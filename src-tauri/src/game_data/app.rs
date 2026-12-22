//! Команды и протокол `gamedata` (только с признаком `game-data`).
//!
//! Порядок первого запуска (его ведёт окно, `src/boot/`):
//! 1. `game_data_status` — где игра, готов ли кэш её версии, есть ли прежний кэш;
//! 2. `game_data_open` — открыть игру (описания типов из exe, индекс архива) в фоне;
//! 3. фоновый поток окна читает ресурсы по протоколу `http://gamedata.localhost/dump|text|loca|textures`
//!    и считает данные теми же функциями, что `ens patch` (`scripts/lib/editor-data.ts`);
//! 4. `game_data_commit` — записать данные в кэш (манифест последним);
//! 5. `game_data_use` — выбрать кэш, из которого окно и Rust (каталог мира) берут данные:
//!    окно загружает `http://gamedata.localhost/cache/data/<имя>.json`.
use super::*;
use ens_pipeline::dump::{self, Game};
use ens_pipeline::game_images::{font as game_font, job_key, render, TexJob, Textures};
use ens_pipeline::map_layers::MapWorld;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use tauri::Emitter;
use serde::Serialize;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, Runtime};

/// Открытая игра на время извлечения.
struct Session {
    game: Game,
    info: GameInfo,
    /// Текстуры интерфейса игры (читаются один раз: и для имён, и для картинок).
    textures: OnceLock<Textures>,
    /// Слои карты (считаются при первом запросе, несколько секунд).
    map: OnceLock<Result<Arc<MapWorld>, String>>,
    /// Ресурсы типа по порядку имён файлов выгрузки (для постраничного чтения).
    index: Mutex<HashMap<String, Arc<Vec<(String, ens_kfc::ResourceInfo)>>>>,
    /// Картинки, посчитанные окном (карта): путь в кэше → (WebP, ключ). Пишутся в кэш при `game_data_commit`.
    puts: Mutex<BTreeMap<String, (Vec<u8>, String)>>,
}

impl Session {
    fn textures(&self) -> Result<&Textures, String> {
        if let Some(t) = self.textures.get() {
            return Ok(t);
        }
        let t = Textures::read(&self.game)?;
        Ok(self.textures.get_or_init(|| t))
    }

    fn map(&self) -> Result<Arc<MapWorld>, String> {
        self.map
            .get_or_init(|| MapWorld::read(&self.game.archive, &self.game.reg, ens_pipeline::par::default_threads()).map(Arc::new))
            .clone()
    }

    fn index(&self, ty: &str) -> Result<Arc<Vec<(String, ens_kfc::ResourceInfo)>>, String> {
        if let Some(v) = self.index.lock().unwrap_or_else(|p| p.into_inner()).get(ty) {
            return Ok(v.clone());
        }
        let v = Arc::new(dump::type_index(&self.game, ty)?);
        self.index.lock().unwrap_or_else(|p| p.into_inner()).insert(ty.to_string(), v.clone());
        Ok(v)
    }
}

static SESSION: Mutex<Option<Arc<Session>>> = Mutex::new(None);
/// Папка кэша, из которой работает программа (выбрана `game_data_use`).
static ACTIVE: Mutex<Option<PathBuf>> = Mutex::new(None);

fn local_dir<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    app.path().app_local_data_dir().map_err(|e| format!("нет папки данных программы: {e}"))
}

fn cache_root<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    Ok(local_dir(app)?.join("game-assets"))
}

fn settings_file<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    Ok(local_dir(app)?.join("settings.json"))
}

/// Состояние для окна первого запуска.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// `ready` — кэш этой версии готов; `extract` — нужно извлечь; `no-game` — игра не найдена;
    /// `bad-game` — в выбранной папке не та игра (см. `problem`).
    pub state: &'static str,
    pub game: Option<GameInfo>,
    pub problem: Option<Problem>,
    /// Папка игры выбрана вручную (а не найдена в Steam).
    pub manual: bool,
    /// Прежний готовый кэш (версия игры), если с ним можно работать, пока новый не готов.
    pub fallback: Option<u64>,
    /// Папка, которую проверяли (для сообщения).
    pub dir: Option<String>,
}

fn status_of(root: &Path, settings: &Settings) -> Status {
    let manual = settings.game_dir.is_some();
    let dir = settings.game_dir.as_ref().map(PathBuf::from).or_else(crate::game::game_dir);
    let fallback = latest_cache(root);
    let Some(dir) = dir else {
        return Status { state: "no-game", game: None, problem: None, manual, fallback, dir: None };
    };
    let shown = Some(dir.to_string_lossy().into_owned());
    match probe_game(&dir) {
        Err(p) => Status { state: "bad-game", game: None, problem: Some(p), manual, fallback, dir: shown },
        Ok(g) => {
            let state = if cache_ready(root, &g) { "ready" } else { "extract" };
            Status { state, game: Some(g), problem: None, manual, fallback, dir: shown }
        }
    }
}

