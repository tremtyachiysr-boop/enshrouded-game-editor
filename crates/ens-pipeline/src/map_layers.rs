//! Слои карты прямо из файлов игры (`форматы/текстуры.md`, раздел 9): значки, плитки высот
//! 1 м, высоты мира, туман, тени, индекс биомов, вода и текстуры земли. Раскладка папки —
//! как у `данные-игры/ассеты-карта`. Файлы игры только читаются.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use ens_assets::game;
use ens_assets::texture::{decode_level_rgba8, level_raw_u16, TextureDesc};
use ens_kfc::{fnv1a32, Archive, Guid, Reader, ResourceInfo};
use ens_reflect::{ResourceParser, TypeRegistry, Value};

pub const UI_TEXTURE_TYPE: &str = "keen::UiTextureResource";
pub const UI_MAP_TYPE: &str = "keen::UiMapResource";
pub const BIOME_MAP_TYPE: &str = "keen::BiomeMapResource";
pub const WATER_CHUNK_TYPE: &str = "keen::WaterChunkResource";
pub const WORLD_MATERIAL_TYPE: &str = "keen::SimpleWorldMaterialResource";

/// Сторона плитки карты в текстурах игры.
pub const TILE: usize = 1024;
/// Плиток по каждой оси.
pub const TILES: usize = 10;
/// Клеток мира (по 8 м) по каждой оси.
pub const WORLD: usize = 1280;
/// Порядок имён биомов: номер = значение пикселя индекса.
pub const BIOMES: [&str; 8] = ["Grassland", "Steppes", "Desert", "Deepforest", "ColdHeights", "TallTrees", "Wetland", "AncientLand"];

/// Значки карты: одноимённые текстуры интерфейса (`ассеты/ui/<имя>.png`).
pub const ICONS: [&str; 62] = [
    "attention_marker",
    "compass_player",
    "icon_chest",
    "icon_combat",
    "icon_fish",
    "icon_glider",
    "icon_goal",
    "icon_loot",
    "icon_ore",
    "icon_plants",
    "icon_water",
    "icon_wildlife",
    "mapmarker_balefire",
    "mapmarker_balefire_muted",
    "mapmarker_bigDungeon",
    "mapmarker_bigDungeon_muted",
    "mapmarker_cave",
    "mapmarker_cave_muted",
    "mapmarker_challenge_chamber",
    "mapmarker_completed",
    "mapmarker_dungeon",
    "mapmarker_dungeon_muted",
    "mapmarker_enemycamp_muted",
    "mapmarker_farm",
    "mapmarker_farm_muted",
    "mapmarker_fastTravel",
    "mapmarker_flame_altar",
    "mapmarker_flame_essence",
    "mapmarker_flame_essence_muted",
    "mapmarker_fognest",
    "mapmarker_fognest_muted",
    "mapmarker_frame",
    "mapmarker_hint",
    "mapmarker_investigation",
    "mapmarker_mine",
    "mapmarker_mine_muted",
    "mapmarker_nightTemple_muted",
    "mapmarker_nighttemple",
    "mapmarker_obelisk",
    "mapmarker_obelisk_muted",
    "mapmarker_playerPing",
    "mapmarker_playerWaterSource",
    "mapmarker_player_corpse",
    "mapmarker_quest",
    "mapmarker_questImportant",
    "mapmarker_selector",
    "mapmarker_shroudforge",
    "mapmarker_shroudforge_muted",
    "mapmarker_spawn_flame_altar",
    "mapmarker_special_enemy_camp",
    "mapmarker_survivorcamp",
    "mapmarker_survivorcamp_muted",
    "mapmarker_tomb",
    "mapmarker_tomb_muted",
    "mapmarker_tower",
    "mapmarker_tower_locked",
    "mapmarker_village",
    "mapmarker_village_muted",
    "mapmarker_well_plant",
    "mapmarker_well_plant_muted",
    "marker_dungeon",
    "marker_home_base",
];

