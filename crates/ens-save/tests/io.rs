//! Запись модели на диск: отпечаток, проверка собранного файла, бэкап, пара «персонаж + мир».
//!
//! Часть тестов работает на копиях настоящих сохранений из песочницы (только чтение, копия во
//! временную папку). Папка: переменная `ENS_SAVE_SANDBOX`, по умолчанию
//! `../../../сейвы-копии/песочница` от крейта. Если папки нет, эти тесты пропускаются с сообщением.

mod common;

use common::*;
use ens_save::io::{self, ModelWrite, CHANGED_MSG};
use ens_save::rules::NO_RULES;
use ens_save::{build, parse, Body, SaveModel};
use std::fs;
use std::path::{Path, PathBuf};

const STAMP: &str = "2026-01-01_00-00-00";

struct Dir {
    tmp: tempfile::TempDir,
}

impl Dir {
    fn new() -> Self {
        Dir { tmp: tempfile::tempdir().unwrap() }
    }
    fn root(&self) -> PathBuf {
        self.tmp.path().join("bk")
    }
    fn put(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let p = self.tmp.path().join(name);
        fs::write(&p, bytes).unwrap();
        p
    }
    /// Имена всего, что лежит рядом с сейвами (без папки бэкапов).
    fn names(&self) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(self.tmp.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n != "bk")
            .collect();
        v.sort();
        v
    }
    fn backups(&self) -> usize {
        fn count(dir: &Path) -> usize {
            let Ok(rd) = fs::read_dir(dir) else { return 0 };
            rd.flatten().map(|e| if e.path().is_dir() { count(&e.path()) } else { 1 }).sum()
        }
        count(&self.root())
    }
}

fn level_mut(model: &mut SaveModel) -> &mut u32 {
    model
        .blocks
        .iter_mut()
        .find_map(|b| match &mut b.body {
            Body::Character(c) => Some(&mut c.level),
            _ => None,
        })
        .expect("в файле нет блока персонажа")
}

/// Файл «мира»: два блока, которые библиотека не разбирает.
fn world_file() -> Vec<u8> {
    file(&[
        ("world_meta", block(40, 1, Pack::Plain, &[7; 40])),
        ("fogofwar", block(16, 1, Pack::Streaming, &[0x5A; 3000])),
    ])
}

/// Правка мира, которую формат допускает: счётчик сохранений в заголовке файла.
fn bump_counter(model: &mut SaveModel) {
    model.header.0[28] = model.header.0[28].wrapping_add(1);
}

// ------------------------------------------------------------ открытие

#[test]
fn open_gives_sha_model_and_requested_payloads() {
    let dir = Dir::new();
    let bytes = character_file();
    let path = dir.put("character0.ksd", &bytes);
    let names = ["fogofwar".to_string(), "voiceover".to_string(), "no_such_block".to_string()];

    let opened = io::open(&path, &names, true).unwrap();
    assert_eq!(opened.sha256, io::sha256_hex(&bytes));
    assert_eq!(opened.model.as_ref(), Some(&parse(&bytes).unwrap()));
    assert_eq!(opened.payloads.len(), 2, "блока нет — нет ключа");
    assert_eq!(opened.payloads["fogofwar"].as_slice(), &[0x5A; 3000][..]);
    assert_eq!(opened.payloads["voiceover"].as_slice(), &voiceover()[..]);
    assert!(opened.problems.is_empty());

    let light = io::open(&path, &[], false).unwrap();
    assert_eq!((light.model, light.payloads.len()), (None, 0));
    assert_eq!(light.sha256, opened.sha256);

    // Имена полей ответа — как в контракте с интерфейсом.
    let json = serde_json::to_value(&opened).unwrap();
    let keys: Vec<&str> = json.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["model", "payloads", "problems", "sha256"]);
    assert_eq!(json["payloads"]["voiceover"], ens_save::bytes::encode(&voiceover()));

    assert!(io::open(&dir.put("junk.ksd", b"not a save"), &[], true).is_err());
    assert!(io::open(&dir.tmp.path().join("none.ksd"), &[], true).is_err());
}

#[test]
fn open_reports_blocks_that_did_not_parse() {
    // Блок знаний с оборванным телом: разбор есть, но не сходится.
    let mut body = knowledge(&KNOWLEDGE);
    body.truncate(body.len() - 3);
    let bytes = file(&[("player_knowledge", block(15, 100, Pack::Sized, &body))]);
    let opened = io::open_bytes(&bytes, &[], true).unwrap();
    assert_eq!(opened.problems.len(), 1);
    assert_eq!(opened.problems[0].0, "player_knowledge");
    assert!(matches!(opened.model.unwrap().blocks[0].body, Body::Opaque {}));
}