/// Папка игры, с которой работает программа (выбранная вручную или из Steam), — для файла поддержки.
pub fn chosen_game_dir<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    let settings = read_settings(&settings_file(app).ok()?);
    settings.game_dir.map(PathBuf::from).or_else(crate::game::game_dir)
}

#[tauri::command(async)]
pub fn game_data_status(app: AppHandle) -> Result<Status, String> {
    Ok(status_of(&cache_root(&app)?, &read_settings(&settings_file(&app)?)))
}

/// Папка игры, выбранная вручную. Запоминается, только если подходит; `None` — снова искать в Steam.
#[tauri::command(async)]
pub fn game_data_set_dir(app: AppHandle, dir: Option<String>) -> Result<Status, String> {
    let root = cache_root(&app)?;
    let file = settings_file(&app)?;
    let mut s = read_settings(&file);
    if let Some(d) = &dir {
        // Выбрали сам exe — берём его папку.
        let p = PathBuf::from(d);
        let p = if p.is_file() { p.parent().map(Path::to_path_buf).unwrap_or(p) } else { p };
        if let Err(problem) = probe_game(&p) {
            let shown = Some(p.to_string_lossy().into_owned());
            return Ok(Status { state: "bad-game", game: None, problem: Some(problem), manual: true, fallback: latest_cache(&root), dir: shown });
        }
        s.game_dir = Some(p.to_string_lossy().into_owned());
    } else {
        s.game_dir = None;
    }
    write_settings(&file, &s)?;
    Ok(status_of(&root, &s))
}

/// В отдельном потоке с большим стеком (разбор описаний типов и ресурсов рекурсивен); паника — ошибка, а не падение.
fn on_big_stack<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> tauri::async_runtime::JoinHandle<Result<T, String>> {
    tauri::async_runtime::spawn_blocking(move || {
        std::thread::Builder::new()
            .name("gamedata-open".into())
            .stack_size(64 << 20)
            .spawn(move || std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err("сбой разбора".into())))
            .map_err(|e| e.to_string())?
            .join()
            .unwrap_or_else(|_| Err("сбой разбора".into()))
    })
}

/// Открыть игру для извлечения: описания типов из exe и индекс архива (несколько секунд).
#[tauri::command]
pub async fn game_data_open(app: AppHandle) -> Result<GameInfo, String> {
    let app2 = app.clone();
    let st = tauri::async_runtime::spawn_blocking(move || game_data_status(app2)).await.map_err(|e| e.to_string())??;
    let info = st.game.ok_or("game-not-found")?;
    if let Ok(dir) = local_dir(&app) {
        let _ = LOG_FILE.set(dir.join(FIRST_RUN_LOG));
    }
    let dir = info.dir.clone();
    let game = on_big_stack(move || dump::open(Path::new(&dir)))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("unsupported|{e}"))?;
    *SESSION.lock().unwrap_or_else(|p| p.into_inner()) = Some(Arc::new(Session {
        game,
        info: info.clone(),
        textures: OnceLock::new(),
        map: OnceLock::new(),
        index: Mutex::new(HashMap::new()),
        puts: Mutex::new(BTreeMap::new()),
    }));
    Ok(info)
}

/// Забыть кэш версии игры, который не открылся (повреждён): следующий запуск считает данные заново.
#[tauri::command(async)]
pub fn game_data_forget(app: AppHandle, build: u64) -> Result<(), String> {
    *ACTIVE.lock().unwrap_or_else(|p| p.into_inner()) = None;
    forget(&cache_root(&app)?, build)
}

/// Закрыть игру (после извлечения или при ошибке): освобождает память индекса.
/// Журнал сбоев первого запуска: точная причина, по которой не прочитались данные игры, и ресурсы игры,
/// пропущенные при чтении (например, изменённые модами).
const FIRST_RUN_LOG: &str = "first-run.log";
static LOG_FILE: OnceLock<PathBuf> = OnceLock::new();

