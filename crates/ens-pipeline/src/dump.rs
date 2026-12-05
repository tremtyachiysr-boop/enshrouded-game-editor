//! Выгрузка ресурсов игры в JSON: общий код для `ens dump` (файлы `<Тип>/<ключ>.json`) и для программы
//! (те же байты в памяти — данные редактора считаются при первом запуске из установленной игры).
//! Файлы игры только читаются.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use ens_assets::{game, loca};
use ens_kfc::{Archive, ContentKey, Reader, ResourceInfo};
use ens_reflect::{write_json, ResourceParser, TypeRegistry};

use crate::par;

/// Открытая игра: описания типов из exe и индекс архива.
pub struct Game {
    pub reg: TypeRegistry,
    pub archive: Archive,
}

/// Путь к exe: сам файл, либо `enshrouded.exe` в папке игры.
pub fn exe_path(game: &Path) -> PathBuf {
    if game.is_file() {
        game.to_path_buf()
    } else {
        game.join("enshrouded.exe")
    }
}

/// Читает exe и строит реестр типов; нарушения самопроверки — ошибка.
pub fn load_registry(game: &Path) -> Result<TypeRegistry, String> {
    let exe = exe_path(game);
    let bytes = std::fs::read(&exe).map_err(|e| format!("не удалось прочитать {}: {e}", exe.display()))?;
    ens_reflect::load_registry(&bytes).map_err(|e| e.to_string())
}

/// Описания типов из exe и индекс архива `.kfc` из папки игры.
///
/// Загрузчики модов (EML, Kiln) переписывают `enshrouded.kfc`, а исходный индекс хранят рядом в
/// `enshrouded.kfc.bak`; изменённые ресурсы они только дописывают в конец файлов ресурсов. Если копия есть
/// и она от той же версии игры, читаем по ней — это данные игры без модов.
pub fn open(game: &Path) -> Result<Game, String> {
    let archive = Archive::open(game).map_err(|e| e.to_string())?;
    let archive = original_index(game, &archive).unwrap_or(archive);
    Ok(Game { reg: load_registry(game)?, archive })
}

fn prefix<T: PartialEq>(a: &[T], b: &[T]) -> bool {
    a.len() <= b.len() && a == &b[..a.len()]
}

/// Исходный индекс из `enshrouded.kfc.bak` той же версии игры; иначе `None`.
fn original_index(game: &Path, current: &Archive) -> Option<Archive> {
    let bytes = std::fs::read(game.join(format!("{}.bak", ens_kfc::KFC_FILE))).ok()?;
    let bak = Archive::parse(game, &bytes).ok()?;
    if bak.build().raw != current.build().raw || bak.build().game_build == 0 {
        return None;
    }
    // Загрузчик модов только дописывает: чанки ресурсов и файлы `.dat` копии — начало текущих таблиц, и файлы
    // на диске не короче. Иначе копия от другого состояния файлов — не берём.
    let len = |p: PathBuf| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    let ok = prefix(bak.chunks(), current.chunks())
        && prefix(bak.dat_files(), current.dat_files())
        && len(bak.resources_path()) >= bak.resources_file_size()
        && bak.dat_files().iter().enumerate().all(|(i, d)| len(bak.dat_path(i as u16)) >= d.size);
    ok.then_some(bak)
}

/// Короткое имя типа для папки выгрузки: последняя часть полного имени.
pub fn folder_name(qualified: &str) -> &str {
    qualified.rsplit("::").next().unwrap_or(qualified)
}

/// Хеши типов: 8 hex-цифр, короткое или полное имя типа. Только типы, у которых есть ресурсы.
pub fn type_filter(reg: &TypeRegistry, archive: &Archive, tokens: &[String]) -> Result<Option<HashSet<u32>>, String> {
    if tokens.is_empty() {
        return Ok(None);
    }
    let have: HashSet<u32> = archive.resource_types().iter().copied().collect();
    let mut out = HashSet::new();
    for tok in tokens.iter().flat_map(|t| t.split(',')).map(str::trim).filter(|t| !t.is_empty()) {
        let mut found: Vec<u32> = Vec::new();
        if tok.len() == 8 && tok.bytes().all(|b| b.is_ascii_hexdigit()) {
            found.push(u32::from_str_radix(tok, 16).expect("hex проверен"));
        }
        if let Some(id) = reg.by_qualified_name(tok) {
            found.push(reg.get(id).qualified_hash);
        }
        found.extend(reg.by_short_name(tok).iter().map(|&id| reg.get(id).qualified_hash));
        found.retain(|h| have.contains(h));
        if found.is_empty() {
            return Err(format!("тип «{tok}» не найден среди типов ресурсов игры"));
        }
        out.extend(found);
    }
    Ok(Some(out))
}

