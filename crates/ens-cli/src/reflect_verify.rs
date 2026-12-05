//! `ens verify`: сверка своих описаний типов и разбора ресурсов с эталоном.
//!
//! Описания типов — с `reflection_data.json` по ключу `qualifiedHash`. Ресурсы — разобранные
//! из игры против файлов эталонной выгрузки: сначала побайтово как текст (равный текст
//! гарантирует равное содержимое), при отличии текста — по содержимому (разобранный JSON,
//! правила проекта, п. 4.2). Покрытие байтов проверяется без эталона.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use ens_kfc::{Archive, ResourceKey};
use ens_reflect::{compare_types, compare_values, parse_json, write_json, Coverage, ResourceParser, TypeDef, TypeRegistry};
use serde_json::{json, Value as J};

use crate::kfc_verify::scan_reference;
use crate::par;
use crate::reflect_cmd::{exe_path, folder_name, select, type_filter};

/// Сколько записей каждого вида писать в файл расхождений.
const MAX_LISTED: usize = 1000;

pub struct Args {
    pub game: PathBuf,
    pub against: PathBuf,
    pub types_against: Option<PathBuf>,
    pub out: Option<PathBuf>,
    pub types: Vec<String>,
    pub threads: Option<usize>,
    pub sample: Option<usize>,
}

/// Пишет разобранное значение и сразу сверяет текст с файлом эталона по ходу записи.
struct CompareWriter {
    file: File,
    tmp: Vec<u8>,
    mismatch: bool,
}

impl CompareWriter {
    fn at_eof(&mut self) -> bool {
        let mut b = [0u8; 1];
        matches!(self.file.read(&mut b), Ok(0))
    }
}

impl Write for CompareWriter {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.mismatch {
            return Err(io::Error::other("текст отличается"));
        }
        for part in data.chunks(1 << 16) {
            self.tmp.resize(part.len(), 0);
            let ok = self.file.read_exact(&mut self.tmp).is_ok() && self.tmp[..] == *part;
            if !ok {
                self.mismatch = true;
                return Err(io::Error::other("текст отличается"));
            }
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Default, Clone)]
struct TypeStat {
    total: u64,
    content_equal: u64,
    text_equal: u64,
    content_differs: u64,
    errors: u64,
    no_reference: u64,
    key_order_differs: u64,
    resources_not_covered: u64,
    coverage: Coverage,
}

impl TypeStat {
    fn merge(&mut self, o: &TypeStat) {
        self.total += o.total;
        self.content_equal += o.content_equal;
        self.text_equal += o.text_equal;
        self.content_differs += o.content_differs;
        self.errors += o.errors;
        self.no_reference += o.no_reference;
        self.key_order_differs += o.key_order_differs;
        self.resources_not_covered += o.resources_not_covered;
        self.coverage.add(&o.coverage);
    }
}

struct Worker<'a> {
    parser: ResourceParser<'a>,
    stats: HashMap<u32, TypeStat>,
    /// (проверка, вид, подробности)
    lines: Vec<(&'static str, String, J)>,
    notes: BTreeMap<&'static str, u64>,
}

#[derive(Default)]
struct Report {
    lines: Vec<String>,
    counts: BTreeMap<(String, String), usize>,
}

impl Report {
    fn add(&mut self, check: &str, kind: &str, mut detail: J) {
        let n = self.counts.entry((check.to_string(), kind.to_string())).or_default();
        *n += 1;
        if *n <= MAX_LISTED {
            let obj = detail.as_object_mut().expect("подробности — объект");
            obj.insert("проверка".into(), json!(check));
            obj.insert("вид".into(), json!(kind));
            self.lines.push(detail.to_string());
        }
    }

    fn total(&self, check: &str) -> usize {
        self.counts.iter().filter(|((c, _), _)| c == check).map(|(_, n)| n).sum()
    }
}