/// Текстуры земли: (файл без `.png`, `debugName` в `SimpleWorldMaterialResource`). Выбор по имени:
/// номера в списке сдвигаются между сборками.
pub const MATERIALS: [(&str, &str); 30] = [
    ("basalt_top", "PbrMaterial_env_ancientLand_Basalt_top_normal_albedo"),
    ("cliff_greenhill", "PbrMaterial_env_greenhillzone_cliff1_albedo"),
    ("dirt_ancient", "PbrMaterial_env_ancientLand_Dirt_top_normal_albedo"),
    ("dirt_coldheights", "PbrMaterial_env_coldheights_dirt1_albedo"),
    ("dirt_deepforest", "PbrMaterial_env_deepforest_dirt_normal_albedo"),
    ("dirt_desert", "PbrMaterial_env_desert_dirt_normal_albedo"),
    ("floor_coldheights", "PbrMaterial_env_coldheights_floor1_albedo"),
    ("grass_grassland", "PbrMaterial_env_grassland_grass_normal_albedo"),
    ("grass_steppes", "PbrMaterial_env_steppes_grass_base_albedo"),
    ("grass_wetland", "PbrMaterial_env_Wetland_Grass_normal_albedo"),
    ("highgrass_ancient", "PbrMaterial_env_ancientLand_highgrass_top_normal_albedo"),
    ("highgrass_grassland", "PbrMaterial_env_grassland_highgrass_albedo"),
    ("highgrass_steppes_dry", "PbrMaterial_env_steppes_highgrass_albedo"),
    ("highgrass_wetland", "PbrMaterial_env_Wetland_Highgrass_base_albedo"),
    ("moss", "PbrMaterial_env_global_moss1_albedo"),
    ("obsidian", "PbrMaterial_env_global_obsidian_albedo"),
    ("sand_desert", "PbrMaterial_env_desert_sand_normal_albedo"),
    ("sand_greenhill", "PbrMaterial_env_greenhillzone_sand1_albedo"),
    ("sand_wetland", "PbrMaterial_env_Wetland_Sand_normal_albedo"),
    ("snow", "PbrMaterial_env_coldheights_snow1_albedo"),
    ("soil", "PbrMaterial_env_global_soil_albedo"),
    ("soil_basalt", "PbrMaterial_env_global_soil_basalt_albedo"),
    ("soil_improved", "PbrMaterial_env_global_soil_improved_albedo"),
    ("soil_shroudinfused", "PbrMaterial_env_global_soil_ShroudInfused_albedo"),
    ("stone_ancient", "PbrMaterial_env_ancientLand_Stone_top_normal_albedo"),
    ("stone_deepforest", "PbrMaterial_env_deepforest_stone_normal_albedo"),
    ("stone_desert", "PbrMaterial_env_desert_stone_normal_albedo"),
    ("stone_grassland", "PbrMaterial_env_grassland_stone_normal_albedo"),
    ("stone_top_grassland", "PbrMaterial_env_grassland_stone_top_normal_albedo"),
    ("stone_top_wetland", "PbrMaterial_env_Wetland_Stone_top_normal_albedo"),
];

// ---------------------------------------------------------------- чистые функции

/// Серое 8 бит: два прохода усреднения 8:1 (сначала по горизонтали, затем по вертикали),
/// каждый `(сумма 8 + 4) / 8` с целочисленным делением. `src` — сторона `side` (кратна 8).
pub fn average_8x8(src: &[u8], side: usize) -> Vec<u8> {
    let n = side / 8;
    let mut h = vec![0u8; n * side];
    for y in 0..side {
        for x in 0..n {
            let s: u32 = src[y * side + x * 8..][..8].iter().map(|&v| v as u32).sum();
            h[y * n + x] = ((s + 4) / 8) as u8;
        }
    }
    let mut out = vec![0u8; n * n];
    for y in 0..n {
        for x in 0..n {
            let s: u32 = (0..8).map(|k| h[(y * 8 + k) * n + x] as u32).sum();
            out[y * n + x] = ((s + 4) / 8) as u8;
        }
    }
    out
}

/// Серое 8 бит: сумма блока 4×4 делится на 16 с отбрасыванием остатка. Сторона `side` кратна 4.
pub fn shade_4x4(src: &[u8], side: usize) -> Vec<u8> {
    let n = side / 4;
    let mut out = vec![0u8; n * n];
    for y in 0..n {
        for x in 0..n {
            let mut s = 0u32;
            for dy in 0..4 {
                s += src[(y * 4 + dy) * side + x * 4..][..4].iter().map(|&v| v as u32).sum::<u32>();
            }
            out[y * n + x] = (s / 16) as u8;
        }
    }
    out
}

/// Кладёт плитку `side`×`side` в мозаику шириной `width` с левым верхним углом `(col, row)`.
pub fn place(dst: &mut [u8], width: usize, tile: &[u8], side: usize, col: usize, row: usize) {
    for y in 0..side {
        dst[(row + y) * width + col..][..side].copy_from_slice(&tile[y * side..][..side]);
    }
}

/// Индекс биома: имена построчно с юга на север; результат — север сверху, значение — номер в `BIOMES`.
pub fn biome_index(names: &[&str], side: usize) -> Result<Vec<u8>, String> {
    if names.len() != side * side {
        return Err(format!("биомов {}, а ждали {}", names.len(), side * side));
    }
    let mut out = vec![0u8; side * side];
    for (i, n) in names.iter().enumerate() {
        let k = BIOMES.iter().position(|b| b == n).ok_or_else(|| format!("неизвестный биом «{n}»"))?;
        let (row, col) = (i / side, i % side);
        out[(side - 1 - row) * side + col] = k as u8;
    }
    Ok(out)
}

/// Маска воды 1280×1280 (255 — вода, север сверху) из масок чанков: чанк `p` — строка `p / 40`
/// с юга, столбец `p % 40`; 16 слов `u64`, бит `b` слова `w` — клетка (строка `w*2 + b/32`, столбец `b%32`).
pub fn water_mask(chunks: &[(usize, [u64; 16])]) -> Result<Vec<u8>, String> {
    let mut m = vec![0u8; WORLD * WORLD];
    for (p, words) in chunks {
        let (cz, cx) = (p / 40, p % 40);
        if cz >= 40 {
            return Err(format!("чанк воды {p} вне сетки 40×40"));
        }
        for (w, v) in words.iter().enumerate() {
            for b in 0..64 {
                if (v >> b) & 1 == 1 {
                    let south_row = cz * 32 + w * 2 + b / 32;
                    m[(WORLD - 1 - south_row) * WORLD + cx * 32 + b % 32] = 255;
                }
            }
        }
    }
    Ok(m)
}

