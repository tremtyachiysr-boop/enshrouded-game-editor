// Тест по файлу exe установленной игры (только чтение файла). Путь можно задать ENSHROUDED_EXE.
// Нет файла — тесты по exe пропускаются, но отдельный тест `exe_file_present` тогда ПАДАЕТ,
// если пропуск не объявлен явно переменной LIVE_SKIP_EXE=1 (чтобы пропуск был виден в сводке).
// SHA-256 = профиль, каждая сигнатура ровно один раз в .text, все derive выводят из кода числа
// раздела ecs (тем же кодом, что программа на новой версии игры — adapt.rs), найдены 5 самоссылок
// конструктора мира и размер мира. Плюс сверка хешей и размеров типов с reflection_data.json.
use std::path::Path;
use std::sync::OnceLock;

use super::adapt::{adapt, derive_all, find_sigs, leaves, Derived, NOT_FROM_CODE};
use super::ecs::fnv1a32;
use super::mem::{ImageMem, MemRead};
use super::pe::{sha256_hex, PeFile};
use super::profile::{self, num, Profile};
use super::sig::Pattern;

const EXE: &str = r"C:\Program Files (x86)\Steam\steamapps\common\Enshrouded\enshrouded.exe";
const REFLECTION: &str = "../../../инструменты/reflection_data.json";

fn exe_path() -> String {
    std::env::var("ENSHROUDED_EXE").unwrap_or_else(|_| EXE.to_string())
}

#[test]
fn exe_file_present() {
    if exe().is_some() {
        return;
    }
    if std::env::var("LIVE_SKIP_EXE").as_deref() == Ok("1") {
        eprintln!("ПРОПУСК объявлен (LIVE_SKIP_EXE=1): нет файла {}", exe_path());
        return;
    }
    panic!("нет файла {} — тесты по exe не выполнены; задайте ENSHROUDED_EXE или объявите пропуск LIVE_SKIP_EXE=1", exe_path());
}

fn exe() -> Option<&'static PeFile> {
    static PE: OnceLock<Option<PeFile>> = OnceLock::new();
    PE.get_or_init(|| {
        let bytes = std::fs::read(exe_path()).ok()?;
        Some(PeFile::parse(bytes).expect("exe не разобрался как PE"))
    })
    .as_ref()
}

macro_rules! need_exe {
    () => {
        match exe() {
            Some(p) => p,
            None => {
                eprintln!("ПРОПУСК: нет файла {} (см. exe_file_present)", exe_path());
                return;
            }
        }
    };
}

fn the_profile(pe: &PeFile) -> Profile {
    let sha = sha256_hex(&pe.bytes);
    profile::select(&sha).unwrap_or_else(|| panic!("нет профиля для exe с SHA-256 {sha}"))
}

/// RVA начала `.text` и его байты.
fn text(pe: &PeFile) -> (u32, &[u8]) {
    let t = pe.section(".text").expect("нет .text");
    (t.rva, pe.section_data(t))
}

#[test]
fn exe_build_matches_profile() {
    let pe = need_exe!();
    let p = the_profile(pe);
    assert_eq!(sha256_hex(&pe.bytes), p.exe_sha256);
    assert_eq!(pe.time_date_stamp, p.time_date_stamp);
    assert_eq!(pe.size_of_image, p.size_of_image);
    assert!(!pe.functions().is_empty(), ".pdata пуст");
}

#[test]
fn exe_each_signature_exactly_once() {
    let pe = need_exe!();
    let p = the_profile(pe);
    for (name, rva) in find_sigs(pe, &p).unwrap() {
        eprintln!("сигнатура {name:<26} RVA {rva:#x}");
    }
}

#[test]
fn exe_derive_matches_profile_numbers() {
    let pe = need_exe!();
    let p = the_profile(pe);
    // Тот же вывод, что делает программа на незнакомой версии (adapt.rs).
    let got = derive_all(pe, &p).unwrap();
    for (f, v) in &got {
        let want = p.ecs_value(f).unwrap_or_else(|| panic!("в ecs нет поля {f}"));
        match v {
            Derived::Num(v) => assert_eq!(Some(*v), num(want), "derive {f}: из кода {v:#x}"),
            Derived::Str(s) => assert_eq!(Some(s.as_str()), want.as_str(), "derive {f}"),
        }
        eprintln!("derive {f:<30} = {v:?}");
    }
    // Самоссылки конструктора мира и размер мира — обязательно из кода.
    for i in 0..5 {
        for j in 0..2 {
            assert!(got.contains_key(&format!("selfPointers.{i}.{j}")), "самоссылка {i}.{j} не выведена");
        }
    }
    for f in ["worldSize", "storage", "kind", "entityMap", "singletons.array", "singletons.stride", "singletons.hash", "singletons.ptr"] {
        assert!(got.contains_key(f), "{f} не выведено из кода");
    }
    // Что в ecs не выводится из кода — ровно объявленный список.
    let mut all = Vec::new();
    leaves(p.ecs_raw().unwrap_or(&serde_json::Value::Null), String::new(), &mut all);
    let missing: Vec<&str> = all.iter().filter(|f| !got.contains_key(*f)).map(|s| s.as_str()).collect();
    let allowed: Vec<&str> = NOT_FROM_CODE.iter().map(|(f, _)| *f).collect();
    for (f, why) in NOT_FROM_CODE {
        eprintln!("не из кода: {f} — {why}");
    }
    assert_eq!(missing, allowed, "поля ecs без правила derive и без объявленной причины");
}