fn check_resource(w: &mut Worker<'_>, reg: &TypeRegistry, reader: &mut ens_kfc::Reader<'_>, info: &ens_kfc::ResourceInfo, against: &Path) {
    let key = info.key;
    let name = key.to_string();
    let hash = key.type_hash;
    let st = w.stats.entry(hash).or_default();
    st.total += 1;
    let line = |w_lines: &mut Vec<(&'static str, String, J)>, st: &mut TypeStat, check: &'static str, kind: &str, d: J| {
        if check == "Р" {
            st.errors += 1;
        }
        w_lines.push((check, kind.to_string(), d));
    };
    let blob = match reader.read_resource_info(info) {
        Ok(b) => b,
        Err(e) => {
            line(&mut w.lines, st, "Р", "ресурс не прочитан из архива", json!({ "ключ": name, "ошибка": e.to_string() }));
            return;
        }
    };
    let parsed = match w.parser.parse(hash, &blob) {
        Ok(p) => p,
        Err(e) => {
            line(&mut w.lines, st, "Р", "ошибка разбора", json!({ "ключ": name, "ошибка": e.to_string() }));
            return;
        }
    };
    st.coverage.add(&parsed.coverage);
    if !parsed.coverage.is_complete() {
        st.resources_not_covered += 1;
        w.lines.push((
            "О",
            "непрочитанные ненулевые байты или повторное чтение".into(),
            json!({ "ключ": name, "не прочитано ненулевых": parsed.coverage.unread_nonzero, "прочитано повторно": parsed.coverage.overlap }),
        ));
    }
    for (k, n) in &parsed.notes {
        *w.notes.entry(k).or_insert(0) += n;
    }
    let folder = folder_name(&reg.get(parsed.root).qualified_name).to_string();
    let doc = parsed.into_document(reg, &key.guid.to_string(), key.part);
    let path = against.join(&folder).join(format!("{name}.json"));
    let file = match File::open(&path) {
        Ok(f) => f,
        Err(_) => {
            st.no_reference += 1;
            w.lines.push(("Р", "нет файла эталона".into(), json!({ "ключ": name, "файл": path.display().to_string() })));
            return;
        }
    };
    let mut cw = CompareWriter { file, tmp: Vec::new(), mismatch: false };
    let printed = write_json(&mut cw, &doc);
    if printed.is_ok() && cw.at_eof() {
        st.text_equal += 1;
        st.content_equal += 1;
        return;
    }
    if let Err(e) = &printed {
        if !cw.mismatch {
            line(&mut w.lines, st, "Р", "значение не печатается", json!({ "ключ": name, "ошибка": e.to_string() }));
            return;
        }
    }
    // Текст отличается: сравниваем содержимое.
    let reference = match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| parse_json(&b).map_err(|e| e.to_string())) {
        Ok(v) => v,
        Err(e) => {
            line(&mut w.lines, st, "Р", "файл эталона не разобран", json!({ "ключ": name, "ошибка": e }));
            return;
        }
    };
    let cmp = compare_values(&doc, &reference, 20);
    if cmp.key_order_differs {
        st.key_order_differs += 1;
        w.lines.push(("Р", "порядок ключей отличается".into(), json!({ "ключ": name })));
    }
    if cmp.is_equal() {
        st.content_equal += 1;
    } else {
        st.content_differs += 1;
        for d in &cmp.diffs {
            w.lines.push(("Р", "содержимое отличается".into(), json!({ "ключ": name, "путь": d.path, "описание": d.what })));
        }
    }
}

fn yes(b: bool) -> &'static str {
    if b {
        "да"
    } else {
        "НЕТ"
    }
}

