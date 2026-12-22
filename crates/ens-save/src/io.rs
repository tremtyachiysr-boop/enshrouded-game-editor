//! Файлы сохранений на диске (признак `io`): открыть, записать модель, бэкапы.
//!
//! Запись модели ([`write_model`], [`write_model_pair`]):
//! 1. файл читается с диска, его SHA-256 должен совпасть с отпечатком при открытии;
//! 2. `build(байты с диска, модель)`;
//! 3. результат разбирается заново и сверяется с моделью и с исходником ([`verify_build`]);
//! 4. результат равен исходнику — на диске ничего не меняется;
//! 5. иначе: бэкап (сверка побайтно, сброс на диск) -> временный файл рядом -> перечитать и
//!    сверить -> переименовать -> ротация бэкапов.
//!
//! При любой ошибке исходный файл не тронут, временный файл удалён.
use crate::{container, parse_with, Body, Bytes, DefaultCodec, SaveModel};
use crate::rules::{Rules, NO_RULES};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// Записи сейвов — строго по одной: команды программы идут параллельно, а у цели один временный файл
/// `<цель>.tmp` и сверка отпечатка до замены. Берётся в начале каждой записи и отката (не вложенно).
static WRITE_LOCK: Mutex<()> = Mutex::new(());

fn write_guard() -> MutexGuard<'static, ()> {
    WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

pub const KEEP_BACKUPS: usize = 50;

// Тексты ошибок для интерфейса — стабильные коды вида `код` или `код|подробности`: интерфейс переводит
// код на язык пользователя, подробности уходят только в консоль для отладки.
/// Отказ записи: файл на диске уже не тот, что открывали.
pub const CHANGED_MSG: &str = "changed";

const NOT_KSD_MSG: &str = "not-ksd";

/// Код ошибки ОС: нет места, нет доступа, файл занят; иначе — `fallback`. Подробности — после `|`.
pub fn os_err(fallback: &str, what: &str, e: &std::io::Error) -> String {
    use std::io::ErrorKind;
    let code = match e.raw_os_error() {
        Some(112 | 39) => "disk-full",
        Some(32 | 33) => "file-busy",
        Some(5) => "no-access",
        _ => match e.kind() {
            ErrorKind::PermissionDenied => "no-access",
            ErrorKind::StorageFull => "disk-full",
            _ => fallback,
        },
    };
    format!("{code}|{what}: {e}")
}

/// Сколько раз пробовать действие с файлом, который держит другая программа (антивирус, облако,
/// индексатор: ошибки ОС 32 и 33), и пауза между попытками.
const BUSY_TRIES: u32 = 5;
const BUSY_PAUSE: std::time::Duration = std::time::Duration::from_millis(200);

/// Выполнить `f`; файл занят другой программой — повторить до [`BUSY_TRIES`] раз с паузой
/// [`BUSY_PAUSE`]. Другие ошибки — сразу.
fn busy_retry<T>(mut f: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut left = BUSY_TRIES;
    loop {
        match f() {
            Err(e) if matches!(e.raw_os_error(), Some(32 | 33)) && left > 1 => {
                left -= 1;
                std::thread::sleep(BUSY_PAUSE);
            }
            r => return r,
        }
    }
}

/// Файл «только для чтения» не заменить. Сказать об этом до бэкапа и временного файла, чтобы
/// каждая попытка не оставляла лишний бэкап.
fn check_not_read_only(target: &Path) -> Result<(), String> {
    match fs::metadata(target) {
        Ok(m) if m.permissions().readonly() => Err(format!("read-only|{}", target.display())),
        _ => Ok(()),
    }
}

/// Ошибка шага бэкапа: нет места — `disk-full`, нет доступа — `backup-no-access`, иначе
/// `backup-failed`. Подробности — после `|`.
fn backup_err(what: &str, e: &std::io::Error) -> String {
    let text = os_err("backup-failed", what, e);
    match text.strip_prefix("no-access") {
        Some(rest) => format!("backup-no-access{rest}"),
        None => text,
    }
}

/// Все корни бэкапов: основной `Documents\Enshrouded-Backups\enshrouded-editor` и запасной
/// `%LOCALAPPDATA%\local.enshrouded.editor\backups`. Ничего не создаёт: по ним ведутся список
/// бэкапов и откат, потому что корень для записи мог быть разным в разных запусках.
pub fn backup_roots() -> Vec<PathBuf> {
    let main = dirs::document_dir().map(|d| d.join("Enshrouded-Backups").join("enshrouded-editor"));
    let spare = dirs::data_local_dir().map(|d| d.join("local.enshrouded.editor").join("backups"));
    [main, spare].into_iter().flatten().collect()
}

/// Корень, куда пишутся бэкапы: основной; если в него писать нельзя (нет папки «Документы», защита
/// папок, сетевой диск, Wine) — запасной.
pub fn backup_root() -> Result<PathBuf, String> {
    pick_root(&backup_roots())
}

/// Можно ли писать в корень: папка создаётся и в ней создаётся и удаляется пробный файл.
fn root_writable(root: &Path) -> std::io::Result<()> {
    fs::create_dir_all(root)?;
    let probe = root.join(format!(".write-test-{}", std::process::id()));
    fs::write(&probe, b"")?;
    fs::remove_file(&probe)
}

/// Первый корень, в который можно писать. Ни одного — ошибка основного.
fn pick_root(roots: &[PathBuf]) -> Result<PathBuf, String> {
    let mut first = None;
    for root in roots {
        match root_writable(root) {
            Ok(()) => return Ok(root.clone()),
            Err(e) => first = first.or(Some(backup_err("create backup folder", &e))),
        }
    }
    Err(first.unwrap_or_else(|| "no-documents".to_string()))
}

pub fn stamp_now() -> String {
    chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string()
}

/// SHA-256 строкой из 64 шестнадцатеричных знаков (строчные).
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().map(|x| format!("{x:02x}")).collect()
}

fn file_name(target: &Path) -> Result<String, String> {
    target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| "bad-path".to_string())
}

/// FNV-1a 32 бита: стабильный хэш (в отличие от DefaultHasher не меняется между запусками).
fn fnv1a(s: &str) -> u32 {
    s.bytes().fold(0x811c9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x01000193))
}

/// Полный путь в нормальном виде: абсолютный, без префикса `\\?\`, в нижнем регистре.
fn normalized(target: &Path) -> String {
    let abs = target
        .canonicalize()
        .or_else(|_| std::path::absolute(target))
        .unwrap_or_else(|_| target.to_path_buf());
    let s = abs.to_string_lossy().replace('/', "\\").to_lowercase();
    s.strip_prefix("\\\\?\\").map(str::to_string).unwrap_or(s)
}

/// Папка бэкапов одного файла: `<имя-файла>__<8 hex хэша полного пути>`.
pub fn backup_dir(root: &Path, target: &Path) -> Result<PathBuf, String> {
    Ok(root.join(format!("{}__{:08x}", file_name(target)?, fnv1a(&normalized(target)))))
}

fn is_ksd(p: &Path) -> bool {
    p.extension().is_some_and(|x| x.eq_ignore_ascii_case("ksd"))
}

/// Время создания бэкапа (мс, локальное время) из имени `YYYY-MM-DD_HH-MM-SS[_N].ksd`.
pub fn stamp_to_ms(path: &Path) -> Option<u64> {
    use chrono::TimeZone;
    let stem = path.file_stem()?.to_str()?;
    let s: String = stem.chars().take(19).collect();
    let n = chrono::NaiveDateTime::parse_from_str(&s, "%Y-%m-%d_%H-%M-%S").ok()?;
    let t = chrono::Local.from_local_datetime(&n).earliest()?;
    u64::try_from(t.timestamp_millis()).ok()
}

