//! Пакет заданий картинок для сборщиков `scripts/` (`ens image <jobs.json>`): чтение PNG или сырых
//! пикселей, «вписать в квадрат», запись WebP или PNG. Задания независимы и идут параллельно.
//!
//! Файл заданий — JSON `{ "jobs": [ … ] }` (или просто массив). Задание:
//!
//! ```json
//! { "src": "a.png", "out": "a.webp", "quality": 90, "alphaQuality": 100 }
//! { "src": "world.rgb", "raw": { "width": 2560, "height": 2560, "channels": 3 }, "out": "world.webp", "quality": 84 }
//! { "src": "icon.png", "contain": 128, "out": "1.webp", "quality": 80, "alphaQuality": 90 }
//! { "src": "a.png", "out": "b.png", "format": "png" }
//! ```
//!
//! Правило каналов (оно даёт те же байты WebP, что давала прежняя сборка): картинка идёт в
//! кодировщик с альфой, если альфа есть во входе (PNG вида RGBA или «серый + альфа», PNG с куском
//! `tRNS`, сырые пиксели с 4 каналами) или её добавило вписывание в квадрат (появились поля);
//! иначе — без альфы (`WebpPixels::Rgb`). Серый вход раскрывается в RGB.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use ens_assets::image::{decode_png_rgba8, encode_png_rgba8, encode_webp, resize_contain, WebpPixels};
use serde::Deserialize;

/// Сырые пиксели: строки сверху вниз, без заголовка, 8 бит на канал.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RawShape {
    pub width: u32,
    pub height: u32,
    /// 1 — серый, 3 — RGB, 4 — RGBA.
    pub channels: u8,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    #[default]
    Webp,
    Png,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Job {
    /// Входной файл: PNG либо сырые пиксели (тогда задано `raw`).
    pub src: PathBuf,
    #[serde(default)]
    pub raw: Option<RawShape>,
    /// Вписать в квадрат со стороной N (Lanczos3, по центру, поля прозрачные).
    #[serde(default)]
    pub contain: Option<u32>,
    pub out: PathBuf,
    /// Если не задан — по расширению `out` (`.png` — PNG, иначе WebP).
    #[serde(default)]
    pub format: Option<Format>,
    #[serde(default = "default_quality")]
    pub quality: f32,
    #[serde(default = "default_alpha_quality")]
    pub alpha_quality: i32,
}

fn default_quality() -> f32 {
    80.0
}

fn default_alpha_quality() -> i32 {
    100
}

#[derive(Deserialize)]
#[serde(untagged)]
enum JobsFile {
    List(Vec<Job>),
    Wrapped { jobs: Vec<Job> },
}

/// Разбирает текст файла заданий.
pub fn parse_jobs(text: &str) -> Result<Vec<Job>, String> {
    let file: JobsFile = serde_json::from_str(text).map_err(|e| format!("файл заданий: {e}"))?;
    Ok(match file {
        JobsFile::List(jobs) | JobsFile::Wrapped { jobs } => jobs,
    })
}

/// Картинка в памяти: RGBA 8 бит и признак «во входе есть альфа».
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub alpha: bool,
}

/// Есть ли альфа в PNG: вид цвета 4 или 6 в IHDR либо кусок `tRNS` до данных.
fn png_has_alpha(file: &[u8]) -> bool {
    if file.len() < 33 || file[..8] != *b"\x89PNG\r\n\x1a\n" {
        return false;
    }
    if matches!(file[25], 4 | 6) {
        return true;
    }
    let mut at = 8usize;
    while at + 8 <= file.len() {
        let len = u32::from_be_bytes([file[at], file[at + 1], file[at + 2], file[at + 3]]) as usize;
        match &file[at + 4..at + 8] {
            b"tRNS" => return true,
            b"IDAT" | b"IEND" => return false,
            _ => {}
        }
        at = at.saturating_add(len).saturating_add(12);
    }
    false
}

/// PNG (8 бит на канал) в картинку.
pub fn picture_from_png(file: &[u8]) -> Result<Picture, String> {
    let alpha = png_has_alpha(file);
    let (width, height, rgba) = decode_png_rgba8(file).map_err(|e| e.to_string())?;
    Ok(Picture { width, height, rgba, alpha })
}