fn png_encode(data: &[u8], w: u32, h: u32, color: png::ColorType, depth: png::BitDepth) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(color);
    e.set_depth(depth);
    e.set_compression(png::Compression::Fast);
    e.set_filter(png::Filter::Adaptive);
    let fail = |e: png::EncodingError| format!("запись PNG: {e}");
    let mut wr = e.write_header().map_err(fail)?;
    wr.write_image_data(data).map_err(fail)?;
    wr.finish().map_err(fail)?;
    Ok(out)
}

/// PNG серый 8 бит.
pub fn png_gray8(px: &[u8], w: u32, h: u32) -> Result<Vec<u8>, String> {
    png_encode(px, w, h, png::ColorType::Grayscale, png::BitDepth::Eight)
}

/// PNG серый 16 бит (значения `u16` пишутся старшим байтом вперёд).
pub fn png_gray16(px: &[u16], w: u32, h: u32) -> Result<Vec<u8>, String> {
    let bytes: Vec<u8> = px.iter().flat_map(|v| v.to_be_bytes()).collect();
    png_encode(&bytes, w, h, png::ColorType::Grayscale, png::BitDepth::Sixteen)
}

/// PNG RGB 8 бит.
pub fn png_rgb8(px: &[u8], w: u32, h: u32) -> Result<Vec<u8>, String> {
    png_encode(px, w, h, png::ColorType::Rgb, png::BitDepth::Eight)
}

/// PNG RGBA 8 бит.
pub fn png_rgba8(px: &[u8], w: u32, h: u32) -> Result<Vec<u8>, String> {
    png_encode(px, w, h, png::ColorType::Rgba, png::BitDepth::Eight)
}

/// Первый канал RGBA, повторённый в трёх каналах RGB (так записаны плитки `detail-1m`).
pub fn red_as_rgb(rgba: &[u8]) -> Vec<u8> {
    rgba.chunks_exact(4).flat_map(|p| [p[0], p[0], p[0]]).collect()
}

/// RGBA → RGB без альфы.
pub fn rgba_to_rgb(rgba: &[u8]) -> Vec<u8> {
    rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect()
}

/// Номер части плитки `DetailHeight(x, y)`; `FogZone(x, y)` — на единицу больше.
pub fn detail_part(x: usize, y: usize) -> u32 {
    (7 + 2 * (y * TILES + x)) as u32
}

// ---------------------------------------------------------------- чтение игры

fn err<E: std::fmt::Display>(what: &str) -> impl Fn(E) -> String + '_ {
    move |e| format!("{what}: {e}")
}

fn parse_resource(parser: &mut ResourceParser<'_>, reader: &mut Reader<'_>, info: &ResourceInfo) -> Result<Value, String> {
    let blob = reader.read_resource_info(info).map_err(err(&info.key.to_string()))?;
    let p = parser.parse(info.key.type_hash, &blob).map_err(err(&info.key.to_string()))?;
    if !p.coverage.is_complete() {
        return Err(format!("ресурс {} разобран не полностью", info.key));
    }
    Ok(p.value)
}

fn of_type<'a>(archive: &'a Archive, type_name: &str) -> Vec<&'a ResourceInfo> {
    let hash = fnv1a32(type_name.as_bytes());
    archive.resources().filter(|r| r.key.type_hash == hash).collect()
}

fn single<'a>(archive: &'a Archive, type_name: &str) -> Result<&'a ResourceInfo, String> {
    let v = of_type(archive, type_name);
    match v[..] {
        [one] => Ok(one),
        _ => Err(format!("ресурсов {type_name}: {}, а нужен один", v.len())),
    }
}

/// Параллельный обход заданий: каждый поток со своим читателем и разборщиком.
fn par_jobs<T: Sync, R: Send>(
    archive: &Archive,
    reg: &TypeRegistry,
    jobs: &[T],
    threads: usize,
    work: impl Fn(&mut ResourceParser<'_>, &mut Reader<'_>, &T) -> Result<R, String> + Sync,
) -> Result<Vec<R>, String> {
    let next = AtomicUsize::new(0);
    let out: Mutex<Vec<(usize, R)>> = Mutex::new(Vec::new());
    let failed: Mutex<Option<String>> = Mutex::new(None);
    std::thread::scope(|s| {
        for _ in 0..threads.clamp(1, 32) {
            std::thread::Builder::new()
                .stack_size(64 << 20)
                .spawn_scoped(s, || {
                    let mut parser = ResourceParser::new(reg);
                    let mut reader = archive.reader();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(job) = jobs.get(i) else { break };
                        match work(&mut parser, &mut reader, job) {
                            Ok(r) => out.lock().expect("замок").push((i, r)),
                            Err(e) => {
                                failed.lock().expect("замок").get_or_insert(e);
                                break;
                            }
                        }
                    }
                })
                .expect("поток");
        }
    });
    if let Some(e) = failed.into_inner().expect("замок") {
        return Err(e);
    }
    let mut v = out.into_inner().expect("замок");
    v.sort_by_key(|x| x.0);
    Ok(v.into_iter().map(|x| x.1).collect())
}