/// Копия текущего файла в `<root>\<папка файла>\<stamp>.ksd`. Ротацию делает вызывающий после
/// успешной замены. `expect` — байты, которые обязаны лежать в файле (те, чей отпечаток сверен):
/// файл с другим содержимым не копируется, запись отменяется.
///
/// Файл читается целиком и записывается заново (не системным копированием: его счётчик байт и
/// перенос признаков файла зависят от системы), сбрасывается на диск, перечитывается и сверяется
/// побайтно: бэкап должен быть точной копией до замены сейва.
fn make_backup(target: &Path, root: &Path, stamp: &str, expect: Option<&[u8]>) -> Result<PathBuf, String> {
    let dir = backup_dir(root, target)?;
    fs::create_dir_all(&dir).map_err(|e| backup_err("create backup folder", &e))?;
    let bytes = busy_retry(|| fs::read(target)).map_err(|e| os_err("read-failed", "read save", &e))?;
    if expect.is_some_and(|want| bytes != want) {
        return Err(CHANGED_MSG.into());
    }
    // Имя занято (в том числе другим экземпляром программы в ту же секунду) — берём следующее;
    // чужой файл не трогаем.
    let mut n = 1;
    let (dest, mut f) = loop {
        let name = if n == 1 { format!("{stamp}.ksd") } else { format!("{stamp}_{n}.ksd") };
        let dest = dir.join(name);
        match fs::OpenOptions::new().write(true).create_new(true).open(&dest) {
            Ok(f) => break (dest, f),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 1000 => n += 1,
            Err(e) => return Err(backup_err("create backup", &e)),
        }
    };
    // Дальше файл наш: при ошибке удаляем недописанное.
    let written = (|| {
        use std::io::Write;
        f.write_all(&bytes).map_err(|e| backup_err("write backup", &e))?;
        f.sync_all().map_err(|e| backup_err("sync backup", &e))?;
        let back = fs::read(&dest).map_err(|e| backup_err("reread backup", &e))?;
        if back != bytes {
            return Err("backup-failed|backup differs".to_string());
        }
        Ok(())
    })();
    drop(f);
    if let Err(e) = written {
        let _ = fs::remove_file(&dest);
        return Err(e);
    }
    Ok(dest)
}

fn mtime_ms(p: &Path) -> u64 {
    fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64)
}

/// Порядок бэкапов по времени: время из имени (нет — время изменения), затем время изменения,
/// затем номер `_N` той же секунды (длина имени и само имя).
fn age_key(p: &Path) -> (u64, u64, usize, PathBuf) {
    let modified = mtime_ms(p);
    (stamp_to_ms(p).unwrap_or(modified), modified, p.as_os_str().len(), p.to_path_buf())
}

/// Файлы `.ksd` папки бэкапов, старые первыми. Папка не читается — пусто.
fn backups_by_age(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(dir) else { return vec![] };
    let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| is_ksd(p)).collect();
    v.sort_by_cached_key(|p| age_key(p));
    v
}

/// Оставить самый первый бэкап (файл до правок программой) и последние [`KEEP_BACKUPS`].
/// Ошибки не сообщаются: лишний старый бэкап не беда.
fn rotate(dir: &Path) {
    let names = backups_by_age(dir);
    if names.len() > KEEP_BACKUPS + 1 {
        for old in &names[1..names.len() - KEEP_BACKUPS] {
            let _ = fs::remove_file(old);
        }
    }
}

fn tmp_path(target: &Path) -> PathBuf {
    let mut s = target.as_os_str().to_owned();
    s.push(".tmp");
    PathBuf::from(s)
}

fn write_tmp_verified(tmp: &Path, bytes: &[u8]) -> Result<(), String> {
    {
        use std::io::Write;
        let mut f = busy_retry(|| fs::File::create(tmp)).map_err(|e| os_err("write-failed", "create temp", &e))?;
        f.write_all(bytes).map_err(|e| os_err("write-failed", "write temp", &e))?;
        f.sync_all().map_err(|e| os_err("write-failed", "sync temp", &e))?;
    }
    let back = fs::read(tmp).map_err(|e| os_err("write-failed", "reread temp", &e))?;
    if back != bytes {
        return Err("write-failed|temp file differs".into());
    }
    Ok(())
}

fn write_tmp_and_swap(target: &Path, tmp: &Path, bytes: &[u8]) -> Result<(), String> {
    write_tmp_verified(tmp, bytes)?;
    busy_retry(|| fs::rename(tmp, target)).map_err(|e| os_err("write-failed", "replace save", &e))
}

/// Одна замена файла: куда, что записать и (если известно) что там обязано лежать сейчас.
#[derive(Clone, Copy)]
struct Job<'a> {
    target: &'a Path,
    bytes: &'a [u8],
    original: Option<&'a [u8]>,
}

impl Job<'_> {
    fn backup(&self, root: &Path, stamp: &str) -> Result<Option<PathBuf>, String> {
        if self.target.exists() {
            make_backup(self.target, root, stamp, self.original).map(Some)
        } else if self.original.is_some() {
            Err(CHANGED_MSG.into())
        } else {
            Ok(None)
        }
    }
}

fn backup_text(p: Option<PathBuf>) -> String {
    p.map(|b| b.to_string_lossy().into_owned()).unwrap_or_default()
}

fn replace_one(job: Job, root: &Path, stamp: &str) -> Result<String, String> {
    if !is_ksd(job.target) {
        return Err(NOT_KSD_MSG.into());
    }
    if job.original.is_some() {
        check_not_read_only(job.target)?;
    }
    let backup = job.backup(root, stamp)?;
    let tmp = tmp_path(job.target);
    let res = write_tmp_and_swap(job.target, &tmp, job.bytes);
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res?;
    // Ротация — только после успешной замены: неудачная запись не стоит старого бэкапа.
    // Её ошибка отказом не становится: файл уже записан.
    if let Some(dir) = backup.as_deref().and_then(Path::parent) {
        rotate(dir);
    }
    Ok(backup_text(backup))
}

fn check_pair_paths(a: &Path, b: &Path) -> Result<(), String> {
    if !is_ksd(a) || !is_ksd(b) {
        return Err(NOT_KSD_MSG.into());
    }
    if normalized(a) == normalized(b) {
        return Err("same-file".into());
    }
    Ok(())
}

fn replace_pair(a: Job, b: Job, root: &Path, stamp: &str) -> Result<(String, String), String> {
    check_pair_paths(a.target, b.target)?;
    for j in [&a, &b].into_iter().filter(|j| j.original.is_some()) {
        check_not_read_only(j.target)?;
    }
    let ba = a.backup(root, stamp)?;
    let bb = b.backup(root, stamp)?;
    let (ta, tb) = (tmp_path(a.target), tmp_path(b.target));
    let cleanup = || {
        let _ = fs::remove_file(&ta);
        let _ = fs::remove_file(&tb);
    };
    if let Err(e) = write_tmp_verified(&ta, a.bytes).and_then(|_| write_tmp_verified(&tb, b.bytes)) {
        cleanup();
        return Err(e);
    }
    if let Err(e) = busy_retry(|| fs::rename(&ta, a.target)) {
        cleanup();
        return Err(os_err("write-failed", "replace save", &e));
    }
    if let Err(e) = busy_retry(|| fs::rename(&tb, b.target)) {
        cleanup();
        // Первый файл уже новый — возвращаем его из бэкапа, чтобы персонаж и мир не разошлись.
        let undo = match &ba {
            Some(p) => fs::read(p).map_err(|e| e.to_string()).and_then(|old| write_tmp_and_swap(a.target, &ta, &old)),
            None => fs::remove_file(a.target).map_err(|e| e.to_string()),
        };
        let _ = fs::remove_file(&ta);
        return Err(match undo {
            Ok(()) => format!("pair-undone|world replace failed ({e}); Персонаж возвращён как был"),
            Err(u) => format!(
                "pair-broken|world replace failed ({e}); undo failed ({u}); backup: {}",
                ba.as_deref().map_or_else(|| "бэкапа нет, файла до записи не было".to_string(), |p| p.display().to_string())
            ),
        });
    }
    // Ошибка ротации отказом не становится: оба файла уже записаны.
    for d in [&ba, &bb].into_iter().flatten().filter_map(|p| p.parent()) {
        rotate(d);
    }
    Ok((backup_text(ba), backup_text(bb)))
}