#[test]
fn summary_reads_name_and_level() {
    let dir = Dir::new();
    let path = dir.put("character0.ksd", &character_file());
    let s = io::summary(&path).unwrap();
    assert_eq!((s.name.as_str(), s.level), ("Тест", 9));
    assert_eq!(serde_json::to_string(&s).unwrap(), r#"{"name":"Тест","level":9,"unread":false}"#);
    // Блок персонажа есть, но после навыков не сошёлся (незнакомый признак вещи): слот остаётся
    // в списке с пометкой, уровень прочитан. Блок с именем не разобран — имя пустое.
    let mut odd = character_full(9);
    let n = odd.len();
    odd.truncate(n - 3);
    let partly = file(&[
        ("character_data", block(10, 3, Pack::Sized, &character_data("Тест", true))),
        ("player_character", block(9, 5, Pack::Sized, &odd)),
    ]);
    let s = io::summary(&dir.put("character1.ksd", &partly)).unwrap();
    assert_eq!((s.name.as_str(), s.level, s.unread), ("Тест", 9, true));
    let nameless = file(&[
        ("character_data", block(10, 99, Pack::Sized, &character_data("Тест", true))),
        ("player_character", block(9, 5, Pack::Sized, &character_full(9))),
    ]);
    let s = io::summary(&dir.put("character2.ksd", &nameless)).unwrap();
    assert_eq!((s.name.as_str(), s.level, s.unread), ("", 9, true));
    assert!(io::summary(&dir.put("world0.ksd", &world_file())).is_err(), "в мире нет персонажа");
    assert!(io::summary(&dir.put("junk.ksd", b"junk")).is_err());
}

// ------------------------------------------------------------ запись одного файла

#[test]
fn foreign_sha_is_refused_without_backup() {
    let dir = Dir::new();
    let bytes = character_file();
    let path = dir.put("character0.ksd", &bytes);
    let mut model = parse(&bytes).unwrap();
    *level_mut(&mut model) += 1;

    let err = io::write_model(&path, &io::sha256_hex(b"other"), &model, &dir.root(), STAMP).unwrap_err();
    assert_eq!(err, CHANGED_MSG);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(dir.backups(), 0);
    assert!(!dir.root().exists());
    assert_eq!(dir.names(), ["character0.ksd"]);
}

#[test]
fn file_saved_by_game_after_open_is_refused() {
    let dir = Dir::new();
    let opened = character_file();
    let path = dir.put("character0.ksd", &opened);
    let mut model = parse(&opened).unwrap();
    *level_mut(&mut model) += 1;
    // «Игра» пересохранила слот: на диске другой корректный файл.
    let mut by_game = parse(&opened).unwrap();
    *level_mut(&mut by_game) = 25;
    let newer = build(&opened, &by_game).unwrap();
    fs::write(&path, &newer).unwrap();

    let err = io::write_model(&path, &io::sha256_hex(&opened), &model, &dir.root(), STAMP).unwrap_err();
    assert_eq!(err, CHANGED_MSG);
    assert_eq!(fs::read(&path).unwrap(), newer);
    assert_eq!(dir.backups(), 0);
}

#[test]
fn no_edits_leave_the_file_untouched() {
    let dir = Dir::new();
    let bytes = character_file();
    let path = dir.put("character0.ksd", &bytes);
    let before = fs::metadata(&path).unwrap().modified().unwrap();
    let model = parse(&bytes).unwrap();

    let done = io::write_model(&path, &io::sha256_hex(&bytes), &model, &dir.root(), STAMP).unwrap();
    assert_eq!(done.backup, "");
    assert_eq!(done.sha256, io::sha256_hex(&bytes));
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), before);
    assert!(!dir.root().exists(), "бэкап не делается");
    assert_eq!(dir.names(), ["character0.ksd"]);
}

