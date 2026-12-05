//! `ens assets verify`: сверка текстур, шрифтов, строк и манифеста с эталоном.
//! Текстуры — попиксельно (уровень 0 против PNG), остальное — байт в байт.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use ens_assets::image::decode_png_rgba8;
use ens_assets::texture::decode_level_rgba8;
use ens_assets::ui::{self, FontEntry, UiEntry, UiTarget, UiTexture};
use ens_assets::game;

use crate::assets_cmd::{self, Game};
use crate::par;

pub struct Args {
    pub game: PathBuf,
    pub against_assets: Option<PathBuf>,
    pub against_loca: Option<PathBuf>,
    pub out: Option<PathBuf>,
    pub threads: Option<usize>,
}

/// Счётчики сверки текстур одного формата.
#[derive(Default, Clone)]
struct FormatStat {
    textures: u64,
    exact: u64,
    pixels: u64,
    diff_pixels: u64,
    max_diff: u8,
}

#[derive(Default)]
struct TextureState {
    by_format: BTreeMap<String, FormatStat>,
    problems: Vec<String>,
}

/// Число отличающихся пикселей и наибольшая разница канала.
fn pixel_diff(a: &[u8], b: &[u8]) -> (u64, u8) {
    if a == b {
        return (0, 0);
    }
    let (mut count, mut max) = (0u64, 0u8);
    for (p, q) in a.chunks_exact(4).zip(b.chunks_exact(4)) {
        if p != q {
            count += 1;
            for c in 0..4 {
                max = max.max(p[c].abs_diff(q[c]));
            }
        }
    }
    (count, max)
}

/// Место первого отличия двух файлов (для сообщения).
fn bytes_diff(ours: &[u8], reference: &[u8]) -> String {
    let at = ours.iter().zip(reference).position(|(a, b)| a != b).unwrap_or(ours.len().min(reference.len()));
    format!("байт у нас {}, в эталоне {}, первое отличие по адресу {at}", ours.len(), reference.len())
}

/// Имена файлов в папке эталона (без подпапок). Нет папки — пустой набор.
fn file_names(dir: &Path) -> BTreeSet<String> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

fn yes(ok: bool) -> &'static str {
    if ok { "да" } else { "НЕТ" }
}

struct Section {
    md: String,
    ok: bool,
    problems: Vec<String>,
}

fn verify_textures(g: &Game, reference: &Path, textures: &[UiTexture], plan: &[UiEntry], threads: usize) -> Section {
    let jobs: Vec<(&UiTexture, &str)> = textures
        .iter()
        .zip(plan)
        .filter_map(|(t, e)| match &e.target {
            UiTarget::File(file) => Some((t, file.as_str())),
            UiTarget::Error(_) => None,
        })
        .collect();
    eprintln!("сверка {} текстур…", jobs.len());
    let states = par::run_items(&g.archive, &jobs, threads, TextureState::default, |st, reader, (t, file)| {
        let stat = st.by_format.entry(t.desc.format.clone()).or_default();
        stat.textures += 1;
        let result: Result<(u64, u8), String> = (|| {
            let content = game::read_content(reader, &t.desc.content).map_err(|e| e.to_string())?;
            let ours = decode_level_rgba8(&t.desc, &content, 0).map_err(|e| e.to_string())?;
            let path = reference.join(file);
            let png = std::fs::read(&path).map_err(|e| format!("файл эталона не прочитан: {e}"))?;
            let (w, h, theirs) = decode_png_rgba8(&png).map_err(|e| e.to_string())?;
            if (w, h) != (t.desc.width, t.desc.height) {
                return Err(format!("размер у нас {}×{}, в эталоне {w}×{h}", t.desc.width, t.desc.height));
            }
            Ok(pixel_diff(&ours, &theirs))
        })();
        stat.pixels += t.desc.width as u64 * t.desc.height as u64;
        match result {
            Ok((0, _)) => stat.exact += 1,
            Ok((count, max)) => {
                stat.diff_pixels += count;
                stat.max_diff = stat.max_diff.max(max);
                st.problems.push(format!("{file}: отличных пикселей {count}, наибольшая разница канала {max}"));
            }
            Err(e) => st.problems.push(format!("{file}: {e}")),
        }
    });

    let mut by_format: BTreeMap<String, FormatStat> = BTreeMap::new();
    let mut problems = Vec::new();
    for st in states {
        for (format, s) in st.by_format {
            let t = by_format.entry(format).or_default();
            t.textures += s.textures;
            t.exact += s.exact;
            t.pixels += s.pixels;
            t.diff_pixels += s.diff_pixels;
            t.max_diff = t.max_diff.max(s.max_diff);
        }
        problems.extend(st.problems);
    }
    problems.sort();
    // Файлы эталона, которых у нас нет.
    let planned: BTreeSet<&str> = jobs.iter().map(|(_, file)| file.trim_start_matches("ui/")).collect();
    for extra in file_names(&reference.join("ui")).iter().filter(|n| !planned.contains(n.as_str())) {
        problems.push(format!("ui/{extra}: файл есть в эталоне, а в игре такой текстуры нет"));
    }

    let total = by_format.values().fold(FormatStat::default(), |mut a, s| {
        a.textures += s.textures;
        a.exact += s.exact;
        a.pixels += s.pixels;
        a.diff_pixels += s.diff_pixels;
        a
    });
    let mut md = String::new();
    let _ = writeln!(
        md,
        "- Текстуры попиксельно: **{} из {}** точно; пикселей {}, отличных {}\n",
        total.exact, total.textures, total.pixels, total.diff_pixels
    );
    let _ = writeln!(md, "| Формат | Текстур | Точно | Пикселей | Отличных пикселей | Наибольшая разница канала |");
    let _ = writeln!(md, "|---|---|---|---|---|---|");
    for (format, s) in &by_format {
        let _ = writeln!(md, "| `{format}` | {} | {} | {} | {} | {} |", s.textures, s.exact, s.pixels, s.diff_pixels, s.max_diff);
    }
    let without: Vec<String> = plan
        .iter()
        .filter_map(|e| match &e.target {
            UiTarget::Error(why) => Some(format!("`{}` ({}, {}×{}: {why})", e.name, e.format, e.width, e.height)),
            UiTarget::File(_) => None,
        })
        .collect();
    let _ = writeln!(md, "\n- Нет эталона (не ошибка): {} — {}", without.len(), if without.is_empty() { "—".into() } else { without.join("; ") });
    Section { md, ok: problems.is_empty(), problems }
}