/// Записать готовые байты. Возвращает путь бэкапа (пустая строка, если файла ещё не было и
/// бэкапить нечего).
pub fn write_atomic(target: &Path, bytes: &[u8], root: &Path, stamp: &str) -> Result<String, String> {
    replace_one(Job { target, bytes, original: None }, root, stamp)
}

/// Персонаж и мир одного слота — вместе: оба бэкапа, оба временных файла записаны и сверены,
/// только потом обе замены. Вторая замена не вышла — первый файл возвращается из своего бэкапа.
/// Возвращает пути бэкапов (пустая строка — файла не было).
pub fn write_pair_atomic(a: (&Path, &[u8]), b: (&Path, &[u8]), root: &Path, stamp: &str) -> Result<(String, String), String> {
    replace_pair(
        Job { target: a.0, bytes: a.1, original: None },
        Job { target: b.0, bytes: b.1, original: None },
        root,
        stamp,
    )
}

// ---------------------------------------------------------------- открытие

/// Открытый файл: отпечаток, модель, распакованные тела запрошенных блоков, причины
/// неразобранных блоков.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    pub sha256: String,
    pub model: Option<SaveModel>,
    /// Имя блока -> распакованное тело. Блока нет в файле — нет ключа.
    pub payloads: BTreeMap<String, Bytes>,
    /// Пары «имя блока, причина»: разбор есть, но не сошёлся, либо тело не распаковалось.
    pub problems: Vec<(String, String)>,
}

/// Имя персонажа и уровень — для списка слотов.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// Пусто, если блок с именем не прочитан.
    pub name: String,
    /// 0, если блок персонажа не прочитан.
    pub level: u32,
    /// Персонаж прочитан не полностью: программа покажет его с пояснением.
    pub unread: bool,
}

fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    busy_retry(|| fs::read(path)).map_err(|e| os_err("read-failed", &path.display().to_string(), &e))
}

/// Разобрать байты файла: то же, что [`open`], без чтения с диска.
pub fn open_bytes(bytes: &[u8], payloads: &[String], model: bool) -> Result<Opened, String> {
    let codec = DefaultCodec::default();
    let mut problems = crate::opaque_reasons(bytes, &codec).map_err(|e| format!("unreadable|{e}"))?;
    let mut bodies = BTreeMap::new();
    for name in payloads {
        match crate::payload_with(bytes, name, &codec) {
            Ok(Some(data)) => {
                bodies.insert(name.clone(), Bytes(data));
            }
            Ok(None) => {}
            Err(e) => problems.push((name.clone(), e.to_string())),
        }
    }
    let model = if model { Some(parse_with(bytes, &codec).map_err(|e| format!("unreadable|{e}"))?) } else { None };
    Ok(Opened { sha256: sha256_hex(bytes), model, payloads: bodies, problems })
}

/// Прочитать файл с диска и разобрать. `payloads` — имена блоков, чьи распакованные тела нужны;
/// `model = false` — модель не строится (нужны только тела блоков).
pub fn open(path: &Path, payloads: &[String], model: bool) -> Result<Opened, String> {
    open_bytes(&read_file(path)?, payloads, model)
}

/// Имя и уровень из модели (`character_data.name`, `player_character.level`).
pub fn summary_of(model: &SaveModel) -> Result<Summary, String> {
    // Файл без блока персонажа — не сейв персонажа.
    if !model.blocks.iter().any(|b| b.name == "player_character") {
        return Err("no-character".into());
    }
    let name = model.blocks.iter().find_map(|b| match &b.body {
        Body::CharacterData(d) => Some(d.name.clone()),
        _ => None,
    });
    let character = model.blocks.iter().find_map(|b| match &b.body {
        Body::Character(c) => Some(c),
        _ => None,
    });
    // Блок есть, но прочитан не весь (или не прочитан): слот всё равно показывается в списке —
    // с пометкой, а не пропадает.
    let unread = name.is_none() || character.is_none_or(|c| c.frozen.is_some());
    Ok(Summary { name: name.unwrap_or_default(), level: character.map_or(0, |c| c.level), unread })
}

/// Имя и уровень персонажа из файла на диске.
pub fn summary(path: &Path) -> Result<Summary, String> {
    let bytes = read_file(path)?;
    let model = parse_with(&bytes, &DefaultCodec::default()).map_err(|e| format!("unreadable|{e}"))?;
    summary_of(&model)
}

// ---------------------------------------------------------------- запись модели

/// Итог записи модели.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    /// Путь бэкапа; пустая строка — файл не менялся (модель равна тому, что на диске).
    pub backup: String,
    /// SHA-256 файла, который теперь лежит на диске.
    pub sha256: String,
    /// Модель файла, который теперь лежит на диске (`parse` записанных байт). Следующая запись
    /// идёт от неё: у пересобранных блоков новый `raw`, а `build` требует `raw` файла.
    pub model: SaveModel,
}

/// Ответ записи по байтам, которые теперь лежат (или сейчас лягут) на диск.
fn written(backup: String, on_disk: &[u8]) -> Result<Written, String> {
    let model = parse_with(on_disk, &DefaultCodec::default()).map_err(|e| format!("unreadable|{e}"))?;
    Ok(Written { backup, sha256: sha256_hex(on_disk), model })
}

/// Одна запись модели: файл, его отпечаток при открытии и модель.
#[derive(Clone, Copy)]
pub struct ModelWrite<'a> {
    pub path: &'a Path,
    pub expect_sha: &'a str,
    pub model: &'a SaveModel,
    /// Проверки по данным игры (краски); [`NO_RULES`] — новые краски не пишутся.
    pub rules: &'a Rules,
}

/// Прочитать файл и убедиться, что он тот же, что открывали (отпечаток SHA-256 при открытии).
/// Файла нет — тоже отказ: модель пишется только поверх открытого файла.
pub fn read_checked(path: &Path, expect_sha: &str) -> Result<Vec<u8>, String> {
    let now = read_file(path)?;
    if !sha256_hex(&now).eq_ignore_ascii_case(expect_sha.trim()) {
        return Err(CHANGED_MSG.into());
    }
    Ok(now)
}