#[test]
fn level_edit_is_written_with_backup_and_reads_back() {
    let dir = Dir::new();
    let bytes = character_file();
    let path = dir.put("character0.ksd", &bytes);
    let mut model = parse(&bytes).unwrap();
    *level_mut(&mut model) = 17;

    let done = io::write_model(&path, &io::sha256_hex(&bytes), &model, &dir.root(), STAMP).unwrap();
    let on_disk = fs::read(&path).unwrap();
    assert_ne!(on_disk, bytes);
    assert_eq!(done.sha256, io::sha256_hex(&on_disk));
    assert_eq!(fs::read(&done.backup).unwrap(), bytes, "бэкап — исходный файл");
    assert!(done.backup.ends_with(&format!("{STAMP}.ksd")));
    assert_eq!(dir.names(), ["character0.ksd"], "временного файла нет");

    let back = parse(&on_disk).unwrap();
    assert_eq!(back.header, model.header);
    for (got, want) in back.blocks.iter().zip(&model.blocks) {
        assert_eq!(got.body, want.body, "блок {}", want.name);
        if want.name != "player_character" {
            assert_eq!(got.raw, want.raw, "блок {} не правили", want.name);
        }
    }

    // Следующая запись — от нового отпечатка; старый отпечаток больше не подходит.
    *level_mut(&mut model) = 18;
    assert_eq!(io::write_model(&path, &io::sha256_hex(&bytes), &model, &dir.root(), STAMP).unwrap_err(), CHANGED_MSG);
    let fresh = io::open(&path, &[], true).unwrap();
    let mut next = fresh.model.unwrap();
    *level_mut(&mut next) = 18;
    let again = io::write_model(&path, &done.sha256, &next, &dir.root(), STAMP).unwrap();
    assert_eq!(fs::read(&again.backup).unwrap(), on_disk);
    assert_ne!(again.backup, done.backup, "та же секунда — другой файл бэкапа");
    assert_eq!(*level_mut(&mut parse(&fs::read(&path).unwrap()).unwrap()), 18);
}

#[test]
fn second_write_goes_from_the_returned_model() {
    // Две записи подряд без переоткрытия: вторая идёт от модели и отпечатка из ответа первой.
    let dir = Dir::new();
    let bytes = character_file();
    let path = dir.put("character0.ksd", &bytes);
    let mut model = parse(&bytes).unwrap();
    *level_mut(&mut model) = 17;
    let first = io::write_model(&path, &io::sha256_hex(&bytes), &model, &dir.root(), STAMP).unwrap();
    let on_disk = fs::read(&path).unwrap();
    assert_eq!(first.model, parse(&on_disk).unwrap());
    assert_ne!(first.model.blocks[1].raw, model.blocks[1].raw, "у пересобранного блока новый raw");

    // Отправленная модель со старым raw больше не годится — нужна модель из ответа.
    *level_mut(&mut model) = 18;
    assert!(io::write_model(&path, &first.sha256, &model, &dir.root(), STAMP).is_err());
    assert_eq!(fs::read(&path).unwrap(), on_disk);

    let mut next = first.model.clone();
    *level_mut(&mut next) = 18;
    if let Body::Knowledge(k) = &mut next.blocks[3].body {
        k.entries[0].value += 1;
    }
    let second = io::write_model(&path, &first.sha256, &next, &dir.root(), STAMP).unwrap();
    assert_eq!(fs::read(&second.backup).unwrap(), on_disk);
    assert_eq!(second.model, parse(&fs::read(&path).unwrap()).unwrap());
    assert_eq!(second.model.blocks.iter().map(|b| &b.body).collect::<Vec<_>>(), next.blocks.iter().map(|b| &b.body).collect::<Vec<_>>());

    // Без правок: в ответе модель того, что на диске, файл не тронут.
    let third = io::write_model(&path, &second.sha256, &second.model, &dir.root(), STAMP).unwrap();
    assert_eq!((third.backup.as_str(), &third.sha256, &third.model), ("", &second.sha256, &second.model));
    assert_eq!(dir.backups(), 2);
}

// ------------------------------------------------------------ откат из бэкапа