/// Ресурсы по порядку смещений, с отбором по типам и «не больше `sample` на тип».
pub fn select<'a>(archive: &'a Archive, filter: &Option<HashSet<u32>>, sample: Option<usize>) -> Vec<&'a ResourceInfo> {
    let mut per_type: BTreeMap<u32, usize> = BTreeMap::new();
    archive
        .resources_by_offset()
        .into_iter()
        .filter(|r| filter.as_ref().map_or(true, |f| f.contains(&r.key.type_hash)))
        .filter(|r| match sample {
            Some(n) => {
                let c = per_type.entry(r.key.type_hash).or_insert(0);
                *c += 1;
                *c <= n
            }
            None => true,
        })
        .collect()
}

/// Один ресурс в JSON — те же байты, что пишет `ens dump`.
pub struct Doc {
    pub json: Vec<u8>,
    /// Разбор неполный: непрочитанные ненулевые байты или повторное чтение (текст для отчёта).
    pub incomplete: Option<String>,
}

/// Читает и разбирает ресурс, превращает в JSON.
pub fn resource_json(
    reg: &TypeRegistry,
    parser: &mut ResourceParser<'_>,
    reader: &mut Reader<'_>,
    info: &ResourceInfo,
) -> Result<Doc, String> {
    let blob = reader.read_resource_info(info).map_err(|e| e.to_string())?;
    let parsed = parser.parse(info.key.type_hash, &blob).map_err(|e| e.to_string())?;
    let incomplete = (!parsed.coverage.is_complete()).then(|| {
        format!(
            "непрочитанных ненулевых байт {}, прочитано повторно {}",
            parsed.coverage.unread_nonzero, parsed.coverage.overlap
        )
    });
    let doc = parsed.into_document(reg, &info.key.guid.to_string(), info.key.part);
    let mut json = Vec::new();
    write_json(&mut json, &doc).map_err(|e| e.to_string())?;
    Ok(Doc { json, incomplete })
}

/// Ресурс в памяти: имя файла выгрузки без `.json` (`<guid>_<хеш типа>_<часть>`) и JSON.
pub type Named = (String, Vec<u8>);

/// Выгрузка типов в память, строго: любой сбой или неполный разбор — ошибка (данные иначе были бы
/// неполными). Результат: короткое имя типа → ресурсы по порядку имён файлов (как `readdir` папки выгрузки).
/// `types` — короткие или полные имена типов; тип без ресурсов в этой версии игры — ошибка.
pub fn dump_types(g: &Game, types: &[String], threads: usize) -> Result<BTreeMap<String, Vec<Named>>, String> {
    let (by_type, mut errors, incomplete) = dump_types_all(g, types, threads)?;
    errors.extend(incomplete);
    if !errors.is_empty() {
        errors.sort();
        let first: Vec<&str> = errors.iter().take(5).map(String::as_str).collect();
        return Err(format!("не разобрано ресурсов: {} ({})", errors.len(), first.join("; ")));
    }
    Ok(by_type)
}

/// Выгрузка типов с терпимостью к изменённым файлам игры (моды): ресурс, который не разобрался, пропускается,
/// разобранный не до конца — берётся как есть. Второе значение — что пропущено или разобрано не до конца.
pub fn dump_types_tolerant(g: &Game, types: &[String], threads: usize) -> Result<(BTreeMap<String, Vec<Named>>, Vec<String>), String> {
    let (by_type, mut errors, incomplete) = dump_types_all(g, types, threads)?;
    let read: usize = by_type.values().map(Vec::len).sum();
    too_many_skipped(errors.len(), read + errors.len(), &errors)?;
    errors.iter_mut().for_each(|e| *e = format!("пропущен {e}"));
    errors.extend(incomplete.into_iter().map(|e| format!("не до конца {e}")));
    errors.sort();
    Ok((by_type, errors))
}

/// Пропусков слишком много (больше 2% ресурсов, не меньше 3) — это уже не отдельные изменённые модами
/// ресурсы, а другой формат данных: данные были бы заметно неполными, поэтому ошибка.
pub fn too_many_skipped(skipped: usize, total: usize, errors: &[String]) -> Result<(), String> {
    if skipped > (total / 50).max(3) {
        let mut first: Vec<&str> = errors.iter().map(String::as_str).collect();
        first.sort();
        first.truncate(5);
        return Err(format!("не разобрано ресурсов: {skipped} из {total} ({})", first.join("; ")));
    }
    Ok(())
}