/// Сырые пиксели в картинку.
pub fn picture_from_raw(data: &[u8], shape: RawShape) -> Result<Picture, String> {
    let RawShape { width, height, channels } = shape;
    if !matches!(channels, 1 | 3 | 4) {
        return Err(format!("сырые пиксели: каналов {channels}, а нужно 1, 3 или 4"));
    }
    let need = (width as usize).checked_mul(height as usize).and_then(|n| n.checked_mul(channels as usize));
    if width == 0 || height == 0 || need != Some(data.len()) {
        return Err(format!("сырые пиксели: {} байт не подходят к {width}×{height} при {channels} каналах", data.len()));
    }
    let rgba = match channels {
        4 => data.to_vec(),
        3 => data.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        _ => data.iter().flat_map(|&v| [v, v, v, 255]).collect(),
    };
    Ok(Picture { width, height, rgba, alpha: channels == 4 })
}

/// Вписывает в квадрат `side`. Альфа появляется, если появились поля.
pub fn contain(picture: &Picture, side: u32) -> Result<Picture, String> {
    let rgba = resize_contain(&picture.rgba, picture.width, picture.height, side).map_err(|e| e.to_string())?;
    let alpha = picture.alpha || picture.width != picture.height;
    Ok(Picture { width: side, height: side, rgba, alpha })
}

/// Байты выходного файла.
pub fn encode(picture: &Picture, format: Format, quality: f32, alpha_quality: i32) -> Result<Vec<u8>, String> {
    let Picture { width, height, ref rgba, alpha } = *picture;
    let bytes = match format {
        Format::Png => encode_png_rgba8(rgba, width, height),
        Format::Webp if alpha => encode_webp(WebpPixels::Rgba(rgba), width, height, quality, alpha_quality),
        Format::Webp => {
            let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]).collect();
            encode_webp(WebpPixels::Rgb(&rgb), width, height, quality, alpha_quality)
        }
    };
    bytes.map_err(|e| e.to_string())
}

fn format_of(job: &Job) -> Format {
    job.format.unwrap_or_else(|| {
        let png = job.out.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"));
        if png {
            Format::Png
        } else {
            Format::Webp
        }
    })
}

/// Выполняет одно задание; возвращает число записанных байт. Относительные пути — от `base`.
pub fn run_job(job: &Job, base: &Path) -> Result<usize, String> {
    let src = base.join(&job.src);
    let out = base.join(&job.out);
    let data = std::fs::read(&src).map_err(|e| format!("{}: {e}", src.display()))?;
    let at = |e: String| format!("{}: {e}", src.display());
    let mut picture = match job.raw {
        Some(shape) => picture_from_raw(&data, shape),
        None => picture_from_png(&data),
    }
    .map_err(at)?;
    drop(data);
    if let Some(side) = job.contain {
        picture = contain(&picture, side).map_err(at)?;
    }
    let bytes = encode(&picture, format_of(job), job.quality, job.alpha_quality).map_err(at)?;
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(&out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(bytes.len())
}

/// Итог пакета.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub done: usize,
    pub bytes: u64,
    /// Ошибки в порядке заданий: (номер задания, текст).
    pub errors: Vec<(usize, String)>,
}