#[test]
fn restore_takes_only_own_readable_backup() {
    let dir = Dir::new();
    let bytes = character_file();
    let path = dir.put("character0.ksd", &bytes);
    let mut model = parse(&bytes).unwrap();
    *level_mut(&mut model) = 17;
    let done = io::write_model(&path, &io::sha256_hex(&bytes), &model, &dir.root(), STAMP).unwrap();
    let edited = fs::read(&path).unwrap();
    let backup = PathBuf::from(&done.backup);
    let refused = |b: &Path, t: &Path| {
        let before = dir.backups();
        assert!(io::restore_backup(b, t, &dir.root(), STAMP).is_err(), "{} -> {}", b.display(), t.display());
        assert_eq!(dir.backups(), before, "при отказе бэкап не делается");
        assert_eq!(fs::read(&path).unwrap(), edited);
    };

    // чужой файл вне папки бэкапов
    refused(&dir.put("stranger.ksd", &bytes), &path);
    // бэкап другого файла (другая папка внутри корня)
    let other = dir.put("character1.ksd", &bytes);
    let mut m = parse(&bytes).unwrap();
    *level_mut(&mut m) = 5;
    let other_done = io::write_model(&other, &io::sha256_hex(&bytes), &m, &dir.root(), STAMP).unwrap();
    refused(Path::new(&other_done.backup), &path);
    // файл во вложенной папке своей папки бэкапов
    let nested = backup.parent().unwrap().join("sub");
    fs::create_dir(&nested).unwrap();
    fs::write(nested.join("x.ksd"), &bytes).unwrap();
    refused(&nested.join("x.ksd"), &path);
    // цели нет, цель — папка, цель не .ksd
    refused(&backup, &dir.tmp.path().join("none.ksd"));
    refused(&backup, backup.parent().unwrap());
    refused(&backup, &dir.put("notes.txt", b"x"));
    assert!(!dir.tmp.path().join("none.ksd").exists());
    // бэкап не читается как сейв
    let broken = backup.parent().unwrap().join("2026-01-01_00-00-09.ksd");
    fs::write(&broken, &bytes[..bytes.len() - 5]).unwrap();
    refused(&broken, &path);
    fs::write(&broken, b"junk").unwrap();
    refused(&broken, &path);
    fs::remove_file(&broken).unwrap();

    // свой целый бэкап — откат, с бэкапом текущего файла
    let before = dir.backups();
    io::restore_backup(&backup, &path, &dir.root(), "2026-01-01_00-00-10").unwrap();
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(dir.backups(), before + 1);
    let list = io::list_backups(&dir.root(), &path).unwrap();
    assert!(list[0].path.ends_with("2026-01-01_00-00-10.ksd"));
    assert_eq!(fs::read(&list[0].path).unwrap(), edited);
}

#[test]
fn build_error_leaves_source_and_no_tmp() {
    let dir = Dir::new();
    let bytes = character_file();
    let path = dir.put("character0.ksd", &bytes);
    let sha = io::sha256_hex(&bytes);
    let base = parse(&bytes).unwrap();

    let mut edits: Vec<(&str, SaveModel)> = Vec::new();
    let mut m = base.clone();
    m.blocks[1].raw.0[20] ^= 1;
    edits.push(("raw только для чтения", m));
    let mut m = base.clone();
    m.blocks.pop();
    edits.push(("блок удалён", m));
    let mut m = base.clone();
    m.header.0[0] = b'X';
    edits.push(("постоянная часть заголовка", m));
    let mut m = base.clone();
    if let Body::Character(c) = &mut m.blocks[1].body {
        c.tail.0[4] = 1;
    }
    edits.push(("хвост персонажа", m));

    for (what, model) in &edits {
        assert!(io::write_model(&path, &sha, model, &dir.root(), STAMP).is_err(), "{what}");
        assert_eq!(fs::read(&path).unwrap(), bytes, "{what}");
        assert_eq!(dir.names(), ["character0.ksd"], "{what}");
        assert!(!dir.root().exists(), "{what}: бэкап не делается");
    }
}

#[test]
fn only_ksd_files_are_written() {
    let dir = Dir::new();
    let bytes = character_file();
    let path = dir.put("character0.txt", &bytes);
    let mut model = parse(&bytes).unwrap();
    *level_mut(&mut model) += 1;
    assert!(io::write_model(&path, &io::sha256_hex(&bytes), &model, &dir.root(), STAMP).is_err());
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert!(!dir.root().exists());
}

// ------------------------------------------------------------ проверка собранного файла

#[test]
fn verify_accepts_what_build_gives() {
    let bytes = character_file();
    let mut model = parse(&bytes).unwrap();
    io::verify_build(&bytes, &model, &bytes).unwrap();
    *level_mut(&mut model) = 30;
    bump_counter(&mut model);
    let built = build(&bytes, &model).unwrap();
    io::verify_build(&bytes, &model, &built).unwrap();
    assert_eq!(io::build_checked(&bytes, &model).unwrap(), built);
}

