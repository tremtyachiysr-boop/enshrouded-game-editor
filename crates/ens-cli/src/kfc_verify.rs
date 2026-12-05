//! `ens kfc verify`: сверка архива с эталонной выгрузкой (проверки С1–С6).
//!
//! С1 состав, С2 распаковка, С3 размер против типа, С4 выборочные поля,
//! С5 содержимое в пределах файлов, С6 целостность хеш-таблиц.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use ens_kfc::{Archive, Guid, ResourceKey};
use serde_json::{json, Value};

/// Поля для С4: имя типа (= папка эталона) и пути полей. Путь одинаков в описании
/// типа и в JSON эталона; смещения берутся из файла описаний типов.
const FIELD_CHECKS: &[(&str, &[&str])] = &[
    ("ItemInfo", &["itemId.value", "objectId", "maxStackSize"]),
    ("ImpactProgram", &["id.value", "programGuid", "stackSize"]),
    ("SoundResource", &["framesPerSecond", "frameCount"]),
    ("VfxMeshResource", &["indexCount", "vertexCount"]),
    ("RenderTextureResource", &["width", "height"]),
];

/// Сколько расхождений каждого вида писать в файл и в сводку.
const MAX_LISTED: usize = 1000;

pub struct DiskCheck {
    pub resources_ok: bool,
    pub dats_ok: usize,
    /// Размеры файлов .dat на диске (None — файла нет).
    pub dat_sizes: Vec<Option<u64>>,
    pub problems: Vec<String>,
}

/// Размеры файлов на диске против таблиц индекса.
pub fn files_on_disk(a: &Archive) -> DiskCheck {
    let mut problems = Vec::new();
    let len = |p: &Path| std::fs::metadata(p).ok().map(|m| m.len());
    let res = len(&a.resources_path());
    let resources_ok = res == Some(a.resources_file_size());
    if !resources_ok {
        problems.push(format!(
            "enshrouded.kfc_resources: на диске {}, по таблице чанков {}",
            res.map_or("нет файла".to_string(), |n| n.to_string()),
            a.resources_file_size()
        ));
    }
    let mut dats_ok = 0;
    let mut dat_sizes = Vec::new();
    for (i, d) in a.dat_files().iter().enumerate() {
        let size = len(&a.dat_path(i as u16));
        if size == Some(d.size) {
            dats_ok += 1;
        } else {
            problems.push(format!(
                "enshrouded_{i:03}.dat: на диске {}, по индексу {}",
                size.map_or("нет файла".to_string(), |n| n.to_string()),
                d.size
            ));
        }
        dat_sizes.push(size);
    }
    DiskCheck { resources_ok, dats_ok, dat_sizes, problems }
}

/// Строка сводки.
struct Row {
    id: &'static str,
    name: &'static str,
    total: usize,
    matched: usize,
    /// Проверка не выполнялась (нет входных данных).
    skipped: bool,
    note: String,
}

impl Row {
    fn new(id: &'static str, name: &'static str) -> Self {
        Row { id, name, total: 0, matched: 0, skipped: false, note: String::new() }
    }
    fn ok(&self) -> bool {
        !self.skipped && self.total == self.matched
    }
}

