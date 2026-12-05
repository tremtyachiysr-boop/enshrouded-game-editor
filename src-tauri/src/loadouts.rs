// Наборы навыков: библиотека программы (`loadouts.json`) и файл обмена `.ensset`.
// Файл обмена — свой двоичный, закодированный (скрытие от блокнота и защита от случайной порчи, не от подделки:
// ключ в открытом коде). Поэтому после проверки суммы содержимое всё равно проверяется по каталогу игры в интерфейсе.
// Все числа little-endian. Устройство файла:
//   метка "EGSS" (4) · номер устройства (1, сейчас 1) · длина тела N (u16) · тело, закодированное (N) · сумма (8)
//   сумма — первые 8 байт SHA-256 от (метка + номер + длина + тело до кодирования).
//   тело до кодирования: u32 версия игры · u8 длина названия + название UTF-8 (≤ 120 байт) · u16 число узлов · узлы × (u32 id, u8 rank)
//   кодирование — XOR с потоком SHA-256(ключ ‖ номер ‖ счётчик u32) блок за блоком.
// Коды ошибок (переводятся в интерфейсе, `src/i18n/errors.ts`): loadout-too-large, loadout-not-set, loadout-newer,
// loadout-corrupt, loadout-bad, loadout-write-failed, loadout-save-folder, loadouts-save-failed.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

const MAGIC: &[u8; 4] = b"EGSS";
const VERSION: u8 = 1;
const KEY: &[u8] = b"Enshrouded Game Editor / skill set file / 5f3c9a17-2b64-4e0d-9d1a-71c3a8e6b204";
/// Настоящий файл — до ≈1,4 КБ; больше 4 КБ не читаем.
pub const MAX_FILE: usize = 4096;
const MIN_FILE: usize = 15;
const CHECK_LEN: usize = 8;
const MAX_NAME_BYTES: usize = 120;
pub const MAX_NAME_CHARS: usize = 40;
pub const MAX_NODES: usize = 256;
pub const MAX_SETS: usize = 200;
const EXT: &str = "ensset";
const LIBRARY_FILE: &str = "loadouts.json";
const LIBRARY_BAD: &str = "loadouts.bad.json";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LoadoutNode {
    pub id: u32,
    pub rank: u8,
}

/// Набор навыков: версия игры (для сведения), название, купленные узлы.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LoadoutSet {
    pub game: u32,
    pub name: String,
    pub nodes: Vec<LoadoutNode>,
}

/// Название: управляющие знаки — в пробелы, не больше 40 знаков, края обрезаны.
pub fn clean_name(raw: &str) -> String {
    let s: String = raw.chars().map(|c| if c.is_control() || c == '\u{2028}' || c == '\u{2029}' { ' ' } else { c }).take(MAX_NAME_CHARS).collect();
    s.trim().to_string()
}

fn check_set(set: &LoadoutSet) -> Result<(), String> {
    if set.nodes.is_empty() || set.nodes.len() > MAX_NODES {
        return Err("loadout-bad".into());
    }
    let mut ids: Vec<u32> = set.nodes.iter().map(|n| n.id).collect();
    if set.nodes.iter().any(|n| n.rank == 0) {
        return Err("loadout-bad".into());
    }
    ids.sort_unstable();
    if ids.windows(2).any(|w| w[0] == w[1]) {
        return Err("loadout-bad".into());
    }
    Ok(())
}

fn keystream_xor(data: &mut [u8], version: u8) {
    for (i, chunk) in data.chunks_mut(32).enumerate() {
        let mut h = Sha256::new();
        h.update(KEY);
        h.update([version]);
        h.update((i as u32).to_le_bytes());
        let block = h.finalize();
        for (b, k) in chunk.iter_mut().zip(block.iter()) {
            *b ^= k;
        }
    }
}

fn checksum(head: &[u8], plain_body: &[u8]) -> [u8; CHECK_LEN] {
    let mut h = Sha256::new();
    h.update(head);
    h.update(plain_body);
    let full = h.finalize();
    let mut out = [0u8; CHECK_LEN];
    out.copy_from_slice(&full[..CHECK_LEN]);
    out
}

/// Название для файла: очищено и обрезано до 120 байт по границе знака.
fn name_for_file(name: &str) -> String {
    let mut s = clean_name(name);
    while s.len() > MAX_NAME_BYTES {
        s.pop();
    }
    s
}