#[test]
fn verify_rejects_a_file_that_reads_differently() {
    let bytes = character_file();
    let mut model = parse(&bytes).unwrap();
    *level_mut(&mut model) = 30;

    // Собрано с другим уровнем.
    let mut other = model.clone();
    *level_mut(&mut other) = 31;
    let err = io::verify_build(&bytes, &model, &build(&bytes, &other).unwrap()).unwrap_err();
    assert!(err.contains("player_character") && err.contains("читается иначе"), "{err}");

    // Вместе с уровнем изменился блок, который не правили.
    let mut other = model.clone();
    if let Body::Knowledge(k) = &mut other.blocks[3].body {
        k.entries[0].value += 1;
    }
    let err = io::verify_build(&bytes, &model, &build(&bytes, &other).unwrap()).unwrap_err();
    assert!(err.contains("player_knowledge"), "{err}");

    // Другой счётчик в заголовке файла.
    let mut other = model.clone();
    bump_counter(&mut other);
    let err = io::verify_build(&bytes, &model, &build(&bytes, &other).unwrap()).unwrap_err();
    assert!(err.contains("заголовок файла"), "{err}");

    // Собранный файл не читается.
    assert!(io::verify_build(&bytes, &model, b"junk").is_err());
    let built = build(&bytes, &model).unwrap();
    assert!(io::verify_build(&bytes, &model, &built[..built.len() - 1]).is_err());
}

#[test]
fn verify_rejects_changed_bytes_of_an_untouched_block() {
    // Два файла читаются одинаково, но блок тумана сжат по-разному: тело то же, байты другие.
    let with = |pack| {
        file(&[
            ("player_character", block(9, 5, Pack::Sized, &character_full(9))),
            ("fogofwar", block(16, 1, pack, &[0x5A; 3000])),
        ])
    };
    let (a, b) = (with(Pack::Sized), with(Pack::Streaming));
    assert_ne!(a, b);
    let model = parse(&a).unwrap();
    assert_eq!(parse(&b).unwrap().blocks[0], model.blocks[0]);
    let err = io::verify_build(&a, &model, &b).unwrap_err();
    assert!(err.contains("fogofwar") && err.contains("не правили"), "{err}");

    // Другое число блоков.
    let short = file(&[("player_character", block(9, 5, Pack::Sized, &character_full(9)))]);
    assert!(io::verify_build(&a, &model, &short).unwrap_err().contains("число блоков"));
}

// ------------------------------------------------------------ пара «персонаж + мир»

struct Pair {
    dir: Dir,
    c: PathBuf,
    w: PathBuf,
    c_bytes: Vec<u8>,
    w_bytes: Vec<u8>,
}

fn pair() -> Pair {
    let dir = Dir::new();
    let (c_bytes, w_bytes) = (character_file(), world_file());
    let c = dir.put("character0.ksd", &c_bytes);
    let w = dir.put("world0.ksd", &w_bytes);
    Pair { dir, c, w, c_bytes, w_bytes }
}

impl Pair {
    fn write(&self, c_sha: &str, c: &SaveModel, w_sha: &str, w: &SaveModel) -> Result<(io::Written, io::Written), String> {
        io::write_model_pair(
            ModelWrite { path: &self.c, expect_sha: c_sha, model: c, rules: &NO_RULES, reveal_fog: false },
            ModelWrite { path: &self.w, expect_sha: w_sha, model: w, rules: &NO_RULES, reveal_fog: false },
            &self.dir.root(),
            STAMP,
        )
    }
    fn assert_untouched(&self) {
        assert_eq!(fs::read(&self.c).unwrap(), self.c_bytes);
        assert_eq!(fs::read(&self.w).unwrap(), self.w_bytes);
        assert_eq!(self.dir.names(), ["character0.ksd", "world0.ksd"]);
        assert_eq!(self.dir.backups(), 0);
    }
}

#[test]
fn pair_writes_both_files_with_backups() {
    let p = pair();
    let (mut c, mut w) = (parse(&p.c_bytes).unwrap(), parse(&p.w_bytes).unwrap());
    *level_mut(&mut c) = 21;
    bump_counter(&mut w);
    let (dc, dw) = p.write(&io::sha256_hex(&p.c_bytes), &c, &io::sha256_hex(&p.w_bytes), &w).unwrap();

    let (c_now, w_now) = (fs::read(&p.c).unwrap(), fs::read(&p.w).unwrap());
    assert_eq!((dc.sha256, dw.sha256), (io::sha256_hex(&c_now), io::sha256_hex(&w_now)));
    assert_eq!(fs::read(&dc.backup).unwrap(), p.c_bytes);
    assert_eq!(fs::read(&dw.backup).unwrap(), p.w_bytes);
    assert_eq!(*level_mut(&mut parse(&c_now).unwrap()), 21);
    assert_eq!(parse(&w_now).unwrap().header, w.header);
    assert_eq!(parse(&w_now).unwrap().blocks, parse(&p.w_bytes).unwrap().blocks);
    assert_eq!(p.dir.names(), ["character0.ksd", "world0.ksd"]);
}