struct Report {
    lines: Vec<String>,
    counts: BTreeMap<(&'static str, String), usize>,
}

impl Report {
    fn add(&mut self, check: &'static str, kind: &str, mut detail: Value) {
        let n = self.counts.entry((check, kind.to_string())).or_default();
        *n += 1;
        if *n <= MAX_LISTED {
            let obj = detail.as_object_mut().expect("подробности — объект");
            obj.insert("проверка".into(), json!(check));
            obj.insert("вид".into(), json!(kind));
            self.lines.push(detail.to_string());
        }
    }
}

/// Примитив на известном смещении ресурса.
#[derive(Clone, Copy, Debug)]
enum Prim {
    Uint(usize),
    Sint(usize),
    Bool,
    Guid,
}

struct FieldSpec {
    path: &'static str,
    offset: usize,
    prim: Prim,
}

/// Описания типов: по индексу и по хешу полного имени.
struct Reflection {
    types: Vec<Value>,
    by_hash: HashMap<u32, usize>,
    version: String,
}

impl Reflection {
    fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("не удалось прочитать описания типов {}: {e}", path.display()))?;
        let root: Value = serde_json::from_str(&text)
            .map_err(|e| format!("описания типов {}: неверный JSON: {e}", path.display()))?;
        let version = root["version"].as_str().unwrap_or("").to_string();
        let types = match root.get("types").and_then(Value::as_array) {
            Some(t) => t.clone(),
            None => return Err(format!("описания типов {}: нет массива «types»", path.display())),
        };
        let mut by_hash = HashMap::new();
        for (i, t) in types.iter().enumerate() {
            if let Some(h) = t["qualifiedHash"].as_u64() {
                by_hash.insert(h as u32, i);
            }
        }
        Ok(Reflection { types, by_hash, version })
    }

    fn by_index(&self, v: &Value) -> Option<&Value> {
        self.types.get(v.as_u64()? as usize)
    }

    /// Смещение и вид примитива по пути полей от типа `t`.
    fn locate<'a>(&'a self, mut t: &'a Value, path: &[&str]) -> Option<(usize, Prim)> {
        for _ in 0..16 {
            if t["primitiveType"] != "TYPEDEF" {
                break;
            }
            t = self.by_index(&t["innerType"])?;
        }
        let Some((first, rest)) = path.split_first() else {
            return Some((
                0,
                match t["primitiveType"].as_str()? {
                    "UINT8" => Prim::Uint(1),
                    "UINT16" => Prim::Uint(2),
                    "UINT32" => Prim::Uint(4),
                    "UINT64" => Prim::Uint(8),
                    "SINT8" => Prim::Sint(1),
                    "SINT16" => Prim::Sint(2),
                    "SINT32" => Prim::Sint(4),
                    "SINT64" => Prim::Sint(8),
                    "BOOL" => Prim::Bool,
                    "GUID" => Prim::Guid,
                    _ => return None,
                },
            ));
        };
        let field = t["structFields"].get(*first)?;
        let offset = field["dataOffset"].as_u64()? as usize;
        let (inner, prim) = self.locate(self.by_index(&field["type"])?, rest)?;
        Some((offset + inner, prim))
    }
}

/// Сравнивает примитив из байт ресурса со значением эталонного JSON.
/// Возвращает `Err((наше, эталон))` при расхождении.
fn compare_field(data: &[u8], spec: &FieldSpec, doc: &Value) -> Result<(), (String, String)> {
    let mut theirs = doc;
    for seg in spec.path.split('.') {
        theirs = &theirs[seg];
    }
    let size = match spec.prim {
        Prim::Uint(n) | Prim::Sint(n) => n,
        Prim::Bool => 1,
        Prim::Guid => 16,
    };
    let Some(bytes) = data.get(spec.offset..spec.offset + size) else {
        return Err(("ресурс короче смещения поля".into(), theirs.to_string()));
    };
    let mut wide = [0u8; 8];
    if size <= 8 {
        wide[..size].copy_from_slice(bytes);
    }
    let raw = u64::from_le_bytes(wide);
    let (ours, same) = match spec.prim {
        Prim::Uint(_) => (raw.to_string(), theirs.as_u64() == Some(raw)),
        Prim::Sint(n) => {
            let shift = 64 - 8 * n as u32;
            let v = ((raw << shift) as i64) >> shift;
            (v.to_string(), theirs.as_i64() == Some(v))
        }
        Prim::Bool => ((raw != 0).to_string(), raw <= 1 && theirs.as_bool() == Some(raw != 0)),
        Prim::Guid => {
            let mut g = [0u8; 16];
            g.copy_from_slice(bytes);
            let text = Guid(g).to_string();
            let same = theirs.as_str() == Some(text.as_str());
            (text, same)
        }
    };
    if same {
        Ok(())
    } else {
        Err((ours, theirs.to_string()))
    }
}

/// Эталон: ключ ресурса → папка; папки и хеши типов.
pub(crate) struct Reference {
    pub(crate) keys: HashMap<ResourceKey, usize>,
    pub(crate) folders: Vec<String>,
    folder_hashes: Vec<BTreeSet<u32>>,
    pub(crate) bad_names: Vec<String>,
}