/// Набор → байты файла `.ensset`.
pub fn encode(set: &LoadoutSet) -> Result<Vec<u8>, String> {
    check_set(set)?;
    let name = name_for_file(&set.name);
    let mut nodes = set.nodes.clone();
    nodes.sort_by_key(|n| n.id);
    let mut body = Vec::with_capacity(7 + name.len() + nodes.len() * 5);
    body.extend_from_slice(&set.game.to_le_bytes());
    body.push(name.len() as u8);
    body.extend_from_slice(name.as_bytes());
    body.extend_from_slice(&(nodes.len() as u16).to_le_bytes());
    for n in &nodes {
        body.extend_from_slice(&n.id.to_le_bytes());
        body.push(n.rank);
    }
    let mut head = Vec::with_capacity(7);
    head.extend_from_slice(MAGIC);
    head.push(VERSION);
    head.extend_from_slice(&(body.len() as u16).to_le_bytes());
    let sum = checksum(&head, &body);
    let mut coded = body;
    keystream_xor(&mut coded, VERSION);
    let mut out = head;
    out.extend_from_slice(&coded);
    out.extend_from_slice(&sum);
    Ok(out)
}

/// Разбор тела до конца с проверкой границ на каждом шаге; память по числам из файла не выделяется сверх 256 узлов.
fn parse_body(body: &[u8]) -> Result<LoadoutSet, String> {
    let bad = || "loadout-corrupt".to_string();
    let mut pos = 0usize;
    let mut take = |n: usize| -> Result<&[u8], String> {
        let end = pos.checked_add(n).filter(|e| *e <= body.len()).ok_or_else(bad)?;
        let s = &body[pos..end];
        pos = end;
        Ok(s)
    };
    let game = u32::from_le_bytes(take(4)?.try_into().unwrap());
    let name_len = take(1)?[0] as usize;
    if name_len > MAX_NAME_BYTES {
        return Err(bad());
    }
    let name = std::str::from_utf8(take(name_len)?).map_err(|_| bad())?.to_string();
    let count = u16::from_le_bytes(take(2)?.try_into().unwrap()) as usize;
    if count == 0 || count > MAX_NODES {
        return Err(bad());
    }
    let mut nodes = Vec::with_capacity(count);
    for _ in 0..count {
        let id = u32::from_le_bytes(take(4)?.try_into().unwrap());
        let rank = take(1)?[0];
        nodes.push(LoadoutNode { id, rank });
    }
    if pos != body.len() {
        return Err(bad()); // хвост после последнего узла
    }
    let set = LoadoutSet { game, name: clean_name(&name), nodes };
    check_set(&set).map_err(|_| bad())?;
    Ok(set)
}

/// Байты файла → набор. Порядок проверок — по проекту: размер, метка, номер, длина, сумма, тело.
pub fn decode(bytes: &[u8]) -> Result<LoadoutSet, String> {
    if bytes.len() > MAX_FILE {
        return Err("loadout-too-large".into());
    }
    if bytes.len() < MIN_FILE || &bytes[..4] != MAGIC {
        return Err("loadout-not-set".into());
    }
    let version = bytes[4];
    if version > VERSION {
        return Err("loadout-newer".into()); // сумму не сверяем
    }
    if version == 0 {
        return Err("loadout-corrupt".into());
    }
    let len = u16::from_le_bytes([bytes[5], bytes[6]]) as usize;
    if bytes.len() != 7 + len + CHECK_LEN {
        return Err("loadout-corrupt".into());
    }
    let mut body = bytes[7..7 + len].to_vec();
    keystream_xor(&mut body, version);
    if checksum(&bytes[..7], &body)[..] != bytes[7 + len..] {
        return Err("loadout-corrupt".into());
    }
    parse_body(&body)
}

// ---------- библиотека ----------

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Library {
    format: u32,
    sets: Vec<LoadoutSet>,
}

fn validate_sets(sets: &[LoadoutSet]) -> Result<(), String> {
    if sets.len() > MAX_SETS {
        return Err("loadout-bad".into());
    }
    for s in sets {
        check_set(s)?;
        if s.name.chars().count() > MAX_NAME_CHARS || s.name.chars().any(|c| c.is_control()) {
            return Err("loadout-bad".into());
        }
    }
    Ok(())
}

