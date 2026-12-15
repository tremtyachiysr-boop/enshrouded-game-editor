// Настоящее подключение для `service`: найти процесс игры, опознать сборку и только после этого
// получить право читать память (порядок держит тип `ProcessHandle`), проверить заголовок и `.text`.
// Всё — только чтение: память процесса, файл exe и лог игры.
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::mem::{MemError, MemRead, Region};
use super::process::{find_pids, main_module, single_pid, AttachError, ProcessHandle, ProcessMem};
use super::service::{ConnectError, Connected, Link, Source};
use super::{pe, probe, profile, session};

pub const GAME_EXE: &str = "enshrouded.exe";
const LOG_FILE: &str = "enshrouded.log";
/// Лог больше этого не читаем (подсказка о переходах не стоит такого чтения).
const MAX_LOG: u64 = 64 << 20;

/// Отпечаток файла: путь, размер и время изменения.
type FileKey = (PathBuf, u64, SystemTime);

pub struct WindowsGame {
    exe_name: String,
    /// Файл неизвестной сборки — чтобы не перечитывать его при каждом повторе (и номер набора файлов поддержки).
    unknown: Option<(FileKey, u64)>,
    /// Профиль, выведенный программой для новой версии игры (автоподстройка) или принятый из файла поддержки
    /// после сверки с кодом, — по файлу exe и набору файлов поддержки.
    adapted: Option<(FileKey, u64, profile::Profile)>,
}

impl WindowsGame {
    pub fn new(exe_name: &str) -> WindowsGame {
        WindowsGame { exe_name: exe_name.to_string(), unknown: None, adapted: None }
    }
}

pub struct GameLink {
    mem: ProcessMem,
    log: LogCounter,
    /// Файл exe и база модуля — для свежей сверки кода перед открытием записи.
    #[cfg(feature = "trainer-write")]
    code: (pe::PeFile, u64),
}

impl MemRead for GameLink {
    fn read(&self, addr: u64, buf: &mut [u8]) -> Result<(), MemError> {
        self.mem.read(addr, buf)
    }
    fn regions(&self) -> Vec<Region> {
        self.mem.regions()
    }
    fn readable(&self, r: Region) -> Vec<Region> {
        self.mem.readable(r)
    }
}

impl Link for GameLink {
    fn is_alive(&self) -> bool {
        self.mem.is_alive()
    }
    fn session_changes(&mut self) -> Option<usize> {
        self.log.count()
    }
    /// Отдельный дескриптор записи к ТОМУ ЖЕ процессу (pid и время запуска совпадают).
    #[cfg(feature = "trainer-write")]
    fn open_writer(&self) -> Result<Box<dyn crate::trainer::hold::MemWrite>, String> {
        let started = self.mem.started().ok_or("не узнать время запуска игры")?;
        let w = crate::trainer::writer::ProcessWriter::open(self.mem.pid(), started)
            .map_err(|code| if code == 0 { "процесс игры сменился".to_string() } else { format!("Windows не дала права записи (код {code})") })?;
        Ok(Box::new(w))
    }
    /// Свежая сверка кода игры с файлом exe (перед каждым открытием записи).
    #[cfg(feature = "trainer-write")]
    fn recheck_foreign_patches(&self) -> Option<bool> {
        probe::compare_text(&self.mem, self.code.1, &self.code.0).ok()?.foreign_patches()
    }
    #[cfg(feature = "trainer-write")]
    fn process_key(&self) -> Option<(u32, u64)> {
        let t = self.mem.started()?.duration_since(std::time::UNIX_EPOCH).ok()?;
        Some((self.mem.pid(), t.as_nanos() as u64))
    }
}

impl Source for WindowsGame {
    type Link = GameLink;
    fn connect(&mut self) -> Result<Connected<GameLink>, ConnectError> {
        let pid = single_pid(&find_pids(&self.exe_name).map_err(refused)?).map_err(refused)?;
        // Пока сборка не опознана, есть только ProcessHandle — читать им память нечем.
        let handle = ProcessHandle::open(pid).map_err(refused)?;
        let started = handle.started();
        let exe = handle.exe_path().ok_or(ConnectError::CheckFailed)?;
        if !exe.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(&self.exe_name)) {
            return Err(ConnectError::CheckFailed);
        }
        let (profile, bytes) = self.known_build(&exe)?;
        readable_build(&profile)?;
        let pe = pe::PeFile::parse(bytes).map_err(|_| ConnectError::CheckFailed)?;
        let log = LogCounter::new(exe.with_file_name(LOG_FILE), started);
        let mem = handle.into_reader(&profile);