#[test]
fn pair_with_one_foreign_sha_changes_nothing() {
    let p = pair();
    let (mut c, mut w) = (parse(&p.c_bytes).unwrap(), parse(&p.w_bytes).unwrap());
    *level_mut(&mut c) = 21;
    bump_counter(&mut w);
    let (c_sha, w_sha, bad) = (io::sha256_hex(&p.c_bytes), io::sha256_hex(&p.w_bytes), io::sha256_hex(b"other"));

    assert_eq!(p.write(&c_sha, &c, &bad, &w).unwrap_err(), CHANGED_MSG);
    p.assert_untouched();
    assert_eq!(p.write(&bad, &c, &w_sha, &w).unwrap_err(), CHANGED_MSG);
    p.assert_untouched();
}

#[test]
fn pair_with_one_build_error_changes_nothing() {
    let p = pair();
    let (c_sha, w_sha) = (io::sha256_hex(&p.c_bytes), io::sha256_hex(&p.w_bytes));
    let (mut c, mut w) = (parse(&p.c_bytes).unwrap(), parse(&p.w_bytes).unwrap());
    *level_mut(&mut c) = 21;
    // Мир с недопустимой правкой: персонаж не должен записаться.
    w.blocks[0].raw.0[20] ^= 1;
    assert!(p.write(&c_sha, &c, &w_sha, &w).is_err());
    p.assert_untouched();

    // И наоборот: недопустимая правка персонажа, мир корректен.
    let (mut c, mut w) = (parse(&p.c_bytes).unwrap(), parse(&p.w_bytes).unwrap());
    c.blocks.pop();
    bump_counter(&mut w);
    assert!(p.write(&c_sha, &c, &w_sha, &w).is_err());
    p.assert_untouched();
}

#[test]
fn pair_touches_only_the_file_that_changed() {
    let p = pair();
    let (c_sha, w_sha) = (io::sha256_hex(&p.c_bytes), io::sha256_hex(&p.w_bytes));
    let (c0, w0) = (parse(&p.c_bytes).unwrap(), parse(&p.w_bytes).unwrap());

    let (dc, dw) = p.write(&c_sha, &c0, &w_sha, &w0).unwrap();
    assert_eq!((dc.backup.as_str(), dw.backup.as_str()), ("", ""));
    assert_eq!((dc.sha256.as_str(), dw.sha256.as_str()), (c_sha.as_str(), w_sha.as_str()));
    p.assert_untouched();

    let mut c = c0.clone();
    *level_mut(&mut c) = 21;
    let (dc, dw) = p.write(&c_sha, &c, &w_sha, &w0).unwrap();
    assert_eq!(fs::read(&dc.backup).unwrap(), p.c_bytes);
    assert_eq!((dw.backup.as_str(), dw.sha256.as_str()), ("", w_sha.as_str()));
    assert_eq!(fs::read(&p.w).unwrap(), p.w_bytes);
    assert_eq!(dc.sha256, io::sha256_hex(&fs::read(&p.c).unwrap()));
    assert_eq!(p.dir.backups(), 1);

    let mut w = w0.clone();
    bump_counter(&mut w);
    let c_now = parse(&fs::read(&p.c).unwrap()).unwrap();
    let (dc2, dw2) = p.write(&dc.sha256, &c_now, &w_sha, &w).unwrap();
    assert_eq!((dc2.backup.as_str(), dc2.sha256.as_str()), ("", dc.sha256.as_str()));
    assert_eq!(fs::read(&dw2.backup).unwrap(), p.w_bytes);
    assert_eq!(p.dir.backups(), 2);
}

#[test]
fn pair_refuses_the_same_file_twice() {
    let p = pair();
    let c = parse(&p.c_bytes).unwrap();
    let sha = io::sha256_hex(&p.c_bytes);
    let same = ModelWrite { path: &p.c, expect_sha: &sha, model: &c, rules: &NO_RULES, reveal_fog: false };
    assert!(io::write_model_pair(same, same, &p.dir.root(), STAMP).is_err());
    p.assert_untouched();
}