/// Что сделано: счётчики по слоям.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub icons: usize,
    pub detail_tiles: usize,
    pub materials: usize,
    pub water_chunks: usize,
    pub files: usize,
    pub seconds: f64,
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// Слой карты в памяти: пиксели как после чтения PNG той же раскладки (`ens map-layers`).
/// 16 бит — значения `u16` младшим байтом вперёд.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub channels: u8,
    pub bits: u8,
    pub data: Vec<u8>,
}

impl Raster {
    fn gray8(data: Vec<u8>, side: usize) -> Self {
        Raster { width: side as u32, height: side as u32, channels: 1, bits: 8, data }
    }

    /// Тот же PNG, что пишет `ens map-layers`.
    pub fn png(&self) -> Result<Vec<u8>, String> {
        match (self.channels, self.bits) {
            (1, 16) => {
                let px: Vec<u16> = self.data.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
                png_gray16(&px, self.width, self.height)
            }
            (1, 8) => png_gray8(&self.data, self.width, self.height),
            (3, 8) => png_rgb8(&self.data, self.width, self.height),
            (4, 8) => png_rgba8(&self.data, self.width, self.height),
            other => Err(format!("слой {other:?} не пишется в PNG")),
        }
    }
}

/// Слои мира, посчитанные один раз (около 20 МБ): высоты, туман, тени, биомы, вода, значки.
/// Плитки высот 1 м и текстуры земли большие — читаются из игры по запросу (`detail_tile`, `material`).
pub struct MapWorld {
    pub base_height: Vec<u16>,
    pub fog_r: Vec<u8>,
    pub fog_g: Vec<u8>,
    pub shade: Vec<u8>,
    pub biome: Vec<u8>,
    pub water: Vec<u8>,
    /// Значки в порядке `ICONS`, RGBA.
    pub icons: Vec<Raster>,
    /// Описания плиток DetailHeight: `[y * TILES + x]` (y — номер в игре, с юга).
    detail: Vec<TextureDesc>,
    /// Текстуры земли в порядке `MATERIALS`.
    materials: Vec<TextureDesc>,
    pub report: Report,
}

struct TileOut {
    x: usize,
    y: usize,
    desc: TextureDesc,
    /// Красный канал плитки (только для записи PNG в `build`).
    red: Option<Vec<u8>>,
    shade: Vec<u8>,
    fog_r: Vec<u8>,
    fog_g: Vec<u8>,
}

/// Плитка высот 1 м по красному каналу RGBA: три равных канала (как PNG `detail-1m`).
fn detail_raster(rgba: &[u8]) -> Raster {
    Raster { width: TILE as u32, height: TILE as u32, channels: 3, bits: 8, data: red_as_rgb(rgba) }
}

