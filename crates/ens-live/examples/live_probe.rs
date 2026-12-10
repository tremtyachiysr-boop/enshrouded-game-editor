// Живая проба (этап 1): ТОЛЬКО ЧТЕНИЕ запущенной игры. Отдельный инструмент разработчика —
// в приложение и установщик не входит. Запуск из `editor` (пакет ens-live):
//
//   cargo run --release -p ens-live --example live_probe -- status
//   cargo run --release -p ens-live --example live_probe -- pos [--label "текст"] [--fixture]
//   cargo run --release -p ens-live --example live_probe -- watch [--seconds 120]
//   cargo run --release -p ens-live --example live_probe -- attrs [--seconds N]
//   cargo run --release -p ens-live --example live_probe -- comp --type keen::ecs::FallDamage --size 24 [--seconds N]
//   cargo run --release -p ens-live --example live_probe -- clock [--bytes 4096] [--wait 5] [--wide]
//
// status  — процесс, сборка, модули, сверка .text с файлом, состояние сессии из лога;
// pos     — то же + скан миров, позиция и курс, ближайшие точки карты, сдвиг с прошлого замера;
// watch   — следить: вход/выход из мира, новый скан после потери мира, строки переходов сессии;
// attrs   — показатели своего игрока (этап 3): все слоты атрибутов в серверном и клиентском мирах,
//           NetworkPlayerAttributes; с --seconds — строка при каждом изменении слотов (опыт Э4).
//
// Отчёт печатается и дописывается в `target/probe-live/probe-log.txt`.
// В отчёт и фикстуру не попадают строки из памяти, строки лога (кроме разобранных переходов
// сессии) и полные пути файлов.
use ens_live::live;

#[cfg(not(windows))]
fn main() {
    eprintln!("проба работает только в Windows");
}

#[cfg(windows)]
fn main() {
    app::main();
}