/// Проверка собранного файла `built` перед записью:
/// - он разбирается, и число, порядок и имена блоков те же, что в модели и в исходнике;
/// - заголовок файла: счётчик и время — как в модели, постоянная часть — как в исходнике;
/// - заголовок каждого блока — как в исходнике;
/// - тело каждого блока читается ровно тем, что задано в модели;
/// - блок, чьё тело в модели равно исходному, совпадает с исходным байт в байт.
pub fn verify_build(original: &[u8], model: &SaveModel, built: &[u8]) -> Result<(), String> {
    let codec = DefaultCodec::default();
    let fail = |what: String| format!("verify-failed|Проверка перед записью не прошла: {what}. Файл не изменён");
    let base = parse_with(original, &codec).map_err(|e| fail(format!("исходный файл не читается ({e})")))?;
    let got = parse_with(built, &codec).map_err(|e| fail(format!("собранный файл не читается ({e})")))?;

    let free = container::HEADER_FREE;
    let header_ok = container::same_fixed_header(got.header.as_slice(), base.header.as_slice())
        && container::same_fixed_header(got.header.as_slice(), model.header.as_slice())
        && got.header.as_slice()[free.clone()] == model.header.as_slice()[free];
    if !header_ok {
        return Err(fail("заголовок файла отличается от заданного".into()));
    }
    if got.blocks.len() != model.blocks.len() || got.blocks.len() != base.blocks.len() {
        return Err(fail("число блоков изменилось".into()));
    }
    for ((new, want), old) in got.blocks.iter().zip(&model.blocks).zip(&base.blocks) {
        if new.name != want.name || new.name != old.name {
            return Err(fail(format!("блок «{}» оказался на месте блока «{}»", new.name, old.name)));
        }
        if new.head != old.head {
            return Err(fail(format!("блок «{}»: изменился заголовок блока", old.name)));
        }
        if new.body != want.body {
            return Err(fail(format!("блок «{}» читается иначе, чем задано", old.name)));
        }
        if want.body == old.body && new.raw != old.raw {
            return Err(fail(format!("блок «{}» не правили, а его байты изменились", old.name)));
        }
    }
    Ok(())
}

/// `build` и [`verify_build`]: байты файла, которые можно писать на диск. Без данных игры
/// ([`NO_RULES`]: новые краски не пишутся) — см. [`build_checked_with`].
pub fn build_checked(original: &[u8], model: &SaveModel) -> Result<Vec<u8>, String> {
    build_checked_with(original, model, &NO_RULES)
}

/// Как [`build_checked`], с проверками по данным игры `rules` (краски). Отказ по краске — код
/// `bad-paint|…` (интерфейс показывает свой текст), прочие отказы сборки — `build-failed|…`.
pub fn build_checked_with(original: &[u8], model: &SaveModel, rules: &Rules) -> Result<Vec<u8>, String> {
    let built = crate::build_with_rules(original, model, &DefaultCodec::default(), rules).map_err(|e| match e {
        crate::error::SaveError::Block { block, reason } if reason.starts_with(BAD_PAINT_PREFIX) => {
            format!("{BAD_PAINT_PREFIX}блок {block}: {}", &reason[BAD_PAINT_PREFIX.len()..])
        }
        e => format!("build-failed|{e}"),
    })?;
    verify_build(original, model, &built)?;
    Ok(built)
}

const BAD_PAINT_PREFIX: &str = "bad-paint|";

/// Записать модель в файл, открытый с отпечатком `expect_sha` (порядок — в описании модуля).
/// Модель равна тому, что на диске, — файл не трогается, бэкап не делается, `backup` пуст.
pub fn write_model(path: &Path, expect_sha: &str, model: &SaveModel, root: &Path, stamp: &str) -> Result<Written, String> {
    write_model_with(path, expect_sha, model, &NO_RULES, root, stamp)
}

/// Как [`write_model`], с проверками по данным игры `rules` (краски).
pub fn write_model_with(path: &Path, expect_sha: &str, model: &SaveModel, rules: &Rules, root: &Path, stamp: &str) -> Result<Written, String> {
    let _write = write_guard();
    if !is_ksd(path) {
        return Err(NOT_KSD_MSG.into());
    }
    let original = read_checked(path, expect_sha)?;
    let built = build_checked_with(&original, model, rules)?;
    // Ответ готовится до записи: после замены файла отказов больше нет.
    // Без правок собранные байты равны исходным.
    let mut done = written(String::new(), &built)?;
    if built != original {
        done.backup = replace_one(Job { target: path, bytes: &built, original: Some(&original) }, root, stamp)?;
    }
    Ok(done)
}

/// Записать файл, открытый с отпечатком `expect_sha`, правкой его байт: `patch(байты с диска)` даёт
/// новые байты (и сам проверяет их, как [`crate::world::apply_edits`]). Дальше — как у
/// [`write_model`]: собранный файл разбирается, равен исходнику — диск не трогается; иначе бэкап и
/// замена через временный файл.
pub fn write_bytes(
    path: &Path,
    expect_sha: &str,
    patch: impl FnOnce(&[u8]) -> Result<Vec<u8>, String>,
    root: &Path,
    stamp: &str,
) -> Result<Written, String> {
    let _write = write_guard();
    if !is_ksd(path) {
        return Err(NOT_KSD_MSG.into());
    }
    let original = read_checked(path, expect_sha)?;
    let built = patch(&original)?;
    let mut done = written(String::new(), &built)?;
    if built != original {
        done.backup = replace_one(Job { target: path, bytes: &built, original: Some(&original) }, root, stamp)?;
    }
    Ok(done)
}

/// Персонаж и мир одного слота одной операцией. Оба отпечатка сверяются, обе модели собираются и
/// проверяются до первой записи: любая ошибка — ни один файл не меняется. Файл, чья модель равна
/// тому, что на диске, не трогается; если изменились оба — замена как в [`write_pair_atomic`].
pub fn write_model_pair(a: ModelWrite, b: ModelWrite, root: &Path, stamp: &str) -> Result<(Written, Written), String> {
    let _write = write_guard();
    check_pair_paths(a.path, b.path)?;
    let orig_a = read_checked(a.path, a.expect_sha)?;
    let orig_b = read_checked(b.path, b.expect_sha)?;
    let built_a = build_checked_with(&orig_a, a.model, a.rules)?;
    let built_b = build_checked_with(&orig_b, b.model, b.rules)?;
    let job_a = Job { target: a.path, bytes: &built_a, original: Some(&orig_a) };
    let job_b = Job { target: b.path, bytes: &built_b, original: Some(&orig_b) };
    // Ответы готовятся до записи: после замены файлов отказов больше нет.
    // У файла без правок собранные байты равны исходным.
    let mut done_a = written(String::new(), &built_a)?;
    let mut done_b = written(String::new(), &built_b)?;
    match (built_a != orig_a, built_b != orig_b) {
        (false, false) => {}
        (true, false) => done_a.backup = replace_one(job_a, root, stamp)?,
        (false, true) => done_b.backup = replace_one(job_b, root, stamp)?,
        (true, true) => (done_a.backup, done_b.backup) = replace_pair(job_a, job_b, root, stamp)?,
    }
    Ok((done_a, done_b))
}

/// Как [`write_model_pair`], но второй файл (мир) собирается функцией `patch(байты с диска)`
/// (модель и/или правки сундуков, как [`write_bytes`]). Оба отпечатка сверяются и оба файла
/// собираются до первой записи: любая ошибка — ни один файл не меняется.
pub fn write_pair_with(
    a: ModelWrite,
    b_path: &Path,
    b_expect: &str,
    patch: impl FnOnce(&[u8]) -> Result<Vec<u8>, String>,
    root: &Path,
    stamp: &str,
) -> Result<(Written, Written), String> {
    let _write = write_guard();
    check_pair_paths(a.path, b_path)?;
    let orig_a = read_checked(a.path, a.expect_sha)?;
    let orig_b = read_checked(b_path, b_expect)?;
    let built_a = build_checked_with(&orig_a, a.model, a.rules)?;
    let built_b = patch(&orig_b)?;
    let job_a = Job { target: a.path, bytes: &built_a, original: Some(&orig_a) };
    let job_b = Job { target: b_path, bytes: &built_b, original: Some(&orig_b) };
    let mut done_a = written(String::new(), &built_a)?;
    let mut done_b = written(String::new(), &built_b)?;
    match (built_a != orig_a, built_b != orig_b) {
        (false, false) => {}
        (true, false) => done_a.backup = replace_one(job_a, root, stamp)?,
        (false, true) => done_b.backup = replace_one(job_b, root, stamp)?,
        (true, true) => (done_a.backup, done_b.backup) = replace_pair(job_a, job_b, root, stamp)?,
    }
    Ok((done_a, done_b))
}