#[test]
fn pair_with_patch_writes_both_or_nothing() {
    let p = pair();
    let mut c = parse(&p.c_bytes).unwrap();
    *level_mut(&mut c) = 22;
    let (c_sha, w_sha) = (io::sha256_hex(&p.c_bytes), io::sha256_hex(&p.w_bytes));
    let cw = ModelWrite { path: &p.c, expect_sha: &c_sha, model: &c, rules: &NO_RULES, reveal_fog: false };
    // мир не собрался — ни один файл не меняется
    let err = io::write_pair_with(cw, &p.w, &w_sha, |_| Err("edit-failed|x".into()), &p.dir.root(), STAMP).unwrap_err();
    assert!(err.starts_with("edit-failed"), "{err}");
    p.assert_untouched();
    // чужой отпечаток мира — отказ до записи
    assert!(io::write_pair_with(cw, &p.w, "00", |b| Ok(b.to_vec()), &p.dir.root(), STAMP).is_err());
    p.assert_untouched();
    // мир собирается из байт с диска: тот же файл с другой моделью
    let mut w = parse(&p.w_bytes).unwrap();
    bump_counter(&mut w);
    let (dc, dw) = io::write_pair_with(cw, &p.w, &w_sha, |b| io::build_checked(b, &w), &p.dir.root(), STAMP).unwrap();
    assert_eq!(fs::read(&dc.backup).unwrap(), p.c_bytes);
    assert_eq!(fs::read(&dw.backup).unwrap(), p.w_bytes);
    assert_eq!(io::sha256_hex(&fs::read(&p.w).unwrap()), dw.sha256);
}

// ------------------------------------------------------------ настоящие сохранения (копии)

fn sandbox() -> Option<PathBuf> {
    let dir = match std::env::var_os("ENS_SAVE_SANDBOX") {
        Some(v) => PathBuf::from(v),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../сейвы-копии/песочница"),
    };
    if dir.join("character0.ksd").is_file() && dir.join("world0.ksd").is_file() {
        Some(dir)
    } else {
        eprintln!("пропуск: нет копий сохранений в {}", dir.display());
        None
    }
}

/// Копии `character0.ksd` и `world0.ksd` во временной папке; исходные байты для сверки.
fn sandbox_pair() -> Option<Pair> {
    let from = sandbox()?;
    let dir = Dir::new();
    let c_bytes = fs::read(from.join("character0.ksd")).unwrap();
    let w_bytes = fs::read(from.join("world0.ksd")).unwrap();
    let c = dir.put("character0.ksd", &c_bytes);
    let w = dir.put("world0.ksd", &w_bytes);
    Some(Pair { dir, c, w, c_bytes, w_bytes })
}

#[test]
fn real_save_without_edits_is_not_touched() {
    let Some(p) = sandbox_pair() else { return };
    let opened = io::open(&p.c, &[], true).unwrap();
    assert!(opened.problems.is_empty(), "{:?}", opened.problems);
    let done = io::write_model(&p.c, &opened.sha256, opened.model.as_ref().unwrap(), &p.dir.root(), STAMP).unwrap();
    assert_eq!((done.backup.as_str(), &done.sha256), ("", &opened.sha256));

    let world = io::open(&p.w, &[], true).unwrap();
    let (dc, dw) = p.write(&opened.sha256, opened.model.as_ref().unwrap(), &world.sha256, world.model.as_ref().unwrap()).unwrap();
    assert_eq!((dc.backup.as_str(), dw.backup.as_str()), ("", ""));
    p.assert_untouched();
}

#[test]
fn real_save_level_edit_is_written_and_reads_back() {
    let Some(p) = sandbox_pair() else { return };
    let opened = io::open(&p.c, &[], true).unwrap();
    let summary = io::summary(&p.c).unwrap();
    let mut model = opened.model.unwrap();
    assert_eq!(*level_mut(&mut model), summary.level);
    *level_mut(&mut model) = summary.level % 40 + 1;

    assert_eq!(io::write_model(&p.c, &io::sha256_hex(b"other"), &model, &p.dir.root(), STAMP).unwrap_err(), CHANGED_MSG);
    p.assert_untouched();

    let done = io::write_model(&p.c, &opened.sha256, &model, &p.dir.root(), STAMP).unwrap();
    assert_eq!(fs::read(&done.backup).unwrap(), p.c_bytes);
    let back = io::open(&p.c, &[], true).unwrap();
    assert_eq!(back.sha256, done.sha256);
    let back = back.model.unwrap();
    assert_eq!(back.header, model.header);
    for (got, want) in back.blocks.iter().zip(&model.blocks) {
        assert_eq!(got.body, want.body, "блок {}", want.name);
        if !matches!(want.body, Body::Character(_)) {
            assert_eq!(got.raw, want.raw, "блок {} не правили", want.name);
        }
    }
    assert_eq!(io::summary(&p.c).unwrap().level, summary.level % 40 + 1);
    assert_eq!(p.dir.names(), ["character0.ksd", "world0.ksd"]);
    assert_eq!(fs::read(&p.w).unwrap(), p.w_bytes);
}