pub fn run(a: Args) -> Result<ExitCode, String> {
    let started = Instant::now();
    let mut report = Report::default();
    let mut notes: Vec<String> = Vec::new();
    let mut ok = true;
    let mut md_types = String::new();

    // ---- Типы из exe.
    eprintln!("извлечение типов из {}…", exe_path(&a.game).display());
    let exe_file = exe_path(&a.game);
    let exe = std::fs::read(&exe_file).map_err(|e| format!("не удалось прочитать {}: {e}", exe_file.display()))?;
    let t0 = Instant::now();
    let defs: Vec<TypeDef> = ens_reflect::extract_types(&exe).map_err(|e| e.to_string())?;
    let reg = TypeRegistry::new(defs).map_err(|e| e.to_string())?;
    let extract_secs = t0.elapsed().as_secs_f64();
    let problems = reg.check();
    for p in &problems {
        report.add("Т0", "самопроверка типов", json!({ "описание": p }));
    }
    ok &= problems.is_empty();
    let _ = writeln!(md_types, "- Типов найдено в exe: **{}** за {:.1} с; самопроверка без эталона: {}", reg.len(), extract_secs, if problems.is_empty() { "пройдена".to_string() } else { format!("НАРУШЕНИЙ {}", problems.len()) });

    let archive = Archive::open(&a.game).map_err(|e| e.to_string())?;
    // Типы из .kfc против наших.
    let (mut kfc_total, mut kfc_found, mut kfc_internal) = (0, 0, 0);
    let mut roots = Vec::new();
    for t in archive.types() {
        kfc_total += 1;
        match reg.by_hash(t.type_hash) {
            Some(id) => {
                kfc_found += 1;
                roots.push(id);
                if reg.get(id).internal_hash == t.internal_hash {
                    kfc_internal += 1;
                } else {
                    report.add("Т1", "internalHash не равен таблице типов .kfc", json!({ "тип": reg.get(id).qualified_name }));
                }
                if reg.get(reg.resolve(id)).kind != ens_reflect::Kind::Struct {
                    report.add("Т1", "корневой тип не структура", json!({ "тип": reg.get(id).qualified_name }));
                }
            }
            None => report.add("Т1", "хеша типа из .kfc нет среди типов exe", json!({ "хеш": format!("{:08x}", t.type_hash) })),
        }
    }
    let ds = reg.reachable_ds(&roots);
    for id in &ds {
        report.add("Т1", "в достижимых типах есть DS_* или HAS_DS", json!({ "тип": reg.get(*id).qualified_name }));
    }
    let kfc_ok = kfc_found == kfc_total && kfc_internal == kfc_total && ds.is_empty() && report.total("Т1") == 0;
    ok &= kfc_ok;
    let _ = writeln!(
        md_types,
        "- Типы ресурсов из `.kfc` (корни): найдено среди типов exe {kfc_found} из {kfc_total}, `internalHash` совпал {kfc_internal} из {kfc_total}; типов с DS_*/HAS_DS среди достижимых из корней: {}",
        ds.len()
    );

    // Типы против эталона.
    let mut types_row = None;
    if let Some(p) = &a.types_against {
        eprintln!("сверка типов с {}…", p.display());
        let text = std::fs::read(p).map_err(|e| format!("не удалось прочитать {}: {e}", p.display()))?;
        let refv = parse_json(&text).map_err(|e| format!("{}: {e}", p.display()))?;
        let cmp = compare_types(&reg, &refv, MAX_LISTED).map_err(|e| e.to_string())?;
        for (t, kind, detail) in &cmp.mismatches {
            report.add("Т", kind, json!({ "тип": t, "подробности": detail }));
        }
        for t in &cmp.only_mine {
            report.add("Т", "тип есть у нас, нет в эталоне", json!({ "тип": t }));
        }
        for t in &cmp.only_reference {
            report.add("Т", "тип есть в эталоне, нет у нас", json!({ "тип": t }));
        }
        ok &= cmp.is_equal();
        let _ = writeln!(
            md_types,
            "- Типы против эталона `{}`: у нас {}, в эталоне {}, **совпало полностью {} из {}**",
            p.display(),
            cmp.mine,
            cmp.reference,
            cmp.matched,
            cmp.mine
        );
        let items: Vec<String> = cmp.compared.iter().map(|(k, n)| format!("{k}: {n}")).collect();
        let _ = writeln!(md_types, "- Сравнено: {}", items.join("; "));
        if !cmp.mismatch_counts.is_empty() {
            let items: Vec<String> = cmp.mismatch_counts.iter().map(|(k, n)| format!("{k}: {n}")).collect();
            let _ = writeln!(md_types, "- Расхождения по видам: {}", items.join("; "));
        }
        types_row = Some(cmp.matched == cmp.mine && cmp.is_equal());
    } else {
        notes.push("Описания типов с эталоном не сверялись (нет `--types-against`).".into());
    }

    // ---- Состав.
    eprintln!("чтение списка файлов эталона {}…", a.against.display());
    let reference = scan_reference(&a.against)?;
    let filter = type_filter(&reg, &archive, &a.types)?;
    let partial = filter.is_some() || a.sample.is_some();
    let items = select(&archive, &filter, a.sample);
    let ours: HashSet<ResourceKey> = archive.resources().map(|r| r.key).collect();
    for k in &ours {
        if !reference.keys.contains_key(k) {
            report.add("С", "есть в игре, нет в эталоне", json!({ "ключ": k.to_string() }));
        }
    }
    for k in reference.keys.keys() {
        if !ours.contains(k) {
            report.add("С", "есть в эталоне, нет в игре", json!({ "ключ": k.to_string() }));
        }
    }
    for n in &reference.bad_names {
        report.add("С", "имя файла эталона не разобрано", json!({ "файл": n }));
    }
    let composition_ok = report.total("С") == 0 && ours.len() == reference.keys.len();
    ok &= composition_ok;

    // ---- Ресурсы.
    eprintln!("разбор и сверка {} ресурсов…", items.len());
    let t1 = Instant::now();
    let reg_ref = &reg;
    let against = a.against.as_path();
    let workers = par::run(
        &archive,
        &items,
        a.threads.unwrap_or_else(par::default_threads),
        || Worker { parser: ResourceParser::new(reg_ref), stats: HashMap::new(), lines: Vec::new(), notes: BTreeMap::new() },
        |w, reader, info| check_resource(w, reg_ref, reader, info, against),
        |n| eprintln!("  обработано {n}"),
    );
    let res_secs = t1.elapsed().as_secs_f64();
    let mut stats: BTreeMap<u32, TypeStat> = BTreeMap::new();
    let mut all_notes: BTreeMap<&'static str, u64> = BTreeMap::new();
    let mut raw_lines: Vec<(&'static str, String, J)> = Vec::new();
    for w in workers {
        for (h, s) in &w.stats {
            stats.entry(*h).or_default().merge(s);
        }
        for (k, n) in w.notes {
            *all_notes.entry(k).or_insert(0) += n;
        }
        raw_lines.extend(w.lines);
    }
    // Строки потоков приходят в произвольном порядке: упорядочим по ключу для повторяемости.
    raw_lines.sort_by(|x, y| (x.0, &x.1, x.2["ключ"].as_str()).cmp(&(y.0, &y.1, y.2["ключ"].as_str())));
    for (check, kind, d) in raw_lines {
        report.add(check, &kind, d);
    }

    let mut total = TypeStat::default();
    for s in stats.values() {
        total.merge(s);
    }
    let resources_ok = total.total as usize == items.len()
        && total.content_equal == total.total
        && total.errors == 0
        && total.no_reference == 0
        && total.coverage.is_complete();
    ok &= resources_ok;

    // ---- Сводка.
    let mut md = String::new();
    let all_ok = ok && !partial;
    let _ = writeln!(md, "# Сверка `ens verify`\n");
    let _ = writeln!(md, "- Игра: `{}`", a.game.display());
    let _ = writeln!(md, "- Строка версии: `{}`", archive.build().raw);
    let _ = writeln!(md, "- Эталон выгрузки: `{}`", a.against.display());
    let _ = writeln!(md, "- Время: типы {:.1} с, ресурсы {:.1} с, всего {:.1} с", extract_secs, res_secs, started.elapsed().as_secs_f64());
    if partial {
        let _ = writeln!(md, "- **Частичная проверка** (отбор по типам или `--sample`): итог «полное совпадение» не выдаётся.");
    }
    let _ = writeln!(
        md,
        "- Итог: **{}**\n",
        if all_ok { "полное совпадение" } else if ok { "выбранная часть совпала полностью (проверка частичная)" } else { "ЕСТЬ РАСХОЖДЕНИЯ" }
    );
    let _ = writeln!(md, "## Описания типов\n\n{md_types}");
    if let Some(r) = types_row {
        let _ = writeln!(md, "- Типы равны эталону по сравниваемым полям: {}\n", yes(r));
    }
    let _ = writeln!(md, "## Состав\n");
    let _ = writeln!(
        md,
        "- Ресурсов в игре {}, файлов в эталоне {}; расхождений состава: {} (совпадает: {})\n",
        ours.len(),
        reference.keys.len(),
        report.total("С"),
        yes(composition_ok)
    );
    let _ = writeln!(md, "## Ресурсы по типам\n");
    let _ = writeln!(md, "Разобрано {} ресурсов; «равны» — равенство содержимого (JSON после разбора); «текст» — из них и байт в байт; ошибок — не разобраны/не прочитаны/нет файла эталона.\n", total.total);
    let _ = writeln!(md, "| Тип | Всего | Равны | Текст байт в байт | Отличаются | Ошибок | Не покрыто ненулевых байт | Байт всего |");
    let _ = writeln!(md, "|---|---:|---:|---:|---:|---:|---:|---:|");
    for (h, s) in &stats {
        let name = reg.by_hash(*h).map(|id| reg.get(id).qualified_name.clone()).unwrap_or_else(|| format!("{h:08x}"));
        let _ = writeln!(
            md,
            "| {name} | {} | {} | {} | {} | {} | {} | {} |",
            s.total, s.content_equal, s.text_equal, s.content_differs, s.errors + s.no_reference, s.coverage.unread_nonzero, s.coverage.total
        );
    }
    let _ = writeln!(
        md,
        "| **Итого ({} типов)** | {} | {} | {} | {} | {} | {} | {} |\n",
        stats.len(),
        total.total,
        total.content_equal,
        total.text_equal,
        total.content_differs,
        total.errors + total.no_reference,
        total.coverage.unread_nonzero,
        total.coverage.total
    );
    let c = &total.coverage;
    let pct = if c.total > 0 { (c.read + c.unread_zero) as f64 * 100.0 / c.total as f64 } else { 100.0 };
    let _ = writeln!(md, "## Покрытие байтов\n");
    let _ = writeln!(
        md,
        "- Всего байт блобов: {}; прочитано полями: {}; не прочитано нулевых (набивка, выравнивание): {}; **не прочитано ненулевых: {}**; прочитано повторно: {}",
        c.total, c.read, c.unread_zero, c.unread_nonzero, c.overlap
    );
    let _ = writeln!(md, "- Покрыто прочитанным или нулевым: {pct:.4} %; ресурсов с ненулевым остатком или повторным чтением: {}", total.resources_not_covered);
    let _ = writeln!(md, "- Ресурсов с отличающимся порядком ключей: {}", total.key_order_differs);
    if !all_notes.is_empty() {
        let items: Vec<String> = all_notes.iter().map(|(k, n)| format!("{k}: {n}")).collect();
        let _ = writeln!(md, "- Наблюдения разбора (не ошибки; случаи, которых раньше не было): {}", items.join("; "));
    } else {
        let _ = writeln!(md, "- Наблюдений разбора нет: перечислений без имени, битов без имени, NaN, строк не UTF-8 не встретилось");
    }
    if !report.counts.is_empty() {
        let _ = writeln!(md, "\n## Расхождения по видам\n");
        let _ = writeln!(md, "| Проверка | Вид | Число |");
        let _ = writeln!(md, "|---|---|---:|");
        for ((check, kind), n) in &report.counts {
            let _ = writeln!(md, "| {check} | {kind} | {n} |");
        }
        let _ = writeln!(md, "\nПервые строки — `расхождения.jsonl` (не более {MAX_LISTED} на вид). Проверки: Т0 самопроверка типов, Т1 типы и таблица типов `.kfc`, Т типы против эталона, С состав, Р ресурсы, О покрытие байтов.");
        let first: Vec<&String> = report.lines.iter().filter(|l| l.contains("\"путь\"")).take(20).collect();
        if !first.is_empty() {
            let _ = writeln!(md, "\nПервые расхождения содержимого:\n");
            for l in first {
                let _ = writeln!(md, "- `{l}`");
            }
        }
    }
    for n in &notes {
        let _ = writeln!(md, "\n- {n}");
    }
    for w in archive.warnings() {
        let _ = writeln!(md, "- Предупреждение читателя архива: {w}");
    }
    print!("{md}");
    if let Some(dir) = &a.out {
        let fail = |e: io::Error| format!("не удалось записать отчёт в {}: {e}", dir.display());
        std::fs::create_dir_all(dir).map_err(fail)?;
        std::fs::write(dir.join("сводка.md"), &md).map_err(fail)?;
        let mut lines = report.lines.join("\n");
        if !lines.is_empty() {
            lines.push('\n');
        }
        std::fs::write(dir.join("расхождения.jsonl"), lines).map_err(fail)?;
        eprintln!("отчёт записан в {}", dir.display());
    }
    Ok(if all_ok {
        ExitCode::SUCCESS
    } else if ok {
        ExitCode::from(3)
    } else {
        ExitCode::from(2)
    })
}