pub(crate) fn scan_reference(dir: &Path) -> Result<Reference, String> {
    let read = |p: &Path| {
        std::fs::read_dir(p).map_err(|e| format!("не удалось прочитать папку эталона {}: {e}", p.display()))
    };
    let mut r = Reference { keys: HashMap::new(), folders: Vec::new(), folder_hashes: Vec::new(), bad_names: Vec::new() };
    let mut dirs: Vec<_> = read(dir)?.filter_map(|e| e.ok()).filter(|e| e.path().is_dir()).collect();
    dirs.sort_by_key(|e| e.file_name());
    for d in dirs {
        let folder = d.file_name().to_string_lossy().into_owned();
        let index = r.folders.len();
        let mut hashes = BTreeSet::new();
        for f in read(&d.path())? {
            let f = f.map_err(|e| format!("папка эталона {folder}: {e}"))?;
            let name = f.file_name().to_string_lossy().into_owned();
            let Some(stem) = name.strip_suffix(".json") else { continue };
            match stem.parse::<ResourceKey>() {
                Ok(key) => {
                    hashes.insert(key.type_hash);
                    if r.keys.insert(key, index).is_some() {
                        r.bad_names.push(format!("{folder}/{name} (ключ встречается дважды)"));
                    }
                }
                Err(_) => r.bad_names.push(format!("{folder}/{name}")),
            }
        }
        r.folders.push(folder);
        r.folder_hashes.push(hashes);
    }
    Ok(r)
}