/// Считает слои мира. `keep_detail` — сохранить красный канал плиток (для записи PNG).
fn read_world(
    archive: &Archive,
    reg: &TypeRegistry,
    threads: usize,
    keep_detail: bool,
    log: &(dyn Fn(&str) + Sync),
) -> Result<(MapWorld, Vec<Option<Vec<u8>>>), String> {
    let started = Instant::now();
    let mut report = Report::default();
    let mut main = ResourceParser::new(reg);
    let mut reader = archive.reader();

    // Карта и её текстуры: все ресурсы UiTextureResource с GUID карты.
    let map_info = single(archive, UI_MAP_TYPE)?;
    let map = parse_resource(&mut main, &mut reader, map_info)?;
    let tc = map.get("tileCount").ok_or("в UiMapResource нет tileCount")?;
    if (tc.get("x").and_then(Value::as_u64), tc.get("y").and_then(Value::as_u64)) != (Some(TILES as u64), Some(TILES as u64)) {
        return Err("плиток карты не 10×10".into());
    }
    let map_guid: Guid = map_info.key.guid;
    let ui_hash = fnv1a32(UI_TEXTURE_TYPE.as_bytes());
    let mut parts: Vec<(u32, &ResourceInfo)> =
        archive.resources().filter(|r| r.key.type_hash == ui_hash && r.key.guid == map_guid).map(|r| (r.key.part, r)).collect();
    parts.sort_by_key(|p| p.0);
    let part = |n: u32| -> Result<&ResourceInfo, String> {
        parts.iter().find(|p| p.0 == n).map(|p| p.1).ok_or_else(|| format!("у карты нет текстуры части {n}"))
    };
    let desc_of = |parser: &mut ResourceParser<'_>, reader: &mut Reader<'_>, info: &ResourceInfo| -> Result<TextureDesc, String> {
        let v = parse_resource(parser, reader, info)?;
        TextureDesc::from_ui(&v).map_err(err(&info.key.to_string()))
    };

    // baseHeight: сырые u16.
    let base_height = {
        let d = desc_of(&mut main, &mut reader, part(6)?)?;
        if !(d.name == "_map_shader_parameters_baseHeight" && d.width == WORLD as u32 && d.height == WORLD as u32) {
            return Err(format!("часть 6 карты — «{}», а ждали baseHeight {WORLD}×{WORLD}", d.name));
        }
        let content = game::read_content(&mut reader, &d.content).map_err(|e| e.to_string())?;
        let px = level_raw_u16(&d, &content, 0).map_err(|e| e.to_string())?;
        log("baseHeight");
        px
    };

    // Плитки DetailHeight и FogZone.
    let jobs: Vec<(usize, usize)> = (0..TILES).flat_map(|y| (0..TILES).map(move |x| (x, y))).collect();
    let tiles = par_jobs(archive, reg, &jobs, threads, |parser, reader, &(x, y)| {
        let dd = desc_of(parser, reader, part(detail_part(x, y))?)?;
        let fd = desc_of(parser, reader, part(detail_part(x, y) + 1)?)?;
        if (dd.width, dd.height, fd.width, fd.height) != (TILE as u32, TILE as u32, TILE as u32, TILE as u32) {
            return Err(format!("плитка ({x},{y}): размер не {TILE}×{TILE}"));
        }
        let dc = game::read_content(reader, &dd.content).map_err(|e| e.to_string())?;
        let drgba = decode_level_rgba8(&dd, &dc, 0).map_err(|e| e.to_string())?;
        let fc = game::read_content(reader, &fd.content).map_err(|e| e.to_string())?;
        let frgba = decode_level_rgba8(&fd, &fc, 0).map_err(|e| e.to_string())?;
        let red: Vec<u8> = drgba.chunks_exact(4).map(|p| p[0]).collect();
        let fr: Vec<u8> = frgba.chunks_exact(4).map(|p| p[0]).collect();
        let fg: Vec<u8> = frgba.chunks_exact(4).map(|p| p[1]).collect();
        Ok(TileOut {
            x,
            y,
            desc: dd,
            shade: shade_4x4(&red, TILE),
            red: keep_detail.then_some(red),
            fog_r: average_8x8(&fr, TILE),
            fog_g: average_8x8(&fg, TILE),
        })
    })?;
    let (fs, ss) = (TILE / 8, TILE / 4);
    let mut fog_r = vec![0u8; WORLD * WORLD];
    let mut fog_g = vec![0u8; WORLD * WORLD];
    let mut shade = vec![0u8; ss * TILES * ss * TILES];
    let mut detail = Vec::with_capacity(tiles.len());
    let mut reds = Vec::with_capacity(tiles.len());
    for t in tiles {
        let row = TILES - 1 - t.y;
        place(&mut fog_r, WORLD, &t.fog_r, fs, t.x * fs, row * fs);
        place(&mut fog_g, WORLD, &t.fog_g, fs, t.x * fs, row * fs);
        place(&mut shade, ss * TILES, &t.shade, ss, t.x * ss, row * ss);
        if detail.len() != t.y * TILES + t.x {
            return Err("плитки высот пришли не по порядку".into());
        }
        detail.push(t.desc);
        reds.push(t.red);
    }
    report.detail_tiles = detail.len();
    log("плитки DetailHeight и FogZone");

    // Биомы и вода: самая большая BiomeMapResource (мир 1280×1280) и чанки воды с её GUID.
    let mut world: Option<(Guid, Value)> = None;
    for info in of_type(archive, BIOME_MAP_TYPE) {
        let v = parse_resource(&mut main, &mut reader, info)?;
        let size = v.get("worldSize");
        let dims = (size.and_then(|s| s.get("x")).and_then(Value::as_u64), size.and_then(|s| s.get("y")).and_then(Value::as_u64));
        if dims == (Some(WORLD as u64), Some(WORLD as u64)) {
            if world.is_some() {
                return Err("карт биомов 1280×1280 больше одной".into());
            }
            world = Some((info.key.guid, v));
        }
    }
    let (world_guid, biomes) = world.ok_or("нет карты биомов 1280×1280")?;
    let biome = {
        let map = biomes.get("biomeMap").ok_or("нет biomeMap")?;
        let n = map.array_len().ok_or("biomeMap не массив")?;
        let items: Vec<std::borrow::Cow<'_, Value>> = (0..n).map(|i| map.array_item(i).expect("индекс")).collect();
        let names: Vec<&str> = items.iter().map(|v| v.as_str().ok_or("имя биома не строка")).collect::<Result<_, _>>()?;
        let b = biome_index(&names, WORLD)?;
        log("индекс биомов");
        b
    };
    let water = {
        let water_hash = fnv1a32(WATER_CHUNK_TYPE.as_bytes());
        let infos: Vec<&ResourceInfo> = archive.resources().filter(|r| r.key.type_hash == water_hash && r.key.guid == world_guid).collect();
        let chunks = par_jobs(archive, reg, &infos, threads, |parser, reader, info| {
            let v = parse_resource(parser, reader, info)?;
            let mask = v.get("waterTileNotEmptyMask").ok_or("нет waterTileNotEmptyMask")?;
            if mask.array_len() != Some(16) {
                return Err(format!("{}: в маске воды не 16 слов", info.key));
            }
            let mut w = [0u64; 16];
            for (i, slot) in w.iter_mut().enumerate() {
                *slot = mask.array_item(i).and_then(|x| x.as_u64()).ok_or("слово маски воды не число")?;
            }
            Ok((info.key.part as usize, w))
        })?;
        report.water_chunks = chunks.len();
        let m = water_mask(&chunks)?;
        log("вода");
        m
    };

    // Значки: одноимённые текстуры интерфейса.
    let icons = {
        let all: Vec<&ResourceInfo> = archive.resources().filter(|r| r.key.type_hash == ui_hash).collect();
        let found = par_jobs(archive, reg, &all, threads, |parser, reader, info| {
            let v = parse_resource(parser, reader, info)?;
            let d = TextureDesc::from_ui(&v).map_err(err(&info.key.to_string()))?;
            if let Some(name) = ICONS.iter().find(|n| **n == d.name) {
                let c = game::read_content(reader, &d.content).map_err(|e| e.to_string())?;
                let rgba = decode_level_rgba8(&d, &c, 0).map_err(|e| e.to_string())?;
                return Ok(Some((info.key.guid.to_string(), *name, Raster { width: d.width, height: d.height, channels: 4, bits: 8, data: rgba })));
            }
            Ok(None)
        })?;
        // Тёзки: как в `ens assets ui`, файл без суффикса получает первая по порядку GUID.
        let mut found: Vec<_> = found.into_iter().flatten().collect();
        found.sort_by(|a, b| a.0.cmp(&b.0));
        let mut icons = Vec::with_capacity(ICONS.len());
        for name in ICONS {
            let hit = found.iter().position(|f| f.1 == name).ok_or_else(|| format!("значок «{name}» не найден в текстурах интерфейса"))?;
            icons.push(found[hit].2.clone());
        }
        report.icons = icons.len();
        log("значки");
        icons
    };

    // Текстуры земли по debugName (описания; пиксели — по запросу).
    let materials = {
        let info = single(archive, WORLD_MATERIAL_TYPE)?;
        let v = parse_resource(&mut main, &mut reader, info)?;
        let list = v.get("layerPbrMaterialsDataBlock").and_then(|b| b.get("textures")).ok_or("нет layerPbrMaterialsDataBlock.textures")?;
        let n = list.array_len().ok_or("textures не массив")?;
        let mut descs = Vec::with_capacity(n);
        for i in 0..n {
            let item = list.array_item(i).expect("индекс");
            let t = item.get("texture").ok_or("у записи нет texture")?;
            descs.push(TextureDesc::from_streamed(t).map_err(|e| e.to_string())?);
        }
        let mut out = Vec::with_capacity(MATERIALS.len());
        for (_, name) in MATERIALS {
            let hits: Vec<&TextureDesc> = descs.iter().filter(|d| d.name == name).collect();
            let first = hits.first().ok_or_else(|| format!("текстуры земли «{name}» нет в игре"))?;
            if hits.iter().any(|h| h.content != first.content) {
                return Err(format!("тёзки «{name}» с разным содержимым"));
            }
            out.push((*first).clone());
        }
        out
    };
    report.seconds = started.elapsed().as_secs_f64();
    let world = MapWorld { base_height, fog_r, fog_g, shade, biome, water, icons, detail, materials, report };
    Ok((world, reds))
}

