// Высота земли по карте игры — для телепорта по карте (только расчёт, без чтения и записи игры).
// Источник: текстура карты `_map_shader_parameters_baseHeight` (1280×1280 клеток по 8 м, uint16,
// 1/16 м, строка 0 = север), выгружена `ens map-layers` со сборки 27063612 (игра 1314962) и сжата
// zstd как есть (`data/ground-1280.u16.zst`, little-endian). Сверка с игрой 02.12.2026: алтарь
// 3733.5/1462 — игра 842, карта 842.5.
// Это верх рельефа по карте: постройки игроков, пещеры и навесы в нём не видны.
#[cfg(not(feature = "external-data"))]
use std::sync::OnceLock;

/// Сторона мира, м.
pub const WORLD_M: f64 = 10240.0;
/// Клеток по стороне.
pub const CELLS: usize = 1280;
/// Метров в клетке.
pub const CELL_M: f64 = WORLD_M / CELLS as f64;
/// Ниже этой высоты по карте — «за краем суши» (плоское дно ≈ 9073…9098 / 16 м).
pub const VOID_M: f64 = 9450.0 / 16.0;

#[cfg(not(feature = "external-data"))]
static PACKED: &[u8] = include_bytes!("../../data/ground-1280.u16.zst");
#[cfg(not(feature = "external-data"))]
static GRID: OnceLock<Option<Vec<u16>>> = OnceLock::new();

/// Сырые u16 little-endian 1280×1280 → сетка; другой размер — None.
fn unpack(raw: &[u8]) -> Option<Vec<u16>> {
    (raw.len() == CELLS * CELLS * 2).then(|| raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect())
}

#[cfg(not(feature = "external-data"))]
fn grid() -> Option<&'static [u16]> {
    GRID.get_or_init(|| unpack(&zstd::decode_all(PACKED).ok()?)).as_deref()
}

/// Высоты из кэша данных игры (выпуск «1.0»): задаются при выборе кэша; до того — высот нет
/// (телепорт по карте недоступен).
#[cfg(feature = "external-data")]
static EXTERNAL: std::sync::RwLock<Option<&'static [u16]>> = std::sync::RwLock::new(None);

#[cfg(feature = "external-data")]
fn grid() -> Option<&'static [u16]> {
    // Тесты: вшитые высоты из папки данных крейта (в программу не попадают).
    #[cfg(test)]
    if EXTERNAL.read().unwrap_or_else(|p| p.into_inner()).is_none() {
        let _ = set_grid(&zstd::decode_all(&include_bytes!("../../data/ground-1280.u16.zst")[..]).unwrap_or_default());
    }
    *EXTERNAL.read().unwrap_or_else(|p| p.into_inner())
}

/// Забыть высоты (перед выбором другого кэша).
#[cfg(feature = "external-data")]
pub fn clear_grid() {
    *EXTERNAL.write().unwrap_or_else(|p| p.into_inner()) = None;
}

/// Задать высоты (сырые u16 little-endian, 1280×1280, строка 0 — север). Неверный размер — отказ.
/// Сетка живёт до конца программы (кэш выбирается раз-два за запуск).
#[cfg(feature = "external-data")]
pub fn set_grid(raw: &[u8]) -> Result<(), String> {
    let g = unpack(raw).ok_or("высоты земли: неверный размер")?;
    *EXTERNAL.write().unwrap_or_else(|p| p.into_inner()) = Some(Vec::leak(g));
    Ok(())
}

/// Высота клетки (столбец `u` — на восток, строка `v` — с севера), м.
fn cell(g: &[u16], u: usize, v: usize) -> f64 {
    g[v.min(CELLS - 1) * CELLS + u.min(CELLS - 1)] as f64 / 16.0
}

/// Земля в точке: высота по карте (плавно между клетками) и наибольшая высота в радиусе
/// `radius_cells` клеток вокруг. None — точка вне мира или данные не читаются.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    pub surface: f64,
    pub highest_near: f64,
}

pub fn ground_at(x: f64, z: f64, radius_cells: usize) -> Option<Ground> {
    if !(x.is_finite() && z.is_finite()) || !(0.0..WORLD_M).contains(&x) || !(0.0..WORLD_M).contains(&z) {
        return None;
    }
    let g = grid()?;
    // Центр клетки (u, v) — в ((u + 0.5)·8, WORLD − (v + 0.5)·8).
    let fu = (x / CELL_M - 0.5).clamp(0.0, (CELLS - 1) as f64);
    let fv = ((WORLD_M - z) / CELL_M - 0.5).clamp(0.0, (CELLS - 1) as f64);
    let (u, v) = (fu.floor() as usize, fv.floor() as usize);
    let (tu, tv) = (fu - u as f64, fv - v as f64);
    let (a, b, c, d) = (cell(g, u, v), cell(g, u + 1, v), cell(g, u, v + 1), cell(g, u + 1, v + 1));
    let surface = a + (b - a) * tu + (c - a) * tv + (a - b - c + d) * tu * tv;
    let r = radius_cells as isize;
    let mut highest_near = surface;
    for dv in -r..=r + 1 {
        for du in -r..=r + 1 {
            let (uu, vv) = (u as isize + du, v as isize + dv);
            if uu >= 0 && vv >= 0 && (uu as usize) < CELLS && (vv as usize) < CELLS {
                highest_near = highest_near.max(cell(g, uu as usize, vv as usize));
            }
        }
    }
    Some(Ground { surface, highest_near })
}

/// На суше ли точка (не за краем мира).
pub fn on_land(x: f64, z: f64) -> bool {
    ground_at(x, z, 0).is_some_and(|g| g.surface > VOID_M)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "external-data")]
    #[test]
    fn external_grid_size_checked() {
        assert!(set_grid(&[0u8; 10]).is_err());
    }

    #[test]
    fn data_unpacks_and_matches_game_samples() {
        let g = grid().expect("данные высот читаются");
        assert_eq!(g.len(), CELLS * CELLS);
        // Алтарь мира «442» и замеры пробы 29.11 (игра стояла на земле): разница ≤ 1.5 м.
        for (x, z, y) in [(3733.5, 1462.0, 842.0), (3727.9, 1454.25, 842.68), (3729.55, 1434.6, 843.17), (3737.5, 1461.19, 842.47)] {
            let gr = ground_at(x, z, 0).unwrap();
            assert!((gr.surface - y).abs() <= 1.5, "{x}/{z}: карта {} игра {y}", gr.surface);
            assert!(gr.highest_near >= gr.surface);
        }
    }

    #[test]
    fn outside_world_is_none() {
        for (x, z) in [(-1.0, 100.0), (100.0, -1.0), (10240.0, 5.0), (f64::NAN, 1.0), (5.0, f64::INFINITY)] {
            assert_eq!(ground_at(x, z, 1), None);
        }
        assert!(!on_land(-5.0, 5.0));
        assert!(on_land(3733.5, 1462.0));
    }

    #[test]
    fn neighbourhood_max_grows_with_radius() {
        let a = ground_at(5000.0, 5000.0, 0).unwrap();
        let b = ground_at(5000.0, 5000.0, 3).unwrap();
        assert!(b.highest_near >= a.highest_near);
        assert_eq!(a.surface, b.surface);
    }
}