/// Выгрузка: документы (и неполные тоже), ошибки разбора, список неполных.
type DumpAll = (BTreeMap<String, Vec<Named>>, Vec<String>, Vec<String>);

fn dump_types_all(g: &Game, types: &[String], threads: usize) -> Result<DumpAll, String> {
    let filter = type_filter(&g.reg, &g.archive, types)?;
    let items = select(&g.archive, &filter, None);
    let reg = &g.reg;
    let states = par::run(
        &g.archive,
        &items,
        threads,
        || (Vec::<(u32, Named)>::new(), Vec::<String>::new(), Vec::<String>::new(), ResourceParser::new(reg)),
        |(out, errors, incomplete, parser), reader, info| {
            let name = info.key.to_string();
            match resource_json(reg, parser, reader, info) {
                Ok(Doc { json, incomplete: why }) => {
                    if let Some(why) = why {
                        incomplete.push(format!("{name}: {why}"));
                    }
                    out.push((info.key.type_hash, (name, json)));
                }
                Err(e) => errors.push(format!("{name}: {e}")),
            }
        },
        |_| {},
    );
    let mut by_type: BTreeMap<String, Vec<Named>> = BTreeMap::new();
    let mut errors = Vec::new();
    let mut partial = Vec::new();
    for (docs, errs, inc, _) in states {
        errors.extend(errs);
        partial.extend(inc);
        for (hash, named) in docs {
            let id = reg.by_hash(hash).ok_or_else(|| format!("тип {hash:08x} не найден в описаниях"))?;
            by_type.entry(folder_name(&reg.get(id).qualified_name).to_string()).or_default().push(named);
        }
    }
    for v in by_type.values_mut() {
        v.sort_by(|a, b| a.0.cmp(&b.0));
    }
    Ok((by_type, errors, partial))
}

/// Ресурсы типа (короткое или полное имя) по порядку имён файлов выгрузки: имя без `.json` и ресурс.
/// Для постраничного чтения больших типов (`docs`).
pub fn type_index(g: &Game, ty: &str) -> Result<Vec<(String, ResourceInfo)>, String> {
    let filter = type_filter(&g.reg, &g.archive, &[ty.to_string()])?;
    let mut v: Vec<(String, ResourceInfo)> = select(&g.archive, &filter, None).into_iter().map(|r| (r.key.to_string(), *r)).collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(v)
}

/// JSON ресурсов в заданном порядке, строго (как `dump_types`): сбой или неполный разбор — ошибка.
pub fn docs(g: &Game, infos: &[ResourceInfo], threads: usize) -> Result<Vec<Vec<u8>>, String> {
    let mut all = Vec::with_capacity(infos.len());
    let mut errors = Vec::new();
    for (info, r) in infos.iter().zip(docs_all(g, infos, threads)) {
        match r {
            Ok(Doc { json, incomplete: None }) => all.push(json),
            Ok(Doc { incomplete: Some(why), .. }) => errors.push(format!("{}: {why}", info.key)),
            Err(e) => errors.push(format!("{}: {e}", info.key)),
        }
    }
    if let Some(e) = errors.into_iter().min() {
        return Err(format!("не разобран ресурс {e}"));
    }
    Ok(all)
}

/// Разбор ресурсов в заданном порядке, без отбраковки: у каждого — документ (может быть неполным) или ошибка.
pub fn docs_all(g: &Game, infos: &[ResourceInfo], threads: usize) -> Vec<Result<Doc, String>> {
    let reg = &g.reg;
    let jobs: Vec<(usize, &ResourceInfo)> = infos.iter().enumerate().collect();
    let states = par::run_items(
        &g.archive,
        &jobs,
        threads,
        || (Vec::<(usize, Result<Doc, String>)>::new(), ResourceParser::new(reg)),
        |(out, parser), reader, &(i, info)| out.push((i, resource_json(reg, parser, reader, info))),
    );
    let mut all: Vec<(usize, Result<Doc, String>)> = states.into_iter().flat_map(|(v, _)| v).collect();
    all.sort_by_key(|x| x.0);
    all.into_iter().map(|x| x.1).collect()
}

/// Строки языка в виде файла `<Язык>.json`: байты и число строк в блоке.
pub fn language_json(reader: &mut Reader<'_>, name: &str, key: &ContentKey) -> Result<(Vec<u8>, usize), String> {
    let block = game::read_content(reader, key).map_err(|e| format!("язык {name}: {e}"))?;
    let tags = loca::parse_language(&block).map_err(|e| format!("язык {name}: {e}"))?;
    Ok((loca::write_json(&tags), tags.len()))
}