/// Текстура земли RGB: у 4096 — уровень 1 игры (2048).
fn material_raster(reader: &mut Reader<'_>, d: &TextureDesc) -> Result<Raster, String> {
    let level = if d.width > 2048 { (d.width / 2048).trailing_zeros() } else { 0 };
    let c = game::read_content(reader, &d.content).map_err(|e| e.to_string())?;
    let rgba = decode_level_rgba8(d, &c, level).map_err(|e| e.to_string())?;
    let (w, h, _) = d.level_dims(level);
    Ok(Raster { width: w, height: h, channels: 3, bits: 8, data: rgba_to_rgb(&rgba) })
}

impl MapWorld {
    /// Слои мира из игры (несколько секунд).
    pub fn read(archive: &Archive, reg: &TypeRegistry, threads: usize) -> Result<Self, String> {
        read_world(archive, reg, threads, false, &|_| {}).map(|r| r.0)
    }

    /// Имена в подпапке слоёв (`icons`, `materials`, `detail-1m`) без `.png`, по алфавиту.
    pub fn names(&self, dir: &str) -> Option<Vec<String>> {
        let mut v: Vec<String> = match dir {
            "icons" => ICONS.iter().map(|s| s.to_string()).collect(),
            "materials" => MATERIALS.iter().map(|m| m.0.to_string()).collect(),
            "detail-1m" => (0..TILES).flat_map(|x| (0..TILES).map(move |r| format!("{x}_{r}"))).collect(),
            _ => return None,
        };
        v.sort();
        Some(v)
    }

