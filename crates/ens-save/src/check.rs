//! Сверка на папке сохранений: разбор и сборка должны давать исходные байты.
//! Файлы только читаются.

use crate::codec::Codec;
use crate::{build_with, from_json, opaque_reasons, parse_with, stats, to_json};
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

/// Итог сверки.
#[derive(Debug, Default)]
pub struct Report {
    pub files: usize,
    /// parse -> build совпал с исходником байт в байт.
    pub direct_ok: usize,
    /// parse -> JSON -> build совпал с исходником байт в байт.
    pub json_ok: usize,
    pub blocks: usize,
    pub typed_blocks: usize,
    pub opaque_blocks: usize,
    pub known_items: usize,
    pub unknown_items: usize,
    /// Число блоков по именам: (разобрано, не разобрано).
    pub by_name: BTreeMap<String, (usize, usize)>,
    /// Блоки, для которых разбор есть, но не сошёлся: файл, блок, причина.
    pub fallbacks: Vec<(PathBuf, String, String)>,
    /// Файлы, не прошедшие сверку: путь и причина.
    pub failures: Vec<(PathBuf, String)>,
}

impl Report {
    pub fn all_ok(&self) -> bool {
        self.files > 0 && self.direct_ok == self.files && self.json_ok == self.files
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "файлов: {}", self.files)?;
        writeln!(
            f,
            "parse -> build байт в байт: {}/{}",
            self.direct_ok, self.files
        )?;
        writeln!(
            f,
            "parse -> JSON -> build байт в байт: {}/{}",
            self.json_ok, self.files
        )?;
        writeln!(
            f,
            "блоков: {} (типизировано {}, не разобрано {})",
            self.blocks, self.typed_blocks, self.opaque_blocks
        )?;
        writeln!(
            f,
            "предметов: {} (не разобрано {})",
            self.known_items + self.unknown_items,
            self.unknown_items
        )?;
        for (name, (typed, opaque)) in &self.by_name {
            writeln!(f, "  {name}: типизировано {typed}, не разобрано {opaque}")?;
        }
        for (path, block, reason) in &self.fallbacks {
            writeln!(
                f,
                "разбор не сошёлся: {} [{block}]: {reason}",
                path.display()
            )?;
        }
        for (path, reason) in &self.failures {
            writeln!(f, "ОШИБКА: {}: {reason}", path.display())?;
        }
        Ok(())
    }
}

/// Является ли имя файлом сохранения: `*.ksd` или `*.ksd.backup-*`.
pub fn is_save_name(name: &str) -> bool {
    name.ends_with(".ksd") || name.contains(".ksd.backup-")
}

/// Все файлы сохранений в папке, рекурсивно, по алфавиту.
pub fn list_saves(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                stack.push(path);
            } else if is_save_name(&entry.file_name().to_string_lossy()) {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Сверка всех файлов папки кодеком по умолчанию.
#[cfg(any(feature = "native-zstd", feature = "pure-zstd"))]
pub fn roundtrip_dir(root: &Path) -> std::io::Result<Report> {
    roundtrip_dir_with(root, &crate::DefaultCodec::default())
}

pub fn roundtrip_dir_with(root: &Path, codec: &dyn Codec) -> std::io::Result<Report> {
    let mut report = Report::default();
    for path in list_saves(root)? {
        let bytes = std::fs::read(&path)?;
        report.files += 1;
        if let Err(reason) = check_file(&bytes, codec, &path, &mut report) {
            report.failures.push((path, reason));
        }
    }
    Ok(report)
}

fn check_file(
    bytes: &[u8],
    codec: &dyn Codec,
    path: &Path,
    report: &mut Report,
) -> Result<(), String> {
    let model = parse_with(bytes, codec).map_err(|e| format!("разбор: {e}"))?;
    let st = stats(&model);
    report.blocks += st.blocks;
    report.typed_blocks += st.typed_blocks;
    report.opaque_blocks += st.opaque_blocks;
    report.known_items += st.known_items;
    report.unknown_items += st.unknown_items;
    for block in &model.blocks {
        let row = report.by_name.entry(block.name.clone()).or_default();
        if matches!(block.body, crate::Body::Opaque {}) {
            row.1 += 1;
        } else {
            row.0 += 1;
        }
    }
    if let Ok(reasons) = opaque_reasons(bytes, codec) {
        for (block, reason) in reasons {
            report.fallbacks.push((path.to_path_buf(), block, reason));
        }
    }

    let mut problems = Vec::new();
    match build_with(bytes, &model, codec) {
        Ok(out) if out == bytes => report.direct_ok += 1,
        Ok(_) => problems.push("parse -> build: байты отличаются".to_string()),
        Err(e) => problems.push(format!("parse -> build: {e}")),
    }
    let via_json = to_json(&model)
        .and_then(|json| from_json(&json))
        .and_then(|back| build_with(bytes, &back, codec));
    match via_json {
        Ok(out) if out == bytes => report.json_ok += 1,
        Ok(_) => problems.push("parse -> JSON -> build: байты отличаются".to_string()),
        Err(e) => problems.push(format!("parse -> JSON -> build: {e}")),
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}