pub fn run(game: &Path, against: &Path, reflection: Option<&Path>, out: Option<&Path>) -> Result<ExitCode, String> {
    let started = Instant::now();
    let a = crate::kfc::open(game)?;
    let mut report = Report { lines: Vec::new(), counts: BTreeMap::new() };
    let mut notes: Vec<String> = Vec::new();

    eprintln!("чтение эталона {}…", against.display());
    let reference = scan_reference(against)?;
    let refl = reflection.map(Reflection::load).transpose()?;
    if let Some(r) = &refl {
        if r.version != a.build().raw {
            notes.push(format!(
                "Описания типов сняты с другой сборки: «{}», игра — «{}».",
                r.version,
                a.build().raw
            ));
        }
    }

    // ---- С1. Состав.
    let mut c1 = Row::new("С1", "Состав");
    let ours: HashSet<ResourceKey> = a.resources().map(|r| r.key).collect();
    c1.total = ours.len().max(reference.keys.len());
    c1.matched = ours.iter().filter(|k| reference.keys.contains_key(k)).count();
    for k in ours.iter().filter(|k| !reference.keys.contains_key(k)) {
        report.add("С1", "есть в игре, нет в эталоне", json!({ "ключ": k.to_string() }));
    }
    for (k, &folder) in reference.keys.iter().filter(|(k, _)| !ours.contains(k)) {
        report.add("С1", "есть в эталоне, нет в игре", json!({ "ключ": k.to_string(), "папка": reference.folders[folder] }));
    }
    for name in &reference.bad_names {
        report.add("С1", "имя файла эталона не разобрано", json!({ "файл": name }));
    }
    // Папка ↔ хеш типа один к одному.
    let mut hash_folders: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (i, hashes) in reference.folder_hashes.iter().enumerate() {
        if hashes.len() != 1 {
            report.add("С1", "в папке эталона не один хеш типа", json!({
                "папка": reference.folders[i],
                "хеши": hashes.iter().map(|h| format!("{h:08x}")).collect::<Vec<_>>(),
            }));
        }
        for &h in hashes {
            hash_folders.entry(h).or_default().push(i);
        }
    }
    let mut folder_of: HashMap<u32, &str> = HashMap::new();
    let mut types_paired = 0;
    let archive_types: BTreeSet<u32> = a.resource_types().iter().copied().collect();
    for (&h, folders) in &hash_folders {
        if folders.len() == 1 && reference.folder_hashes[folders[0]].len() == 1 {
            folder_of.insert(h, &reference.folders[folders[0]]);
            if archive_types.contains(&h) {
                types_paired += 1;
            }
        } else if folders.len() > 1 {
            report.add("С1", "хеш типа в нескольких папках эталона", json!({
                "хеш": format!("{h:08x}"),
                "папки": folders.iter().map(|&i| reference.folders[i].clone()).collect::<Vec<_>>(),
            }));
        }
        if !archive_types.contains(&h) {
            report.add("С1", "тип есть в эталоне, нет в игре", json!({ "хеш": format!("{h:08x}") }));
        }
    }
    for h in archive_types.iter().filter(|h| !hash_folders.contains_key(h)) {
        report.add("С1", "тип есть в игре, нет в эталоне", json!({ "хеш": format!("{h:08x}") }));
    }
    let types_total = archive_types.len().max(reference.folders.len());
    c1.note = format!(
        "ресурсов в игре {}, файлов эталона {}; типы ↔ папки один к одному: {types_paired} из {types_total}",
        ours.len(),
        reference.keys.len()
    );
    let c1_extra_ok = types_paired == types_total && reference.bad_names.is_empty();

    // ---- Подготовка С3 и С4.
    let mut c3 = Row::new("С3", "Размер против типа");
    let mut c4 = Row::new("С4", "Выборочные поля");
    let mut type_sizes: HashMap<u32, u64> = HashMap::new();
    let mut field_specs: HashMap<u32, (&'static str, Vec<FieldSpec>)> = HashMap::new();
    let mut c4_per_type: BTreeMap<&'static str, (usize, usize)> = BTreeMap::new();
    let mut fnv_ok = 0;
    match &refl {
        None => {
            c3.skipped = true;
            c4.skipped = true;
            c3.note = "не задан --reflection".into();
            c4.note = "не задан --reflection".into();
        }
        Some(r) => {
            for &h in a.resource_types() {
                let Some(t) = r.by_hash.get(&h).map(|&i| &r.types[i]) else {
                    report.add("С3", "типа нет в описаниях типов", json!({ "хеш": format!("{h:08x}") }));
                    continue;
                };
                if let Some(size) = t["size"].as_u64() {
                    type_sizes.insert(h, size);
                }
                if t["qualifiedName"].as_str().is_some_and(|n| ens_kfc::fnv1a32(n.as_bytes()) == h) {
                    fnv_ok += 1;
                }
                let name = t["name"].as_str().unwrap_or("");
                if let Some(&(type_name, paths)) = FIELD_CHECKS.iter().find(|(n, _)| *n == name) {
                    let mut specs = Vec::new();
                    for &path in paths {
                        let segs: Vec<&str> = path.split('.').collect();
                        match r.locate(t, &segs) {
                            Some((offset, prim)) => specs.push(FieldSpec { path, offset, prim }),
                            None => report.add("С4", "поле не найдено в описании типа", json!({ "тип": type_name, "поле": path })),
                        }
                    }
                    c4_per_type.insert(type_name, (0, 0));
                    field_specs.insert(h, (type_name, specs));
                }
            }
            for (name, _) in FIELD_CHECKS.iter().filter(|(n, _)| !c4_per_type.contains_key(n)) {
                report.add("С4", "тип для проверки полей не найден", json!({ "тип": name }));
            }
        }
    }

    // ---- С2 (+ С3, С4 по тем же байтам). Проход в порядке смещений: чанк распаковывается один раз.
    eprintln!("распаковка {} ресурсов…", ours.len());
    let mut c2 = Row::new("С2", "Распаковка");
    let mut reader = a.reader();
    let mut bytes_total = 0u64;
    let mut c4_no_file = 0usize;
    let pass_started = Instant::now();
    for info in a.resources_by_offset() {
        c2.total += 1;
        let data = match reader.read_resource_info(info) {
            Ok(d) if d.len() as u64 == info.size => d,
            Ok(d) => {
                report.add("С2", "размер не равен заявленному", json!({ "ключ": info.key.to_string(), "получено": d.len(), "заявлено": info.size }));
                continue;
            }
            Err(e) => {
                report.add("С2", "ошибка чтения", json!({ "ключ": info.key.to_string(), "ошибка": e.to_string() }));
                continue;
            }
        };
        c2.matched += 1;
        bytes_total += info.size;

        if let Some(&type_size) = type_sizes.get(&info.key.type_hash) {
            c3.total += 1;
            if info.size >= type_size {
                c3.matched += 1;
            } else {
                report.add("С3", "ресурс короче своего типа", json!({ "ключ": info.key.to_string(), "размер": info.size, "размер типа": type_size }));
            }
        }

        if let Some((type_name, specs)) = field_specs.get(&info.key.type_hash) {
            let Some(folder) = folder_of.get(&info.key.type_hash) else { continue };
            let path = against.join(folder).join(format!("{}.json", info.key));
            let doc: Value = match std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()) {
                Some(v) => v,
                None => {
                    c4_no_file += 1;
                    continue;
                }
            };
            c4.total += 1;
            let per = c4_per_type.get_mut(type_name).expect("тип внесён при подготовке");
            per.0 += 1;
            let mut all = true;
            for spec in specs {
                if let Err((ours, theirs)) = compare_field(&data, spec, &doc) {
                    all = false;
                    report.add("С4", "поле не совпало", json!({
                        "ключ": info.key.to_string(), "тип": type_name, "поле": spec.path,
                        "смещение": spec.offset, "в игре": ours, "в эталоне": theirs,
                    }));
                }
            }
            if all && !specs.is_empty() {
                c4.matched += 1;
                per.1 += 1;
            }
        }
    }
    let pass_seconds = pass_started.elapsed().as_secs_f64();
    c2.note = format!("{bytes_total} байт за {pass_seconds:.1} с (вместе с С3 и С4)");
    if refl.is_some() {
        let missing_types = a.resource_types().len() - type_sizes.len();
        c3.note = format!(
            "типов с описанием {} из {}; хеш типа = FNV-1a32(qualifiedName): {fnv_ok} из {}",
            type_sizes.len(),
            a.resource_types().len(),
            a.resource_types().len()
        );
        if missing_types > 0 {
            // Ресурсы без описания типа проверить нельзя: считаем несовпавшими.
            let unchecked = a.resources().filter(|r| !type_sizes.contains_key(&r.key.type_hash)).count();
            c3.total += unchecked;
        }
        let mut note = String::new();
        for (name, (total, ok)) in &c4_per_type {
            let fields = FIELD_CHECKS.iter().find(|(n, _)| n == name).map(|(_, f)| f.join(", ")).unwrap_or_default();
            let _ = write!(note, "{name} ({fields}): {ok} из {total}; ");
        }
        if c4_no_file > 0 {
            let _ = write!(note, "без файла эталона (не сравнивались): {c4_no_file}; ");
        }
        if c4_per_type.len() != FIELD_CHECKS.len() || report.counts.keys().any(|(c, k)| *c == "С4" && k.contains("не найден")) {
            c4.total += 1; // не найденный тип или поле — проверка не полная
            note.push_str("часть типов или полей не найдена в описаниях; ");
        }
        c4.note = note.trim_end_matches("; ").to_string();
    }

    // ---- С5. Содержимое.
    eprintln!("проверка содержимого…");
    let mut c5 = Row::new("С5", "Содержимое");
    let disk = files_on_disk(&a);
    for p in &disk.problems {
        report.add("С5", "размер файла на диске не равен индексу", json!({ "файл": p }));
    }
    for c in a.contents() {
        c5.total += 1;
        let end = c.offset + c.key.size as u64;
        match disk.dat_sizes.get(c.container as usize).copied().flatten() {
            Some(size) if end <= size => c5.matched += 1,
            size => report.add("С5", "запись за пределами файла .dat", json!({
                "ключ": c.key.to_string(), "файл": c.container, "смещение": c.offset,
                "размер файла": size,
            })),
        }
    }
    let disk_ok = disk.problems.is_empty();
    c5.note = format!(
        "файлов .dat с размером по индексу: {} из {}; .kfc_resources: {}; шрифты байт в байт — отдельным тестом приложения (real_game_fonts_match_dev_copy), здесь не сверяются",
        disk.dats_ok,
        a.dat_files().len(),
        if disk.resources_ok { "размер совпал" } else { "размер НЕ совпал" }
    );

    // ---- С6. Таблицы.
    let mut c6 = Row::new("С6", "Целостность таблиц");
    let t = a.check_tables();
    c6.total = t.content_total + t.type_total;
    c6.matched = t.content_in_bucket + t.type_in_bucket;
    for p in &t.problems {
        report.add("С6", "нарушение в хеш-таблицах", json!({ "описание": p }));
    }
    let yes = |b: bool| if b { "да" } else { "НЕТ" };
    c6.note = format!(
        "содержимое по hash0: {} из {}; типы по младшим битам хеша: {} из {}; корзины подряд и покрывают ключи — содержимое: {}, ресурсы: {}, типы: {}; порядок типов — перестановка: {}, диапазоны типов: {} из {}. Поиск ключа ресурса через корзину игры НЕ СДЕЛАН: функция хеша неизвестна, проверены только диапазоны корзин",
        t.content_in_bucket, t.content_total, t.type_in_bucket, t.type_total,
        yes(t.content_buckets_cover), yes(t.resource_buckets_cover), yes(t.type_buckets_cover),
        yes(t.order_is_permutation), t.type_ranges_ok, t.type_total
    );
    let c6_ok = t.is_ok();

    for w in a.warnings() {
        notes.push(format!("Предупреждение читателя: {w}"));
    }

    // ---- Сводка.
    let rows = [&c1, &c2, &c3, &c4, &c5, &c6];
    let passed = c1.ok() && c1_extra_ok && c2.ok() && c3.ok() && c4.ok() && c5.ok() && disk_ok;
    let mut md = String::new();
    let _ = writeln!(md, "# Сверка `ens kfc verify`\n");
    let _ = writeln!(md, "- Игра: `{}`", game.display());
    let _ = writeln!(md, "- Строка версии: `{}`", a.build().raw);
    let _ = writeln!(md, "- Эталон: `{}`", against.display());
    if let Some(p) = reflection {
        let _ = writeln!(md, "- Описания типов: `{}`", p.display());
    }
    let _ = writeln!(md, "- Время сверки: {:.1} с", started.elapsed().as_secs_f64());
    let _ = writeln!(
        md,
        "- Итог С1–С5: **{}**; С6: {}\n",
        if passed { "полное совпадение" } else { "ЕСТЬ РАСХОЖДЕНИЯ ИЛИ ПРОПУСКИ" },
        if c6_ok { "проверенная часть в порядке" } else { "ЕСТЬ НАРУШЕНИЯ" }
    );
    let _ = writeln!(md, "| Проверка | Всего | Совпало | Расхождений | Примечание |");
    let _ = writeln!(md, "|---|---:|---:|---:|---|");
    for r in rows {
        if r.skipped {
            let _ = writeln!(md, "| {}. {} | — | — | — | пропущено: {} |", r.id, r.name, r.note);
        } else {
            let _ = writeln!(md, "| {}. {} | {} | {} | {} | {} |", r.id, r.name, r.total, r.matched, r.total - r.matched, r.note);
        }
    }
    if !report.counts.is_empty() {
        let _ = writeln!(md, "\n## Расхождения по видам\n");
        let _ = writeln!(md, "| Проверка | Вид | Число |");
        let _ = writeln!(md, "|---|---|---:|");
        for ((check, kind), n) in &report.counts {
            let _ = writeln!(md, "| {check} | {kind} | {n} |");
        }
        let _ = writeln!(md, "\nПолный список — `расхождения.jsonl` (не более {MAX_LISTED} строк на вид).");
    }
    if !notes.is_empty() {
        let _ = writeln!(md, "\n## Замечания\n");
        for n in &notes {
            let _ = writeln!(md, "- {n}");
        }
    }

    print!("{md}");
    if let Some(dir) = out {
        let fail = |e: std::io::Error| format!("не удалось записать отчёт в {}: {e}", dir.display());
        std::fs::create_dir_all(dir).map_err(fail)?;
        std::fs::write(dir.join("сводка.md"), &md).map_err(fail)?;
        let mut lines = report.lines.join("\n");
        if !lines.is_empty() {
            lines.push('\n');
        }
        std::fs::write(dir.join("расхождения.jsonl"), lines).map_err(fail)?;
        eprintln!("отчёт записан в {}", dir.display());
    }
    Ok(if passed { ExitCode::SUCCESS } else { ExitCode::from(2) })
}