/// Читает библиотеку из папки. Нет файла — пустая. Испорченный файл откладывается как `loadouts.bad.json`
/// (прежний отложенный заменяется), начинается пустая; второй результат — «библиотека была испорчена».
pub fn read_library(dir: &Path) -> (Vec<LoadoutSet>, bool) {
    let path = dir.join(LIBRARY_FILE);
    let Ok(text) = std::fs::read_to_string(&path) else {
        // нет файла — пустая; файл есть, но не читается как текст — испорчен
        return if path.exists() { set_aside(dir, &path) } else { (Vec::new(), false) };
    };
    match serde_json::from_str::<Library>(&text) {
        Ok(lib) if lib.format == 1 && validate_sets(&lib.sets).is_ok() => (lib.sets, false),
        _ => set_aside(dir, &path),
    }
}

fn set_aside(dir: &Path, path: &Path) -> (Vec<LoadoutSet>, bool) {
    let bad = dir.join(LIBRARY_BAD);
    let _ = std::fs::remove_file(&bad);
    let _ = std::fs::rename(path, bad);
    (Vec::new(), true)
}

/// Запись библиотеки через временный файл и переименование: оборванная запись прежний файл не портит.
pub fn write_library(dir: &Path, sets: &[LoadoutSet]) -> Result<(), String> {
    validate_sets(sets)?;
    let fail = |_| "loadouts-save-failed".to_string();
    std::fs::create_dir_all(dir).map_err(fail)?;
    let path = dir.join(LIBRARY_FILE);
    let tmp = path.with_extension("json.partial");
    let lib = Library { format: 1, sets: sets.to_vec() };
    std::fs::write(&tmp, serde_json::to_vec_pretty(&lib).map_err(|_| "loadouts-save-failed".to_string())?).map_err(fail)?;
    std::fs::rename(&tmp, &path).map_err(fail)
}

fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_local_data_dir().map_err(|_| "loadouts-save-failed".to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryState {
    sets: Vec<LoadoutSet>,
    /// Файл библиотеки не открылся: его отложили, список начат заново.
    repaired: bool,
}

#[tauri::command(async)]
pub fn loadouts_load(app: AppHandle) -> LibraryState {
    match data_dir(&app) {
        Ok(dir) => {
            let (sets, repaired) = read_library(&dir);
            LibraryState { sets, repaired }
        }
        Err(_) => LibraryState { sets: Vec::new(), repaired: false },
    }
}

#[tauri::command(async)]
pub fn loadouts_save(app: AppHandle, sets: Vec<LoadoutSet>) -> Result<(), String> {
    write_library(&data_dir(&app)?, &sets)
}

// ---------- файл обмена ----------

/// Лежит ли путь внутри одной из папок (папка файла сравнивается по настоящему пути; самого файла может ещё не быть).
/// Папку не удалось разобрать — `None` (тогда не пишем, но и не называем её папкой сейвов).
fn inside_roots(path: &Path, roots: &[PathBuf]) -> Option<bool> {
    let name = path.file_name();
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let real_dir = dir.canonicalize().ok()?;
    let real = match name {
        Some(n) => real_dir.join(n),
        None => real_dir,
    };
    Some(roots.iter().filter_map(|r| r.canonicalize().ok()).any(|r| real.starts_with(&r)))
}

/// Имя файла с расширением `.ensset` (принудительно).
fn with_ext(path: PathBuf) -> PathBuf {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXT)) { path } else { path.with_extension(EXT) }
}

/// Имя файла по умолчанию из названия набора: буквы, цифры, пробел, дефис; остальное — «-».
pub fn default_file_name(name: &str) -> String {
    let s: String = clean_name(name).chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '-' }).collect();
    let s = s.trim().to_string();
    format!("{}.{EXT}", if s.is_empty() { "skill-set" } else { &s })
}

pub fn read_file(path: &Path) -> Result<LoadoutSet, String> {
    use std::io::Read;
    // читаем не больше предела + 1 байт: файл мог вырасти после проверки размера
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_FILE as u64 + 1).read_to_end(&mut bytes))
        .map_err(|_| "read-failed".to_string())?;
    if bytes.len() > MAX_FILE {
        return Err("loadout-too-large".into());
    }
    decode(&bytes)
}