#[cfg(windows)]
mod app {
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant, SystemTime};

    use ens_live::live::attrs::{self, AttrRead, Attributes};
    use ens_live::live::ecs::{self, World, KIND_CLIENT, KIND_SERVER};
    use ens_live::live::mem::{MemRead, SnapshotMem};
    use ens_live::live::pe::{sha256_hex, PeFile};
    use ens_live::live::player::{Frame, Position, PositionReader, Reject};
    use ens_live::live::probe;
    use ens_live::live::process::{find_pids, main_module, single_pid, AttachError, ProcessHandle, ProcessMem};
    use ens_live::live::profile::{self, Profile};
    use ens_live::live::session::{self, Inputs, OwnPlayer, SessionState};

    const GAME_EXE: &str = "enshrouded.exe";
    const LOG_FILE: &str = "enshrouded.log";

    struct Report {
        dir: PathBuf,
        file: Option<std::fs::File>,
    }

    impl Report {
        fn new() -> Report {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/probe-live");
            let file = std::fs::create_dir_all(&dir)
                .and_then(|_| std::fs::OpenOptions::new().create(true).append(true).open(dir.join("probe-log.txt")))
                .ok();
            if file.is_none() {
                eprintln!("(отчёт в файл не пишется)");
            }
            Report { dir, file }
        }
        fn line(&mut self, s: impl AsRef<str>) {
            println!("{}", s.as_ref());
            if let Some(f) = &mut self.file {
                let _ = writeln!(f, "{}", s.as_ref());
            }
        }
    }

    fn now() -> String {
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
    }

    struct Attached {
        mem: ProcessMem,
        profile: Profile,
        pid: u32,
        started: Option<SystemTime>,
        game_dir: PathBuf,
    }

    fn attach_error(e: AttachError) -> String {
        match e {
            AttachError::NotRunning => "игра не запущена".into(),
            AttachError::SeveralProcesses(n) => format!("процессов {GAME_EXE}: {n} — не угадываю, отказ"),
            AttachError::NoAccess(c) => format!("Windows не дала открыть процесс на чтение (код {c})"),
            AttachError::System(c) => format!("ошибка системы (код {c})"),
        }
    }

    /// Подключиться и пройти проверки. Любое сомнение — отказ.
    fn attach(out: &mut Report) -> Result<Attached, String> {
        let pid = single_pid(&find_pids(GAME_EXE).map_err(attach_error)?).map_err(attach_error)?;
        // Пока сборка не опознана, у нас только ProcessHandle — читать им память нечем.
        let handle = ProcessHandle::open(pid).map_err(attach_error)?;
        let started = handle.started();
        out.line(format!("процесс: pid {pid}, права только на чтение"));

        let exe = handle.exe_path().ok_or("не узнал путь к exe процесса")?;
        if !exe.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(GAME_EXE)) {
            return Err("главный модуль процесса называется иначе — отказ".into());
        }
        let bytes = std::fs::read(&exe).map_err(|e| format!("файл exe не читается: {e}"))?;
        let sha = sha256_hex(&bytes);
        // Неизвестная сборка: дальше память не читаем.
        // Неизвестная — как в программе: автоподстройка по коду exe (только чтение файла).
        let profile = match profile::select(&sha) {
            Some(p) => p,
            None => {
                let p = ens_live::live::adapt::adapt_exe(&bytes)
                    .map_err(|e| format!("неизвестная сборка игры (SHA-256 {sha}), автоподстройка не вышла: {e} — чтение выключено"))?;
                out.line(format!("сборка: новая (SHA-256 {sha}) — автоподстройка по профилю Steam {}", p.steam_build));
                p
            }
        };
        out.line(format!("сборка: известна — Steam {}, игра {}", profile.steam_build, profile.internal_build));
        let pe = PeFile::parse(bytes)?;
        let game_dir = exe.parent().ok_or("нет папки игры")?.to_path_buf();
        let mem = handle.into_reader(&profile);

        let modules = mem.modules().map_err(attach_error)?;
        let main = main_module(&modules, GAME_EXE).ok_or("главный модуль не найден в списке модулей (или их несколько)")?;
        probe::check_headers(&mem, main.base, profile.time_date_stamp, profile.size_of_image)?;
        out.line(format!("модуль: база {:#x}, размер {:#x}, заголовок = профиль", main.base, main.size));

        report_modules(out, &modules, main.base, &game_dir);

        let t = Instant::now();
        let text = probe::compare_text(&mem, main.base, &pe)?;
        let verdict = match text.foreign_patches() {
            Some(false) => "СОВПАДАЕТ с файлом".to_string(),
            Some(true) => format!("ОТЛИЧАЕТСЯ от файла: {} байт", text.diff_bytes),
            None => format!("сверен не весь: не прочиталось {} байт", text.unreadable),
        };
        out.line(format!(
            ".text: {verdict} (всего {:.1} МБ, не прочиталось {} байт, {} мс)",
            text.total as f64 / 1048576.0,
            text.unreadable,
            t.elapsed().as_millis()
        ));
        for (rva, len) in &text.ranges {
            out.line(format!("  отличие: RVA {rva:#x}, {len} байт"));
        }

        if text.diff_bytes > 0 {
            out.line("  (отличия — не обязательно трейнер: exe в обёртке Steam; сравнить два запуска)");
        }

        // Решение «можно ли читать» (то же, что будет в программе).
        let d = session::decide_read(&Inputs {
            build_known: Some(true),
            foreign_patches: text.foreign_patches(),
            feature_verified: None,
            backup_done: None,
            own_player: OwnPlayer::Unknown,
            session: SessionState::Unknown,
            players_in_server: None,
        });
        for w in &d.warnings {
            out.line(format!("предупреждение: {}", w.text()));
        }
        if !d.allowed {
            return Err(d.reasons.iter().map(|r| r.text()).collect::<Vec<_>>().join("; "));
        }
        Ok(Attached { mem, profile, pid, started, game_dir })
    }

    /// Только имена файлов: пути могут содержать имя пользователя.
    fn report_modules(out: &mut Report, modules: &[ens_live::live::process::Module], main_base: u64, game_dir: &Path) {
        let low = |p: &Path| p.to_string_lossy().to_lowercase();
        let windir = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()).to_lowercase();
        let game = low(game_dir);
        let (mut system, mut in_game, mut other) = (0, Vec::new(), Vec::new());
        for m in modules.iter().filter(|m| m.base != main_base) {
            let p = low(&m.path);
            if p.starts_with(&windir) {
                system += 1;
            } else if p.starts_with(&game) {
                in_game.push(m.name());
            } else {
                other.push(m.name());
            }
        }
        in_game.sort();
        other.sort();
        out.line(format!("модули: всего {}, системных {system}", modules.len()));
        out.line(format!("  из папки игры: {}", in_game.join(", ")));
        out.line(format!("  из других мест: {}", other.join(", ")));
    }

    struct Log {
        state: SessionState,
        /// (время строки от старта процесса в мс, разобранный переход)
        transitions: Vec<(u64, String)>,
        note: String,
    }

    /// Размер и время изменения лога — чтобы не перечитывать неизменившийся.
    fn log_stamp(a: &Attached) -> Option<(u64, SystemTime)> {
        let m = std::fs::metadata(a.game_dir.join(LOG_FILE)).ok()?;
        Some((m.len(), m.modified().ok()?))
    }

    /// Лог игры (только чтение). Наружу отдаются лишь состояние и разобранные переходы сессии.
    fn read_log(a: &Attached) -> Log {
        let path = a.game_dir.join(LOG_FILE);
        let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let Ok(bytes) = std::fs::read(&path) else {
            return Log { state: SessionState::Unknown, transitions: Vec::new(), note: "лог не читается".into() };
        };
        let text = String::from_utf8_lossy(&bytes);
        let state = session::state_for_process(&text, modified, a.started);
        let fresh = matches!((modified, a.started), (Some(m), Some(p)) if m >= p);
        let age = modified.and_then(|m| SystemTime::now().duration_since(m).ok()).map(|d| d.as_secs());
        let note = format!(
            "{} КБ, изменён {} с назад{}",
            bytes.len() / 1024,
            age.map_or("?".into(), |s| s.to_string()),
            if fresh { "" } else { "; старше запуска игры — не учитывается" }
        );
        Log { state, transitions: if fresh { session::transitions_timed(&text) } else { Vec::new() }, note }
    }

    fn report_session(out: &mut Report, a: &Attached) {
        let log = read_log(a);
        out.line(format!("сессия по логу: {} (лог: {})", log.state.name(), log.note));
        for (_, t) in &log.transitions {
            out.line(format!("  [Session] {t}"));
        }
    }

    fn kind_name(k: u8) -> &'static str {
        match k {
            KIND_SERVER => "серверный",
            1 => "предсказания",
            KIND_CLIENT => "клиентский",
            _ => "неизвестный",
        }
    }

    fn mb(bytes: u64) -> f64 {
        bytes as f64 / 1048576.0
    }

    fn scan(out: &mut Report, a: &Attached) -> Result<Vec<World>, String> {
        let volume = probe::scan_volume(&a.mem, &a.profile.ecs);
        out.line(format!("к чтению при скане: {:.0} МБ", mb(volume)));
        probe::check_scan_volume(volume)?;
        let before = a.mem.working_set();
        let t = Instant::now();
        let worlds = ecs::scan_worlds(&a.mem, &a.profile.ecs, ecs::SCAN_CHUNK).map_err(|e| format!("скан: {e:?}"))?;
        out.line(format!("скан миров: {:.2} с; найдено миров: {}", t.elapsed().as_secs_f64(), worlds.len()));
        let show = |v: Option<u64>| v.map_or("?".to_string(), |v| format!("{:.0}", mb(v)));
        out.line(format!("  память игры в ОЗУ: до скана {} МБ, после {} МБ", show(before), show(a.mem.working_set())));
        for w in &worlds {
            out.line(format!("  мир {:#x}: вид {} ({})", w.base, w.kind, kind_name(w.kind)));
        }
        Ok(worlds)
    }

    fn pos_text(p: &Position) -> String {
        format!("x {:.2}, z {:.2}, высота {:.2}; курс {}", p.x, p.z, p.y, probe::compass(p.yaw))
    }

    fn frame_text(f: &Frame) -> String {
        match f {
            Frame::Accepted(p) => pos_text(p),
            Frame::InMenu => "игрок ещё не в мире (меню/загрузка)".into(),
            Frame::Rejected(r) => format!("кадр отклонён: {r:?}"),
        }
    }

    // С external-data (общая сборка `cargo test --workspace` вместе с src-tauri) точек карты нет.
    #[cfg(feature = "external-data")]
    fn report_nearest(out: &mut Report, _p: &Position) {
        out.line("  точки карты недоступны в этой сборке пробы");
    }

    #[cfg(not(feature = "external-data"))]
    fn report_nearest(out: &mut Report, p: &Position) {
        match probe::map_points(probe::MAP_JSON) {
            Ok(points) => {
                for (d, m) in probe::nearest(&points, p.x, p.z, 3) {
                    out.line(format!(
                        "  на карте рядом: {} [{}] x {:.1}, z {:.1} — {d:.1} м (мы восточнее на {:+.1}, севернее на {:+.1})",
                        m.name,
                        m.group,
                        m.x,
                        m.z,
                        p.x - m.x,
                        p.z - m.z
                    ));
                }
            }
            Err(e) => out.line(format!("карта не разобралась: {e}")),
        }
    }

    /// Прошлый замер: чтобы увидеть сдвиг после шага на север или восток.
    fn report_movement(out: &mut Report, p: &Position, pid: u32) {
        let file = out.dir.join("last-pos.json");
        let prev = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<(u32, f64, f64)>(&t).ok());
        if let Some((prev_pid, x, z)) = prev {
            let same = if prev_pid == pid { "" } else { " (прошлый замер — другой запуск игры)" };
            out.line(format!("  сдвиг с прошлого замера: {}{same}", probe::movement((x, z), (p.x, p.z))));
        }
        if let Ok(t) = serde_json::to_string(&(pid, p.x, p.z)) {
            let _ = std::fs::write(file, t);
        }
    }

    fn cmd_pos(out: &mut Report, a: &Attached, fixture: bool) -> Result<(), String> {
        let worlds = scan(out, a)?;
        let lay = &a.profile.ecs;
        let (s, json) = if fixture {
            let (s, json) = probe::record_survey(&a.mem, lay, &worlds);
            (s, Some(json))
        } else {
            (probe::survey(&a.mem, lay, &worlds), None)
        };
        if s.clients.is_empty() {
            out.line("клиентского мира нет — позиции нет");
        }
        for (w, f) in &s.clients {
            out.line(format!("позиция (мир {w:#x}): {}", frame_text(f)));
            if let Frame::Accepted(p) = f {
                report_nearest(out, p);
                if s.clients.len() == 1 {
                    report_movement(out, p, a.pid);
                }
            }
        }
        for (w, n) in &s.players {
            match n {
                Ok(n) => out.line(format!("игроков в серверном мире {w:#x}: {n}")),
                Err(e) => out.line(format!("игроков в серверном мире {w:#x}: не определено ({e:?})")),
            }
        }
        match &s.own {
            Ok(o) => out.line(format!("свой игрок в серверном мире: найден (id {}), {}", o.id, pos_text(&o.position))),
            Err(e) => out.line(format!("свой игрок в серверном мире: не определён ({e:?})")),
        }
        match json {
            None => {}
            Some(Err(e)) => out.line(format!("фикстура НЕ сохранена: {e}")),
            Some(Ok(j)) => {
                let name = format!("fixture-{}.json", chrono::Local::now().format("%Y%m%d-%H%M%S"));
                std::fs::write(out.dir.join(&name), &j).map_err(|e| format!("фикстура не записалась: {e}"))?;
                let same = SnapshotMem::from_json(&j).map(|m| probe::survey(&m, lay, &worlds) == s);
                out.line(format!(
                    "фикстура: {name}, {:.1} КБ; повтор по ней даёт тот же результат: {}",
                    j.len() as f64 / 1024.0,
                    if same == Ok(true) { "да" } else { "НЕТ (если игрок двигался, это возможно)" }
                ));
            }
        }
        if !a.mem.is_alive() {
            return Err("игра закрылась во время чтения".into());
        }
        Ok(())
    }

    const TICK: Duration = Duration::from_millis(250);

    fn read_text(r: &AttrRead) -> String {
        match r {
            AttrRead::Absent => "нет компонента".into(),
            AttrRead::Bad => "заголовок неправдоподобен".into(),
            AttrRead::Ok(v) => format!(
                "rootId {:#010x}, storageOffset {}, flags {:#04x} ({}), storageCount {}",
                v.root_id,
                v.storage_offset,
                v.flags,
                if v.active { "активен" } else { "НЕ активен" },
                v.storage_count
            ),
        }
    }

    fn slots_of(r: &AttrRead) -> Option<&[i32]> {
        if let AttrRead::Ok(v) = r { Some(&v.slots) } else { None }
    }

    /// Полный отчёт: все слоты всех атрибутов в обоих мирах и NetworkPlayerAttributes.
    fn report_attrs(out: &mut Report, lay: &ens_live::live::profile::EcsLayout, a: &Attributes) {
        out.line(format!("свой игрок: id {} (серверный мир)", a.entity_id));
        for (i, ty) in lay.attributes.iter().enumerate() {
            let sv = &a.server.attrs[i];
            let cl = a.client.as_ref().map(|c| &c.attrs[i]);
            out.line(format!("— {} [текущее = слот {}, максимум = слот {}]", ty.id, ty.current, ty.max));
            out.line(format!("  сервер: {}", read_text(sv)));
            out.line(format!("  клиент: {}", cl.map_or("сущность не прочиталась".to_string(), read_text)));
            for (k, name) in ty.slots.iter().enumerate() {
                let s = slots_of(sv).map_or("—".to_string(), |v| v[k].to_string());
                let c = cl.and_then(slots_of).map_or("—".to_string(), |v| v[k].to_string());
                out.line(format!("    [{k}] {name:<28} сервер {s:>10}   клиент {c:>10}"));
            }
        }
        let net = |m: &Option<std::collections::BTreeMap<String, f64>>| {
            m.as_ref().map_or("нет компонента".to_string(), |m| m.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", "))
        };
        out.line(format!("NetworkPlayerAttributes, сервер: {}", net(&a.server.network)));
        out.line(format!("NetworkPlayerAttributes, клиент: {}", net(&a.client.as_ref().and_then(|c| c.network.clone()))));
    }

    /// Короткая строка для слежения: текущее/максимум по гипотезе и то же из NetworkPlayerAttributes.
    fn attrs_line(lay: &ens_live::live::profile::EcsLayout, a: &Attributes) -> String {
        let net = a.server.network.as_ref().or(a.client.as_ref().and_then(|c| c.network.as_ref()));
        lay.attributes
            .iter()
            .enumerate()
            .map(|(i, ty)| {
                let v = slots_of(&a.server.attrs[i]).map_or("—".into(), |s| format!("{}/{}", s[ty.current], s[ty.max]));
                let n = net
                    .and_then(|m| Some(format!(" (сеть {}/{})", m.get(&ty.id)?, m.get(&format!("{}Max", ty.id))?)))
                    .unwrap_or_default();
                format!("{} {v}{n}", ty.id)
            })
            .collect::<Vec<_>>()
            .join(" | ")
    }

    /// Какие слоты изменились: «stamina[0] 100→93».
    fn slot_changes(lay: &ens_live::live::profile::EcsLayout, old: &Attributes, new: &Attributes) -> Vec<String> {
        let mut out = Vec::new();
        for (i, ty) in lay.attributes.iter().enumerate() {
            if let (Some(a), Some(b)) = (slots_of(&old.server.attrs[i]), slots_of(&new.server.attrs[i])) {
                for k in 0..a.len().min(b.len()) {
                    if a[k] != b[k] {
                        out.push(format!("{}[{k}] {}→{}", ty.id, a[k], b[k]));
                    }
                }
            }
        }
        out
    }

    /// Байты компонента как числа: по 4 байта — hex, f32, i32.
    fn comp_dump(b: &[u8]) -> Vec<String> {
        b.chunks(4)
            .enumerate()
            .map(|(i, c)| {
                let mut w = [0u8; 4];
                w[..c.len()].copy_from_slice(c);
                let (u, f) = (u32::from_le_bytes(w), f32::from_le_bytes(w));
                format!("    +{:#04x}: {u:#010x}  f32 {f:>12.4}  i32 {:>11}", i * 4, u as i32)
            })
            .collect()
    }

    /// Компонент типа `name` у своего игрока в мире `w`: None — типа или компонента нет.
    fn read_comp(a: &Attached, w: u64, id: u32, hash: u32, size: u64) -> Result<Option<Vec<u8>>, ecs::EcsError> {
        let lay = &a.profile.ecs;
        let p = ecs::entity_record_ptr(&a.mem, lay, w, id)?;
        let rec = ecs::read_record(&a.mem, lay, p)?;
        let t = match ecs::type_index(&a.mem, lay, w, hash) {
            Ok(t) => t,
            Err(ecs::EcsError::NotFound) => return Ok(None),
            Err(e) => return Err(e),
        };
        let Some(addr) = ecs::component_addr(&a.mem, lay, &rec, t, size)? else { return Ok(None) };
        let b = a.mem.read_vec(addr, size as usize)?;
        if ecs::read_record(&a.mem, lay, p)? != rec {
            return Err(ecs::EcsError::Torn);
        }
        Ok(Some(b))
    }

    /// Любой компонент своего игрока (исследования этапа 7): тип по полному имени, размер — из выгрузки.
    /// Печатает байты в обоих мирах; с `--seconds` — строку при каждом изменении в серверном мире.
    /// Какие компоненты из списка имён (файл, по имени в строке) есть у своего игрока в серверном и
    /// клиентском мире. Только чтение.
    fn cmd_has(out: &mut Report, a: &Attached, list: &str, filter: Option<String>) -> Result<(), String> {
        let names = std::fs::read_to_string(list).map_err(|e| format!("список {list}: {e}"))?;
        let worlds = scan(out, a)?;
        let lay = &a.profile.ecs;
        let own = ens_live::live::player::own_server_player(&a.mem, lay, &worlds).map_err(|e| format!("свой игрок не найден: {e:?}"))?;
        let client = worlds.iter().find(|w| w.kind == KIND_CLIENT).map(|w| w.base).ok_or("нет клиентского мира")?;
        out.line(format!("свой игрок: id {}", own.id));
        for (what, w) in [("сервер", own.server_world), ("клиент", client)] {
            let p = ecs::entity_record_ptr(&a.mem, lay, w, own.id).map_err(|e| format!("{e:?}"))?;
            let rec = ecs::read_record(&a.mem, lay, p).map_err(|e| format!("{e:?}"))?;
            let (mut known, mut have) = (0, Vec::new());
            for name in names.lines().map(str::trim).filter(|n| !n.is_empty()) {
                let Ok(t) = ecs::type_index(&a.mem, lay, w, ecs::fnv1a32(name.as_bytes())) else { continue };
                known += 1;
                if filter.as_deref().is_some_and(|f| name.contains(f)) {
                    out.line(format!("  {what}: тип {name} в мире есть (индекс {t})"));
                }
                if ecs::has_component(&a.mem, lay, &rec, t).unwrap_or(false) {
                    have.push(name);
                }
            }
            out.line(format!("{what}: типов из списка в мире {known}, у игрока {}:", have.len()));
            have.chunks(6).for_each(|c| out.line(format!("  {}", c.join(", "))));
        }
        Ok(())
    }

    fn cmd_comp(out: &mut Report, a: &Attached, name: &str, size: u64, seconds: Option<u64>) -> Result<(), String> {
        let hash = ecs::fnv1a32(name.as_bytes());
        out.line(format!("компонент {name}: хеш {hash:#010x}, размер {size}"));
        let worlds = scan(out, a)?;
        let lay = &a.profile.ecs;
        let own = ens_live::live::player::own_server_player(&a.mem, lay, &worlds).map_err(|e| format!("свой игрок не найден: {e:?}"))?;
        out.line(format!("свой игрок: id {}", own.id));
        let client = worlds.iter().find(|w| w.kind == KIND_CLIENT).map(|w| w.base).ok_or("нет клиентского мира")?;
        let show = |out: &mut Report, what: &str, r: Result<Option<Vec<u8>>, ecs::EcsError>| match r {
            Ok(Some(b)) => {
                out.line(format!("  {what}:"));
                comp_dump(&b).into_iter().for_each(|l| out.line(l));
            }
            Ok(None) => out.line(format!("  {what}: нет компонента")),
            Err(e) => out.line(format!("  {what}: не прочиталось ({e:?})")),
        };
        let first = read_comp(a, own.server_world, own.id, hash, size);
        show(out, "сервер", first.clone());
        show(out, "клиент", read_comp(a, client, own.id, hash, size));
        let Some(secs) = seconds else { return Ok(()) };
        out.line(format!("[{}] слежение {secs} с за серверным миром", now()));
        let (mut prev, end) = (first.ok().flatten(), Instant::now() + Duration::from_secs(secs));
        while Instant::now() < end {
            std::thread::sleep(TICK);
            if !a.mem.is_alive() {
                return Err("игра закрылась".into());
            }
            if let Ok(cur) = read_comp(a, own.server_world, own.id, hash, size) {
                if cur != prev {
                    out.line(format!("[{}] изменилось:", now()));
                    if let Some(b) = &cur {
                        comp_dump(b).into_iter().for_each(|l| out.line(l));
                    }
                    prev = cur;
                }
            }
        }
        Ok(())
    }

    /// Исследование «Восходящего потока» (30.11): у своего игрока в обоих мирах — `DynamicLocomotion`
    /// (state @+89, flags u16 @+248, бит 6 IsUpdraftDepleted; jumpCount @+341; gliderUpstream* @+392/+396)
    /// и мана (слоты Mana). Опрос каждые 10 мс, строка — только при изменении флагов/состояния/маны.
    /// Плюс: куплен ли узел 3088989644 (UnlockedSkillNodes.knownSkillNodes, сервер).
    fn cmd_updraft(out: &mut Report, a: &Attached, seconds: u64) -> Result<(), String> {
        const LOCO: &str = "keen::ecs::DynamicLocomotion";
        const LOCO_SIZE: u64 = 456;
        let loco = ecs::fnv1a32(LOCO.as_bytes());
        let worlds = scan(out, a)?;
        let lay = &a.profile.ecs;
        let own = ens_live::live::player::own_server_player(&a.mem, lay, &worlds).map_err(|e| format!("свой игрок не найден: {e:?}"))?;
        let client = worlds.iter().find(|w| w.kind == KIND_CLIENT).map(|w| w.base).ok_or("нет клиентского мира")?;
        out.line(format!("свой игрок: id {}; DynamicLocomotion хеш {loco:#010x}", own.id));
        // Узел дерева.
        let usn = ecs::fnv1a32(b"keen::ecs::UnlockedSkillNodes");
        match read_comp(a, own.server_world, own.id, usn, 2316) {
            Ok(Some(b)) => {
                let ids: Vec<u32> = (0..256).map(|i| u32_at(&b, 4 + 4 * i)).collect();
                let pos = ids.iter().position(|&x| x == 3_088_989_644);
                out.line(format!(
                    "UnlockedSkillNodes (хеш {usn:#010x}): initialized {}, узлов ≠0: {}, Updraft 3088989644: {}",
                    b[0],
                    ids.iter().filter(|&&x| x != 0).count(),
                    pos.map_or("НЕ куплен".into(), |i| format!("куплен, слот {i}, unlockLevel {}", b[2052 + i]))
                ));
            }
            Ok(None) => out.line("UnlockedSkillNodes: нет компонента у своего игрока (сервер)"),
            Err(e) => out.line(format!("UnlockedSkillNodes: не прочиталось ({e:?})")),
        }
        let pick = |b: &[u8]| -> String {
            let flags = u16::from_le_bytes([b[248], b[249]]);
            let f = |o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap());
            format!(
                "state {:>2} prev {:>2} flags {flags:#06x} depleted {} jumps {} upF {:.3} upUp {:.3}",
                b[89],
                b[90],
                (flags >> 6) & 1,
                b[341],
                f(392),
                f(396)
            )
        };
        let mana_t = lay.attributes.iter().find(|t| t.id == "mana").ok_or("в профиле нет маны")?.clone();
        let mana = |w: u64| -> String {
            match read_comp(a, w, own.id, mana_t.ty.hash, mana_t.ty.size) {
                Ok(Some(b)) => match attrs::decode_attr(&b, mana_t.slots.len()) {
                    AttrRead::Ok(v) => format!("{}/{}", v.slots[mana_t.current], v.slots[mana_t.max]),
                    _ => "плохой заголовок".into(),
                },
                Ok(None) => "нет".into(),
                Err(_) => "?".into(),
            }
        };
        let line = || -> String {
            let s = read_comp(a, own.server_world, own.id, loco, LOCO_SIZE);
            let c = read_comp(a, client, own.id, loco, LOCO_SIZE);
            let t = |r: Result<Option<Vec<u8>>, ecs::EcsError>| match r {
                Ok(Some(b)) => pick(&b),
                Ok(None) => "нет компонента".into(),
                Err(e) => format!("не прочиталось {e:?}"),
            };
            // Сетевая копия: DynamicNetworkLocomotion (64 байта): state u8 @+36, flags u16 @+38.
            let net = |w: u64| match read_comp(a, w, own.id, ecs::fnv1a32(b"keen::ecs::DynamicNetworkLocomotion"), 64) {
                Ok(Some(b)) => format!("net state {} flags {:#06x}", b[36], u16::from_le_bytes([b[38], b[39]])),
                Ok(None) => "net нет".into(),
                Err(e) => format!("net ? {e:?}"),
            };
            format!("СЕРВЕР {} {} мана {} || КЛИЕНТ {} {}", t(s), net(own.server_world), mana(own.server_world), t(c), net(client))
        };
        // Где ещё есть DynamicLocomotion: тип в реестре клиента и сущности 1…20000 с этим компонентом.
        for (name, w) in [("клиент", client), ("сервер", own.server_world)] {
            match ecs::type_index(&a.mem, lay, w, loco) {
                Ok(t) => {
                    let mut found = Vec::new();
                    for id in 1..20_000u32 {
                        let Ok(p) = ecs::entity_record_ptr(&a.mem, lay, w, id) else { continue };
                        let Ok(rec) = ecs::read_record(&a.mem, lay, p) else { continue };
                        if ecs::has_component(&a.mem, lay, &rec, t).unwrap_or(false) {
                            found.push(id);
                        }
                    }
                    out.line(format!("{name}: тип DynamicLocomotion есть (индекс {t}), у сущностей: {found:?}"));
                }
                Err(e) => out.line(format!("{name}: тип DynamicLocomotion в реестре не найден ({e:?})")),
            }
        }
        let mut prev = line();
        out.line(format!("[{}] {prev}", now()));
        out.line(format!("[{}] слежение {seconds} с, шаг 10 мс", now()));
        let end = Instant::now() + Duration::from_secs(seconds);
        while Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
            if !a.mem.is_alive() {
                return Err("игра закрылась".into());
            }
            let cur = line();
            if cur != prev {
                out.line(format!("[{}] {cur}", now()));
                prev = cur;
            }
        }
        Ok(())
    }

    /// Телепорт (исследование 02.12, только чтение): как игра сама переносит игрока. Каждые 10 мс —
    /// позиция в обоих мирах, счётчики TeleportCount, компонент Teleport, версии действий телепорта
    /// (клиентский ввод, серверная копия ввода, «использовано сервером»), FallDamage. Строка — при
    /// изменении любого счётчика или при скачке позиции больше 5 м за тик.
    fn cmd_tp(out: &mut Report, a: &Attached, seconds: u64, write: Option<(&str, f64, f64)>) -> Result<(), String> {
        let h = |n: &str| ecs::fnv1a32(n.as_bytes());
        let worlds = scan(out, a)?;
        let lay = &a.profile.ecs;
        let own = ens_live::live::player::own_server_player(&a.mem, lay, &worlds).map_err(|e| format!("свой игрок не найден: {e:?}"))?;
        let client = worlds.iter().find(|w| w.kind == KIND_CLIENT).map(|w| w.base).ok_or("нет клиентского мира")?;
        let (sw, id) = (own.server_world, own.id);
        out.line(format!("свой игрок: id {id}"));
        let u32a = |b: &[u8], o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        let f32a = |b: &[u8], o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        let i64m = |b: &[u8], o: usize| i64::from_le_bytes(b[o..o + 8].try_into().unwrap()) as f64 / 4294967296.0;
        let pos3 = |b: &[u8], o: usize| (i64m(b, o), i64m(b, o + 8), i64m(b, o + 16));
        let ptxt = |p: (f64, f64, f64)| format!("{:.2}/{:.2}/{:.2}", p.0, p.1, p.2);
        // (ключ без позиций, позиция сервера, строка)
        let sample = || -> (String, Option<(f64, f64, f64)>, String) {
            let rc = |w: u64, n: &str, size: u64| read_comp(a, w, id, h(n), size).ok().flatten();
            let sct = rc(sw, "keen::ecs::CurrentTransform", 56).map(|b| pos3(&b, 0));
            let cct = rc(client, "keen::ecs::CurrentTransform", 56).map(|b| pos3(&b, 0));
            let lt = rc(sw, "keen::ecs::LastTransform", 72);
            let tc = |w: u64| rc(w, "keen::ecs::TeleportCount", 16).map_or("нет".into(), |b| format!("{}", b[0]));
            let tel = rc(sw, "keen::ecs::Teleport", 80).map_or("нет".into(), |b| {
                format!("цель {} ent {} applied {} search {}", ptxt(pos3(&b, 0)), u32a(&b, 0x38), b[0x48], b[0x49])
            });
            let cons = rc(sw, "keen::ecs::ServerConsumedPlayerInput", 224)
                .map_or("нет".into(), |b| format!("tp {} admTp {} wp {}", u32a(&b, 0x54), u32a(&b, 0xac), u32a(&b, 0x64)));
            let pin = rc(sw, "keen::ecs::PlayerInput", 1480).map_or("нет".into(), |b| {
                let t = 0x8 + 0x16c;
                let ad = 0x3c8 + 0x74;
                format!(
                    "tp(ent {} type {} v {}) adm(v {} pos {:.1}/{:.1}/{:.1} search {}) wp v {}",
                    u32a(&b, t), b[t + 4], u32a(&b, t + 8), u32a(&b, ad + 0x24), f32a(&b, ad), f32a(&b, ad + 4), f32a(&b, ad + 8), b[ad + 0x20], u32a(&b, 0x8 + 0x238 + 0x1c)
                )
            });
            let cin = rc(client, "keen::ecs::ClientPlayerInput", 1544).map_or("нет".into(), |b| {
                let t = 0x16c;
                let ad = 0x3c0 + 0x74;
                format!("tp(ent {} type {} v {}) adm v {} wp v {}", u32a(&b, t), b[t + 4], u32a(&b, t + 8), u32a(&b, ad + 0x24), u32a(&b, 0x238 + 0x1c))
            });
            let fd = rc(sw, "keen::ecs::FallDamage", 16).map_or("нет".into(), |b| format!("{} {:.1}", u32a(&b, 0), f32a(&b, 4)));
            let key = format!("TC с{} к{} | Teleport {tel} | consumed {cons} | серв.ввод {pin} | клиент.ввод {cin} | падение {fd}", tc(sw), tc(client));
            let vel = lt.as_ref().map_or("?".into(), |b| format!("{:.1}/{:.1}/{:.1}", f32a(b, 0x38), f32a(b, 0x3c), f32a(b, 0x40)));
            let line = format!(
                "сервер {} (земля по карте {}) клиент {} last {} v {vel} | {key}",
                sct.map_or("?".into(), ptxt),
                sct.and_then(|p| ens_live::live::ground::ground_at(p.0, p.2, 1)).map_or("?".into(), |g| format!("{:.1}, рядом до {:.1}", g.surface, g.highest_near)),
                cct.map_or("?".into(), ptxt),
                lt.as_ref().map_or("?".into(), |b| ptxt(pos3(b, 0)))
            );
            (key, sct, line)
        };
        let (mut key, mut pos, line) = sample();
        out.line(format!("[{}] {line}", now()));
        #[cfg(feature = "trainer-write")]
        let writer = match write {
            Some((mode, x, z)) => Some((tp_write(out, a, &worlds, client, mode, x, z)?, std::cell::Cell::new(0u32), std::cell::Cell::new(false))),
            None => None,
        };
        #[cfg(not(feature = "trainer-write"))]
        if write.is_some() {
            return Err("запись не встроена".into());
        }
        out.line(format!("[{}] слежение {seconds} с, шаг 10 мс", now()));
        let end = Instant::now() + Duration::from_secs(seconds);
        let mut last_print = Instant::now();
        while Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
            if !a.mem.is_alive() {
                return Err("игра закрылась".into());
            }
            let (k, p, line) = sample();
            #[cfg(feature = "trainer-write")]
            if let Some(((w, target), replaced, below)) = &writer {
                fall_guard(out, a, sw, id, w, p);
                // Страховка: ниже земли по карте больше 3 м — вернуть в точку над землёй (не больше 5 раз).
                if let Some(pp) = p {
                    let g = ens_live::live::ground::ground_at(pp.0, pp.2, 0);
                    let low = g.is_some_and(|g| pp.1 < g.surface - 3.0);
                    let twice = low && below.get();
                    below.set(low);
                    if twice && replaced.get() < 5 {
                        replaced.set(replaced.get() + 1);
                        out.line(format!("  ПРОВАЛ: высота {:.1}, земля {:.1} — возвращаю в цель (раз {})", pp.1, g.unwrap().surface, replaced.get()));
                        if let Err(e) = put_player(out, a, w, sw, id, *target) {
                            out.line(format!("  возврат не вышел: {e}"));
                        }
                    }
                }
            }
            let jump = match (pos, p) {
                (Some(a), Some(b)) => ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2) + (a.2 - b.2).powi(2)).sqrt() > 5.0,
                _ => pos.is_some() != p.is_some(),
            };
            if k != key || jump || last_print.elapsed() > Duration::from_secs(5) {
                out.line(format!("[{}]{} {line}", now(), if jump { " СКАЧОК" } else { "" }));
                last_print = Instant::now();
            }
            key = k;
            pos = p;
        }
        Ok(())
    }

    /// Адрес компонента своего игрока: (указатель записи, запись, адрес компонента).
    #[cfg(feature = "trainer-write")]
    fn comp_at(a: &Attached, w: u64, id: u32, name: &str, size: u64) -> Result<(u64, ecs::EntityRecord, u64), String> {
        let lay = &a.profile.ecs;
        let p = ecs::entity_record_ptr(&a.mem, lay, w, id).map_err(|e| format!("{name}: {e:?}"))?;
        let rec = ecs::read_record(&a.mem, lay, p).map_err(|e| format!("{name}: {e:?}"))?;
        let t = ecs::type_index(&a.mem, lay, w, ecs::fnv1a32(name.as_bytes())).map_err(|e| format!("{name}: тип {e:?}"))?;
        let addr = ecs::component_addr(&a.mem, lay, &rec, t, size).map_err(|e| format!("{name}: {e:?}"))?.ok_or(format!("{name}: нет компонента"))?;
        Ok((p, rec, addr))
    }

    /// ОПЫТ 02.12 (по команде пользователя, тестовый персонаж): перенос своего игрока в (x, z).
    /// `admin` — встроенная команда игры AdminTeleport в клиентском вводе (поиск места приземления);
    /// `direct` — как серверная программа teleport: LastTransform, CurrentTransform, TeleportCount + 1.
    #[cfg(feature = "trainer-write")]
    fn tp_write(out: &mut Report, a: &Attached, worlds: &[World], client: u64, mode: &str, x: f64, z: f64) -> Result<(ens_live::trainer::writer::ProcessWriter, (f64, f64, f64)), String> {
        use ens_live::live::ground::{ground_at, on_land};
        use ens_live::trainer::hold::MemWrite;
        let lay = &a.profile.ecs;
        if !on_land(x, z) {
            return Err("точка вне суши — отказ".into());
        }
        let g = ground_at(x, z, 1).ok_or("нет высоты")?;
        let y = g.highest_near.max(g.surface) + 1.5;
        let own = ens_live::live::player::own_server_player(&a.mem, lay, worlds).map_err(|e| format!("свой игрок: {e:?}"))?;
        let d = ((own.position.x - x).powi(2) + (own.position.z - z).powi(2)).sqrt();
        out.line(format!("ЗАПИСЬ {mode}: цель {x:.2}/{y:.2}/{z:.2} (земля {:.2}, рядом до {:.2}), до цели {d:.0} м", g.surface, g.highest_near));
        let started = a.started.ok_or("нет времени запуска")?;
        let w = ens_live::trainer::writer::ProcessWriter::open(a.pid, started).map_err(|c| format!("запись не открылась ({c})"))?;
        let wr = |addr: u64, b: &[u8]| w.write(addr, b).map_err(|e| format!("запись {addr:#x}: {e:?}"));
        match mode {
            "admin" => {
                let (p, rec, base) = comp_at(a, client, own.id, "keen::ecs::ClientPlayerInput", 1544)?;
                let cur = a.mem.read_vec(base, 1544).map_err(|e| format!("{e:?}"))?;
                let u = |o: usize| u32::from_le_bytes(cur[o..o + 4].try_into().unwrap());
                let ad = 0x3c0 + 0x74;
                let ver = [u(0x16c + 8), u(0x238 + 0x1c), u(ad + 0x24)].into_iter().max().unwrap_or(0).wrapping_add(1);
                let t = base + ad as u64;
                let f = |v: f32| v.to_le_bytes();
                let cat = |a: [u8; 4], b: [u8; 4]| [a, b].concat();
                wr(t, &cat(f(x as f32), f(y as f32)))?;
                wr(t + 8, &cat(f(z as f32), f(1.0)))?;
                wr(t + 0x10, &cat(f(0.0), f(0.0)))?;
                wr(t + 0x18, &cat(f(0.0), f(1.0)))?;
                wr(t + 0x20, &[1])?;
                if ecs::read_record(&a.mem, lay, p).ok() != Some(rec) {
                    return Err("запись сущности изменилась — версию не пишу".into());
                }
                wr(t + 0x24, &ver.to_le_bytes())?;
                out.line(format!("  записано: adminTeleport, версия {ver}"));
            }
            "direct" => put_player(out, a, &w, own.server_world, own.id, (x, y, z))?,
            _ => return Err("режим: admin или direct".into()),
        }
        Ok((w, (x, y, z)))
    }

    /// Серверная позиция своего игрока, как программа игры teleport: LastTransform (позиция, скорость 0),
    /// CurrentTransform, TeleportCount + 1. Запись сущности сверяется до и после.
    #[cfg(feature = "trainer-write")]
    fn put_player(out: &mut Report, a: &Attached, w: &ens_live::trainer::writer::ProcessWriter, sw: u64, id: u32, (x, y, z): (f64, f64, f64)) -> Result<(), String> {
        use ens_live::trainer::hold::MemWrite;
        let lay = &a.profile.ecs;
        let wr = |addr: u64, b: &[u8]| w.write(addr, b).map_err(|e| format!("запись {addr:#x}: {e:?}"));
        let (p, rec, lt) = comp_at(a, sw, id, "keen::ecs::LastTransform", 72)?;
        let (_, _, ct) = comp_at(a, sw, id, "keen::ecs::CurrentTransform", 56)?;
        let (_, _, tc) = comp_at(a, sw, id, "keen::ecs::TeleportCount", 16)?;
        let q = |v: f64| ((v * 4294967296.0) as i64).to_le_bytes();
        let counter = a.mem.read_vec(tc, 1).map_err(|e| format!("{e:?}"))?[0];
        if ecs::read_record(&a.mem, lay, p).ok() != Some(rec) {
            return Err("запись сущности изменилась — отказ".into());
        }
        let block = [q(x), q(y), q(z)].concat();
        for base in [lt, ct] {
            w.write_block(base, &block).map_err(|e| format!("запись {base:#x}: {e:?}"))?;
        }
        wr(lt + 0x38, &[0; 8])?;
        wr(lt + 0x40, &[0; 4])?;
        wr(tc, &[counter.wrapping_add(1)])?;
        if ecs::read_record(&a.mem, lay, p).ok() != Some(rec) {
            out.line("  ВНИМАНИЕ: запись сущности изменилась во время записи");
        }
        out.line(format!("  записано: позиция {x:.2}/{y:.2}/{z:.2}, TeleportCount {counter} -> {}", counter.wrapping_add(1)));
        Ok(())
    }

    /// После опыта: пока свой игрок в воздухе, высота начала падения не выше текущей (без урона).
    #[cfg(feature = "trainer-write")]
    fn fall_guard(out: &mut Report, a: &Attached, sw: u64, id: u32, w: &ens_live::trainer::writer::ProcessWriter, pos: Option<(f64, f64, f64)>) {
        use ens_live::trainer::hold::MemWrite;
        let Some((_, y, _)) = pos else { return };
        let Ok((_, _, addr)) = comp_at(a, sw, id, "keen::ecs::FallDamage", 16) else { return };
        let Ok(b) = a.mem.read_vec(addr, 8) else { return };
        let flag = u32::from_le_bytes(b[0..4].try_into().unwrap());
        let start = f32::from_le_bytes(b[4..8].try_into().unwrap());
        if flag == 1 && start.is_finite() && start > y as f32 + 0.5 && start - (y as f32) < 5000.0 && w.write(addr + 4, &(y as f32).to_le_bytes()).is_ok() {
            out.line(format!("  без урона: высота начала падения {start:.1} -> {y:.1}"));
        }
    }

    fn u32_at(b: &[u8], o: usize) -> u32 {
        u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
    }

    /// Инвентари своего игрока (часть 3, только чтение): InventorySetup → сущности-инвентари → ячейки
    /// ItemStack (id предмета, count, pide) → у pide: Durability (атрибут: слоты @+8/+12), NetworkDurability,
    /// ItemState. Серверный мир; клиентский — для сравнения count.
    fn cmd_inv(out: &mut Report, a: &Attached) -> Result<(), String> {
        let h = |n: &str| ecs::fnv1a32(n.as_bytes());
        let worlds = scan(out, a)?;
        let lay = &a.profile.ecs;
        let own = ens_live::live::player::own_server_player(&a.mem, lay, &worlds).map_err(|e| format!("свой игрок не найден: {e:?}"))?;
        let client = worlds.iter().find(|w| w.kind == KIND_CLIENT).map(|w| w.base).ok_or("нет клиентского мира")?;
        let sw = own.server_world;
        out.line(format!("свой игрок: id {}", own.id));
        for (what, w) in [("сервер", sw), ("клиент", client)] {
            let setup = read_comp(a, w, own.id, h("keen::ecs::InventorySetup"), 84);
            let Ok(Some(s)) = setup else {
                out.line(format!("InventorySetup ({what}): {setup:?}"));
                continue;
            };
            let links: Vec<(u32, u8)> = (0..16).map(|i| (u32_at(&s, 4 * i), s[0x40 + i])).collect();
            out.line(format!("InventorySetup ({what}): flags {:#04x} generic {} available {} init {}", s[0x50], s[0x51], s[0x52], s[0x53]));
            out.line(format!("  ссылки (id:категория): {}", links.iter().filter(|l| l.0 != 0).map(|(i, c)| format!("{i}:{c}")).collect::<Vec<_>>().join(" ")));
            // Вложенные наборы (рюкзак несёт свой InventorySetup): ссылки на уровень глубже.
            let mut links = links;
            for (id, _) in links.clone().into_iter().filter(|l| l.0 != 0) {
                if let Ok(Some(s2)) = read_comp(a, w, id, h("keen::ecs::InventorySetup"), 84) {
                    let sub: Vec<(u32, u8)> = (0..16).map(|i| (u32_at(&s2, 4 * i), s2[0x40 + i])).filter(|l| l.0 != 0).collect();
                    out.line(format!("  у {id} свой InventorySetup: flags {:#04x}, ссылки {}", s2[0x50], sub.iter().map(|(i, c)| format!("{i}:{c}")).collect::<Vec<_>>().join(" ")));
                    links.extend(sub);
                }
            }
            for (inv, cat) in links.into_iter().filter(|l| l.0 != 0) {
                match read_comp(a, w, inv, h("keen::ecs::Inventory"), 96) {
                    Ok(Some(b)) => {
                        out.line(format!("  инвентарь {inv} (категория {cat}):"));
                        for k in 0..8 {
                            let (id, count, pide) = (u32_at(&b, 12 * k), u32_at(&b, 12 * k + 4), u32_at(&b, 12 * k + 8));
                            if id == 0 && count == 0 && pide == 0 {
                                continue;
                            }
                            let mut line = format!("    [{k}] item {id} count {count} pide {pide}");
                            if pide != 0 && what == "сервер" {
                                if let Ok(Some(d)) = read_comp(a, w, pide, h("keen::ecs::Durability"), 16) {
                                    line += &format!(" | Durability root {:#x} off {} flags {:#x} cnt {} = {} / {}", u32_at(&d, 0), u16::from_le_bytes([d[4], d[5]]), d[6], d[7], u32_at(&d, 8) as i32, u32_at(&d, 12) as i32);
                                }
                                if let Ok(Some(n)) = read_comp(a, w, pide, h("keen::ecs::NetworkDurability"), 4) {
                                    line += &format!(" | net {} / {}", u16::from_le_bytes([n[0], n[1]]), u16::from_le_bytes([n[2], n[3]]));
                                }
                                if let Ok(Some(st)) = read_comp(a, w, pide, h("keen::ecs::ItemState"), 20) {
                                    line += &format!(" | state {:#06x}", u16::from_le_bytes([st[0xE], st[0xF]]));
                                }
                            }
                            out.line(line);
                        }
                    }
                    r => out.line(format!("  инвентарь {inv} (категория {cat}): {r:?}")),
                }
            }
        }
        Ok(())
    }

    /// Показатели своего игрока (этап 3): полный отчёт, с `--seconds N` — ещё и слежение за изменениями.
    fn cmd_attrs(out: &mut Report, a: &Attached, seconds: Option<u64>) -> Result<(), String> {
        let worlds = scan(out, a)?;
        let lay = &a.profile.ecs;
        let clients: Vec<&World> = worlds.iter().filter(|w| w.kind == KIND_CLIENT).collect();
        let [client] = clients[..] else {
            return Err(format!("клиентских миров: {} — не выбираю", clients.len()));
        };
        let mut reader = PositionReader::new(client.base);
        match reader.tick(&a.mem, lay) {
            Frame::Accepted(p) => out.line(format!("позиция: {}", pos_text(&p))),
            other => return Err(format!("позиция не читается: {}", frame_text(&other))),
        }
        let read = |tries: u32| {
            let mut last = Err(ecs::EcsError::NotFound);
            for _ in 0..tries {
                last = attrs::read_attributes(&a.mem, lay, client.base, &worlds);
                if last != Err(ecs::EcsError::Torn) {
                    break;
                }
            }
            last
        };
        let first = read(5).map_err(|e| format!("показатели не читаются: {e:?}"))?;
        report_attrs(out, lay, &first);
        let Some(secs) = seconds else { return Ok(()) };
        out.line(format!("[{}] слежение {secs} с: строка — при каждом изменении слотов", now()));
        out.line(format!("[{}] {}", now(), attrs_line(lay, &first)));
        let (mut prev, end, mut torn, mut fails) = (first, Instant::now() + Duration::from_secs(secs), 0u32, 0u32);
        while Instant::now() < end {
            std::thread::sleep(TICK);
            if !a.mem.is_alive() {
                return Err("игра закрылась".into());
            }
            match read(1) {
                Ok(cur) => {
                    let ch = slot_changes(lay, &prev, &cur);
                    if !ch.is_empty() || cur.entity_id != prev.entity_id {
                        out.line(format!("[{}] {}", now(), attrs_line(lay, &cur)));
                        out.line(format!("    изменилось: {}", ch.join(", ")));
                    }
                    prev = cur;
                }
                Err(ecs::EcsError::Torn) => torn += 1,
                Err(e) => {
                    fails += 1;
                    if fails <= 3 {
                        out.line(format!("[{}] не прочиталось: {e:?}", now()));
                    }
                }
            }
        }
        out.line(format!("итог: «рваных» чтений {torn}, отказов {fails}"));
        report_attrs(out, lay, &prev);
        Ok(())
    }

    /// Запись, которая ничего не пишет: проба остаётся только чтением.
    struct NoWrite;
    impl ens_live::trainer::hold::MemWrite for NoWrite {
        fn write(&self, _addr: u64, _bytes: &[u8]) -> Result<(), ens_live::live::mem::MemError> {
            Ok(())
        }
    }

    /// Те же проверки, что делает трейнер для «держать» атрибута `id` (hold_once), каждые 20 мс,
    /// без записи. Печатает каждую смену результата: так видно, какой отказ выключил функцию
    /// (например, при быстром перемещении игры между шпилями). Ecs-ошибки → новый скан миров.
    fn cmd_holdwatch(out: &mut Report, a: &Attached, id: &str, seconds: u64) -> Result<(), String> {
        use ens_live::trainer::hold::{hold_once, Outcome};
        let lay = &a.profile.ecs;
        let attr = lay.attributes.iter().find(|x| x.id == id).ok_or_else(|| format!("атрибута {id} в профиле нет"))?.clone();
        let mut worlds = scan(out, a)?;
        let end = Instant::now() + Duration::from_secs(seconds);
        let mut root: Option<u32> = None;
        let mut last = String::new();
        let mut counts: std::collections::BTreeMap<String, u32> = Default::default();
        out.line(format!("[{}] слежу за «{id}» {seconds} с (каждые 20 мс, без записи)", now()));
        while Instant::now() < end {
            if !a.mem.is_alive() {
                return Err("игра закрылась".into());
            }
            let client = worlds.iter().find(|w| w.kind == KIND_CLIENT).map(|w| w.base);
            let res = match client {
                Some(c) => hold_once(&a.mem, &NoWrite, lay, c, &worlds, &attr, root),
                None => Err(ens_live::trainer::hold::Refuse::Ecs(ecs::EcsError::NotFound)),
            };
            let text = match &res {
                Ok(Outcome::Full { root_id, value }) => format!("Full (root {root_id:#x}, {value})"),
                Ok(Outcome::Topped { root_id, from, to }) => format!("Topped (root {root_id:#x}, {from}→{to})"),
                Ok(Outcome::Dead { root_id }) => format!("Dead (root {root_id:#x})"),
                Err(e) => format!("{e:?}"),
            };
            let kind = text.split(|c: char| c == ' ' || c == '(').next().unwrap_or("").to_string();
            *counts.entry(kind.clone()).or_default() += 1;
            if let Ok(o) = &res {
                root.get_or_insert(o.root_id());
            }
            let show = if kind == "Topped" || kind == "Full" { "ok".to_string() } else { text.clone() };
            if show != last {
                out.line(format!("[{}] {text}", now()));
                last = show;
            }
            if matches!(res, Err(ens_live::trainer::hold::Refuse::Ecs(_))) {
                if let Ok(w) = ecs::scan_worlds(&a.mem, lay, ecs::SCAN_CHUNK) {
                    worlds = w;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        out.line(format!("итог: {}", counts.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", ")));
        Ok(())
    }

    fn cmd_watch(out: &mut Report, a: &Attached, seconds: u64) -> Result<(), String> {
        let lay = &a.profile.ecs;
        let end = Instant::now() + Duration::from_secs(seconds);
        let mut reader: Option<PositionReader> = None;
        let mut next_scan = Instant::now();
        let mut next_log = Instant::now();
        let mut seen = 0usize; // сколько переходов сессии уже показано
        let mut stamp = None;
        let mut first_log = true;
        let mut failed_scans = 0u32;
        let mut state = String::new();
        let mut shown: Option<(Instant, f64, f64)> = None;
        let (mut ticks, mut accepted, mut torn) = (0u32, 0u32, 0u32);
        out.line(format!("слежу {seconds} с…"));
        while Instant::now() < end {
            if !a.mem.is_alive() {
                out.line(format!("[{}] игра закрылась", now()));
                break;
            }
            if Instant::now() >= next_log {
                next_log = Instant::now() + Duration::from_secs(1);
                let now_stamp = log_stamp(a);
                if first_log || now_stamp != stamp {
                    stamp = now_stamp;
                    let log = read_log(a);
                    if log.transitions.len() < seen {
                        seen = 0;
                    }
                    let fresh = &log.transitions[seen..];
                    for (ms, t) in fresh {
                        // Прошлые переходы показываем как есть; у новых — насколько отстал лог.
                        let lag = (!first_log).then(|| probe::log_lag(a.started, SystemTime::now(), *ms)).flatten();
                        let lag = lag.map_or(String::new(), |s| format!(" (замечен через ~{s:.0} с)"));
                        out.line(format!("[{}] [Session] {t}{lag}", now()));
                    }
                    if first_log || !fresh.is_empty() {
                        out.line(format!("[{}] состояние по логу: {} (лог: {})", now(), log.state.name(), log.note));
                    }
                    // Новый переход — повод искать мир сразу, не дожидаясь паузы.
                    if !first_log && !fresh.is_empty() && reader.is_none() {
                        failed_scans = 0;
                        next_scan = Instant::now() + Duration::from_secs(3);
                    }
                    seen = log.transitions.len();
                    first_log = false;
                }
            }
            if reader.is_none() && Instant::now() >= next_scan {
                out.line(format!("[{}] ищу мир…", now()));
                let worlds = scan(out, a)?;
                let clients: Vec<&World> = worlds.iter().filter(|w| w.kind == KIND_CLIENT).collect();
                if let [c] = clients[..] {
                    reader = Some(PositionReader::new(c.base));
                    failed_scans = 0;
                    state.clear();
                } else {
                    let pause = probe::rescan_pause(failed_scans);
                    failed_scans += 1;
                    out.line(format!(
                        "  клиентских миров: {} — не выбираю; следующий поиск через {} с",
                        clients.len(),
                        pause.as_secs()
                    ));
                    next_scan = Instant::now() + pause;
                }
            }
            if let Some(r) = &mut reader {
                let f = r.tick(&a.mem, lay);
                ticks += 1;
                let key = match f {
                    Frame::Accepted(p) => {
                        accepted += 1;
                        let due = shown.map_or(true, |(t, x, z)| t.elapsed() >= Duration::from_secs(5) || (p.x - x).hypot(p.z - z) >= 3.0);
                        if due || state != "позиция" {
                            out.line(format!("[{}] {}", now(), pos_text(&p)));
                            shown = Some((Instant::now(), p.x, p.z));
                        }
                        "позиция".to_string()
                    }
                    other => {
                        if other == Frame::Rejected(Reject::Torn) {
                            torn += 1;
                        }
                        let t = frame_text(&other);
                        if t != state {
                            out.line(format!("[{}] {t}", now()));
                        }
                        t
                    }
                };
                state = key;
                if f == Frame::Rejected(Reject::WorldLost) {
                    reader = None;
                    shown = None;
                    next_scan = Instant::now();
                }
            }
            std::thread::sleep(TICK);
        }
        out.line(format!("итог слежения: кадров {ticks}, принято {accepted}, «рваных» {torn}"));
        Ok(())
    }

    /// Самая длинная строка из печатных ASCII (имя типа синглтона лежит в его записи).
    fn ascii_run(b: &[u8]) -> String {
        let (mut best, mut cur) = (String::new(), String::new());
        for &c in b {
            if (c.is_ascii_alphanumeric() || c == b'_' || c == b':') && cur.len() < 80 {
                cur.push(c as char);
            } else {
                if cur.len() > best.len() {
                    best = std::mem::take(&mut cur);
                }
                cur.clear();
            }
        }
        if cur.len() > best.len() { cur } else { best }
    }

    /// Прочитать до `max` байт с `addr` кусками по 256 — сколько прочитается подряд.
    fn read_upto(a: &Attached, addr: u64, max: usize) -> Vec<u8> {
        let mut v = Vec::new();
        while v.len() < max {
            match a.mem.read_vec(addr + v.len() as u64, 256) {
                Ok(b) => v.extend_from_slice(&b),
                Err(_) => break,
            }
        }
        v
    }

    fn i64s(b: &[u8]) -> impl Iterator<Item = (usize, i64)> + '_ {
        b.chunks_exact(8).enumerate().map(|(i, c)| (i * 8, i64::from_le_bytes(c.try_into().unwrap())))
    }

    const HOUR_NS: f64 = 3.6e12;

    fn clock_text(v: i64) -> String {
        let h = (v as f64 / HOUR_NS).rem_euclid(24.0);
        format!("{:.3} ч всего, {:02}:{:02} суток", v as f64 / HOUR_NS, h as u32, ((h.fract()) * 60.0) as u32)
    }

    /// Исследование времени суток и погоды (05.12): ТОЛЬКО ЧТЕНИЕ.
    /// Синглтоны всех миров (имя, указатель) и в их данных (до `bytes`) — int64, которые растут
    /// быстрее реального времени (игровые часы, нс) или вровень с ним (часы ECS), и f32 1…200.
    /// `--wide`: то же по всей памяти, которую перебирает скан миров (только int64, только «быстрые»).
    fn cmd_clock(out: &mut Report, a: &Attached, bytes: usize, wait: u64, wide: bool) -> Result<(), String> {
        let worlds = scan(out, a)?;
        let lay = &a.profile.ecs;
        let mut snaps: Vec<(String, u64, Vec<u8>)> = Vec::new();
        for w in &worlds {
            let arr = a.mem.read_u64(w.base + lay.singleton_array).map_err(|e| format!("{e:?}"))?;
            let count = a.mem.read_u64(w.base + lay.singleton_count).map_err(|e| format!("{e:?}"))?;
            out.line(format!("мир {:#x} ({}): синглтонов {count}", w.base, kind_name(w.kind)));
            for i in 0..count.min(4096) {
                let e = arr + i * lay.singleton_stride;
                let Ok(entry) = a.mem.read_vec(e, lay.singleton_stride as usize) else { continue };
                let hash = u32::from_le_bytes(entry[lay.singleton_hash as usize..][..4].try_into().unwrap());
                let p = u64::from_le_bytes(entry[lay.singleton_ptr as usize..][..8].try_into().unwrap());
                let name = ascii_run(&entry[..lay.singleton_hash as usize]);
                out.line(format!("  #{i:<3} {hash:#010x} {p:#014x} {name}"));
                if p != 0 {
                    snaps.push((format!("{} #{i} {name}", kind_name(w.kind)), p, read_upto(a, p, bytes)));
                }
            }
        }
        let wide_regions: Vec<(u64, Vec<(usize, i64)>)> = if wide {
            let mut v = Vec::new();
            let mut total = 0usize;
            for r in a.mem.regions() {
                for part in a.mem.readable(r) {
                    let mut at = part.base;
                    while at < part.end() {
                        let len = (part.end() - at).min(1 << 20) as usize;
                        if let Ok(b) = a.mem.read_vec(at, len) {
                            let c: Vec<(usize, i64)> = i64s(&b).filter(|&(_, x)| x > 1_000_000_000 && x < 8_640_000_000_000_000).collect();
                            total += c.len();
                            v.push((at, c));
                        }
                        at += len as u64;
                    }
                }
                if total > 60_000_000 {
                    out.line("широкий поиск: кандидатов слишком много, остановлен");
                    break;
                }
            }
            out.line(format!("широкий поиск: кандидатов {total}"));
            v
        } else {
            Vec::new()
        };
        let t0 = Instant::now();
        out.line(format!("жду {wait} с…"));
        std::thread::sleep(Duration::from_secs(wait));
        let dt = t0.elapsed().as_nanos() as f64;
        for (what, p, before) in &snaps {
            let after = read_upto(a, *p, before.len());
            let n = after.len().min(before.len());
            for ((o, x0), (_, x1)) in i64s(&before[..n]).zip(i64s(&after[..n])) {
                let r = (x1.wrapping_sub(x0)) as f64 / dt;
                if (0.8..1.25).contains(&r) || (2.0..500.0).contains(&r) {
                    out.line(format!("  {what} +{o:#06x}: {x0} → {x1}, скорость ×{r:.2} ({})", clock_text(x1)));
                }
            }
            for (o, c) in after[..n].chunks_exact(4).enumerate() {
                let f = f32::from_le_bytes(c.try_into().unwrap());
                let f0 = f32::from_le_bytes(before[o * 4..][..4].try_into().unwrap());
                if f == f0 && (1.5..200.0).contains(&f) && f.fract() != 0.0 {
                    out.line(format!("  {what} +{:#06x}: f32 {f}", o * 4));
                }
            }
        }
        if wide {
            let dt2 = t0.elapsed().as_nanos() as f64;
            let mut hits = 0;
            for (at, cands) in &wide_regions {
                let Some(&(last, _)) = cands.last() else { continue };
                let Ok(b) = a.mem.read_vec(*at, last + 8) else { continue };
                for &(o, x0) in cands {
                    let x1 = i64::from_le_bytes(b[o..o + 8].try_into().unwrap());
                    let r = x1.wrapping_sub(x0) as f64 / dt2;
                    if (2.0..500.0).contains(&r) && hits < 200 {
                        hits += 1;
                        out.line(format!("  память {:#x}: {x0} → {x1}, скорость ×{r:.2} ({})", at + o as u64, clock_text(x1)));
                    }
                }
            }
            out.line(format!("широкий поиск: «быстрых» {hits}"));
        }
        Ok(())
    }

    /// Байты синглтона по полному имени в каждом мире (только чтение); с `--seconds` — изменения раз в 250 мс.
    fn cmd_single(out: &mut Report, a: &Attached, name: &str, bytes: usize, seconds: Option<u64>) -> Result<(), String> {
        let worlds = scan(out, a)?;
        let lay = &a.profile.ecs;
        let mut cur = Vec::new();
        for w in &worlds {
            match ecs::find_singleton(&a.mem, lay, w.base, name) {
                Ok(p) => {
                    let b = read_upto(a, p, bytes);
                    out.line(format!("{} {name} @ {p:#x}: {} байт", kind_name(w.kind), b.len()));
                    comp_dump(&b).into_iter().for_each(|l| out.line(l));
                    cur.push((w.kind, p, b));
                }
                Err(e) => out.line(format!("{}: {name} не найден ({e:?})", kind_name(w.kind))),
            }
        }
        let Some(secs) = seconds else { return Ok(()) };
        let end = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < end {
            std::thread::sleep(TICK);
            for (k, p, prev) in cur.iter_mut() {
                let b = read_upto(a, *p, prev.len());
                if b.len() != prev.len() {
                    continue;
                }
                let ch: Vec<String> = (0..b.len() / 4)
                    .filter(|&i| b[i * 4..i * 4 + 4] != prev[i * 4..i * 4 + 4])
                    .map(|i| format!("+{:#x}={:#x}", i * 4, u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap())))
                    .collect();
                // Часы и счётчики меняются постоянно — печатаем только смену поля вне них.
                let ch: Vec<String> = ch.into_iter().filter(|c| !c.starts_with("+0x48=") && !c.starts_with("+0x4c=")).collect();
                if !ch.is_empty() {
                    out.line(format!("[{}] {}: {}", now(), kind_name(*k), ch.join(" ")));
                }
                *prev = b;
            }
        }
        Ok(())
    }

    /// Опыт записи времени суток (05.12, ЗАПИСЬ — только по команде): `--to H` перевести часы вперёд к H,
    /// потом слежение за серверной и клиентской копиями.
    fn cmd_daytime(out: &mut Report, a: &Attached, to: Option<f64>, seconds: u64) -> Result<(), String> {
        use ens_live::trainer::daytime::{self as dt, HOUR};
        let worlds = scan(out, a)?;
        let lay = &a.profile.ecs;
        let l = lay.daytime.as_ref().ok_or("в профиле нет daytime")?;
        let client = worlds.iter().find(|w| w.kind == KIND_CLIENT).map(|w| w.base).ok_or("нет клиентского мира")?;
        let sw = dt::server_world(&a.mem, lay, client, &worlds).map_err(|e| format!("сервер: {e:?}"))?;
        let show = |d: &dt::Daytime| {
            let t = d.time_of_day() as f64 / HOUR as f64;
            format!("{:02}:{:02}, ×{}, версия {}", t as u32, (t.fract() * 60.0) as u32, d.scale, d.version)
        };
        let state = |out: &mut Report| {
            for (what, w) in [("сервер", sw), ("клиент", client)] {
                match dt::read(&a.mem, lay, l, w) {
                    Ok((_, d)) => out.line(format!("  {what}: {}", show(&d))),
                    Err(e) => out.line(format!("  {what}: {e:?}")),
                }
            }
        };
        state(out);
        match dt::selfcheck(&a.mem, lay, l, client, &worlds) {
            Ok(()) => out.line("самопроверка: прошла"),
            Err(e) => out.line(format!("самопроверка: НЕ прошла ({e:?})")),
        }
        if let Some(h) = to {
            let started = a.started.ok_or("нет времени запуска")?;
            let w = ens_live::trainer::writer::ProcessWriter::open(a.pid, started).map_err(|c| format!("запись не открылась ({c})"))?;
            // Сверка хода часов, как в трейнере: два замера через 1,5 с.
            let checked = || -> Result<Option<dt::Daytime>, String> {
                let first = dt::sample(&a.mem, lay, l, client, &worlds).map_err(|e| format!("{e:?}"))?;
                let t = Instant::now();
                std::thread::sleep(Duration::from_millis(1500));
                let cur = dt::sample(&a.mem, lay, l, client, &worlds).map_err(|e| format!("{e:?}"))?;
                let real = t.elapsed().as_nanos() as i64;
                let ok = dt::rate_ok(&first, &cur, real);
                println!("сверка хода: реально {:.3} с — {}", real as f64 / 1e9, if ok { "сходится" } else { "НЕ сходится" });
                Ok(ok.then_some(cur))
            };
            let c = checked()?;
            let r = dt::set_time_once(&a.mem, &w, lay, l, client, &worlds, h, c.as_ref());
            out.line(format!("ЗАПИСЬ время → {h}: сверка {}, {r:?}", c.is_some()));
        }
        let end = Instant::now() + Duration::from_secs(seconds);
        while Instant::now() < end {
            std::thread::sleep(Duration::from_millis(1000));
            out.line(format!("[{}]", now()));
            state(out);
        }
        Ok(())
    }

    const USAGE: &str = "команды: status | pos [--label \"текст\"] [--fixture] | watch [--seconds N] | attrs [--seconds N] | comp --type ИМЯ --size N [--seconds N] | inv | updraft [--seconds N] | tp [--seconds N] | tpwrite --mode admin|direct --x X --z Z | holdwatch [--id stamina] [--seconds N] | clock [--bytes N] [--wait N] [--wide] | single --name ИМЯ [--bytes N] [--seconds N] | daytime [--to ЧАС] [--seconds N]";

    pub fn main() {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let cmd = args.first().map(String::as_str).unwrap_or("");
        let value = |key: &str| args.iter().position(|a| a == key).and_then(|i| args.get(i + 1)).cloned();
        if !matches!(cmd, "status" | "pos" | "watch" | "attrs" | "comp" | "has" | "inv" | "updraft" | "tp" | "tpwrite" | "holdwatch" | "clock" | "single" | "daytime") {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
        let mut out = Report::new();
        let label = value("--label").map(|l| format!(" — {l}")).unwrap_or_default();
        out.line(format!("\n===== {} {cmd}{label} =====", now()));
        let result = attach(&mut out).and_then(|a| {
            if cmd != "watch" {
                report_session(&mut out, &a);
            }
            match cmd {
                "pos" => cmd_pos(&mut out, &a, args.iter().any(|x| x == "--fixture")),
                "comp" => match (value("--type"), value("--size").and_then(|s| s.parse::<u64>().ok())) {
                    (Some(ty), Some(size)) if size > 0 && size <= 1024 => {
                        cmd_comp(&mut out, &a, &ty, size, value("--seconds").and_then(|s| s.parse().ok()).map(|s: u64| s.min(3600)))
                    }
                    _ => Err("comp: нужны --type keen::ecs::Имя и --size 1…1024".into()),
                },
                "has" => match value("--list") {
                    Some(l) => cmd_has(&mut out, &a, &l, value("--show")),
                    None => Err("has: нужен --list ФАЙЛ".into()),
                },
                "inv" => cmd_inv(&mut out, &a),
                "tp" => cmd_tp(&mut out, &a, value("--seconds").and_then(|s| s.parse().ok()).unwrap_or(180).min(3600), None),
                "tpwrite" => match (value("--mode"), value("--x").and_then(|s| s.parse::<f64>().ok()), value("--z").and_then(|s| s.parse::<f64>().ok())) {
                    (Some(m), Some(x), Some(z)) => cmd_tp(&mut out, &a, value("--seconds").and_then(|s| s.parse().ok()).unwrap_or(20).min(120), Some((m.as_str(), x, z))),
                    _ => Err("tpwrite: нужны --mode admin|direct --x X --z Z".into()),
                },
                "updraft" => cmd_updraft(&mut out, &a, value("--seconds").and_then(|s| s.parse().ok()).unwrap_or(90).min(3600)),
                "attrs" => cmd_attrs(&mut out, &a, value("--seconds").and_then(|s| s.parse().ok()).map(|s: u64| s.min(3600))),
                "holdwatch" => cmd_holdwatch(&mut out, &a, &value("--id").unwrap_or_else(|| "stamina".into()), value("--seconds").and_then(|s| s.parse().ok()).unwrap_or(180).min(3600)),
                "daytime" => cmd_daytime(
                    &mut out,
                    &a,
                    value("--to").and_then(|s| s.parse().ok()),
                    value("--seconds").and_then(|s| s.parse().ok()).unwrap_or(5u64).min(600),
                ),
                "single" => match value("--name") {
                    Some(n) => cmd_single(&mut out, &a, &n, value("--bytes").and_then(|s| s.parse().ok()).unwrap_or(256usize).clamp(16, 65536), value("--seconds").and_then(|s| s.parse().ok()).map(|s: u64| s.min(3600))),
                    None => Err("single: нужен --name ИМЯ".into()),
                },
                "clock" => cmd_clock(
                    &mut out,
                    &a,
                    value("--bytes").and_then(|s| s.parse().ok()).unwrap_or(4096usize).clamp(256, 65536),
                    value("--wait").and_then(|s| s.parse().ok()).unwrap_or(5u64).clamp(1, 60),
                    args.iter().any(|x| x == "--wide"),
                ),
                "watch" => cmd_watch(&mut out, &a, value("--seconds").and_then(|s| s.parse().ok()).unwrap_or(120).min(3600)),
                _ => Ok(()),
            }
        });
        if let Err(e) = result {
            out.line(format!("ОТКАЗ: {e}"));
            std::process::exit(1);
        }
    }
}