    /// Слой по пути без `.png` (раскладка `ens map-layers`). Плитки и текстуры земли читаются из игры.
    pub fn layer(&self, archive: &Archive, path: &str) -> Result<Raster, String> {
        let side16 = |v: &[u16]| Raster { width: WORLD as u32, height: WORLD as u32, channels: 1, bits: 16, data: v.iter().flat_map(|x| x.to_le_bytes()).collect() };
        let side = (TILE / 4) * TILES;
        Ok(match path {
            "world-baseheight-16bit-1280" => side16(&self.base_height),
            "world-fogzone-R-1280" => Raster::gray8(self.fog_r.clone(), WORLD),
            "world-fogzone-G-1280" => Raster::gray8(self.fog_g.clone(), WORLD),
            "world-detailshade-2560" => Raster::gray8(self.shade.clone(), side),
            "world-biome-index-1280" => Raster::gray8(self.biome.clone(), WORLD),
            "world-water-1280" => Raster::gray8(self.water.clone(), WORLD),
            _ => match path.split_once('/') {
                Some(("icons", name)) => {
                    let i = ICONS.iter().position(|n| *n == name).ok_or_else(|| format!("нет значка {name}"))?;
                    self.icons[i].clone()
                }
                Some(("materials", name)) => {
                    let i = MATERIALS.iter().position(|m| m.0 == name).ok_or_else(|| format!("нет текстуры {name}"))?;
                    material_raster(&mut archive.reader(), &self.materials[i])?
                }
                Some(("detail-1m", xr)) => {
                    let (x, row) = xr.split_once('_').ok_or("плитка: <x>_<строка>")?;
                    let (x, row): (usize, usize) = (x.parse().map_err(|_| "плитка: x")?, row.parse().map_err(|_| "плитка: строка")?);
                    if x >= TILES || row >= TILES {
                        return Err("плитка вне карты".into());
                    }
                    let d = &self.detail[(TILES - 1 - row) * TILES + x];
                    let mut reader = archive.reader();
                    let c = game::read_content(&mut reader, &d.content).map_err(|e| e.to_string())?;
                    detail_raster(&decode_level_rgba8(d, &c, 0).map_err(|e| e.to_string())?)
                }
                _ => return Err(format!("нет слоя {path}")),
            },
        })
    }
}