/// Строки одного языка игры (`En_Us`, `Ru_Ru`…) — те же байты, что `ens assets loca`.
pub fn language(g: &Game, lang: &str) -> Result<Vec<u8>, String> {
    let all = game::languages(&g.archive, &g.reg).map_err(|e| e.to_string())?;
    let (name, key) = all
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(lang))
        .ok_or_else(|| format!("языка «{lang}» в игре нет"))?;
    Ok(language_json(&mut g.archive.reader(), name, key)?.0)
}

/// Имена текстур интерфейса: `{"textures":[{"file"?,"guid","name"}…]}` по порядку манифеста `ens assets ui`.
pub fn texture_names(g: &Game) -> Result<Vec<u8>, String> {
    crate::game_images::Textures::read(g)?.names_json()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    const GAME: &str = r"C:\Program Files (x86)\Steam\steamapps\common\Enshrouded";

    /// Типы, которые читают сборщики данных редактора (`scripts/lib/editor-data.ts`, REQUIRED_TYPES).
    const DATA_TYPES: &[&str] = &[
        "ItemInfo", "ImpactProgram", "SkillTreeResource", "GameKnowledgeResource", "AchievementDefinitionResource",
        "GameKnowledgeQueryResourceDb", "GameKnowledgeQueryTriggerResource", "Perk", "FbUiBundle", "BalancingTable",
        "ItemRegistryResource", "RecipeRegistryResource", "BuffTypeCollectionResource", "WorkshopRegistryResource",
        "GameSettingsPresetsResource", "AttributeContainerResource",
    ];

    /// Выгрузка `ens patch` для установленной версии игры (по номеру Steam), если она есть.
    fn work_dir() -> Option<PathBuf> {
        let acf = std::fs::read_to_string(
            Path::new(GAME).join("..").join("..").join("appmanifest_1203620.acf"),
        )
        .ok()?;
        let build = acf.lines().find_map(|l| l.trim().strip_prefix("\"buildid\"").map(|v| v.trim().trim_matches('"').to_string()))?;
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../данные-игры").join(format!("ens-build{build}"));
        dir.join("dump").is_dir().then_some(dir)
    }

    /// Выгрузка в память = выгрузка `ens dump` на диске, байт в байт (игра только читается).
    /// Запуск: `cargo test -p ens-pipeline -- --ignored real_game_dump`.
    #[test]
    #[ignore]
    fn real_game_dump_in_memory_matches_files() {
        let Some(work) = work_dir() else {
            eprintln!("нет выгрузки для установленной версии игры — пропуск");
            return;
        };
        let started = Instant::now();
        let g = open(Path::new(GAME)).unwrap();
        let types: Vec<String> = DATA_TYPES.iter().map(|s| s.to_string()).collect();
        let got = dump_types(&g, &types, par::default_threads()).unwrap();
        eprintln!("выгрузка {} типов в память: {:.1} с", got.len(), started.elapsed().as_secs_f64());
        assert_eq!(got.len(), DATA_TYPES.len());
        for (ty, docs) in &got {
            let dir = work.join("dump").join(ty);
            let mut names: Vec<String> = std::fs::read_dir(&dir)
                .unwrap()
                .filter_map(|e| e.ok()?.file_name().into_string().ok()?.strip_suffix(".json").map(str::to_string))
                .collect();
            names.sort();
            let mine: Vec<&String> = docs.iter().map(|d| &d.0).collect();
            assert_eq!(mine, names.iter().collect::<Vec<_>>(), "{ty}: состав");
            for (name, json) in docs {
                let disk = std::fs::read(dir.join(format!("{name}.json"))).unwrap();
                assert!(json == &disk, "{ty}/{name}: отличается от файла");
            }
        }
        for lang in ["Ru_Ru", "En_Us"] {
            let disk = std::fs::read(work.join("loca").join(format!("{lang}.json"))).unwrap();
            assert!(language(&g, lang).unwrap() == disk, "строки {lang}");
        }
        let names = texture_names(&g).unwrap();
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(work.join("assets").join("manifest.json")).unwrap()).unwrap();
        let mine: serde_json::Value = serde_json::from_slice(&names).unwrap();
        let pick = |v: &serde_json::Value| -> Vec<(String, String)> {
            v["textures"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| (t["guid"].as_str().unwrap().to_string(), t["name"].as_str().unwrap().to_string()))
                .collect()
        };
        assert_eq!(pick(&mine), pick(&manifest), "имена текстур");
        eprintln!("всё вместе: {:.1} с", started.elapsed().as_secs_f64());
    }
}