// ---------------------------------------------------------------- бэкапы

/// Бэкап из папки файла.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct BackupEntry {
    pub path: String,
    /// `editor` — бэкап программы, `game` — собственный бэкап игры (`<файл>.backup-N` в папке `backup`).
    pub source: &'static str,
    /// Номер бэкапа игры (N в имени); у бэкапов программы нет.
    pub slot: Option<u32>,
    /// Время создания, мс: из имени файла, иначе время изменения.
    pub created: u64,
    pub size: u64,
}

/// Папка собственных бэкапов игры рядом с сейвом: `<папка сейва>ackup`.
fn game_backup_dir(target: &Path) -> Option<PathBuf> {
    Some(target.parent()?.join("backup"))
}

/// Номер из имени `<имя-сейва>.backup-<N>` (имя сейва — ровно как у `target`, без учёта регистра).
fn game_backup_no(target: &Path, backup: &Path) -> Option<u32> {
    let want = file_name(target).ok()?.to_lowercase();
    let name = backup.file_name()?.to_str()?.to_lowercase();
    let n = name.strip_prefix(&want)?.strip_prefix(".backup-")?;
    if n.is_empty() || n.len() > 6 || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    n.parse().ok()
}

/// Собственные бэкапы игры для `target`, новые первыми (по времени изменения: номер N — ротация, а не возраст).
fn game_backups(target: &Path) -> Vec<(PathBuf, u32)> {
    let Some(dir) = game_backup_dir(target) else { return vec![] };
    let Ok(rd) = fs::read_dir(dir) else { return vec![] };
    let mut v: Vec<(PathBuf, u32)> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter_map(|p| game_backup_no(target, &p).map(|n| (p, n)))
        .collect();
    v.sort_by_key(|(p, n)| (std::cmp::Reverse(mtime_ms(p)), *n));
    v
}

/// Бэкапы файла `target`: программы и игры вместе, новые первыми. Папок нет — пустой список.
pub fn list_backups(root: &Path, target: &Path) -> Result<Vec<BackupEntry>, String> {
    list_backups_in(std::slice::from_ref(&root.to_path_buf()), target)
}

/// То же по нескольким корням бэкапов (см. [`backup_roots`]).
pub fn list_backups_in(roots: &[PathBuf], target: &Path) -> Result<Vec<BackupEntry>, String> {
    let mut dirs = Vec::with_capacity(roots.len());
    for root in roots {
        dirs.push(backup_dir(root, target)?);
    }
    let mut all: Vec<BackupEntry> = game_backups(target)
        .into_iter()
        .map(|(p, n)| BackupEntry {
            source: "game",
            slot: Some(n),
            created: mtime_ms(&p),
            size: fs::metadata(&p).map_or(0, |m| m.len()),
            path: p.to_string_lossy().into_owned(),
        })
        .collect();
    all.extend(dirs.iter().flat_map(|dir| backups_by_age(dir).into_iter().rev()).map(|p| BackupEntry {
        source: "editor",
        slot: None,
        created: stamp_to_ms(&p).unwrap_or_else(|| mtime_ms(&p)),
        size: fs::metadata(&p).map_or(0, |m| m.len()),
        path: p.to_string_lossy().into_owned(),
    }));
    all.sort_by_key(|b| std::cmp::Reverse(b.created));
    Ok(all)
}

/// Откат: бэкап текущего файла, потом запись содержимого `backup` на место `target`.
/// До записи проверяется: `target` — существующий файл `.ksd`; `backup` лежит ровно в папке
/// бэкапов этого файла (`backup_dir(root, target)`) или это бэкап игры `<имя target>.backup-N` в папке
/// `backup` рядом с `target` (бэкап другого слота не принимается); байты бэкапа — корректный контейнер.
pub fn restore_backup(backup: &Path, target: &Path, root: &Path, stamp: &str) -> Result<(), String> {
    restore_backup_in(backup, target, std::slice::from_ref(&root.to_path_buf()), root, stamp)
}