/// Программа «на новой версии» (тот же exe, будто профиль неизвестен) выводит те же рабочие числа.
#[test]
fn exe_adapt_gives_same_layout() {
    let pe = need_exe!();
    let p = the_profile(pe);
    let a = adapt(pe, &p.exe_sha256, &p).unwrap();
    assert!(a.adapted);
    let want = p.ecs.clone();
    let mut got = a.ecs.clone();
    for x in got.attributes.iter_mut() {
        x.max_sum = None;
    }
    // Подстроенный профиль строже (размеры точные) и без таблицы стопок — остальное то же.
    assert!(got.exact_sizes && got.inventory.as_ref().is_some_and(|i| i.max_stack.is_empty()));
    got.exact_sizes = false;
    if let (Some(g), Some(w)) = (got.inventory.as_mut(), want.inventory.as_ref()) {
        g.max_stack = w.max_stack.clone();
    }
    assert_eq!(got, want);
    assert_eq!((a.time_date_stamp, a.size_of_image), (p.time_date_stamp, p.size_of_image));
    // Все функции — как в профиле этой сборки (решение 29.11: на новой версии не выключаем).
    for f in p.features.iter().filter(|f| f.kind == "hold") {
        assert_eq!(a.feature(&f.id).map(|x| x.verified_in_game), Some(f.verified_in_game), "{}", f.id);
    }
}

#[test]
fn exe_image_mem_matches_file() {
    let pe = need_exe!();
    let p = the_profile(pe);
    let img = ImageMem::new(pe, pe.image_base);
    let (trva, t) = text(pe);
    let rva = sigs_first(&p, t) + trva;
    let mut b = [0u8; 16];
    img.read(pe.image_base + rva as u64, &mut b).unwrap();
    assert_eq!(&b, &t[(rva - trva) as usize..(rva - trva) as usize + 16]);
    assert!(img.read_u8(pe.image_base - 1).is_err());
    // В образе exe мира нет: скан ничего не находит и не падает.
    let lay = p.ecs.clone();
    assert!(super::ecs::scan_worlds(&img, &lay, 1 << 20).unwrap().is_empty());
}

fn sigs_first(p: &Profile, t: &[u8]) -> u32 {
    Pattern::parse(&p.sigs[0].1).unwrap().find_all(t)[0] as u32
}

#[test]
fn type_hashes_match_reflection() {
    // reflection_data.json — от установленной (последней) сборки: сверяем с её профилем.
    let p = profile::all().into_iter().max_by_key(|p| p.steam_build).unwrap();
    for ty in [&p.ecs.current_transform, &p.ecs.player_state] {
        assert_eq!(fnv1a32(ty.name.as_bytes()), ty.hash, "{}", ty.name);
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(REFLECTION);
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("ПРОПУСК сверки с рефлексией: нет {}", path.display());
        return;
    };
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let mut found = 0;
    let mut check = |e: &serde_json::Value| {
        for ty in [&p.ecs.current_transform, &p.ecs.player_state] {
            if e.get("qualifiedName").and_then(|x| x.as_str()) == Some(ty.name.as_str()) {
                assert_eq!(e.get("qualifiedHash").and_then(|x| x.as_u64()), Some(ty.hash as u64), "{}", ty.name);
                assert_eq!(e.get("size").and_then(|x| x.as_u64()), Some(ty.size), "{}", ty.name);
                found += 1;
            }
        }
    };
    walk(&v, &mut check);
    assert_eq!(found, 2, "типы не найдены в рефлексии");
}

fn walk(v: &serde_json::Value, f: &mut dyn FnMut(&serde_json::Value)) {
    match v {
        serde_json::Value::Object(m) => {
            if m.contains_key("qualifiedName") {
                f(v);
            }
            m.values().for_each(|x| walk(x, f));
        }
        serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, f)),
        _ => {}
    }
}

/// Вшитый профиль, поданный как профиль файла поддержки, проходит сверку с кодом exe; с подправленным
/// числом из кода — нет (файл поддержки не принимается на веру).
#[test]
fn exe_support_profile_checked_against_code() {
    let pe = need_exe!();
    let p = the_profile(pe);
    let sha = sha256_hex(&pe.bytes);
    let text = p.raw().to_string();
    let got = super::game_link::support_profile(&text, &sha, &pe.bytes, 7).unwrap();
    assert_eq!(got.support, Some(7));
    assert!(!got.adapted && got.ecs.exact_sizes);
    let mut bad = p.raw().clone();
    let ws = num(&bad["ecs"]["worldSize"]).unwrap();
    bad["ecs"]["worldSize"] = serde_json::Value::String(format!("{:#x}", ws + 16));
    assert!(super::game_link::support_profile(&bad.to_string(), &sha, &pe.bytes, 8).is_err());
}