fn verify_manifest(reference: &Path, fonts: &[FontEntry], plan: &[UiEntry]) -> Section {
    let ours = ui::manifest_json(fonts, plan);
    let mut problems = Vec::new();
    match std::fs::read(reference.join("manifest.json")) {
        Ok(theirs) if theirs == ours => {}
        Ok(theirs) => problems.push(format!("manifest.json: {}", bytes_diff(&ours, &theirs))),
        Err(e) => problems.push(format!("manifest.json: файл эталона не прочитан: {e}")),
    }
    let md = format!(
        "- `manifest.json` байт в байт: **{}** ({} байт; текстур {}, шрифтов {})\n",
        yes(problems.is_empty()),
        ours.len(),
        plan.len(),
        fonts.len()
    );
    Section { md, ok: problems.is_empty(), problems }
}

/// Сверяет шрифты с эталоном; возвращает раздел отчёта и записи манифеста.
fn verify_fonts(g: &Game, reference: Option<&Path>) -> Result<(Section, Vec<FontEntry>), String> {
    let mut problems = Vec::new();
    let (mut same, mut total_bytes) = (0u64, 0u64);
    let entries = assets_cmd::fonts(g, |entry, bytes| {
        total_bytes += bytes.len() as u64;
        let Some(reference) = reference else { return Ok(()) };
        match std::fs::read(reference.join(&entry.file)) {
            Ok(theirs) if theirs == bytes => same += 1,
            Ok(theirs) => problems.push(format!("{}: {}", entry.file, bytes_diff(&bytes, &theirs))),
            Err(e) => problems.push(format!("{}: файл эталона не прочитан: {e}", entry.file)),
        }
        Ok(())
    })?;
    if let Some(reference) = reference {
        let ours: BTreeSet<&str> = entries.iter().map(|e| e.file.trim_start_matches("fonts/")).collect();
        for extra in file_names(&reference.join("fonts")).iter().filter(|n| !ours.contains(n.as_str())) {
            problems.push(format!("fonts/{extra}: файл есть в эталоне, а в игре такого шрифта нет"));
        }
    }
    let md = format!("- Шрифты байт в байт: **{same} из {}** ({total_bytes} байт)\n", entries.len());
    Ok((Section { md, ok: problems.is_empty(), problems }, entries))
}

