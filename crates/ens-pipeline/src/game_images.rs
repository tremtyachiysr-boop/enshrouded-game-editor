//! Картинки и шрифты интерфейса прямо из игры, в памяти (для программы, выпуск «1.0»): текстура → RGBA →
//! (вписать в квадрат) → WebP. Тот же результат, что `ens assets ui` (PNG) + `ens image` (WebP): PNG там
//! всегда RGBA, поэтому картинка считается «с альфой». Файлы игры только читаются.

use std::collections::HashMap;

use ens_assets::texture::decode_level_rgba8;
use ens_assets::ui::{UiEntry, UiTarget, UiTexture};
use ens_assets::{font, game, ui};
use ens_kfc::Reader;
use ens_reflect::{write_json, Value};
use serde::Deserialize;

use crate::dump::Game;
use crate::images::{contain, encode, Format, Picture};

/// Текстуры интерфейса игры и их раскладка по файлам (как манифест `ens assets ui`).
pub struct Textures {
    pub list: Vec<UiTexture>,
    pub plan: Vec<UiEntry>,
    by_file: HashMap<String, usize>,
}

impl Textures {
    pub fn read(g: &Game) -> Result<Textures, String> {
        let list = game::ui_textures(&g.archive, &g.reg).map_err(|e| e.to_string())?;
        let plan = ui::plan_ui(&list).map_err(|e| e.to_string())?;
        let by_file = plan
            .iter()
            .enumerate()
            .filter_map(|(i, e)| match &e.target {
                UiTarget::File(f) => Some((f.clone(), i)),
                UiTarget::Error(_) => None,
            })
            .collect();
        Ok(Textures { list, plan, by_file })
    }

    /// Текстура по имени файла манифеста (`ui/<имя>.png`).
    pub fn by_file(&self, file: &str) -> Option<&UiTexture> {
        self.by_file.get(file).map(|&i| &self.list[i])
    }

    /// `{"textures":[{"file"?,"guid","name"}…]}` по порядку манифеста — то, что нужно сборщикам
    /// (данные и список картинок).
    pub fn names_json(&self) -> Result<Vec<u8>, String> {
        let list = self
            .plan
            .iter()
            .map(|e| {
                let mut o = Value::object();
                if let UiTarget::File(f) = &e.target {
                    o.push("file", Value::str(f));
                }
                o.push("guid", Value::str(&e.guid));
                o.push("name", Value::str(&e.name));
                o
            })
            .collect();
        let mut doc = Value::object();
        doc.push("textures", Value::Array(list));
        let mut out = Vec::new();
        write_json(&mut out, &doc).map_err(|e| e.to_string())?;
        Ok(out)
    }
}

/// Задание картинки (составляет `scripts/lib/asset-jobs.ts`).
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TexJob {
    /// Файл текстуры в манифесте `ens assets ui` (`ui/<имя>.png`).
    pub src: String,
    /// Путь в кэше (`items/1.webp`, `ui/x.webp`, `skills/y.webp`).
    pub out: String,
    #[serde(default)]
    pub contain: Option<u32>,
    pub quality: f32,
    pub alpha_quality: i32,
}

/// Ключ результата: содержимое текстуры в игре + параметры. Совпал с прежним — картинку можно не пересчитывать.
pub fn job_key(t: &UiTexture, job: &TexJob) -> String {
    let c = t.desc.content;
    format!(
        "{}-{:08x}{:08x}{:08x}/{}/{}/{}",
        c.size,
        c.hash[0],
        c.hash[1],
        c.hash[2],
        job.contain.unwrap_or(0),
        job.quality,
        job.alpha_quality
    )
}

/// Картинка задания в WebP.
pub fn render(reader: &mut Reader<'_>, t: &UiTexture, job: &TexJob) -> Result<Vec<u8>, String> {
    let content = game::read_content(reader, &t.desc.content).map_err(|e| e.to_string())?;
    let rgba = decode_level_rgba8(&t.desc, &content, 0).map_err(|e| e.to_string())?;
    let mut picture = Picture { width: t.desc.width, height: t.desc.height, rgba, alpha: true };
    if let Some(side) = job.contain {
        picture = contain(&picture, side)?;
    }
    encode(&picture, Format::Webp, job.quality, job.alpha_quality)
}

/// Шрифт игры: номер в таблице шрифтов, расширение (`otf`/`ttf`), байты.
pub fn font(g: &Game, index: usize) -> Result<(String, Vec<u8>), String> {
    let (_, keys) = game::fonts(&g.archive, &g.reg).map_err(|e| e.to_string())?;
    let key = keys.get(index).ok_or_else(|| format!("шрифта {index} нет"))?;
    let bytes = game::read_content(&mut g.archive.reader(), key).map_err(|e| e.to_string())?;
    let ext = font::font_extension(&bytes).map_err(|e| e.to_string())?;
    Ok((ext.to_string(), bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const GAME: &str = r"C:\Program Files (x86)\Steam\steamapps\common\Enshrouded";

    /// Картинки из игры в памяти = вшитые картинки `src/assets` (интерфейс и иконки предметов) байт в байт.
    /// Запуск: `cargo test --release -p ens-pipeline -- --ignored real_game_images`.
    #[test]
    #[ignore]
    fn real_game_images_match_bundled() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/assets");
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/data");
        let g = crate::dump::open(Path::new(GAME)).unwrap();
        let tex = Textures::read(&g).unwrap();
        let file_of = |name: &str| -> String {
            tex.plan
                .iter()
                .find_map(|e| match &e.target {
                    UiTarget::File(f) if e.name == name => Some(f.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("нет текстуры {name}"))
        };
        let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(assets.join("manifest.json")).unwrap()).unwrap();
        let mut jobs = Vec::new();
        for (name, out) in manifest["ui"].as_object().unwrap() {
            jobs.push(TexJob { src: file_of(name), out: out.as_str().unwrap().into(), contain: None, quality: 90.0, alpha_quality: 100 });
        }
        let items: serde_json::Value = serde_json::from_slice(&std::fs::read(data.join("items.json")).unwrap()).unwrap();
        let index: serde_json::Value = serde_json::from_slice(&std::fs::read(assets.join("items/index.json")).unwrap()).unwrap();
        let mut n = 0;
        for it in items.as_array().unwrap() {
            let id = it["id"].as_u64().unwrap().to_string();
            if index.get(&id).is_none() || n >= 300 {
                continue;
            }
            n += 1;
            let name = format!("{}_icon", it["debugName"].as_str().unwrap());
            jobs.push(TexJob { src: file_of(&name), out: format!("items/{id}.webp"), contain: Some(128), quality: 80.0, alpha_quality: 90 });
        }
        let mut reader = g.archive.reader();
        for job in &jobs {
            let t = tex.by_file(&job.src).unwrap();
            let got = render(&mut reader, t, job).unwrap();
            let want = std::fs::read(assets.join(&job.out)).unwrap();
            assert!(got == want, "{} отличается от вшитой", job.out);
        }
        for (index, file) in [(0, "Harmonique-Regular.otf"), (24, "Harmonique-Bold.otf")] {
            let (_, bytes) = font(&g, index).unwrap();
            assert!(bytes == std::fs::read(assets.join("fonts").join(file)).unwrap(), "{file}");
        }
        eprintln!("сверено картинок: {}", jobs.len());
    }
}