pub fn write_file(path: PathBuf, set: &LoadoutSet, roots: &[PathBuf]) -> Result<PathBuf, String> {
    let fixed = with_ext(path.clone());
    // расширение заменили мы — окно не спрашивало про этот файл: чужой не перезаписываем
    if fixed != path && fixed.exists() {
        return Err("loadout-write-failed".into());
    }
    let path = fixed;
    match inside_roots(&path, roots) {
        Some(false) => {}
        Some(true) => return Err("loadout-save-folder".into()),
        None => return Err("loadout-write-failed".into()),
    }
    let bytes = encode(set)?;
    std::fs::write(&path, bytes).map_err(|_| "loadout-write-failed".to_string())?;
    Ok(path)
}

/// «Открыть из файла»: окно выбора открывает Rust (фильтр `.ensset`), путь из интерфейса не приходит.
/// None — окно закрыли без выбора.
#[tauri::command(async)]
pub fn loadout_import(app: AppHandle) -> Result<Option<LoadoutSet>, String> {
    let Some(picked) = app.dialog().file().add_filter("Enshrouded", &[EXT]).blocking_pick_file() else { return Ok(None) };
    let path = picked.into_path().map_err(|_| "read-failed".to_string())?;
    read_file(&path).map(Some)
}

/// «Сохранить в файл»: окно сохранения открывает Rust; расширение `.ensset` принудительно; в папки сейвов — отказ.
/// Возвращает false, если окно закрыли без выбора.
#[tauri::command(async)]
pub fn loadout_export(app: AppHandle, set: LoadoutSet) -> Result<bool, String> {
    check_set(&set)?;
    let Some(picked) = app.dialog().file().add_filter("Enshrouded", &[EXT]).set_file_name(default_file_name(&set.name)).blocking_save_file() else {
        return Ok(false);
    };
    let path = picked.into_path().map_err(|_| "loadout-write-failed".to_string())?;
    write_file(path, &set, &crate::saves::save_roots())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> LoadoutSet {
        LoadoutSet {
            game: 27063612,
            name: "Маг огня".into(),
            nodes: vec![
                LoadoutNode { id: 31613866, rank: 1 },
                LoadoutNode { id: 29426941, rank: 2 },
                LoadoutNode { id: 134064960, rank: 3 },
            ],
        }
    }

    fn sorted(mut s: LoadoutSet) -> LoadoutSet {
        s.nodes.sort_by_key(|n| n.id);
        s
    }

    #[test]
    fn encode_decode_roundtrip() {
        let bytes = encode(&sample()).unwrap();
        assert_eq!(&bytes[..4], b"EGSS");
        assert_eq!(bytes[4], 1);
        assert_eq!(bytes.len(), 7 + (4 + 1 + "Маг огня".len() + 2 + 15) + 8);
        assert_eq!(decode(&bytes).unwrap(), sorted(sample()));
    }

    #[test]
    fn body_is_not_plain() {
        let bytes = encode(&sample()).unwrap();
        let name = "Маг огня".as_bytes();
        assert!(!bytes.windows(name.len()).any(|w| w == name));
    }

    #[test]
    fn every_corrupted_byte_is_refused() {
        let bytes = encode(&sample()).unwrap();
        for i in 0..bytes.len() {
            for flip in [0x01u8, 0x80, 0xff] {
                let mut b = bytes.clone();
                b[i] ^= flip;
                let r = decode(&b);
                match i {
                    0..=3 => assert_eq!(r.unwrap_err(), "loadout-not-set", "байт {i}"),
                    // номер устройства: 1^0x01=0 -> повреждён; 1^0x80=129 и 1^0xff=254 -> «новее»
                    4 => assert!(r.is_err(), "байт {i}"),
                    _ => assert_eq!(r.unwrap_err(), "loadout-corrupt", "байт {i}, маска {flip:#x}"),
                }
            }
        }
    }

    #[test]
    fn truncated_and_tail() {
        let bytes = encode(&sample()).unwrap();
        for n in 0..bytes.len() {
            assert!(decode(&bytes[..n]).is_err(), "обрезан до {n}");
        }
        let mut longer = bytes.clone();
        longer.push(0);
        assert_eq!(decode(&longer).unwrap_err(), "loadout-corrupt");
    }

    #[test]
    fn foreign_magic_and_newer_version() {
        let mut b = encode(&sample()).unwrap();
        b[0] = b'X';
        assert_eq!(decode(&b).unwrap_err(), "loadout-not-set");
        let mut b = encode(&sample()).unwrap();
        b[4] = 2;
        assert_eq!(decode(&b).unwrap_err(), "loadout-newer");
        assert_eq!(decode(b"{\"json\":true}").unwrap_err(), "loadout-not-set");
    }

    #[test]
    fn too_large() {
        assert_eq!(decode(&vec![0u8; MAX_FILE + 1]).unwrap_err(), "loadout-too-large");
    }

    /// Файл с чужим содержимым тела, но верной оболочкой и суммой (как собрал бы подделыватель).
    fn forge(body: &[u8]) -> Vec<u8> {
        let mut head = MAGIC.to_vec();
        head.push(1);
        head.extend_from_slice(&(body.len() as u16).to_le_bytes());
        let sum = checksum(&head, body);
        let mut coded = body.to_vec();
        keystream_xor(&mut coded, 1);
        let mut out = head;
        out.extend_from_slice(&coded);
        out.extend_from_slice(&sum);
        out
    }

    fn body_of(name: &[u8], nodes: &[(u32, u8)], count: u16) -> Vec<u8> {
        let mut b = 1u32.to_le_bytes().to_vec();
        b.push(name.len() as u8);
        b.extend_from_slice(name);
        b.extend_from_slice(&count.to_le_bytes());
        for (id, r) in nodes {
            b.extend_from_slice(&id.to_le_bytes());
            b.push(*r);
        }
        b
    }

    #[test]
    fn forged_bodies() {
        // верный образец проходит
        assert!(decode(&forge(&body_of(b"ok", &[(1, 1)], 1))).is_ok());
        // 257 узлов
        let many: Vec<(u32, u8)> = (0..257u32).map(|i| (i + 1, 1)).collect();
        assert_eq!(decode(&forge(&body_of(b"x", &many, 257))).unwrap_err(), "loadout-corrupt");
        // 256 узлов — можно
        assert!(decode(&forge(&body_of(b"x", &many[..256], 256))).is_ok());
        // 0 узлов
        assert_eq!(decode(&forge(&body_of(b"x", &[], 0))).unwrap_err(), "loadout-corrupt");
        // название не UTF-8
        assert_eq!(decode(&forge(&body_of(&[0xff, 0xfe], &[(1, 1)], 1))).unwrap_err(), "loadout-corrupt");
        // ранг 0
        assert_eq!(decode(&forge(&body_of(b"x", &[(1, 0)], 1))).unwrap_err(), "loadout-corrupt");
        // один узел дважды
        assert_eq!(decode(&forge(&body_of(b"x", &[(5, 1), (5, 2)], 2))).unwrap_err(), "loadout-corrupt");
        // число узлов больше, чем есть
        assert_eq!(decode(&forge(&body_of(b"x", &[(1, 1)], 2))).unwrap_err(), "loadout-corrupt");
        // хвост после последнего узла
        let mut tail = body_of(b"x", &[(1, 1)], 1);
        tail.push(7);
        assert_eq!(decode(&forge(&tail)).unwrap_err(), "loadout-corrupt");
        // название длиннее 120 байт
        assert_eq!(decode(&forge(&body_of(&[b'a'; 121], &[(1, 1)], 1))).unwrap_err(), "loadout-corrupt");
    }

    #[test]
    fn name_from_file_is_cleaned() {
        let long = "я".repeat(50);
        let raw = format!("  A\u{7}B{long}");
        let set = decode(&forge(&body_of(raw.as_bytes(), &[(1, 1)], 1))).unwrap();
        assert!(set.name.chars().count() <= MAX_NAME_CHARS);
        assert!(!set.name.chars().any(|c| c.is_control()));
        assert!(set.name.starts_with("A B"));
    }

    #[test]
    fn encode_refuses_bad_sets() {
        let mut s = sample();
        s.nodes.clear();
        assert!(encode(&s).is_err());
        let mut s = sample();
        s.nodes[0].rank = 0;
        assert!(encode(&s).is_err());
        let mut s = sample();
        s.nodes.push(s.nodes[0].clone());
        assert!(encode(&s).is_err());
    }

    #[test]
    fn long_name_fits() {
        let mut s = sample();
        s.name = "𝔘".repeat(60); // 4 байта на знак
        let set = decode(&encode(&s).unwrap()).unwrap();
        assert!(set.name.len() <= MAX_NAME_BYTES);
    }

    #[test]
    fn reference_file_is_readable() {
        // эталон: следующая версия программы обязана читать файлы этой
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../test/fixtures/skill-set-ref.ensset");
        if std::env::var("ENSSET_WRITE_FIXTURE").is_ok() {
            std::fs::write(&path, encode(&sample()).unwrap()).unwrap();
        }
        let bytes = std::fs::read(&path).expect("нет эталонного файла test/fixtures/skill-set-ref.ensset");
        assert_eq!(decode(&bytes).unwrap(), sorted(sample()));
        assert_eq!(bytes, encode(&sample()).unwrap(), "кодирование изменилось: старые файлы перестанут читаться");
    }

    #[test]
    fn export_refused_inside_save_roots() {
        let root = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let roots = vec![root.path().to_path_buf()];
        let into_root = root.path().join("набор.ensset");
        assert_eq!(write_file(into_root.clone(), &sample(), &roots).unwrap_err(), "loadout-save-folder");
        assert!(!into_root.exists());
        // подпапка папки сейвов, и чужое расширение тоже
        let sub = root.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        assert_eq!(write_file(sub.join("a.txt"), &sample(), &roots).unwrap_err(), "loadout-save-folder");
        // в другую папку — можно, расширение принудительно
        let ok = write_file(other.path().join("a.txt"), &sample(), &roots).unwrap();
        assert_eq!(ok.extension().unwrap(), "ensset");
        assert_eq!(read_file(&ok).unwrap(), sorted(sample()));
        // «a.txt» → «a.ensset» уже есть: окно о нём не спрашивало — не перезаписываем
        let before = std::fs::read(&ok).unwrap();
        assert_eq!(write_file(other.path().join("a.txt"), &sample(), &roots).unwrap_err(), "loadout-write-failed");
        assert_eq!(std::fs::read(&ok).unwrap(), before);
        // путь, выбранный в окне с нужным расширением, — перезапись разрешена (окно само спросило)
        assert!(write_file(ok.clone(), &sample(), &roots).is_ok());
        // обход через «..»
        let sneaky = other.path().join("..").join(root.path().file_name().unwrap()).join("b.ensset");
        assert_eq!(write_file(sneaky, &sample(), &roots).unwrap_err(), "loadout-save-folder");
    }

    #[test]
    fn read_file_checks_size_first() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("big.ensset");
        std::fs::write(&p, vec![0u8; MAX_FILE + 1]).unwrap();
        assert_eq!(read_file(&p).unwrap_err(), "loadout-too-large");
    }

    #[test]
    fn default_name() {
        assert_eq!(default_file_name("Маг: огня/1"), "Маг- огня-1.ensset");
        assert_eq!(default_file_name("  "), "skill-set.ensset");
    }

    #[test]
    fn library_roundtrip_and_bad_file_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_library(dir.path()), (vec![], false));
        write_library(dir.path(), &[sample()]).unwrap();
        assert_eq!(read_library(dir.path()), (vec![sample()], false));
        assert!(!dir.path().join("loadouts.json.partial").exists());
        // испорченный файл: откладывается, список начат заново
        std::fs::write(dir.path().join(LIBRARY_FILE), b"{ not json").unwrap();
        assert_eq!(read_library(dir.path()), (vec![], true));
        assert!(dir.path().join(LIBRARY_BAD).exists());
        assert!(!dir.path().join(LIBRARY_FILE).exists());
        // файл с недопустимым набором (ранг 0) — тоже испорчен
        std::fs::write(dir.path().join(LIBRARY_FILE), br#"{"format":1,"sets":[{"game":1,"name":"a","nodes":[{"id":1,"rank":0}]}]}"#).unwrap();
        assert_eq!(read_library(dir.path()), (vec![], true));
    }

    #[test]
    fn library_limits() {
        let dir = tempfile::tempdir().unwrap();
        let many: Vec<LoadoutSet> = (0..=MAX_SETS).map(|_| sample()).collect();
        assert!(write_library(dir.path(), &many).is_err());
        assert!(write_library(dir.path(), &many[..MAX_SETS]).is_ok());
        let mut s = sample();
        s.name = "я".repeat(41);
        assert!(write_library(dir.path(), &[s]).is_err());
    }
}