/// Выполняет пакет в `threads` потоках. Ошибка одного задания не останавливает остальные.
pub fn run_jobs(jobs: &[Job], base: &Path, threads: usize) -> Summary {
    let next = AtomicUsize::new(0);
    let total = Mutex::new(Summary::default());
    let threads = threads.clamp(1, 64).min(jobs.len().max(1));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(job) = jobs.get(i) else { break };
                let result = run_job(job, base);
                let mut sum = total.lock().unwrap_or_else(|e| e.into_inner());
                match result {
                    Ok(n) => {
                        sum.done += 1;
                        sum.bytes += n as u64;
                    }
                    Err(e) => sum.errors.push((i, e)),
                }
            });
        }
    });
    let mut sum = total.into_inner().unwrap_or_else(|e| e.into_inner());
    sum.errors.sort();
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(w: u32, h: u32, alpha: impl Fn(u32, u32) -> u8) -> Vec<u8> {
        let mut out = Vec::new();
        for y in 0..h {
            for x in 0..w {
                out.extend([(x * 7) as u8, (y * 5) as u8, (x + y) as u8, alpha(x, y)]);
            }
        }
        out
    }

    fn crc(data: &[u8]) -> u32 {
        let mut c = 0xffff_ffffu32;
        for &b in data {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }

    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend((data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend(data);
        out.extend(&body);
        out.extend(crc(&body).to_be_bytes());
    }

    /// PNG 8 бит заданного вида цвета из готовых байт строк (фильтр 0, zlib без сжатия).
    fn tiny_png(w: u32, h: u32, color: u8, row_bytes: &[u8], trns: bool) -> Vec<u8> {
        let stride = row_bytes.len() / h as usize;
        let mut raw = Vec::new();
        for row in row_bytes.chunks(stride) {
            raw.push(0);
            raw.extend(row);
        }
        let (mut a, mut b) = (1u32, 0u32);
        for &v in &raw {
            a = (a + v as u32) % 65521;
            b = (b + a) % 65521;
        }
        let mut z = vec![0x78, 0x01, 0x01];
        z.extend((raw.len() as u16).to_le_bytes());
        z.extend((!(raw.len() as u16)).to_le_bytes());
        z.extend(&raw);
        z.extend(((b << 16) | a).to_be_bytes());
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend(w.to_be_bytes());
        ihdr.extend(h.to_be_bytes());
        ihdr.extend([8, color, 0, 0, 0]);
        chunk(&mut out, b"IHDR", &ihdr);
        if trns {
            chunk(&mut out, b"tRNS", &[0, 1, 0, 2, 0, 3]);
        }
        chunk(&mut out, b"IDAT", &z);
        chunk(&mut out, b"IEND", &[]);
        out
    }

    #[test]
    fn jobs_file_both_shapes_and_defaults() {
        let text = r#"{"jobs":[{"src":"a.png","out":"a.webp","quality":90,"alphaQuality":100},
            {"src":"w.rgb","raw":{"width":2,"height":1,"channels":3},"out":"w.png"},
            {"src":"i.png","contain":128,"out":"i.bin","format":"png"}]}"#;
        let jobs = parse_jobs(text).unwrap();
        assert_eq!(jobs.len(), 3);
        assert_eq!((jobs[0].quality, jobs[0].alpha_quality, format_of(&jobs[0])), (90.0, 100, Format::Webp));
        assert_eq!(jobs[1].raw, Some(RawShape { width: 2, height: 1, channels: 3 }));
        assert_eq!((jobs[1].quality, jobs[1].alpha_quality, format_of(&jobs[1])), (80.0, 100, Format::Png));
        assert_eq!((jobs[2].contain, format_of(&jobs[2])), (Some(128), Format::Png));
        assert_eq!(parse_jobs(r#"[{"src":"a","out":"b"}]"#).unwrap().len(), 1);
        assert!(parse_jobs(r#"[{"src":"a","out":"b","qualty":5}]"#).is_err());
        assert!(parse_jobs(r#"[{"src":"a"}]"#).is_err());
        assert!(parse_jobs("{").is_err());
    }

    #[test]
    fn png_alpha_rule() {
        let rgba = tiny_png(2, 1, 6, &[1, 2, 3, 4, 5, 6, 7, 8], false);
        let p = picture_from_png(&rgba).unwrap();
        assert_eq!((p.alpha, p.rgba.as_slice()), (true, &[1, 2, 3, 4, 5, 6, 7, 8][..]));
        let rgb = tiny_png(2, 1, 2, &[1, 2, 3, 4, 5, 6], false);
        let p = picture_from_png(&rgb).unwrap();
        assert_eq!((p.alpha, p.rgba.as_slice()), (false, &[1, 2, 3, 255, 4, 5, 6, 255][..]));
        let gray = tiny_png(2, 1, 0, &[9, 200], false);
        let p = picture_from_png(&gray).unwrap();
        assert_eq!((p.alpha, p.rgba.as_slice()), (false, &[9, 9, 9, 255, 200, 200, 200, 255][..]));
        let gray_alpha = tiny_png(1, 1, 4, &[9, 100], false);
        let p = picture_from_png(&gray_alpha).unwrap();
        assert_eq!((p.alpha, p.rgba.as_slice()), (true, &[9, 9, 9, 100][..]));
        // RGB с прозрачным цветом (tRNS): альфа есть
        let keyed = tiny_png(2, 1, 2, &[1, 2, 3, 4, 5, 6], true);
        let p = picture_from_png(&keyed).unwrap();
        assert_eq!((p.alpha, p.rgba.as_slice()), (true, &[1, 2, 3, 0, 4, 5, 6, 255][..]));
        assert!(picture_from_png(b"not a png").is_err());
    }

    #[test]
    fn raw_shapes() {
        let p = picture_from_raw(&[7, 8], RawShape { width: 2, height: 1, channels: 1 }).unwrap();
        assert_eq!((p.alpha, p.rgba.as_slice()), (false, &[7, 7, 7, 255, 8, 8, 8, 255][..]));
        let p = picture_from_raw(&[1, 2, 3], RawShape { width: 1, height: 1, channels: 3 }).unwrap();
        assert_eq!((p.alpha, p.rgba.as_slice()), (false, &[1, 2, 3, 255][..]));
        let p = picture_from_raw(&[1, 2, 3, 4], RawShape { width: 1, height: 1, channels: 4 }).unwrap();
        assert_eq!((p.alpha, p.rgba.as_slice()), (true, &[1, 2, 3, 4][..]));
        assert!(picture_from_raw(&[1, 2], RawShape { width: 1, height: 1, channels: 2 }).is_err());
        assert!(picture_from_raw(&[1, 2, 3], RawShape { width: 2, height: 1, channels: 3 }).is_err());
        assert!(picture_from_raw(&[], RawShape { width: 0, height: 0, channels: 3 }).is_err());
    }

    #[test]
    fn webp_channel_choice_matches_direct_encoder() {
        let rgba = gradient(32, 24, |x, _| (x * 8) as u8);
        let with = Picture { width: 32, height: 24, rgba: rgba.clone(), alpha: true };
        assert_eq!(encode(&with, Format::Webp, 90.0, 100).unwrap(), encode_webp(WebpPixels::Rgba(&rgba), 32, 24, 90.0, 100).unwrap());
        // без альфы во входе — путь RGB
        let opaque = gradient(32, 24, |_, _| 255);
        let rgb: Vec<u8> = opaque.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]).collect();
        let without = picture_from_raw(&rgb, RawShape { width: 32, height: 24, channels: 3 }).unwrap();
        assert_eq!(encode(&without, Format::Webp, 84.0, 100).unwrap(), encode_webp(WebpPixels::Rgb(&rgb), 32, 24, 84.0, 100).unwrap());
        // PNG на выходе читается обратно теми же пикселями
        let png = encode(&with, Format::Png, 0.0, 0).unwrap();
        assert_eq!(picture_from_png(&png).unwrap(), with);
        assert!(encode(&with, Format::Webp, 101.0, 100).is_err());
    }

    #[test]
    fn contain_adds_alpha_only_with_margins() {
        let square = Picture { width: 64, height: 64, rgba: gradient(64, 64, |_, _| 255), alpha: false };
        let s = contain(&square, 32).unwrap();
        assert_eq!((s.width, s.height, s.alpha, s.rgba.len()), (32, 32, false, 32 * 32 * 4));
        let wide = Picture { width: 64, height: 32, rgba: gradient(64, 32, |_, _| 255), alpha: false };
        let w = contain(&wide, 32).unwrap();
        assert!(w.alpha);
        assert_eq!(&w.rgba[..4], &[0, 0, 0, 0]); // поле сверху прозрачное
        assert_eq!(w.rgba[(16 * 32 + 16) * 4 + 3], 255);
        assert!(contain(&square, 0).is_err());
    }

    #[test]
    fn batch_writes_files_and_reports_errors() {
        let dir = std::env::temp_dir().join(format!("ens-image-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rgba = gradient(40, 20, |x, _| (x * 6) as u8);
        std::fs::write(dir.join("a.rgba"), &rgba).unwrap();
        std::fs::write(dir.join("b.png"), tiny_png(2, 1, 6, &[1, 2, 3, 4, 5, 6, 7, 8], false)).unwrap();
        let text = r#"[
            {"src":"a.rgba","raw":{"width":40,"height":20,"channels":4},"out":"out/a.webp","quality":90,"alphaQuality":100},
            {"src":"a.rgba","raw":{"width":40,"height":20,"channels":4},"contain":16,"out":"out/a16.png"},
            {"src":"missing.png","out":"out/m.webp"},
            {"src":"b.png","out":"out/b.webp","quality":90},
            {"src":"a.rgba","raw":{"width":41,"height":20,"channels":4},"out":"out/bad.webp"}
        ]"#;
        let jobs = parse_jobs(text).unwrap();
        let sum = run_jobs(&jobs, &dir, 3);
        assert_eq!(sum.done, 3);
        assert_eq!(sum.errors.iter().map(|e| e.0).collect::<Vec<_>>(), vec![2, 4]);
        let a = std::fs::read(dir.join("out/a.webp")).unwrap();
        assert_eq!(a, encode_webp(WebpPixels::Rgba(&rgba), 40, 20, 90.0, 100).unwrap());
        let small_file = std::fs::read(dir.join("out/a16.png")).unwrap();
        let small = picture_from_png(&small_file).unwrap();
        assert_eq!((small.width, small.height), (16, 16));
        assert_eq!(small.rgba, resize_contain(&rgba, 40, 20, 16).unwrap());
        let b = std::fs::read(dir.join("out/b.webp")).unwrap();
        assert_eq!(sum.bytes, (a.len() + b.len() + small_file.len()) as u64);
        assert!(!dir.join("out/bad.webp").exists());
        // один поток и пустой пакет
        assert_eq!(run_jobs(&jobs[..1], &dir, 1).done, 1);
        assert_eq!(run_jobs(&[], &dir, 8), Summary::default());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