/// Строит все слои карты в `out` (PNG). `log` получает короткие сообщения о ходе работы.
pub fn build(archive: &Archive, reg: &TypeRegistry, out: &Path, threads: usize, log: &(dyn Fn(&str) + Sync)) -> Result<Report, String> {
    let started = Instant::now();
    let (w, reds) = read_world(archive, reg, threads, true, log)?;
    let mut report = w.report.clone();
    for name in ["world-baseheight-16bit-1280", "world-fogzone-R-1280", "world-fogzone-G-1280", "world-detailshade-2560", "world-biome-index-1280", "world-water-1280"] {
        write(&out.join(format!("{name}.png")), &w.layer(archive, name)?.png()?)?;
        report.files += 1;
    }
    for (i, red) in reds.into_iter().enumerate() {
        let (x, y) = (i % TILES, i / TILES);
        let red = red.ok_or("нет плитки")?;
        let rgb: Vec<u8> = red.iter().flat_map(|&v| [v, v, v]).collect();
        write(&out.join("detail-1m").join(format!("{}_{}.png", x, TILES - 1 - y)), &png_rgb8(&rgb, TILE as u32, TILE as u32)?)?;
        report.files += 1;
    }
    for (name, r) in ICONS.iter().zip(&w.icons) {
        write(&out.join("icons").join(format!("{name}.png")), &r.png()?)?;
        report.files += 1;
    }
    let jobs: Vec<(&str, &TextureDesc)> = MATERIALS.iter().map(|m| m.0).zip(&w.materials).collect();
    let done = par_jobs(archive, reg, &jobs, threads, |_, reader, (file, d)| Ok((*file, material_raster(reader, d)?.png()?)))?;
    for (file, png) in &done {
        write(&out.join("materials").join(format!("{file}.png")), png)?;
    }
    report.materials = done.len();
    report.files += done.len();
    log("текстуры земли");
    report.seconds = started.elapsed().as_secs_f64();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn two_pass_average_rounds_each_pass() {
        // Один проход (сумма 64 + 32) / 64 дал бы 1; два прохода по правилу — 2.
        let mut src = vec![0u8; 64];
        src[0] = 1;
        src[8] = 1; // один пиксель первой строки блока и один второй
        let s = average_8x8(&src, 8);
        // по горизонтали: строка 0 -> (1+4)/8 = 0, строка 1 -> 0; итог 0
        assert_eq!(s, vec![0]);
        let full = vec![200u8; 64];
        assert_eq!(average_8x8(&full, 8), vec![200]);
        // (сумма 8 + 4) / 8: восемь значений 5 и 6 → (44+4)/8 = 6 по горизонтали
        let mut row = vec![0u8; 64];
        for y in 0..8 {
            for x in 0..8 {
                row[y * 8 + x] = if x < 4 { 5 } else { 6 };
            }
        }
        assert_eq!(average_8x8(&row, 8), vec![6]);
    }

    #[test]
    fn shade_floors_the_sum() {
        let mut src = vec![0u8; 16];
        src[0] = 17;
        assert_eq!(shade_4x4(&src, 4), vec![1]);
        src[0] = 15;
        assert_eq!(shade_4x4(&src, 4), vec![0]);
        assert_eq!(shade_4x4(&vec![255u8; 64], 8), vec![255; 4]);
    }

    #[test]
    fn mosaic_placement() {
        let mut d = vec![0u8; 16];
        place(&mut d, 4, &[1, 2, 3, 4], 2, 2, 2);
        assert_eq!(d, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 0, 0, 3, 4]);
    }

    #[test]
    fn biome_index_flips_and_maps() {
        // 2×2: строка 0 — юг, строка 1 — север
        let r = biome_index(&["Grassland", "Desert", "Wetland", "AncientLand"], 2).unwrap();
        assert_eq!(r, [6, 7, 0, 2]);
        assert!(biome_index(&["Grassland"], 2).is_err());
        assert!(biome_index(&["Nope"], 1).is_err());
    }

    #[test]
    fn water_bits_land_in_the_right_cells() {
        let mut w = [0u64; 16];
        w[0] = 1; // слово 0, бит 0: юг-запад чанка
        w[1] = 1 << 33; // слово 1, бит 33: строка 2*1+1 = 3, столбец 1
        let m = water_mask(&[(41, w)]).unwrap(); // cz = 1, cx = 1
        let at = |south_row: usize, col: usize| m[(WORLD - 1 - south_row) * WORLD + col];
        assert_eq!(at(32, 32), 255);
        assert_eq!(at(32 + 3, 33), 255);
        assert_eq!(m.iter().filter(|&&v| v == 255).count(), 2);
        assert!(water_mask(&[(1600, [0; 16])]).is_err());
    }

    #[test]
    fn tile_parts_follow_the_rule() {
        assert_eq!(detail_part(0, 0), 7);
        assert_eq!(detail_part(1, 0), 9);
        assert_eq!(detail_part(0, 1), 27);
        assert_eq!(detail_part(9, 9), 205);
    }

    #[test]
    fn png_writers_roundtrip() {
        let g = png_gray16(&[0x0102, 0xFFFE, 3, 4], 2, 2).unwrap();
        let mut dec = png::Decoder::new(std::io::Cursor::new(g)).read_info().unwrap();
        let mut buf = vec![0u8; dec.output_buffer_size().unwrap()];
        let info = dec.next_frame(&mut buf).unwrap();
        assert_eq!((info.bit_depth, info.color_type), (png::BitDepth::Sixteen, png::ColorType::Grayscale));
        assert_eq!(&buf[..4], &[1, 2, 0xFF, 0xFE]);
        assert_eq!(red_as_rgb(&[9, 1, 2, 3, 8, 0, 0, 0]), [9, 9, 9, 8, 8, 8]);
        assert_eq!(rgba_to_rgb(&[1, 2, 3, 4]), [1, 2, 3]);
    }

    #[test]
    fn lists_have_unique_names() {
        let mut a: Vec<&str> = ICONS.to_vec();
        a.sort();
        a.dedup();
        assert_eq!(a.len(), 62);
        let mut m: Vec<&str> = MATERIALS.iter().map(|x| x.0).collect();
        m.sort();
        m.dedup();
        assert_eq!(m.len(), 30);
    }

    fn decode(path: &Path) -> (u32, u32, Vec<u8>) {
        let mut d = png::Decoder::new(std::io::Cursor::new(std::fs::read(path).unwrap())).read_info().unwrap();
        let mut buf = vec![0u8; d.output_buffer_size().unwrap()];
        let info = d.next_frame(&mut buf).unwrap();
        buf.truncate(info.buffer_size());
        // серый и RGB с равными каналами сравниваем как один канал
        if info.color_type == png::ColorType::Rgb {
            buf = buf.chunks_exact(3).map(|p| p[0]).collect();
        }
        (info.width, info.height, buf)
    }

    /// Слои из установленной игры против `данные-игры/ассеты-карта` (собран со сборки 26430625):
    /// значки, индекс биомов и 22 текстуры земли совпадают попиксельно, плиток высот не меньше 84.
    #[test]
    #[ignore = "нужна установленная игра и данные-игры/ассеты-карта"]
    fn installed_game_matches_reference_layers() {
        let game = Path::new(r"C:\Program Files (x86)\Steam\steamapps\common\Enshrouded");
        let reg = {
            let bytes = std::fs::read(game.join("enshrouded.exe")).unwrap();
            ens_reflect::load_registry(&bytes).unwrap()
        };
        let archive = Archive::open(game).unwrap();
        let out = std::env::temp_dir().join(format!("ens-map-layers-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        let report = build(&archive, &reg, &out, 8, &|_| {}).unwrap();
        assert_eq!((report.icons, report.detail_tiles, report.materials, report.water_chunks), (62, 100, 30, 1600));
        let reference = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../данные-игры/ассеты-карта");
        let same = |rel: &str| {
            let (a, b) = (decode(&reference.join(rel)), decode(&out.join(rel)));
            a.0 == b.0 && a.1 == b.1 && a.2 == b.2
        };
        for n in ICONS {
            assert!(same(&format!("icons/{n}.png")), "значок {n}");
        }
        assert!(same("world-biome-index-1280.png"));
        let tiles = (0..TILES).flat_map(|x| (0..TILES).map(move |r| (x, r))).filter(|(x, r)| same(&format!("detail-1m/{x}_{r}.png"))).count();
        assert!(tiles >= 84, "плиток совпало {tiles}");
        let mats = MATERIALS.iter().filter(|(f, _)| same(&format!("materials/{f}.png"))).count();
        assert_eq!(mats, 22);
        let _ = std::fs::remove_dir_all(&out);
    }
}