/// Записать в журнал ресурсы, пропущенные или разобранные не до конца (не больше 20 строк на раз).
fn note_skipped(what: &str, lines: &[String]) {
    if lines.is_empty() {
        return;
    }
    let Some(file) = LOG_FILE.get() else { return };
    let mut text = format!("{} {what}: ресурсов с отклонениями {}
", ens_save::io::stamp_now(), lines.len());
    for l in lines.iter().take(20) {
        text.push_str(&format!("  {l}
"));
    }
    crate::saves::log_error(file, &text);
}

/// Записать строку о сбое первого запуска в журнал в папке данных программы; возвращает путь журнала.
#[tauri::command(async)]
pub fn game_data_log(app: AppHandle, line: String) -> Result<String, String> {
    let file = local_dir(&app)?.join(FIRST_RUN_LOG);
    crate::saves::log_error(&file, &format!("{} {line}
", ens_save::io::stamp_now()));
    Ok(file.display().to_string())
}

#[tauri::command]
pub fn game_data_close() {
    *SESSION.lock().unwrap_or_else(|p| p.into_inner()) = None;
}

/// Шрифт игры в кэш: номер в таблице шрифтов игры и путь (`fonts/Harmonique-Regular.otf`).
#[derive(Debug, Clone, serde::Deserialize)]
pub struct FontJob {
    pub index: usize,
    pub out: String,
}

/// Картинка от окна: сырые пиксели телом запроса, в заголовках — `x-rel` (путь в кэше), `x-width`, `x-height`,
/// `x-channels` (1, 3, 4), `x-quality`, `x-alpha-quality`. Кодируется в WebP тем же кодировщиком, что и у сборщиков
/// (не в главном потоке окна). `prefix` — с чего обязан начинаться путь.
async fn encode_request(request: &tauri::ipc::Request<'_>, prefix: &str) -> Result<(String, Vec<u8>), String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else { return Err("ждали сырые пиксели".into()) };
    let h = |k: &str| request.headers().get(k).and_then(|v| v.to_str().ok()).map(str::to_string).ok_or_else(|| format!("нет заголовка {k}"));
    let num = |k: &str| -> Result<f64, String> { h(k)?.parse::<f64>().map_err(|_| format!("{k}: не число")) };
    let rel = h("x-rel")?;
    if !rel.starts_with(prefix) || safe_rel(&rel).is_none() {
        return Err(format!("недопустимый путь {rel}"));
    }
    let (width, height, channels) = (num("x-width")? as u32, num("x-height")? as u32, num("x-channels")? as u8);
    let (quality, alpha) = (num("x-quality")? as f32, num("x-alpha-quality")? as i32);
    let shape = ens_pipeline::images::RawShape { width, height, channels };
    let data = data.clone();
    let webp = tauri::async_runtime::spawn_blocking(move || {
        let pic = ens_pipeline::images::picture_from_raw(&data, shape)?;
        ens_pipeline::images::encode(&pic, ens_pipeline::images::Format::Webp, quality, alpha)
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok((rel, webp))
}

/// Картинка карты, посчитанная окном при извлечении (`map/...webp`): хранится в сессии и пишется в кэш
/// при `game_data_commit`.
#[tauri::command]
pub async fn game_data_put_image(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let (rel, webp) = encode_request(&request, "map/").await?;
    if rel.starts_with("map/tiles/") {
        return Err("плитки пишутся отдельно".into());
    }
    let session = SESSION.lock().unwrap_or_else(|p| p.into_inner()).clone().ok_or("игра не открыта")?;
    // Карта не переиспользуется между версиями игры: ключ — версия и размер файла.
    let key = format!("map-{}-{}", session.info.build, webp.len());
    session.puts.lock().unwrap_or_else(|p| p.into_inner()).insert(rel, (webp, key));
    Ok(())
}

/// Плитки подробной карты рабочего кэша: версия игры кэша и плитки, которых ещё нет. Рисуются окном в фоне
/// после запуска (около десяти минут, один раз на версию игры); без них карта показывает общий фон.
#[derive(Debug, Clone, Serialize)]
pub struct TilesTodo {
    pub build: u64,
    pub missing: Vec<String>,
}

#[tauri::command(async)]
pub fn game_data_tiles_todo() -> Result<TilesTodo, String> {
    let dir = ACTIVE.lock().unwrap_or_else(|p| p.into_inner()).clone().ok_or("кэш не выбран")?;
    let build = read_manifest(&dir).ok_or("нет манифеста")?.game.build;
    Ok(TilesTodo { build, missing: missing_tiles(&dir) })
}

/// Плитка подробной карты (`map/tiles/<уровень>/<x>_<y>.webp`) — сразу в рабочий кэш, если он от версии
/// открытой игры. Запись через временный файл: оборванная запись не оставляет битую плитку.
#[tauri::command]
pub async fn game_data_put_tile(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let (rel, webp) = encode_request(&request, "map/tiles/").await?;
    let session = SESSION.lock().unwrap_or_else(|p| p.into_inner()).clone().ok_or("игра не открыта")?;
    let dir = ACTIVE.lock().unwrap_or_else(|p| p.into_inner()).clone().ok_or("кэш не выбран")?;
    // Тот же кэш, что выбран для этой игры: версия и отпечаток архива совпадают.
    let same = read_manifest(&dir).is_some_and(|m| {
        (m.game.build, m.game.kfc_size, m.game.kfc_modified) == (session.info.build, session.info.kfc_size, session.info.kfc_modified)
    });
    if !same {
        return Err("кэш от другой версии игры".into());
    }
    if !all_tiles().contains(&rel) {
        return Err(format!("нет такой плитки {rel}"));
    }
    write_tile(&dir, &rel, &webp)
}

/// Ход записи картинок (событие окну).
#[derive(Clone, Serialize)]
struct Progress {
    done: usize,
    total: usize,
}

/// Записать посчитанные данные и картинки (рисуются прямо из игры) в кэш версии открытой игры
/// и сделать его рабочим. Картинки с тем же источником берутся из прежнего кэша. Не получилась картинка
/// интерфейса или навыка — ошибка («версия не поддерживается»); иконка предмета — буква-заглушка;
/// шрифт — остаётся Noto Serif.
#[tauri::command]
pub async fn game_data_commit(
    app: AppHandle,
    files: BTreeMap<String, String>,
    images: Vec<TexJob>,
    fonts: Vec<FontJob>,
) -> Result<u64, String> {
    let session = SESSION.lock().unwrap_or_else(|p| p.into_inner()).clone().ok_or("игра не открыта")?;
    let root = cache_root(&app)?;
    let build = session.info.build;
    let app2 = app.clone();
    on_big_stack(move || write_cache(&app2, &root, &session, files, images, fonts))
        .await
        .map_err(|e| e.to_string())??;
    game_data_close();
    game_data_use(app, build)?;
    Ok(build)
}

fn write_cache(
    app: &AppHandle,
    root: &Path,
    s: &Session,
    files: BTreeMap<String, String>,
    images: Vec<TexJob>,
    fonts: Vec<FontJob>,
) -> Result<(), String> {
    let textures = s.textures()?;
    let prev = previous(root);
    let tmp = stage(root, &s.info, &files)?;
    let res = fill_cache(app, root, s, textures, prev.as_ref(), &tmp, files, images, fonts);
    if res.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    res
}

#[allow(clippy::too_many_arguments)]
fn fill_cache(
    app: &AppHandle,
    root: &Path,
    s: &Session,
    textures: &Textures,
    prev: Option<&(PathBuf, Manifest)>,
    tmp: &Path,
    mut files: BTreeMap<String, String>,
    images: Vec<TexJob>,
    fonts: Vec<FontJob>,
) -> Result<(), String> {
    let tmp = tmp.to_path_buf();
    let total = images.len() + fonts.len();
    let done = AtomicUsize::new(0);
    let tick = || {
        let n = done.fetch_add(1, Ordering::Relaxed) + 1;
        if n % 100 == 0 || n == total {
            let _ = app.emit("game-data-progress", Progress { done: n, total });
        }
    };
    let states = ens_pipeline::par::run_items(
        &s.game.archive,
        &images,
        ens_pipeline::par::default_threads(),
        || (Vec::<(String, String)>::new(), Vec::<String>::new()),
        |(ok, failed), reader, job| {
            let res = (|| -> Result<String, String> {
                let t = textures.by_file(&job.src).ok_or("нет текстуры")?;
                let key = job_key(t, job);
                if !reuse(prev, &tmp, &job.out, &key) {
                    let bytes = render(reader, t, job)?;
                    stage_file(&tmp, &job.out, &bytes)?;
                }
                Ok(key)
            })();
            match res {
                Ok(key) => ok.push((job.out.clone(), key)),
                Err(e) => failed.push(format!("{}: {e}", job.out)),
            }
            tick();
        },
    );
    let mut written = BTreeMap::new();
    let mut failed = Vec::new();
    for (ok, bad) in states {
        written.extend(ok);
        failed.extend(bad);
    }
    for f in &fonts {
        match game_font(&s.game, f.index).and_then(|(_, bytes)| stage_file(&tmp, &f.out, &bytes).map(|_| bytes.len())) {
            Ok(len) => {
                written.insert(f.out.clone(), format!("font-{}-{len}", f.index));
            }
            Err(e) => failed.push(format!("{}: {e}", f.out)),
        }
        tick();
    }
    // Необязательные части: карта, данные трейнера, картинки интерфейса. Неудача записывается в журнал и в манифест
    // (`skipped`), первый запуск не прерывается: для работы с сейвом нужны только данные предметов и навыков.
    let mut skipped: Vec<String> = Vec::new();
    // Картинки карты (посчитаны окном): фон, границы и все значки, что есть на карте, — все или ни одной.
    {
        let puts = s.puts.lock().unwrap_or_else(|p| p.into_inner()).clone();
        let check = || -> Result<(), String> {
            let map: serde_json::Value = serde_json::from_str(files.get("map.json").ok_or("нет map.json")?).map_err(|e| e.to_string())?;
            let mut need: Vec<String> = vec!["map/world.webp".into(), "map/borders.webp".into(), "map/icons/mapmarker_completed.webp".into()];
            for g in map.get("groups").and_then(|v| v.as_array()).into_iter().flatten() {
                if let Some(icon) = g.get("icon").and_then(|v| v.as_str()) {
                    need.push(format!("map/icons/{icon}.webp"));
                }
            }
            match need.iter().find(|r| !puts.contains_key(*r)) {
                Some(miss) => Err(format!("картинка карты не получилась: {miss}")),
                None => Ok(()),
            }
        };
        let staged = check().and_then(|_| {
            for (rel, (bytes, _)) in &puts {
                stage_file(&tmp, rel, bytes)?;
            }
            Ok(())
        });
        match staged {
            Ok(()) => written.extend(puts.into_iter().map(|(rel, (_, key))| (rel, key))),
            Err(e) => {
                // карта — все картинки или ни одной: записанное до сбоя убираем
                let _ = std::fs::remove_dir_all(tmp.join("map"));
                skip_part(&mut skipped, PART_MAP, &e);
            }
        }
    }
    // Трейнер: высоты земли по карте и таблица стопок — из этой же игры (каждая часть отдельно).
    {
        let ground = || -> Result<(), String> {
            let world = s.map()?;
            let ground: Vec<u8> = world.base_height.iter().flat_map(|v| v.to_le_bytes()).collect();
            stage_file(&tmp, TRAINER_GROUND, &ground)
        };
        match ground() {
            Ok(()) => {
                written.insert(TRAINER_GROUND.into(), format!("ground-{}", s.info.build));
            }
            Err(e) => skip_part(&mut skipped, PART_TRAINER_GROUND, &e),
        }
        let stacks = || -> Result<(), String> {
            let (items, skipped_res) = dump::dump_types_tolerant(&s.game, &["ItemInfo".to_string()], ens_pipeline::par::default_threads())?;
            note_skipped("таблица стопок", &skipped_res);
            let docs = items.into_values().next().unwrap_or_default();
            let table = ens_pipeline::stacks::collect_docs(docs.iter().map(|d| d.1.as_slice()))?;
            stage_file(&tmp, TRAINER_STACKS, ens_pipeline::stacks::to_json(s.info.steam_build, &table).as_bytes())
        };
        match stacks() {
            Ok(()) => {
                written.insert(TRAINER_STACKS.into(), format!("stacks-{}", s.info.build));
            }
            Err(e) => skip_part(&mut skipped, PART_TRAINER_STACKS, &e),
        }
    }
    failed.sort();
    // Картинки интерфейса и навыков, которых нет, — убрать из раскладки (интерфейс покажет пустое место).
    let bad_ui: Vec<&String> = failed.iter().filter(|f| f.starts_with("ui/") || f.starts_with("skills/")).collect();
    if !bad_ui.is_empty() {
        skip_part(&mut skipped, PART_UI, &format!("не получилось {} шт., например {}", bad_ui.len(), bad_ui[0]));
    }
    // Предметы без иконки и недостающие картинки интерфейса — убрать из раскладки (интерфейс нарисует букву/пусто).
    if failed.iter().any(|f| f.starts_with("items/") || f.starts_with("ui/") || f.starts_with("skills/")) {
        let text = files.get("assets.json").ok_or("нет assets.json")?;
        let text = prune_assets(text, &written)?;
        std::fs::write(tmp.join("data").join("assets.json"), &text).map_err(|e| e.to_string())?;
        files.insert("assets.json".into(), text);
    }
    skipped.sort();
    finish(root, &s.info, &tmp, written, failed, skipped)?;
    s.puts.lock().unwrap_or_else(|p| p.into_inner()).clear();
    Ok(())
}

/// Необязательные части кэша (имена — в `skipped` манифеста).
const PART_MAP: &str = "map";
const PART_TRAINER_GROUND: &str = "trainer-ground";
const PART_TRAINER_STACKS: &str = "trainer-stacks";
const PART_UI: &str = "ui";

/// Часть не получилась: в журнал и в список манифеста; первый запуск продолжается.
fn skip_part(skipped: &mut Vec<String>, part: &str, why: &str) {
    if let Some(file) = LOG_FILE.get() {
        crate::saves::log_error(file, &format!("{} необязательная часть «{part}» не получилась: {why}\n", ens_save::io::stamp_now()));
    }
    if !skipped.iter().any(|p| p == part) {
        skipped.push(part.to_string());
    }
}

/// Раскладка картинок без тех, что не попали в кэш (`written` — путь → ключ).
fn prune_assets(text: &str, written: &BTreeMap<String, String>) -> Result<String, String> {
    let mut doc: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if let Some(items) = doc.get_mut("items").and_then(|v| v.as_object_mut()) {
        items.retain(|id, _| written.contains_key(&format!("items/{id}.webp")));
    }
    if let Some(ui) = doc.get_mut("ui").and_then(|v| v.as_object_mut()) {
        ui.retain(|_, rel| rel.as_str().is_some_and(|r| written.contains_key(r)));
    }
    if let Some(skills) = doc.get_mut("skills").and_then(|v| v.as_object_mut()) {
        skills.retain(|_, n| ["active", "inactive"].iter().all(|k| n.get(k).and_then(|v| v.as_str()).is_some_and(|r| written.contains_key(r))));
    }
    serde_json::to_string(&doc).map_err(|e| e.to_string())
}

/// Выбрать готовый кэш версии игры, из которого работает программа. Возвращает необязательные части,
/// которые при подготовке этого кэша не получились (`skipped` манифеста): окно программы говорит о них человеку.
#[tauri::command]
pub fn game_data_use(app: AppHandle, build: u64) -> Result<Vec<String>, String> {
    let dir = build_dir(&cache_root(&app)?, build);
    let ok = cache_usable(&dir);
    if !ok {
        return Err("cache-missing".into());
    }
    load_trainer_data(&dir);
    let skipped = skipped_of(&dir);
    *ACTIVE.lock().unwrap_or_else(|p| p.into_inner()) = Some(dir);
    Ok(skipped)
}

/// Высоты земли и стопки для трейнера из кэша. Не прочитались — эти функции трейнера просто недоступны.
fn load_trainer_data(dir: &Path) {
    // Высоты прежней версии игры не должны остаться, если новые не прочитались.
    ens_live::live::ground::clear_grid();
    if let Ok(raw) = std::fs::read(dir.join(TRAINER_GROUND)) {
        let _ = ens_live::live::ground::set_grid(&raw);
    }
    if let Ok(text) = std::fs::read_to_string(dir.join(TRAINER_STACKS)) {
        let build = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| v.get("build")?.as_u64());
        if let Some(b) = build.filter(|&b| b != 0) {
            let _ = ens_live::live::profile::set_stacks(b, text);
        }
    }
}

/// Файл данных рабочего кэша (для Rust-части: каталог предметов мира).
pub fn active_data(name: &str) -> Option<String> {
    let dir = ACTIVE.lock().unwrap_or_else(|p| p.into_inner()).clone()?;
    std::fs::read_to_string(dir.join("data").join(data_file_name(name)?)).ok()
}

type Resp = tauri::http::Response<Vec<u8>>;

fn respond(status: u16, mime: &str, body: Vec<u8>) -> Resp {
    tauri::http::Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Access-Control-Allow-Origin", "*")
        .body(body)
        .expect("ответ")
}

fn json(body: Vec<u8>) -> Resp {
    respond(200, "application/json; charset=utf-8", body)
}

fn fail(status: u16, why: String) -> Resp {
    respond(status, "text/plain; charset=utf-8", why.into_bytes())
}

fn mime(rel: &str) -> &'static str {
    match rel.rsplit('.').next().unwrap_or("") {
        "webp" => "image/webp",
        "otf" => "font/otf",
        "ttf" => "font/ttf",
        _ => "application/octet-stream",
    }
}

/// Имя типа или языка в адресе: латиница, цифры, `_`; GUID — hex и `-`.
fn plain(s: &str) -> bool {
    !s.is_empty() && s.len() <= 80 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Ответ на запрос к протоколу (без Tauri — для тестов маршрутов).
fn route(path: &str, query: &str) -> Resp {
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match parts.as_slice() {
        ["cache", "data", name] => {
            let Some(text) = active_data(name) else { return fail(404, format!("нет {name}")) };
            json(text.into_bytes())
        }
        ["cache", rest @ ..] if rest.len() >= 2 && rest[0] != "trainer" => {
            let rel = rest.join("/");
            let Some(rel) = safe_rel(&rel) else { return fail(404, "нет такого адреса".into()) };
            let Some(base) = ACTIVE.lock().unwrap_or_else(|p| p.into_inner()).clone() else {
                return fail(404, "кэш не выбран".into());
            };
            match std::fs::read(base.join(rel)) {
                Ok(bytes) => respond(200, mime(rel), bytes),
                Err(_) => fail(404, format!("нет {rel}")),
            }
        }
        ["dump", ..] | ["text", ..] | ["loca", ..] | ["textures"] | ["names", ..] | ["each", ..] | ["one", ..] | ["map", ..] => {
            let Some(s) = SESSION.lock().unwrap_or_else(|p| p.into_inner()).clone() else {
                return fail(409, "игра не открыта".into());
            };
            if let ["map", "layer", rest @ ..] = parts.as_slice() {
                return match s.map().and_then(|w| w.layer(&s.game.archive, &rest.join("/"))) {
                    Ok(r) => tauri::http::Response::builder()
                        .status(200)
                        .header("Content-Type", "application/octet-stream")
                        .header("Access-Control-Allow-Origin", "*")
                        .header("Access-Control-Expose-Headers", "x-width, x-height, x-channels, x-bits")
                        .header("x-width", r.width)
                        .header("x-height", r.height)
                        .header("x-channels", r.channels as u32)
                        .header("x-bits", r.bits as u32)
                        .body(r.data)
                        .expect("ответ"),
                    Err(e) => fail(500, e),
                };
            }
            match session_route(&s, &parts, query) {
                Ok(body) => json(body),
                Err(e) => fail(500, e),
            }
        }
        _ => fail(404, "нет такого адреса".into()),
    }
}

/// Значение параметра запроса (`a=1&b=2`); значения у нас — латиница и цифры, без раскодирования.
fn param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query.split('&').find_map(|kv| kv.strip_prefix(key)?.strip_prefix('='))
}

/// Имя файла выгрузки: `<guid>_<хеш>_<часть>` (с `.json` или без).
fn file_stem(name: &str) -> &str {
    name.strip_suffix(".json").unwrap_or(name)
}

fn session_route(s: &Session, parts: &[&str], query: &str) -> Result<Vec<u8>, String> {
    let g = &s.game;
    match parts {
        // Имена файлов выгрузки типа (с `.json`, по порядку).
        ["names", ty] if plain(ty) => {
            let names: Vec<String> = s.index(ty)?.iter().map(|x| format!("{}.json", x.0)).collect();
            serde_json::to_vec(&names).map_err(|e| e.to_string())
        }
        // Страница ресурсов типа: `{"total": всего с этим началом имени, "names": [...], "docs": [...]}`.
        ["each", ty] if plain(ty) => {
            let prefix = param(query, "prefix").unwrap_or("");
            if !prefix.is_empty() && !plain(prefix) {
                return Err("prefix: недопустимые знаки".into());
            }
            let from: usize = param(query, "from").unwrap_or("0").parse().map_err(|_| "from: не число")?;
            let count: usize = param(query, "count").unwrap_or("100").parse().map_err(|_| "count: не число")?;
            let idx = s.index(ty)?;
            let all: Vec<&(String, ens_kfc::ResourceInfo)> = idx.iter().filter(|x| x.0.starts_with(prefix)).collect();
            // Страница ограничена и числом, и объёмом (у больших типов ресурс — мегабайты); хотя бы один ресурс.
            const PAGE_BYTES: u64 = 16 << 20;
            let mut bytes = 0u64;
            let page: Vec<&(String, ens_kfc::ResourceInfo)> = all
                .iter()
                .skip(from)
                .take(count.clamp(1, 5000))
                .take_while(|x| {
                    let first = bytes == 0;
                    bytes += x.1.size.max(1);
                    first || bytes <= PAGE_BYTES
                })
                .copied()
                .collect();
            let infos: Vec<ens_kfc::ResourceInfo> = page.iter().map(|x| x.1).collect();
            // Ресурс, который не разобрался (файлы игры изменены модами), пропускается вместе со своим именем.
            let mut docs = Vec::with_capacity(page.len());
            let mut names = Vec::with_capacity(page.len());
            let mut skipped = Vec::new();
            for (x, r) in page.iter().zip(dump::docs_all(g, &infos, ens_pipeline::par::default_threads())) {
                match r {
                    Ok(d) => {
                        if let Some(why) = d.incomplete {
                            skipped.push(format!("не до конца {}: {why}", x.0));
                        }
                        docs.push(d.json);
                        names.push(format!("{}.json", x.0));
                    }
                    Err(e) => skipped.push(format!("пропущен {}: {e}", x.0)),
                }
            }
            let failed: Vec<String> = skipped.iter().filter(|x| x.starts_with("пропущен")).cloned().collect();
            dump::too_many_skipped(failed.len(), page.len(), &failed)?;
            note_skipped(&format!("чтение {ty}"), &skipped);
            // `taken` — сколько ресурсов страница взяла (с пропущенными): окно сдвигает `from` на это число.
            let mut out = format!(
                "{{\"total\":{},\"taken\":{},\"names\":{},\"docs\":[",
                all.len(),
                page.len(),
                serde_json::to_string(&names).map_err(|e| e.to_string())?
            )
            .into_bytes();
            for (i, d) in docs.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                out.extend_from_slice(d);
            }
            out.extend_from_slice(b"]}");
            Ok(out)
        }
        // Один ресурс по имени файла выгрузки.
        ["one", ty, name] if plain(ty) && plain(file_stem(name)) => {
            let idx = s.index(ty)?;
            let stem = file_stem(name);
            let hit = idx.iter().find(|x| x.0 == stem).ok_or_else(|| format!("нет {ty}/{name}"))?;
            let doc = dump::docs_all(g, &[hit.1], 1).remove(0).map_err(|e| format!("{ty}/{name}: {e}"))?;
            if let Some(why) = &doc.incomplete {
                note_skipped(&format!("чтение {ty}"), &[format!("не до конца {name}: {why}")]);
            }
            Ok(doc.json)
        }
        ["map", "layers", dir] => {
            let names = s.map()?.names(dir).ok_or_else(|| format!("нет папки слоёв {dir}"))?;
            serde_json::to_vec(&names).map_err(|e| e.to_string())
        }
        // Все ресурсы типа: JSON-массив документов по порядку имён файлов выгрузки.
        ["dump", ty] if plain(ty) => {
            let (all, skipped) = dump::dump_types_tolerant(g, &[ty.to_string()], ens_pipeline::par::default_threads())?;
            note_skipped(&format!("чтение {ty}"), &skipped);
            let docs = all.into_values().next().unwrap_or_default();
            let mut out = Vec::with_capacity(docs.iter().map(|d| d.1.len() + 1).sum::<usize>() + 2);
            out.push(b'[');
            for (i, (_, doc)) in docs.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                out.extend_from_slice(doc);
            }
            out.push(b']');
            Ok(out)
        }
        // Один ресурс большого типа по GUID (первый по порядку имён).
        ["text", ty, guid] if plain(ty) && plain(guid) => {
            let filter = dump::type_filter(&g.reg, &g.archive, &[ty.to_string()])?;
            let mut found: Vec<&ens_kfc::ResourceInfo> = dump::select(&g.archive, &filter, None)
                .into_iter()
                .filter(|r| r.key.to_string().starts_with(guid))
                .collect();
            found.sort_by_key(|r| r.key.to_string());
            let info = found.first().ok_or_else(|| format!("нет {ty}/{guid}"))?;
            let mut parser = ens_reflect::ResourceParser::new(&g.reg);
            let doc = dump::resource_json(&g.reg, &mut parser, &mut g.archive.reader(), info)?;
            if let Some(why) = &doc.incomplete {
                note_skipped(&format!("чтение {ty}"), &[format!("не до конца {guid}: {why}")]);
            }
            Ok(doc.json)
        }
        ["loca", lang] if plain(lang) => dump::language(g, lang),
        ["textures"] => s.textures()?.names_json(),
        _ => Err("нет такого адреса".into()),
    }
}

/// Протокол `gamedata`: запросы выполняются в отдельном потоке (выгрузка типа — секунды).
pub fn protocol<R: Runtime>(
    _ctx: tauri::UriSchemeContext<'_, R>,
    request: tauri::http::Request<Vec<u8>>,
    responder: tauri::UriSchemeResponder,
) {
    let path = request.uri().path().to_string();
    let query = request.uri().query().unwrap_or("").to_string();
    std::thread::Builder::new()
        .name("gamedata".into())
        .stack_size(64 << 20)
        .spawn(move || {
            // Паника разбора не должна оставить запрос окна без ответа (фоновый поток ждал бы вечно).
            let resp = std::panic::catch_unwind(|| route(&path, &query)).unwrap_or_else(|_| fail(500, "сбой разбора".into()));
            responder.respond(resp)
        })
        .expect("не удалось запустить поток");
}

#[cfg(test)]
mod tests {
    #[test]
    fn prune_assets_drops_missing_images() {
        let text = r#"{"ui":{"a":"ui/a.webp","b":"ui/b.webp"},"skills":{"1":{"active":"skills/x.webp","inactive":"skills/y.webp"},"2":{"active":"skills/x.webp","inactive":"skills/z.webp"}},"items":{"5":"5.webp","6":"6.webp"}}"#;
        let written: BTreeMap<String, String> =
            ["ui/a.webp", "skills/x.webp", "skills/y.webp", "items/5.webp"].iter().map(|k| (k.to_string(), String::new())).collect();
        let out: serde_json::Value = serde_json::from_str(&prune_assets(text, &written).unwrap()).unwrap();
        assert!(out["ui"].get("a").is_some() && out["ui"].get("b").is_none());
        assert!(out["skills"].get("1").is_some() && out["skills"].get("2").is_none());
        assert!(out["items"].get("5").is_some() && out["items"].get("6").is_none());
    }

    #[test]
    fn skip_part_records_once() {
        let mut v = Vec::new();
        skip_part(&mut v, PART_MAP, "x");
        skip_part(&mut v, PART_MAP, "y");
        assert_eq!(v, vec!["map".to_string()]);
    }

    use super::*;

    fn route_(path: &str) -> Resp {
        route(path, "")
    }

    #[test]
    fn routes_without_session_or_cache() {
        assert_eq!(route_("/dump/ItemInfo").status(), 409);
        assert_eq!(route_("/cache/data/items.json").status(), 404);
        assert_eq!(route_("/cache/data/../settings.json").status(), 404);
        assert_eq!(route_("/cache/items/1.webp").status(), 404);
        assert_eq!(route_("/cache/data/x/../../a").status(), 404);
        assert_eq!(route_("/cache/../settings.json").status(), 404);
        assert_eq!(route_("/nothing").status(), 404);
        assert_eq!(route_("/each/ItemInfo").status(), 409);
        assert_eq!(route_("/map/layer/world-water-1280").status(), 409);
        assert_eq!(route_("/cache/trainer/ground.u16").status(), 404, "файлы трейнера окну не отдаются");
        assert_eq!(route_("/cache/map/tiles/1/0_0.webp").status(), 404, "кэш не выбран");
        assert_eq!(param("prefix=ab&from=3", "from"), Some("3"));
        assert_eq!(param("prefix=ab&from=3", "pre"), None);
        assert_eq!(file_stem("a_b_0.json"), "a_b_0");
        assert!(!plain("../x") && !plain("") && plain("ItemInfo") && plain("c3db66d6-0000"));
    }
}