        let modules = mem.modules().map_err(refused)?;
        let main = main_module(&modules, &self.exe_name).ok_or(ConnectError::CheckFailed)?;
        probe::check_headers(&mem, main.base, profile.time_date_stamp, profile.size_of_image)
            .map_err(|_| ConnectError::CheckFailed)?;
        // Отличия кода от файла для чтения — только предупреждение.
        let text = probe::compare_text(&mem, main.base, &pe).map_err(|_| ConnectError::CheckFailed)?;
        let foreign_patches = text.foreign_patches();
        #[cfg(feature = "trainer-write")]
        let link = GameLink { mem, log, code: (pe, main.base) };
        #[cfg(not(feature = "trainer-write"))]
        let link = GameLink { mem, log };
        Ok(Connected { link, profile, foreign_patches })
    }
}

impl WindowsGame {
    /// Профиль по SHA-256 файла exe: из файла поддержки (только после сверки с кодом exe), вшитый,
    /// иначе автоподстройка по коду exe (только чтение файла); не вышло — неизвестная сборка.
    /// Выключатели файла поддержки действуют на любой из этих профилей.
    fn known_build(&mut self, exe: &Path) -> Result<(profile::Profile, Vec<u8>), ConnectError> {
        let meta = std::fs::metadata(exe).map_err(|_| ConnectError::CheckFailed)?;
        let key: FileKey = (exe.to_path_buf(), meta.len(), meta.modified().map_err(|_| ConnectError::CheckFailed)?);
        // Набор файлов поддержки и таблиц стопок: сменился — сохранённые профили устарели.
        let gen = super::support::generation() ^ (profile::stacks_generation() << 40);
        if self.unknown.as_ref() == Some(&(key.clone(), gen)) {
            return Err(ConnectError::UnknownBuild);
        }
        let bytes = std::fs::read(exe).map_err(|_| ConnectError::CheckFailed)?;
        let sha = pe::sha256_hex(&bytes);
        let entry = super::support::get(&sha);
        let mut p = self.pick(key, gen, &sha, &bytes, entry.as_ref())?;
        if let Some(e) = &entry {
            p.off = e.off.clone();
        }
        Ok((p, bytes))
    }

    fn pick(&mut self, key: FileKey, gen: u64, sha: &str, bytes: &[u8], entry: Option<&super::support::Entry>) -> Result<profile::Profile, ConnectError> {
        if let Some((k, g, p)) = &self.adapted {
            if *k == key && *g == gen && p.exe_sha256 == sha {
                return Ok(p.clone());
            }
        }
        if let Some(e) = entry {
            if let Some(text) = &e.profile {
                // Файл с профилем, который не сошёлся с кодом игры, не применяется (дальше — как без него).
                if let Ok(p) = support_profile(text, sha, bytes, e.serial) {
                    self.adapted = Some((key, gen, p.clone()));
                    return Ok(p);
                }
            }
        }
        if let Some(p) = profile::select(sha) {
            return Ok(p);
        }
        match super::adapt::adapt_exe(bytes) {
            Ok(p) => {
                self.adapted = Some((key, gen, p.clone()));
                Ok(p)
            }
            Err(_) => {
                self.unknown = Some((key, gen));
                Err(ConnectError::UnknownBuild)
            }
        }
    }
}

/// Профиль из файла поддержки: разбор + сверка с кодом exe. Размеры раскладок проверяются строго,
/// как у подстроенного профиля.
pub fn support_profile(text: &str, sha: &str, bytes: &[u8], serial: u64) -> Result<profile::Profile, String> {
    let mut p = profile::Profile::parse(text)?;
    let pe = pe::PeFile::parse(bytes.to_vec())?;
    super::adapt::check_against_code(&pe, sha, &p)?;
    p.support = Some(serial);
    p.ecs.exact_sizes = true;
    Ok(p)
}