#[test]
fn real_save_two_writes_in_a_row_without_reopening() {
    let Some(p) = sandbox_pair() else { return };
    let (oc, ow) = (io::open(&p.c, &[], true).unwrap(), io::open(&p.w, &[], true).unwrap());
    let mut c = oc.model.unwrap();
    let start = *level_mut(&mut c);
    *level_mut(&mut c) = start % 40 + 1;
    let first = io::write_model(&p.c, &oc.sha256, &c, &p.dir.root(), STAMP).unwrap();
    let after_first = fs::read(&p.c).unwrap();
    assert_eq!(first.model, parse(&after_first).unwrap());

    // Вторая запись — новая правка поверх модели из ответа, слот не переоткрывается.
    let mut c2 = first.model.clone();
    *level_mut(&mut c2) = (start + 1) % 40 + 1;
    let knowledge = c2.blocks.iter_mut().find_map(|b| match &mut b.body {
        Body::Knowledge(k) => Some(k),
        _ => None,
    });
    if let Some(entry) = knowledge.and_then(|k| k.entries.first_mut()) {
        entry.value = entry.value.wrapping_add(1);
    }
    let second = io::write_model(&p.c, &first.sha256, &c2, &p.dir.root(), STAMP).unwrap();
    assert_eq!(fs::read(&second.backup).unwrap(), after_first);
    let back = parse(&fs::read(&p.c).unwrap()).unwrap();
    assert_eq!(second.model, back);
    assert_eq!(back.blocks.iter().map(|b| &b.body).collect::<Vec<_>>(), c2.blocks.iter().map(|b| &b.body).collect::<Vec<_>>());

    // То же парой: третья запись персонажа вместе с миром, потом ещё одна от ответа пары.
    let mut c3 = second.model.clone();
    *level_mut(&mut c3) = (start + 2) % 40 + 1;
    let mut w = ow.model.unwrap();
    bump_counter(&mut w);
    let (dc, dw) = p.write(&second.sha256, &c3, &ow.sha256, &w).unwrap();
    assert_eq!(dc.model, parse(&fs::read(&p.c).unwrap()).unwrap());
    assert_eq!(dw.model, parse(&fs::read(&p.w).unwrap()).unwrap());
    let (mut c4, mut w2) = (dc.model.clone(), dw.model.clone());
    *level_mut(&mut c4) = (start + 3) % 40 + 1;
    bump_counter(&mut w2);
    let (dc2, dw2) = p.write(&dc.sha256, &c4, &dw.sha256, &w2).unwrap();
    assert_eq!(*level_mut(&mut dc2.model.clone()), (start + 3) % 40 + 1);
    assert_eq!(dw2.model.header, w2.header);
    assert_eq!(p.dir.backups(), 6);
    assert_eq!(p.dir.names(), ["character0.ksd", "world0.ksd"]);
}

#[test]
fn real_pair_is_written_together_or_not_at_all() {
    let Some(p) = sandbox_pair() else { return };
    let (oc, ow) = (io::open(&p.c, &[], true).unwrap(), io::open(&p.w, &[], true).unwrap());
    let (mut c, mut w) = (oc.model.unwrap(), ow.model.unwrap());
    *level_mut(&mut c) = *level_mut(&mut c) % 40 + 1;
    bump_counter(&mut w);

    // Мир «пересохранён игрой»: ни один файл не меняется.
    assert_eq!(p.write(&oc.sha256, &c, &io::sha256_hex(b"other"), &w).unwrap_err(), CHANGED_MSG);
    p.assert_untouched();

    let (dc, dw) = p.write(&oc.sha256, &c, &ow.sha256, &w).unwrap();
    assert_eq!(fs::read(&dc.backup).unwrap(), p.c_bytes);
    assert_eq!(fs::read(&dw.backup).unwrap(), p.w_bytes);
    let (c_now, w_now) = (io::open(&p.c, &[], true).unwrap(), io::open(&p.w, &[], true).unwrap());
    assert_eq!((c_now.sha256, w_now.sha256), (dc.sha256, dw.sha256));
    let (c_now, w_now) = (c_now.model.unwrap(), w_now.model.unwrap());
    assert_eq!(c_now.blocks.iter().map(|b| &b.body).collect::<Vec<_>>(), c.blocks.iter().map(|b| &b.body).collect::<Vec<_>>());
    assert_eq!(w_now.header, w.header);
    assert_eq!(w_now.blocks, w.blocks, "блоки мира не правили");
    assert_eq!(p.dir.names(), ["character0.ksd", "world0.ksd"]);
}