fn verify_loca(g: &Game, reference: &Path) -> Result<Section, String> {
    let languages = game::languages(&g.archive, &g.reg).map_err(|e| e.to_string())?;
    let mut reader = g.archive.reader();
    let mut problems = Vec::new();
    let mut md = String::from("| Язык | Строк | Байт JSON | Сверка |\n|---|---|---|---|\n");
    let (mut same, mut with_reference) = (0, 0);
    let mut without = Vec::new();
    for (name, key) in &languages {
        let (json, strings) = assets_cmd::language_json(&mut reader, name, key)?;
        let file = format!("{name}.json");
        let verdict = match std::fs::read(reference.join(&file)) {
            Ok(theirs) => {
                with_reference += 1;
                if theirs == json {
                    same += 1;
                    "байт в байт"
                } else {
                    problems.push(format!("{file}: {}", bytes_diff(&json, &theirs)));
                    "РАСХОЖДЕНИЕ"
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                without.push(name.as_str());
                "нет эталона"
            }
            Err(e) => {
                problems.push(format!("{file}: файл эталона не прочитан: {e}"));
                "эталон не прочитан"
            }
        };
        let _ = writeln!(md, "| {name} | {strings} | {} | {verdict} |", json.len());
    }
    let known: BTreeSet<String> = languages.iter().map(|(n, _)| format!("{n}.json")).collect();
    for extra in file_names(reference).iter().filter(|n| n.ends_with(".json") && !known.contains(*n)) {
        problems.push(format!("{extra}: файл есть в эталоне, а в игре такого языка нет"));
    }
    if with_reference == 0 {
        problems.push("в папке эталона нет ни одного файла языка".into());
    }
    let _ = writeln!(md, "\n- Локализация байт в байт: **{same} из {with_reference}** языков с эталоном");
    let _ = writeln!(md, "- Нет эталона (не ошибка): {} — {}", without.len(), if without.is_empty() { "—".into() } else { without.join(", ") });
    Ok(Section { md, ok: problems.is_empty(), problems })
}

pub fn run(a: Args) -> Result<ExitCode, String> {
    if a.against_assets.is_none() && a.against_loca.is_none() {
        return Err("не задан эталон: нужен --against-assets и (или) --against-loca".into());
    }
    let started = Instant::now();
    let g = assets_cmd::open(&a.game)?;
    let threads = a.threads.unwrap_or_else(par::default_threads);
    let partial = a.against_assets.is_none() || a.against_loca.is_none();

    let mut md = String::new();
    let mut problems: Vec<String> = Vec::new();
    let mut ok = true;
    let mut add = |title: &str, s: Section, md: &mut String| {
        let _ = writeln!(md, "## {title}\n\n{}", s.md);
        ok &= s.ok;
        problems.extend(s.problems);
    };

    if let Some(reference) = &a.against_assets {
        let (textures, plan) = assets_cmd::ui_plan(&g)?;
        let (fonts_section, font_entries) = verify_fonts(&g, Some(reference))?;
        add("Текстуры интерфейса", verify_textures(&g, reference, &textures, &plan, threads), &mut md);
        add("Манифест", verify_manifest(reference, &font_entries, &plan), &mut md);
        add("Шрифты", fonts_section, &mut md);
    }
    if let Some(reference) = &a.against_loca {
        add("Локализация", verify_loca(&g, reference)?, &mut md);
    }

    let all_ok = ok && !partial;
    let mut head = String::new();
    let _ = writeln!(head, "# Сверка `ens assets verify`\n");
    let _ = writeln!(head, "- Игра: `{}`", a.game.display());
    let _ = writeln!(head, "- Строка версии: `{}`", g.archive.build().raw);
    for (what, dir) in [("текстур и шрифтов", &a.against_assets), ("строк", &a.against_loca)] {
        match dir {
            Some(d) => {
                let _ = writeln!(head, "- Эталон {what}: `{}`", d.display());
            }
            None => {
                let _ = writeln!(head, "- Эталон {what}: **не задан, эта часть не проверялась**");
            }
        }
    }
    let _ = writeln!(head, "- Время: {:.1} с, потоков {threads}", started.elapsed().as_secs_f64());
    let _ = writeln!(
        head,
        "- Итог: **{}**\n",
        if all_ok {
            "полное совпадение"
        } else if ok {
            "проверенная часть совпала полностью (проверка частичная)"
        } else {
            "ЕСТЬ РАСХОЖДЕНИЯ"
        }
    );
    let mut report = head + &md;
    let _ = writeln!(report, "## Расхождения\n\n- Всего: {}", problems.len());
    for p in problems.iter().take(30) {
        let _ = writeln!(report, "- {p}");
    }
    if problems.len() > 30 {
        let _ = writeln!(report, "- … полный список — в `расхождения.txt`");
    }
    print!("{report}");
    if let Some(dir) = &a.out {
        let fail = |e: std::io::Error| format!("не удалось записать отчёт в {}: {e}", dir.display());
        std::fs::create_dir_all(dir).map_err(fail)?;
        std::fs::write(dir.join("сводка.md"), &report).map_err(fail)?;
        let mut lines = problems.join("\n");
        if !lines.is_empty() {
            lines.push('\n');
        }
        std::fs::write(dir.join("расхождения.txt"), lines).map_err(fail)?;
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