/// Читать память можно, если чтение позиции описано в профиле сборки (пометка
/// «проверено в игре» доступ не ограничивает).
fn readable_build(p: &profile::Profile) -> Result<(), ConnectError> {
    match p.feature("position") {
        Some(_) => Ok(()),
        _ => Err(ConnectError::NotVerified),
    }
}

fn refused(e: AttachError) -> ConnectError {
    match e {
        AttachError::NotRunning => ConnectError::Absent,
        AttachError::SeveralProcesses(_) => ConnectError::SeveralProcesses,
        AttachError::NoAccess(_) => ConnectError::NoAccess,
        AttachError::System(_) => ConnectError::CheckFailed,
    }
}

/// Сколько переходов сессии в логе этого запуска. Наружу — только число; сам текст (в нём бывают
/// ники) живёт лишь внутри подсчёта. Перечитывается, только когда файл изменился.
pub struct LogCounter {
    path: PathBuf,
    started: Option<SystemTime>,
    last: Option<((u64, SystemTime), usize)>,
}

impl LogCounter {
    pub fn new(path: PathBuf, started: Option<SystemTime>) -> LogCounter {
        LogCounter { path, started, last: None }
    }

    pub fn count(&mut self) -> Option<usize> {
        let meta = std::fs::metadata(&self.path).ok()?;
        if meta.len() > MAX_LOG {
            return None;
        }
        let stamp = (meta.len(), meta.modified().ok()?);
        if let Some((s, n)) = self.last {
            if s == stamp {
                return Some(n);
            }
        }
        let n = match self.started {
            Some(started) if stamp.1 >= started => {
                let bytes = std::fs::read(&self.path).ok()?;
                session::transitions_timed(&String::from_utf8_lossy(&bytes)).len()
            }
            _ => 0,
        };
        self.last = Some((stamp, n));
        Some(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn no_such_process_is_absent() {
        let mut g = WindowsGame::new("no-such-game-4f1c.exe");
        assert_eq!(g.connect().err(), Some(ConnectError::Absent));
    }

    /// Свой тестовый процесс — «чужая сборка»: дальше опознания дело не идёт.
    #[test]
    fn unknown_build_stops_before_reading_memory() {
        let me = std::env::current_exe().unwrap();
        let mut g = WindowsGame::new(&me.file_name().unwrap().to_string_lossy());
        assert_eq!(g.connect().err(), Some(ConnectError::UnknownBuild));
        // Повтор берёт отпечаток из памяти программы и отвечает так же.
        assert!(g.unknown.is_some());
        assert_eq!(g.connect().err(), Some(ConnectError::UnknownBuild));
    }

    #[test]
    fn feature_without_check_mark_is_readable_but_missing_one_is_not() {
        let mut p = profile::all().remove(0);
        assert_eq!(readable_build(&p), Ok(()));
        for f in &mut p.features {
            f.verified_in_game = false;
        }
        assert_eq!(readable_build(&p), Ok(()));
        p.features.clear();
        assert_eq!(readable_build(&p), Err(ConnectError::NotVerified));
    }

    #[test]
    fn log_counter_counts_only_this_run() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("enshrouded.log");
        let started = SystemTime::now() - Duration::from_secs(60);
        let mut c = LogCounter::new(path.clone(), Some(started));
        assert_eq!(c.count(), None, "лога нет");
        let line = |t: &str, verb: &str| format!("[I {t}] [Session] {verb} transition from 'Lobby' to 'Host_Offline' (current='Host_Offline')!\n");
        std::fs::write(&path, format!("[I 00:00:01,000] hello\n{}", line("00:00:05,000", "started"))).unwrap();
        assert_eq!(c.count(), Some(1));
        std::fs::write(&path, format!("{}{}", line("00:00:05,000", "started"), line("00:00:09,000", "finished"))).unwrap();
        assert_eq!(c.count(), Some(2));
        assert_eq!(c.count(), Some(2), "не изменился — то же число");
        // Лог старше запуска игры — остался от прошлого раза.
        let mut old = LogCounter::new(path.clone(), Some(SystemTime::now() + Duration::from_secs(3600)));
        assert_eq!(old.count(), Some(0));
        let mut unknown = LogCounter::new(path, None);
        assert_eq!(unknown.count(), Some(0));
    }
}