/// То же, когда бэкап может лежать в любом из корней `roots`; бэкап текущего файла перед откатом
/// пишется в `root`.
pub fn restore_backup_in(backup: &Path, target: &Path, roots: &[PathBuf], root: &Path, stamp: &str) -> Result<(), String> {
    let _write = write_guard();
    if !is_ksd(target) {
        return Err(NOT_KSD_MSG.into());
    }
    if !target.is_file() {
        return Err(format!("restore-no-target|{}", target.display()));
    }
    let mut dirs = Vec::with_capacity(roots.len());
    for r in roots {
        dirs.push(backup_dir(r, target)?);
    }
    let canon_parent = |p: &Path| p.canonicalize().ok().and_then(|c| c.parent().map(Path::to_path_buf));
    let own_editor = is_ksd(backup)
        && backup.is_file()
        && canon_parent(backup).is_some_and(|b| dirs.iter().any(|d| d.canonicalize().ok().is_some_and(|d| d == b)));
    let own_game = backup.is_file()
        && backup.canonicalize().ok().is_some_and(|c| game_backup_no(target, &c).is_some())
        && canon_parent(backup).zip(game_backup_dir(target).and_then(|d| d.canonicalize().ok())).is_some_and(|(b, d)| b == d);
    let own = own_editor || own_game;
    if !own {
        return Err("restore-foreign".into());
    }
    let bytes = fs::read(backup).map_err(|e| os_err("read-failed", "read backup", &e))?;
    if let Err(e) = container::read(&bytes) {
        return Err(format!("backup-corrupt|{e}"));
    }
    check_not_read_only(target)?;
    write_atomic(target, &bytes, root, stamp).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// С5: файл, занятый другой программой (ошибки 32/33), пробуется ещё раз; другие ошибки — сразу.
    #[test]
    fn busy_file_is_retried() {
        use std::io::Error;
        let mut calls = 0;
        let r = busy_retry(|| {
            calls += 1;
            if calls < 3 { Err(Error::from_raw_os_error(32)) } else { Ok(calls) }
        });
        assert_eq!(r.unwrap(), 3);
        let mut calls = 0;
        let r: std::io::Result<()> = busy_retry(|| {
            calls += 1;
            Err(Error::from_raw_os_error(33))
        });
        assert_eq!((r.unwrap_err().raw_os_error(), calls), (Some(33), BUSY_TRIES));
        let mut calls = 0;
        let r: std::io::Result<()> = busy_retry(|| {
            calls += 1;
            Err(Error::from_raw_os_error(5))
        });
        assert_eq!((r.unwrap_err().raw_os_error(), calls), (Some(5), 1));
    }

    /// С5 на настоящем файле: сейв держит другая программа без общего доступа и отпускает через
    /// 400 мс — запись проходит со второй-третьей попытки.
    #[cfg(windows)]
    #[test]
    fn write_waits_for_a_briefly_locked_file() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bk");
        let target = dir.path().join("character0.ksd");
        fs::write(&target, b"original").unwrap();
        let lock = fs::OpenOptions::new().read(true).share_mode(0).open(&target).unwrap();
        assert_eq!(fs::read(&target).unwrap_err().raw_os_error(), Some(32), "файл должен быть занят");
        let holder = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(400));
            drop(lock);
        });
        let res = write_atomic(&target, b"new-bytes", &root, "S");
        holder.join().unwrap();
        res.unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new-bytes");
        assert!(!tmp_path(&target).exists());
    }

    /// С4: сейв «только для чтения» — отказ `read-only` до бэкапа: ни бэкапа, ни временного файла,
    /// файлы не меняются (одна запись и пара).
    #[cfg(windows)]
    #[test]
    fn read_only_save_is_refused_before_backup() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bk");
        let (c, w) = (dir.path().join("character0.ksd"), dir.path().join("world0.ksd"));
        fs::write(&c, b"c-old").unwrap();
        fs::write(&w, b"w-old").unwrap();
        let set_ro = |p: &Path, on: bool| {
            let mut perm = fs::metadata(p).unwrap().permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(on);
            fs::set_permissions(p, perm).unwrap();
        };
        set_ro(&w, true);
        let one = replace_one(Job { target: &w, bytes: b"w-new", original: Some(b"w-old") }, &root, "S");
        let pair = replace_pair(
            Job { target: &c, bytes: b"c-new", original: Some(b"c-old") },
            Job { target: &w, bytes: b"w-new", original: Some(b"w-old") },
            &root,
            "S",
        );
        set_ro(&w, false);
        assert!(one.unwrap_err().starts_with("read-only|"));
        assert!(pair.unwrap_err().starts_with("read-only|"));
        assert_eq!((fs::read(&c).unwrap(), fs::read(&w).unwrap()), (b"c-old".to_vec(), b"w-old".to_vec()));
        assert!(!root.exists(), "бэкапов быть не должно");
        assert!(!tmp_path(&c).exists() && !tmp_path(&w).exists());
    }
    #[test]
    fn backup_is_an_exact_copy_even_of_a_read_only_file() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("character0.ksd");
        fs::write(&target, b"save bytes").unwrap();
        let mut p = fs::metadata(&target).unwrap().permissions();
        p.set_readonly(true);
        fs::set_permissions(&target, p).unwrap();
        let root = tmp.path().join("backups");
        let a = make_backup(&target, &root, "2026-01-01_00-00-00", Some(b"save bytes")).unwrap();
        let b = make_backup(&target, &root, "2026-01-01_00-00-00", None).unwrap();
        assert_ne!(a, b);
        for copy in [&a, &b] {
            assert_eq!(fs::read(copy).unwrap(), b"save bytes");
            // бэкап не наследует «только чтение»: ротация должна уметь его удалить
            assert!(!fs::metadata(copy).unwrap().permissions().readonly());
        }
        // файл уже не тот, что открывали: бэкапа нет, запись отменяется
        assert_eq!(make_backup(&target, &root, "2026-01-01_00-00-01", Some(b"other")).unwrap_err(), CHANGED_MSG);
        assert_eq!(backups_by_age(a.parent().unwrap()).len(), 2);
        #[allow(clippy::permissions_set_readonly_false)]
        {
            let mut p = fs::metadata(&target).unwrap().permissions();
            p.set_readonly(false);
            fs::set_permissions(&target, p).unwrap();
        }
    }

    #[test]
    fn backup_root_falls_back_when_the_main_one_cannot_be_made() {
        let tmp = tempfile::tempdir().unwrap();
        // на месте основной папки лежит файл: создать её нельзя
        let blocker = tmp.path().join("Documents");
        fs::write(&blocker, b"x").unwrap();
        let main = blocker.join("Enshrouded-Backups");
        let spare = tmp.path().join("local").join("backups");
        assert_eq!(pick_root(&[main.clone(), spare.clone()]).unwrap(), spare);
        assert!(spare.is_dir());
        assert_eq!(fs::read_dir(&spare).unwrap().count(), 0, "пробный файл удалён");
        let good = tmp.path().join("good");
        assert_eq!(pick_root(&[good.clone(), spare.clone()]).unwrap(), good);
        assert_eq!(pick_root(&[]).unwrap_err(), "no-documents");
        let e = pick_root(&[main.clone(), main]).unwrap_err();
        assert!(e.starts_with("backup-failed|") || e.starts_with("backup-no-access|"), "{e}");
    }

    #[test]
    fn taken_backup_name_is_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("character0.ksd");
        fs::write(&target, b"new").unwrap();
        let root = tmp.path().join("backups");
        let dir = backup_dir(&root, &target).unwrap();
        fs::create_dir_all(&dir).unwrap();
        let other = dir.join("2026-01-01_00-00-00.ksd");
        fs::write(&other, b"someone else's backup").unwrap();
        let mine = make_backup(&target, &root, "2026-01-01_00-00-00", None).unwrap();
        assert_eq!(mine, dir.join("2026-01-01_00-00-00_2.ksd"));
        assert_eq!(fs::read(&other).unwrap(), b"someone else's backup");
        assert_eq!(fs::read(&mine).unwrap(), b"new");
    }

    #[test]
    fn backups_of_both_roots_are_listed_and_restored() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("character0.ksd");
        fs::write(&target, b"x").unwrap();
        let roots = [tmp.path().join("main"), tmp.path().join("spare")];
        let a = make_backup(&target, &roots[0], "2026-01-01_00-00-00", None).unwrap();
        let b = make_backup(&target, &roots[1], "2026-01-02_00-00-00", None).unwrap();
        let listed: Vec<String> = list_backups_in(&roots, &target).unwrap().into_iter().map(|e| e.path).collect();
        assert_eq!(listed, [b.to_string_lossy().into_owned(), a.to_string_lossy().into_owned()]);
        assert_eq!(list_backups(&roots[0], &target).unwrap().len(), 1);
        // бэкап из запасного корня — свой: отказ только из-за содержимого, не «чужой бэкап»
        let e = restore_backup_in(&b, &target, &roots, &roots[0], "2026-01-03_00-00-00").unwrap_err();
        assert!(e.starts_with("backup-corrupt|"), "{e}");
        let e = restore_backup(&b, &target, &roots[0], "2026-01-03_00-00-00").unwrap_err();
        assert_eq!(e, "restore-foreign");
    }

    #[test]
    fn backup_errors_get_their_own_codes() {
        use std::io::{Error, ErrorKind};
        assert!(backup_err("x", &Error::from(ErrorKind::PermissionDenied)).starts_with("backup-no-access|x"));
        assert!(backup_err("x", &Error::from_raw_os_error(112)).starts_with("disk-full|"));
        assert!(backup_err("x", &Error::from(ErrorKind::NotFound)).starts_with("backup-failed|"));
    }

    #[test]
    fn os_errors_get_stable_codes() {
        use std::io::{Error, ErrorKind};
        assert!(os_err("write-failed", "x", &Error::from_raw_os_error(112)).starts_with("disk-full|"));
        assert!(os_err("write-failed", "x", &Error::from_raw_os_error(32)).starts_with("file-busy|"));
        assert!(os_err("write-failed", "x", &Error::from(ErrorKind::PermissionDenied)).starts_with("no-access|"));
        assert!(os_err("write-failed", "x", &Error::from(ErrorKind::NotFound)).starts_with("write-failed|"));
    }


    #[test]
    fn success_writes_file_and_makes_backup() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bk");
        let target = dir.path().join("character0.ksd");
        fs::write(&target, b"old").unwrap();
        let backup = write_atomic(&target, b"new-bytes", &root, "2026-01-01_00-00-00").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new-bytes");
        assert_eq!(fs::read(&backup).unwrap(), b"old");
        assert!(backup.ends_with("2026-01-01_00-00-00.ksd"));
        assert!(Path::new(&backup).parent().unwrap().file_name().unwrap().to_str().unwrap().starts_with("character0.ksd__"));
        assert!(!tmp_path(&target).exists());
    }

    #[test]
    fn rotation_keeps_first_and_last_50() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bk");
        let target = dir.path().join("character0.ksd");
        fs::write(&target, b"v0").unwrap();
        for i in 0..60 {
            write_atomic(&target, format!("v{}", i + 1).as_bytes(), &root, &format!("2026-01-01_00-00-{i:02}")).unwrap();
        }
        let bdir = backup_dir(&root, &target).unwrap();
        let mut names: Vec<String> = fs::read_dir(&bdir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names.len(), KEEP_BACKUPS + 1);
        assert_eq!(names[0], "2026-01-01_00-00-00.ksd"); // самый первый бэкап остаётся
        assert_eq!(fs::read(bdir.join(&names[0])).unwrap(), b"v0");
        assert_eq!(names[1], "2026-01-01_00-00-10.ksd"); // следующие 9 удалены
        assert_eq!(names[50], "2026-01-01_00-00-59.ksd");
    }

    #[test]
    fn same_second_does_not_overwrite_backup() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bk");
        let target = dir.path().join("character0.ksd");
        fs::write(&target, b"a").unwrap();
        let b1 = write_atomic(&target, b"b", &root, "S").unwrap();
        let b2 = write_atomic(&target, b"c", &root, "S").unwrap();
        assert_ne!(b1, b2);
        assert_eq!(fs::read(&b1).unwrap(), b"a");
        assert_eq!(fs::read(&b2).unwrap(), b"b");
    }

    #[test]
    fn error_leaves_original_and_no_tmp() {
        // Путь-папка вместо файла: запись невозможна.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bk");
        let target = dir.path().join("character0.ksd");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("inner"), b"keep").unwrap();
        let err = write_atomic(&target, b"new", &root, "S");
        assert!(err.is_err());
        assert!(target.is_dir());
        assert_eq!(fs::read(target.join("inner")).unwrap(), b"keep");
        assert!(!tmp_path(&target).exists());
    }

    #[test]
    fn pair_writes_both_with_backups() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bk");
        let (c, w) = (dir.path().join("character0.ksd"), dir.path().join("world0.ksd"));
        fs::write(&c, b"c-old").unwrap();
        fs::write(&w, b"w-old").unwrap();
        let (bc, bw) = write_pair_atomic((&c, b"c-new"), (&w, b"w-new"), &root, "2026-01-01_00-00-00").unwrap();
        assert_eq!((fs::read(&c).unwrap(), fs::read(&w).unwrap()), (b"c-new".to_vec(), b"w-new".to_vec()));
        assert_eq!((fs::read(&bc).unwrap(), fs::read(&bw).unwrap()), (b"c-old".to_vec(), b"w-old".to_vec()));
        assert!(!tmp_path(&c).exists() && !tmp_path(&w).exists());
        assert!(write_pair_atomic((&c, b"x"), (&c, b"y"), &root, "S").is_err(), "один и тот же файл");
    }

    #[cfg(windows)]
    #[test]
    fn pair_world_failure_returns_character_as_it_was() {
        // Мир «только чтение»: оба временных файла удаются, замена мира падает — персонаж возвращается.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bk");
        let (c, w) = (dir.path().join("character0.ksd"), dir.path().join("world0.ksd"));
        fs::write(&c, b"c-old").unwrap();
        fs::write(&w, b"w-old").unwrap();
        let mut perm = fs::metadata(&w).unwrap().permissions();
        perm.set_readonly(true);
        fs::set_permissions(&w, perm.clone()).unwrap();
        let err = write_pair_atomic((&c, b"c-new"), (&w, b"w-new"), &root, "S").unwrap_err();
        assert!(err.contains("Персонаж возвращён"), "{err}");
        assert_eq!((fs::read(&c).unwrap(), fs::read(&w).unwrap()), (b"c-old".to_vec(), b"w-old".to_vec()));
        assert!(!tmp_path(&c).exists() && !tmp_path(&w).exists());
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        fs::set_permissions(&w, perm).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn rename_failure_after_backup_keeps_original_backup_no_tmp() {
        // Целевой файл «только чтение»: бэкап и временный файл удаются, замена (rename) падает.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bk");
        let target = dir.path().join("character0.ksd");
        fs::write(&target, b"original").unwrap();
        let mut perm = fs::metadata(&target).unwrap().permissions();
        perm.set_readonly(true);
        fs::set_permissions(&target, perm).unwrap();

        let res = write_atomic(&target, b"new-bytes", &root, "S");

        let mut perm = fs::metadata(&target).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        fs::set_permissions(&target, perm).unwrap();

        assert!(res.is_err(), "ожидалась ошибка замены");
        assert_eq!(fs::read(&target).unwrap(), b"original");
        assert!(!tmp_path(&target).exists());
        let bdir = backup_dir(&root, &target).unwrap();
        let backups: Vec<_> = fs::read_dir(&bdir).unwrap().collect();
        assert_eq!(backups.len(), 1, "бэкап должен остаться");
        assert_eq!(fs::read(backups[0].as_ref().unwrap().path()).unwrap(), b"original");
    }

    #[test]
    fn same_file_name_in_different_dirs_gets_different_backup_folders() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bk");
        let a = dir.path().join("a").join("character0.ksd");
        let b = dir.path().join("b").join("character0.ksd");
        fs::create_dir_all(a.parent().unwrap()).unwrap();
        fs::create_dir_all(b.parent().unwrap()).unwrap();
        fs::write(&a, b"A").unwrap();
        fs::write(&b, b"B").unwrap();
        write_atomic(&a, b"A2", &root, "S").unwrap();
        write_atomic(&b, b"B2", &root, "S").unwrap();
        let (da, db) = (backup_dir(&root, &a).unwrap(), backup_dir(&root, &b).unwrap());
        assert_ne!(da, db);
        assert_eq!(fs::read(da.join("S.ksd")).unwrap(), b"A");
        assert_eq!(fs::read(db.join("S.ksd")).unwrap(), b"B");
        // стабильность: тот же путь — то же имя папки
        assert_eq!(backup_dir(&root, &a).unwrap(), da);
        assert!(da.file_name().unwrap().to_str().unwrap().starts_with("character0.ksd__"));
    }

    #[test]
    fn refuses_non_ksd_without_creating_backup_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bk");
        let target = dir.path().join("notes.txt");
        fs::write(&target, b"x").unwrap();
        assert!(write_atomic(&target, b"y", &root, "S").is_err());
        assert!(!root.exists());
        assert_eq!(fs::read(&target).unwrap(), b"x");
        // регистр расширения не важен
        let up = dir.path().join("CHARACTER0.KSD");
        assert!(write_atomic(&up, b"y", &root, "S").is_ok());
    }

    #[test]
    fn stamp_parses_from_backup_name() {
        assert!(stamp_to_ms(Path::new("2026-01-01_00-00-05.ksd")).is_some());
        assert_eq!(
            stamp_to_ms(Path::new("2026-01-01_00-00-05_2.ksd")),
            stamp_to_ms(Path::new("2026-01-01_00-00-05.ksd"))
        );
        assert!(stamp_to_ms(Path::new("junk.ksd")).is_none());
    }

    #[test]
    fn read_refused_when_file_changed_since_open() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("character0.ksd");
        fs::write(&p, b"opened").unwrap();
        let sha = sha256_hex(b"opened");
        assert_eq!(read_checked(&p, &sha).unwrap(), b"opened");
        assert!(read_checked(&p, &sha.to_uppercase()).is_ok());
        fs::write(&p, b"saved-by-game").unwrap();
        assert_eq!(read_checked(&p, &sha).unwrap_err(), CHANGED_MSG);
        assert!(read_checked(&dir.path().join("none.ksd"), &sha).is_err());
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn backup_must_hold_the_bytes_that_were_checked() {
        // Между сверкой отпечатка и бэкапом файл подменили: запись отменяется, бэкап не остаётся.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bk");
        let target = dir.path().join("character0.ksd");
        fs::write(&target, b"saved-by-game").unwrap();
        let job = Job { target: &target, bytes: b"new", original: Some(b"opened") };
        assert_eq!(replace_one(job, &root, "S").unwrap_err(), CHANGED_MSG);
        assert_eq!(fs::read(&target).unwrap(), b"saved-by-game");
        assert!(!tmp_path(&target).exists());
        assert_eq!(fs::read_dir(backup_dir(&root, &target).unwrap()).unwrap().count(), 0);
        // файл исчез — тоже отказ
        fs::remove_file(&target).unwrap();
        assert_eq!(replace_one(job, &root, "S").unwrap_err(), CHANGED_MSG);
        assert!(!target.exists());
    }

    #[test]
    fn backups_are_listed_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bk");
        let target = dir.path().join("character0.ksd");
        fs::write(&target, b"v0").unwrap();
        assert!(list_backups(&root, &target).unwrap().is_empty());
        write_atomic(&target, b"v1", &root, "2026-01-01_00-00-01").unwrap();
        write_atomic(&target, b"v2", &root, "2026-01-01_00-00-02").unwrap();
        let list = list_backups(&root, &target).unwrap();
        assert_eq!(list.len(), 2);
        assert!(list[0].path.ends_with("2026-01-01_00-00-02.ksd"));
        assert_eq!((list[0].size, list[1].size), (2, 2));
        assert_eq!(Some(list[1].created), stamp_to_ms(Path::new("2026-01-01_00-00-01.ksd")));
    }

    #[test]
    fn rotation_and_list_go_by_time_not_by_name() {
        // Имя без времени («старое» по алфавиту, но свежее по времени изменения) не вытесняется
        // настоящими бэкапами и стоит в списке первым.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bk");
        let target = dir.path().join("character0.ksd");
        fs::write(&target, b"v0").unwrap();
        for i in 0..KEEP_BACKUPS {
            write_atomic(&target, format!("v{}", i + 1).as_bytes(), &root, &format!("2026-01-01_00-00-{i:02}")).unwrap();
        }
        let bdir = backup_dir(&root, &target).unwrap();
        fs::write(bdir.join("0000-manual.ksd"), b"fresh").unwrap();
        // десятая копия той же секунды новее второй, хотя по алфавиту идёт раньше
        fs::write(bdir.join("2026-01-01_00-00-49_2.ksd"), b"second").unwrap();
        fs::write(bdir.join("2026-01-01_00-00-49_10.ksd"), b"tenth").unwrap();
        rotate(&bdir);
        let list = list_backups(&root, &target).unwrap();
        assert_eq!(list.len(), KEEP_BACKUPS + 1);
        assert!(list[0].path.ends_with("0000-manual.ksd"), "{}", list[0].path);
        assert!(bdir.join("2026-01-01_00-00-00.ksd").exists(), "самый первый бэкап остаётся");
        assert!(!bdir.join("2026-01-01_00-00-01.ksd").exists(), "следующие по старости удалены");
        assert!(!bdir.join("2026-01-01_00-00-02.ksd").exists());
        assert!(bdir.join("2026-01-01_00-00-03.ksd").exists());
        let pos = |name: &str| list.iter().position(|b| b.path.ends_with(name)).unwrap();
        assert!(pos("2026-01-01_00-00-49_10.ksd") < pos("2026-01-01_00-00-49_2.ksd"));
        assert!(pos("2026-01-01_00-00-49_2.ksd") < pos("2026-01-01_00-00-49.ksd"));
    }

    #[test]
    fn rotation_failure_is_not_a_write_failure() {
        let dir = tempfile::tempdir().unwrap();
        let none = dir.path().join("none");
        rotate(&none);
        assert!(backups_by_age(&none).is_empty());
    }

    /// Контейнер, который читается как сейв (для проверки отката).

    fn sandbox_char() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../сейвы-копии/песочница/character0.ksd")
    }

    #[test]
    fn game_backups_are_listed_and_only_own_slot_matches() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bk");
        let target = dir.path().join("character1.ksd");
        fs::write(&target, b"now").unwrap();
        let bk = dir.path().join("backup");
        fs::create_dir(&bk).unwrap();
        fs::write(bk.join("character1.ksd.backup-0"), b"a").unwrap();
        fs::write(bk.join("character1.ksd.backup-3"), b"bb").unwrap();
        fs::write(bk.join("character10.ksd.backup-1"), b"other").unwrap();
        fs::write(bk.join("character0.ksd.backup-1"), b"other").unwrap();
        fs::write(bk.join("character1.ksd.backup-x"), b"junk").unwrap();
        fs::write(bk.join("character1.ksd.backup-"), b"junk").unwrap();
        let list = list_backups(&root, &target).unwrap();
        let mut got: Vec<_> = list.iter().map(|b| (b.source, b.slot)).collect();
        got.sort();
        assert_eq!(got, [("game", Some(0)), ("game", Some(3))]);
        assert!(list.iter().all(|b| b.path.contains("character1.ksd.backup-")));
    }

    #[test]
    fn restore_from_game_backup_checks_slot_and_backs_up_current() {
        let src = sandbox_char();
        let Ok(good) = fs::read(&src) else { return };
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bk");
        let target = dir.path().join("character0.ksd");
        fs::write(&target, b"current").unwrap();
        let bk = dir.path().join("backup");
        fs::create_dir(&bk).unwrap();
        fs::write(bk.join("character0.ksd.backup-2"), &good).unwrap();
        fs::write(bk.join("character1.ksd.backup-2"), &good).unwrap();
        // чужой слот и посторонний путь — отказ, файл не тронут
        let foreign = restore_backup(&bk.join("character1.ksd.backup-2"), &target, &root, "S").unwrap_err();
        assert!(foreign.contains("restore-foreign"), "{foreign}");
        let outside = dir.path().join("character0.ksd.backup-9");
        fs::write(&outside, &good).unwrap();
        assert!(restore_backup(&outside, &target, &root, "S").is_err());
        assert_eq!(fs::read(&target).unwrap(), b"current");
        // свой бэкап игры — откат, текущий файл сохранён в бэкап программы
        restore_backup(&bk.join("character0.ksd.backup-2"), &target, &root, "2026-01-01_00-00-00").unwrap();
        assert_eq!(fs::read(&target).unwrap(), good);
        let mine: Vec<_> = list_backups(&root, &target).unwrap().into_iter().filter(|b| b.source == "editor").collect();
        assert_eq!(mine.len(), 1);
        assert_eq!(fs::read(&mine[0].path).unwrap(), b"current");
    }

    /// Настоящие бэкапы игры из копии оригинала (только чтение): откат на копии в temp.
    #[test]
    fn restores_real_game_backup_of_sandbox_copy() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../сейвы-копии/бэкап-оригинал-2026-11-28");
        if !src.join("backup").is_dir() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bk");
        let target = dir.path().join("character0.ksd");
        fs::copy(src.join("character0.ksd"), &target).unwrap();
        fs::create_dir(dir.path().join("backup")).unwrap();
        for e in fs::read_dir(src.join("backup")).unwrap().flatten() {
            fs::copy(e.path(), dir.path().join("backup").join(e.file_name())).unwrap();
        }
        let list = list_backups(&root, &target).unwrap();
        assert_eq!(list.len(), 10, "character0.ksd.backup-0..9");
        assert!(list.windows(2).all(|w| w[0].created >= w[1].created));
        let pick = list.iter().find(|b| b.slot == Some(4)).unwrap();
        let want = fs::read(&pick.path).unwrap();
        let before = fs::read(&target).unwrap();
        restore_backup(Path::new(&pick.path), &target, &root, "2026-01-01_00-00-00").unwrap();
        assert_eq!(fs::read(&target).unwrap(), want);
        let mine = list_backups(&root, &target).unwrap().into_iter().find(|b| b.source == "editor").unwrap();
        assert_eq!(fs::read(mine.path).unwrap(), before, "текущий файл сохранён перед откатом");
    }

    #[test]
    fn new_file_has_no_backup() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("n.ksd");
        let b = write_atomic(&target, b"x", &dir.path().join("bk"), "S").unwrap();
        assert_eq!(b, "");
        assert_eq!(fs::read(&target).unwrap(), b"x");
    }
}
