// Профиль сборки игры: рабочие числа раскладок ECS для одной версии exe. Вшит в программу,
// выбирается строго по SHA-256 файла exe. Неизвестная сборка — профиля нет, всё выключено.
// Раздел `derive` — правила вывода чисел `ecs` из кода: тест по файлу exe сверяет их с профилем,
// а для незнакомой версии игры программа выводит по ним новый профиль (`adapt.rs`).
use serde_json::Value;

const PROFILES: &[&str] = &[include_str!("../../profiles/26430625.json"), include_str!("../../profiles/27054636.json"), include_str!("../../profiles/27063612.json"),
    include_str!("../../profiles/27093864.json"), include_str!("../../profiles/27234833.json"),
    include_str!("../../profiles/27410447.json"),
];
/// Максимум стопки по предметам (из выгрузки ItemInfo) — по сборке Steam.
#[cfg(any(not(feature = "external-data"), test))]
const STACKS: &[(u64, &str)] = &[
    (26430625, include_str!("../../profiles/26430625-stacks.json")),
    (27054636, include_str!("../../profiles/27054636-stacks.json")),
    (27063612, include_str!("../../profiles/27063612-stacks.json")),
    (27093864, include_str!("../../profiles/27093864-stacks.json")),
    (27234833, include_str!("../../profiles/27234833-stacks.json")),
    (27410447, include_str!("../../profiles/27410447-stacks.json")),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HashMapLayout {
    pub occupancy: u64,
    pub capacity: u64,
    pub keys: u64,
    pub values: u64,
    pub count: u64,
}

/// Компоненты телепорта (рефлексия 1314962, живая игра 02.12.2026): LastTransform 72 байта
/// (WorldTransform +0, скорость float3 +0x38), TeleportCount 16 байт (счётчик u8 +0).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeleportTypes {
    pub last_transform: TypeInfo,
    pub teleport_count: TypeInfo,
}

/// Время суток (синглтон `g38_daytime::Daytime`, 05.12): смещения от начала объекта. Блок синхронизации
/// подряд: время ECS (`sync`, i64), время мира (+8, i64), множитель (+16, f32), версия (+20, u32) —
/// пишется одним вызовом (24 байта). `settings` — настройки мира (длины дня и ночи) для самопроверки.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DaytimeLayout {
    pub name: String,
    pub sync: u64,
    pub day_start: u64,
    pub day_end: u64,
    pub day_length: u64,
    pub night_length: u64,
    pub clock: u64,
    pub settings: Option<GameSettingsLayout>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameSettingsLayout {
    pub name: String,
    pub day_length: u64,
    pub night_length: u64,
}

impl DaytimeLayout {
    /// Сколько байт читать с начала объекта, чтобы покрыть все поля.
    pub fn span(&self) -> u64 {
        [self.sync + 24, self.day_start + 8, self.day_end + 8, self.day_length + 8, self.night_length + 8, self.clock + 8].into_iter().max().unwrap_or(0)
    }
}

fn daytime_layout(e: &Value) -> Result<Option<DaytimeLayout>, String> {
    let Some(d) = e.get("daytime") else { return Ok(None) };
    let sync = n(d, "sync")?;
    // Блок синхронизации обязан идти подряд — иначе одной записью его не заменить.
    if (n(d, "gameTime")?, n(d, "scale")?, n(d, "version")?) != (sync + 8, sync + 16, sync + 20) {
        return Err("daytime: блок синхронизации не подряд (gameTime/scale/version)".into());
    }
    let l = DaytimeLayout {
        name: s(d, "singleton")?,
        sync,
        day_start: n(d, "dayStart")?,
        day_end: n(d, "dayEnd")?,
        day_length: n(d, "dayLength")?,
        night_length: n(d, "nightLength")?,
        clock: n(d, "clock")?,
        settings: match d.get("settings") {
            None => None,
            Some(g) => Some(GameSettingsLayout { name: s(g, "singleton")?, day_length: n(g, "dayLength")?, night_length: n(g, "nightLength")? }),
        },
    };
    let offs = [l.sync, l.day_start, l.day_end, l.day_length, l.night_length, l.clock];
    if offs.iter().any(|o| o % 8 != 0) || l.span() > 0x400 {
        return Err("daytime: смещения не выровнены или слишком далеко".into());
    }
    // поля не перекрываются с блоком синхронизации и друг с другом
    let mut r: Vec<(u64, u64)> = vec![(l.sync, 24), (l.day_start, 8), (l.day_end, 8), (l.day_length, 8), (l.night_length, 8), (l.clock, 8)];
    r.sort();
    if r.windows(2).any(|w| w[0].0 + w[0].1 > w[1].0) {
        return Err("daytime: поля перекрываются".into());
    }
    Ok(Some(l))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeInfo {
    pub name: String,
    pub hash: u32,
    pub size: u64,
}

/// Компонент-атрибут (`ecs::SInt32Attribute`): заголовок 8 байт, затем слоты `int32`.
/// Подписи слотов и номера `current`/`max` — по порядку ids из выгрузки; сверены с игрой 29.11.2026 (Э4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttrType {
    pub id: String,
    pub ty: TypeInfo,
    pub slots: Vec<String>,
    pub current: usize,
    pub max: usize,
    /// Живая самопроверка (только на новой версии игры): слоты Max_Base и Max_Adder, max = их сумма.
    pub max_sum: Option<(usize, usize)>,
}

/// Тип слотов атрибута в функции «держать слот».
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotKind {
    I32,
    U32,
    F32,
}

/// Что писать в слоты `write` (числа — в единицах слота).
#[derive(Clone, Debug, PartialEq)]
pub enum SlotTarget {
    /// Равно значению другого слота (Focus: текущее = максимум).
    Slot(usize),
    /// Постоянное число (планер: расход 0).
    Value(f64),
    /// Ввод пользователя в пределах; `max_slot` — ещё не выше значения этого слота (крит ≤ Max).
    Input { min: f64, max: f64, max_slot: Option<usize> },
    /// База × k (k — ввод в пределах); база — значение игры до нашей записи.
    Scale { min: f64, max: f64 },
    /// Разово: слот += k (ввод), не выше «слот `cap_slot` − 1» (без перехода уровня записью).
    Add { min: f64, max: f64, cap_slot: usize },
    /// Прирост слота × k (ввод), не выше «слот `cap_slot` − 1».
    GainScale { min: f64, max: f64, cap_slot: usize },
}

impl SlotTarget {
    /// Пределы ввода пользователя (None — функция без ввода).
    pub fn input_range(&self) -> Option<(f64, f64)> {
        match *self {
            SlotTarget::Input { min, max, .. } | SlotTarget::Scale { min, max } | SlotTarget::Add { min, max, .. } | SlotTarget::GainScale { min, max, .. } => Some((min, max)),
            SlotTarget::Slot(_) | SlotTarget::Value(_) => None,
        }
    }
    /// Слот, который только читается (не пишется).
    pub fn read_slot(&self) -> Option<usize> {
        match *self {
            SlotTarget::Slot(n) => Some(n),
            SlotTarget::Input { max_slot, .. } => max_slot,
            SlotTarget::Add { cap_slot, .. } | SlotTarget::GainScale { cap_slot, .. } => Some(cap_slot),
            SlotTarget::Value(_) | SlotTarget::Scale { .. } => None,
        }
    }
    /// Разовая запись (кнопка «Применить»), а не «держать».
    pub fn once(&self) -> bool {
        matches!(self, SlotTarget::Add { .. })
    }
}

/// Функция «держать слот» (раздел `reflection.slotHolds`): атрибут своего игрока, какие слоты писать и чем.
/// Слоты с Max/Base/Adder/Multiplier в имени писать нельзя — это проверяется при разборе профиля.
#[derive(Clone, Debug, PartialEq)]
pub struct SlotHold {
    pub id: String,
    pub ty: TypeInfo,
    pub kind: SlotKind,
    pub slots: Vec<String>,
    pub write: Vec<usize>,
    pub target: SlotTarget,
    /// Правдоподобные значения читаемых и записываемых слотов; вне — сомнение, не пишем.
    pub range: (f64, f64),
}

// Числа профиля конечны (NaN отклоняется при разборе) — сравнение рефлексивно.
impl Eq for SlotTarget {}
impl Eq for SlotHold {}

/// Инвентари своего игрока (часть 3): InventorySetup игрока → сущности-инвентари (`Inventory`, 8 ячеек
/// ItemStack по 12 байт: id u32, count u32, pide u32) → у предмета-сущности (pide) `Durability` (атрибут,
/// слоты i32: текущая, максимум). Сверено пробой `live_probe inv` 29.11.2026.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvLayout {
    pub setup: TypeInfo,
    pub inventory: TypeInfo,
    pub durability: TypeInfo,
    /// Категории ссылок InventorySetup, где держим прочность (2 — экипировка, 4 — сумка).
    pub durability_categories: Vec<u8>,
    /// Категории, где заполняем стопки (4 — сумка).
    pub stack_categories: Vec<u8>,
    /// itemId → максимум стопки (только > 1).
    pub max_stack: std::collections::BTreeMap<u32, u32>,
}

#[cfg(not(feature = "external-data"))]
fn stacks_text(steam_build: u64) -> Option<String> {
    STACKS.iter().find(|(b, _)| *b == steam_build).map(|x| x.1.to_string())
}

/// Таблицы стопок из кэша данных игры (выпуск «1.0»): сборка Steam → текст `<сборка>-stacks.json`.
#[cfg(feature = "external-data")]
static EXTERNAL_STACKS: std::sync::Mutex<Vec<(u64, String)>> = std::sync::Mutex::new(Vec::new());
static STACKS_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[cfg(feature = "external-data")]
fn stacks_text(steam_build: u64) -> Option<String> {
    let found = EXTERNAL_STACKS.lock().unwrap_or_else(|p| p.into_inner()).iter().find(|x| x.0 == steam_build).map(|x| x.1.clone());
    // Тесты — вшитые таблицы (в программу не попадают).
    #[cfg(test)]
    let found = found.or_else(|| STACKS.iter().find(|(b, _)| *b == steam_build).map(|x| x.1.to_string()));
    found
}

/// Задать таблицу стопок сборки (текст `<сборка>-stacks.json`). Проверяется разбором: плохая — отказ.
#[cfg(feature = "external-data")]
pub fn set_stacks(steam_build: u64, text: String) -> Result<(), String> {
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("таблица стопок: {e}"))?;
    if v.get("build").and_then(Value::as_u64) != Some(steam_build) || !v.get("maxStack").is_some_and(Value::is_object) {
        return Err("таблица стопок не от этой версии игры".into());
    }
    let mut all = EXTERNAL_STACKS.lock().unwrap_or_else(|p| p.into_inner());
    all.retain(|x| x.0 != steam_build);
    all.push((steam_build, text));
    STACKS_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    Ok(())
}

/// Номер набора таблиц стопок (меняется при `set_stacks`): профили, разобранные раньше, устарели.
pub fn stacks_generation() -> u64 {
    STACKS_GEN.load(std::sync::atomic::Ordering::SeqCst)
}

fn inventory_layout(refl: &Value, steam_build: u64) -> Result<Option<InvLayout>, String> {
    let Some(v) = refl.get("inventory") else { return Ok(None) };
    let ty = |k: &str, size: u64| -> Result<TypeInfo, String> {
        let t = plain_type(v.get(k).ok_or_else(|| format!("inventory.{k}: нет"))?, k)?;
        if t.size != size {
            return Err(format!("inventory.{k}: размер не {size}"));
        }
        Ok(t)
    };
    let cats = |k: &str| -> Result<Vec<u8>, String> {
        v.get(k)
            .and_then(|x| x.as_array())
            .ok_or_else(|| format!("inventory.{k}: нет"))?
            .iter()
            .map(|x| x.as_u64().filter(|&c| (1..=5).contains(&c)).map(|c| c as u8).ok_or_else(|| format!("inventory.{k}: категория 1…5")))
            .collect()
    };
    // Нет таблицы для этой сборки (новая версия игры) — стопки не трогаем: таблица пуста.
    let text = stacks_text(steam_build).unwrap_or_else(|| r#"{"maxStack":{}}"#.into());
    let st: Value = serde_json::from_str(&text).map_err(|e| format!("таблица стопок: {e}"))?;
    let max_stack = st
        .get("maxStack")
        .and_then(|x| x.as_object())
        .ok_or("таблица стопок: нет maxStack")?
        .iter()
        .map(|(k, x)| match (k.parse::<u32>(), x.as_u64()) {
            (Ok(id), Some(m)) if id != 0 && (2..=100_000).contains(&m) => Ok((id, m as u32)),
            _ => Err(format!("таблица стопок: плохая запись {k}")),
        })
        .collect::<Result<_, String>>()?;
    Ok(Some(InvLayout {
        setup: ty("setup", 84)?,
        inventory: ty("inventory", 96)?,
        durability: ty("durability", 16)?,
        durability_categories: cats("durabilityCategories")?,
        stack_categories: cats("stackCategories")?,
        max_stack,
    }))
}

/// Части имени слота, которые писать нельзя (пределы и листья формул игры).
pub const FORBIDDEN_SLOT_PARTS: &[&str] = &["Max", "Base", "Adder", "Multiplier"];

/// `ecs::NetworkPlayerAttributes`: поля `u16` и `f32` (имя, смещение).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetAttrs {
    pub ty: TypeInfo,
    pub u16_fields: Vec<(String, u64)>,
    pub f32_fields: Vec<(String, u64)>,
}

/// Рабочие числа (раздел `ecs`). Все смещения — от начала мира W, если не сказано иное.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EcsLayout {
    pub world_size: u64,
    /// Пары (где лежит, на что указывает) — оба смещения от W.
    pub self_pointers: Vec<(u64, u64)>,
    pub storage: u64,
    pub kind: u64,
    pub entity_map: u64,
    /// Смещения карт «хеш типа → индекс» внутри реестра типов, в порядке поиска.
    pub type_maps: Vec<u64>,
    pub hash_map: HashMapLayout,
    pub entity_id_mix: u32,
    pub singleton_array: u64,
    pub singleton_count: u64,
    pub singleton_stride: u64,
    pub singleton_hash: u64,
    pub singleton_ptr: u64,
    pub local_player_data: String,
    pub record_layout: u64,
    pub record_chunk: u64,
    pub record_index: u64,
    pub arch_offsets: u64,
    pub arch_strides: u64,
    pub local_player_entity_id: u64,
    pub player_id_mask: u64,
    pub current_transform: TypeInfo,
    pub player_state: TypeInfo,
    /// Состояние падения своего игрока (живая игра, не выгрузка): нет в профиле — функции нет.
    pub fall_damage: Option<TypeInfo>,
    /// Станции производства (`FactoryStation`, 104 байта) — «Моментальное производство» (18.12).
    /// Нет в профиле — функции нет.
    pub factory_station: Option<TypeInfo>,
    /// Рост растений (`DynamicGrowth`, 16 байт) — «Моментальный рост» (18.12). Нет в профиле — функции нет.
    pub dynamic_growth: Option<TypeInfo>,
    /// Рыбалка своего игрока (`ServerFishing`, 248 байт) — «Моментальный улов» (23.12). Нет в профиле — функции нет.
    pub server_fishing: Option<TypeInfo>,
    /// Телепорт по карте: LastTransform и TeleportCount своего игрока. Нет в профиле — функции нет.
    pub teleport: Option<TeleportTypes>,
    /// Время суток и скорость времени. Нет в профиле — функций нет.
    pub daytime: Option<DaytimeLayout>,
    pub attributes: Vec<AttrType>,
    /// Функции «держать слот» (часть 2 трейнера). Нет раздела — пусто.
    pub slot_holds: Vec<SlotHold>,
    /// Инвентари своего игрока (часть 3). Нет раздела — функций нет.
    pub inventory: Option<InvLayout>,
    pub network_attributes: NetAttrs,
    /// Профиль выведен из кода новой версии игры (`adapt`): размер компонента обязан совпасть с шагом
    /// в архетипе, число слотов в заголовке — с числом слотов профиля (иначе раскладка сменилась).
    pub exact_sizes: bool,
}

#[derive(Clone, Debug)]
pub struct Derive {
    pub field: String,
    pub sig: String,
    pub follow: Option<usize>,
    pub shape: Option<String>,
    pub at: usize,
    pub kind: String,
    pub add: Option<String>,
    pub sub: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Feature {
    pub id: String,
    pub kind: String,
    pub verified_in_game: bool,
}

#[derive(Clone, Debug)]
pub struct Profile {
    pub steam_build: u64,
    pub internal_build: u64,
    pub exe_sha256: String,
    pub time_date_stamp: u32,
    pub size_of_image: u32,
    pub ecs: EcsLayout,
    /// Сигнатуры: (имя, образец). Каждая должна встречаться в `.text` ровно один раз.
    pub sigs: Vec<(String, String)>,
    /// Образцы, которые проверяются только в одном месте (цель перехода), не по всему `.text`.
    pub shapes: Vec<(String, String)>,
    pub derive: Vec<Derive>,
    pub features: Vec<Feature>,
    /// Профиль выведен программой из кода новой версии игры (`adapt`), а не вшит.
    pub adapted: bool,
    /// Профиль из файла поддержки (номер файла), прошедший сверку с кодом exe.
    pub support: Option<u64>,
    /// Функции, выключенные файлом поддержки (недоступны на этой версии игры).
    pub off: std::collections::BTreeSet<String>,
    raw: Value,
}

/// Число из JSON: целое или строка `"0x…"` / десятичная.
pub fn num(v: &Value) -> Option<u64> {
    match v {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => {
            let s = s.trim();
            match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
                Some(h) => u64::from_str_radix(h, 16).ok(),
                None => s.parse().ok(),
            }
        }
        _ => None,
    }
}

/// Значение по пути `a.b.0.c` (числа — индексы массивов).
pub fn at_path<'a>(v: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(v, |cur, part| match part.parse::<usize>() {
        Ok(i) if cur.is_array() => cur.get(i),
        _ => cur.get(part),
    })
}

fn n(v: &Value, path: &str) -> Result<u64, String> {
    at_path(v, path).and_then(num).ok_or_else(|| format!("в профиле нет числа `{path}`"))
}
fn s(v: &Value, path: &str) -> Result<String, String> {
    at_path(v, path)
        .and_then(|x| x.as_str())
        .map(str::to_string)
        .ok_or_else(|| format!("в профиле нет строки `{path}`"))
}
fn type_info(e: &Value, key: &str) -> Result<TypeInfo, String> {
    Ok(TypeInfo {
        name: s(e, &format!("types.{key}.name"))?,
        hash: n(e, &format!("types.{key}.hash"))? as u32,
        size: n(e, &format!("types.{key}.size"))?,
    })
}

/// Необязательный тип `types.<key>` ровно заданного размера: нет в профиле — None.
fn sized_type(e: &Value, key: &str, size: u64) -> Result<Option<TypeInfo>, String> {
    if at_path(e, &format!("types.{key}")).is_none() {
        return Ok(None);
    }
    let t = type_info(e, key)?;
    if t.size != size {
        return Err(format!("types.{key}: размер не {size}"));
    }
    if crate::live::ecs::fnv1a32(t.name.as_bytes()) != t.hash {
        return Err(format!("types.{key}: хеш не от имени"));
    }
    Ok(Some(t))
}

fn plain_type(v: &Value, what: &str) -> Result<TypeInfo, String> {
    Ok(TypeInfo { name: s(v, "name").map_err(|e| format!("{what}: {e}"))?, hash: n(v, "hash")? as u32, size: n(v, "size")? })
}

/// Наибольший размер компонента-атрибута, которому верим.
const MAX_ATTR_SIZE: u64 = 256;

fn attributes(e: &Value) -> Result<Vec<AttrType>, String> {
    let list = e.get("attributes").and_then(|x| x.as_array()).ok_or("нет attributes")?;
    list.iter()
        .map(|a| {
            let id = s(a, "id")?;
            let ty = plain_type(a, &id)?;
            let slots: Vec<String> = a
                .get("slots")
                .and_then(|x| x.as_array())
                .ok_or_else(|| format!("{id}: нет slots"))?
                .iter()
                .map(|x| x.as_str().map(str::to_string).ok_or_else(|| format!("{id}: слот не строка")))
                .collect::<Result<_, _>>()?;
            let (current, max) = (n(a, "current")? as usize, n(a, "max")? as usize);
            // Заголовок 8 байт + 4 на слот — ровно размер компонента; current/max — внутри.
            if ty.size > MAX_ATTR_SIZE || ty.size != 8 + 4 * slots.len() as u64 || current >= slots.len() || max >= slots.len() {
                return Err(format!("{id}: размер, слоты или current/max не сходятся"));
            }
            // «Текущее» трейнер пишет — слот пределов и листьев формул (Max/Base/Adder/Multiplier) писать нельзя.
            if let Some(p) = FORBIDDEN_SLOT_PARTS.iter().find(|p| slots[current].contains(*p)) {
                return Err(format!("{id}: current указывает на запретный слот {} ({p})", slots[current]));
            }
            Ok(AttrType { id, ty, slots, current, max, max_sum: None })
        })
        .collect()
}

fn fnum(v: &Value, key: &str) -> Result<f64, String> {
    v.get(key).and_then(|x| x.as_f64()).filter(|x| x.is_finite()).ok_or_else(|| format!("нет числа `{key}`"))
}

fn slot_holds(e: &Value) -> Result<Vec<SlotHold>, String> {
    let Some(list) = e.get("slotHolds") else { return Ok(Vec::new()) };
    let list = list.as_array().ok_or("slotHolds не список")?;
    let holds = list.iter().map(slot_hold).collect::<Result<Vec<_>, String>>()?;
    for (i, h) in holds.iter().enumerate() {
        if holds[..i].iter().any(|x| x.id == h.id) {
            return Err(format!("slotHolds.{}: повтор id", h.id));
        }
    }
    Ok(holds)
}

fn slot_hold(a: &Value) -> Result<SlotHold, String> {
    let id = s(a, "id")?;
    let err = |m: &str| format!("slotHolds.{id}: {m}");
    let ty = plain_type(a, &id)?;
    let kind = match s(a, "type")?.as_str() {
        "i32" => SlotKind::I32,
        "u32" => SlotKind::U32,
        "f32" => SlotKind::F32,
        _ => return Err(err("тип не i32/u32/f32")),
    };
    let slots: Vec<String> = a
        .get("slots")
        .and_then(|x| x.as_array())
        .ok_or_else(|| err("нет slots"))?
        .iter()
        .map(|x| x.as_str().map(str::to_string).ok_or_else(|| err("слот не строка")))
        .collect::<Result<_, _>>()?;
    if ty.size > MAX_ATTR_SIZE || ty.size != 8 + 4 * slots.len() as u64 {
        return Err(err("размер и число слотов не сходятся"));
    }
    let write: Vec<usize> = a
        .get("write")
        .and_then(|x| x.as_array())
        .ok_or_else(|| err("нет write"))?
        .iter()
        .map(|x| num(x).map(|n| n as usize).filter(|&n| n < slots.len()).ok_or_else(|| err("слот write вне атрибута")))
        .collect::<Result<_, _>>()?;
    if write.is_empty() || (1..write.len()).any(|i| write[..i].contains(&write[i])) {
        return Err(err("write пуст или с повторами"));
    }
    for &w in &write {
        if let Some(p) = FORBIDDEN_SLOT_PARTS.iter().find(|p| slots[w].contains(*p)) {
            return Err(err(&format!("слот {} ({p}) писать нельзя", slots[w])));
        }
    }
    let t = a.get("target").ok_or_else(|| err("нет target"))?;
    let slot_in = |k: &str| -> Result<usize, String> {
        t.get(k).and_then(num).map(|n| n as usize).filter(|&n| n < slots.len()).ok_or_else(|| err(&format!("target.{k} вне атрибута")))
    };
    let target = if t.get("slot").is_some() {
        SlotTarget::Slot(slot_in("slot")?)
    } else if t.get("value").is_some() {
        SlotTarget::Value(fnum(t, "value").map_err(|m| err(&m))?)
    } else {
        let (min, max) = (fnum(t, "min").map_err(|m| err(&m))?, fnum(t, "max").map_err(|m| err(&m))?);
        if min > max {
            return Err(err("min > max"));
        }
        match s(t, "kind")?.as_str() {
            "input" => SlotTarget::Input { min, max, max_slot: if t.get("maxSlot").is_some() { Some(slot_in("maxSlot")?) } else { None } },
            "scale" => SlotTarget::Scale { min, max },
            "add" => SlotTarget::Add { min, max, cap_slot: slot_in("capSlot")? },
            "gainScale" => SlotTarget::GainScale { min, max, cap_slot: slot_in("capSlot")? },
            _ => return Err(err("неизвестный target.kind")),
        }
    };
    if target.read_slot().is_some_and(|r| write.contains(&r)) {
        return Err(err("читаемый слот совпадает с записываемым"));
    }
    let r = a.get("range").and_then(|x| x.as_array()).filter(|x| x.len() == 2).ok_or_else(|| err("нет range"))?;
    let range = (r[0].as_f64().ok_or_else(|| err("range"))?, r[1].as_f64().ok_or_else(|| err("range"))?);
    if !(range.0.is_finite() && range.1.is_finite() && range.0 < range.1) {
        return Err(err("range неправдоподобен"));
    }
    Ok(SlotHold { id, ty, kind, slots, write, target, range })
}

fn network_attributes(e: &Value) -> Result<NetAttrs, String> {
    let v = e.get("networkPlayerAttributes").ok_or("нет networkPlayerAttributes")?;
    let ty = plain_type(v, "networkPlayerAttributes")?;
    if ty.size > MAX_ATTR_SIZE {
        return Err("networkPlayerAttributes: размер больше допустимого".into());
    }
    let fields = |key: &str, width: u64| -> Result<Vec<(String, u64)>, String> {
        let Some(obj) = v.get(key).and_then(|x| x.as_object()) else { return Ok(Vec::new()) };
        obj.iter()
            .map(|(k, x)| match num(x) {
                Some(o) if o + width <= ty.size && o % width == 0 => Ok((k.clone(), o)),
                _ => Err(format!("networkPlayerAttributes.{key}.{k}: смещение вне компонента или не выровнено")),
            })
            .collect()
    };
    let u16_fields = fields("u16", 2)?;
    let f32_fields = fields("f32", 4)?;
    if u16_fields.is_empty() {
        return Err("networkPlayerAttributes: нет u16".into());
    }
    Ok(NetAttrs { ty, u16_fields, f32_fields })
}

fn sig_list(v: &Value, key: &str) -> Result<Vec<(String, String)>, String> {
    let Some(obj) = v.get(key).and_then(|x| x.as_object()) else { return Ok(Vec::new()) };
    obj.iter()
        .map(|(k, p)| Ok((k.clone(), p.as_str().ok_or_else(|| format!("сигнатура `{k}` не строка"))?.to_string())))
        .collect()
}

impl Profile {
    pub fn parse(text: &str) -> Result<Profile, String> {
        let raw: Value = serde_json::from_str(text).map_err(|e| format!("профиль: {e}"))?;
        let e = raw.get("ecs").ok_or("в профиле нет раздела ecs")?;
        // Раздел `reflection` — из выгрузки типов, не из кода exe (тест derive его не касается).
        let refl = raw.get("reflection").ok_or("в профиле нет раздела reflection")?;
        let sp = e.get("selfPointers").and_then(|x| x.as_array()).ok_or("нет selfPointers")?;
        let self_pointers = sp
            .iter()
            .map(|p| Ok((p.get(0).and_then(num).ok_or("selfPointers")?, p.get(1).and_then(num).ok_or("selfPointers")?)))
            .collect::<Result<Vec<_>, &str>>()?;
        if self_pointers.is_empty() {
            return Err("selfPointers пуст".into());
        }
        let type_maps = e
            .get("typeMapsInRegistry")
            .and_then(|x| x.as_array())
            .ok_or("нет typeMapsInRegistry")?
            .iter()
            .map(|x| num(x).ok_or("typeMapsInRegistry"))
            .collect::<Result<Vec<_>, _>>()?;
        let ecs = EcsLayout {
            world_size: n(e, "worldSize")?,
            self_pointers,
            storage: n(e, "storage")?,
            kind: n(e, "kind")?,
            entity_map: n(e, "entityMap")?,
            type_maps,
            hash_map: HashMapLayout {
                occupancy: n(e, "hashMap.occupancy")?,
                capacity: n(e, "hashMap.capacity")?,
                keys: n(e, "hashMap.keys")?,
                values: n(e, "hashMap.values")?,
                count: n(e, "hashMap.count")?,
            },
            entity_id_mix: n(e, "entityIdMix")? as u32,
            singleton_array: n(e, "singletons.array")?,
            singleton_count: n(e, "singletons.count")?,
            singleton_stride: n(e, "singletons.stride")?,
            singleton_hash: n(e, "singletons.hash")?,
            singleton_ptr: n(e, "singletons.ptr")?,
            local_player_data: s(e, "localPlayerData")?,
            record_layout: n(e, "entityRecord.layout")?,
            record_chunk: n(e, "entityRecord.chunk")?,
            record_index: n(e, "entityRecord.index")?,
            arch_offsets: n(e, "archetype.offsets")?,
            arch_strides: n(e, "archetype.strides")?,
            local_player_entity_id: n(e, "localPlayerEntityId")?,
            player_id_mask: n(e, "playerIdMask")?,
            current_transform: type_info(e, "currentTransform")?,
            player_state: type_info(e, "playerState")?,
            fall_damage: match at_path(e, "types.fallDamage") {
                None => None,
                Some(_) => {
                    let t = type_info(e, "fallDamage")?;
                    if t.size != 16 {
                        return Err("types.fallDamage: размер не 16".into());
                    }
                    Some(t)
                }
            },
            factory_station: sized_type(e, "factoryStation", 104)?,
            dynamic_growth: sized_type(e, "dynamicGrowth", 16)?,
            server_fishing: sized_type(e, "serverFishing", 248)?,
            teleport: match (at_path(e, "types.lastTransform"), at_path(e, "types.teleportCount")) {
                (None, None) => None,
                _ => {
                    let t = TeleportTypes { last_transform: type_info(e, "lastTransform")?, teleport_count: type_info(e, "teleportCount")? };
                    if (t.last_transform.size, t.teleport_count.size) != (72, 16) {
                        return Err("types.lastTransform/teleportCount: размеры не 72/16".into());
                    }
                    Some(t)
                }
            },
            daytime: daytime_layout(e)?,
            attributes: attributes(refl)?,
            slot_holds: slot_holds(refl)?,
            inventory: inventory_layout(refl, n(&raw, "build.steam")?)?,
            network_attributes: network_attributes(refl)?,
            exact_sizes: false,
        };
        let derive = raw
            .get("derive")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .map(|d| {
                        Ok(Derive {
                            field: s(d, "field")?,
                            sig: s(d, "sig")?,
                            follow: d.get("follow").and_then(num).map(|x| x as usize),
                            shape: d.get("shape").and_then(|x| x.as_str()).map(str::to_string),
                            at: n(d, "at")? as usize,
                            kind: s(d, "type")?,
                            add: d.get("add").and_then(|x| x.as_str()).map(str::to_string),
                            sub: d.get("sub").and_then(|x| x.as_str()).map(str::to_string),
                        })
                    })
                    .collect::<Result<Vec<_>, String>>()
            })
            .transpose()?
            .unwrap_or_default();
        let features = raw
            .get("features")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .map(|f| {
                        Ok(Feature {
                            id: s(f, "id")?,
                            kind: s(f, "kind")?,
                            verified_in_game: f.get("verifiedInGame").and_then(|x| x.as_bool()).unwrap_or(false),
                        })
                    })
                    .collect::<Result<Vec<_>, String>>()
            })
            .transpose()?
            .unwrap_or_default();
        Ok(Profile {
            steam_build: n(&raw, "build.steam")?,
            internal_build: n(&raw, "build.internal")?,
            exe_sha256: s(&raw, "build.exeSha256")?.to_ascii_lowercase(),
            time_date_stamp: n(&raw, "build.timeDateStamp")? as u32,
            size_of_image: n(&raw, "build.sizeOfImage")? as u32,
            ecs,
            sigs: sig_list(&raw, "sigs")?,
            shapes: sig_list(&raw, "shapes")?,
            derive,
            features,
            adapted: false,
            support: None,
            off: Default::default(),
            raw,
        })
    }

    /// Значение поля раздела `ecs` по пути (для сверки `derive`).
    pub fn ecs_value(&self, path: &str) -> Option<&Value> {
        at_path(self.raw.get("ecs")?, path)
    }

    /// Весь профиль как JSON.
    pub fn raw(&self) -> &Value {
        &self.raw
    }

    /// Весь раздел `ecs` как JSON.
    pub fn ecs_raw(&self) -> Option<&Value> {
        self.raw.get("ecs")
    }

    pub fn feature(&self, id: &str) -> Option<&Feature> {
        self.features.iter().find(|f| f.id == id)
    }
}

/// Все вшитые профили. Ошибка разбора — это ошибка сборки программы (ловится тестом).
pub fn all() -> Vec<Profile> {
    PROFILES.iter().filter_map(|t| Profile::parse(t).ok()).collect()
}

/// Профиль для exe с этим SHA-256. Нет совпадения — None (неизвестная сборка).
pub fn select(sha256: &str) -> Option<Profile> {
    let want = sha256.trim().to_ascii_lowercase();
    if want.len() != 64 {
        return None;
    }
    all().into_iter().find(|p| p.exe_sha256 == want)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "external-data")]
    #[test]
    fn external_stacks_checked_and_bump_generation() {
        let g0 = stacks_generation();
        assert!(set_stacks(1, r#"{"build":2,"maxStack":{}}"#.into()).is_err(), "чужая сборка");
        assert!(set_stacks(1, "не json".into()).is_err());
        set_stacks(1, r#"{"build":1,"maxStack":{"5":20}}"#.into()).unwrap();
        assert!(stacks_generation() > g0);
        assert!(stacks_text(1).unwrap().contains(r#""5":20"#));
    }

    const SHA: &str = "5d9ef2f140b8ed49e30dbee655841b89d08baec20f799a1817e171a18a850c77";

    #[test]
    fn embedded_profiles_parse() {
        for t in PROFILES {
            Profile::parse(t).unwrap();
        }
        assert_eq!(all().len(), PROFILES.len());
    }

    #[test]
    fn attribute_current_must_not_be_forbidden_slot() {
        let mut v: Value = serde_json::from_str(PROFILES[0]).unwrap();
        let a = &mut v["reflection"]["attributes"][0];
        let cur = a["current"].as_u64().unwrap() as usize;
        a["slots"][cur] = Value::String("BaseCurrent".into());
        let e = Profile::parse(&v.to_string()).unwrap_err();
        assert!(e.contains("запретный слот"), "{e}");
    }

    #[test]
    fn select_by_sha_only() {
        let p = select(SHA).unwrap();
        assert_eq!(p.steam_build, 26430625);
        assert_eq!(p.internal_build, 1287369);
        assert_eq!(select(&SHA.to_uppercase()).unwrap().steam_build, 26430625);
        assert!(select("").is_none());
        assert!(select(&SHA[..63]).is_none());
        assert!(select(&format!("{}0", &SHA[..63])).is_none());
    }

    #[test]
    fn numbers_match_architecture_spec() {
        let e = select(SHA).unwrap().ecs;
        assert_eq!(e.world_size, 0x15FD3C0);
        assert_eq!(e.self_pointers[0], (0xE179C0, 0x928));
        assert_eq!(e.self_pointers.len(), 5);
        assert_eq!(e.storage, 0xE179C0);
        assert_eq!(e.kind, 0xE179C8);
        assert_eq!(e.entity_map, 0xE17B08);
        assert_eq!((e.singleton_array, e.singleton_count, e.singleton_stride), (0x7462D0, 0x7462D8, 0xE8));
        assert_eq!((e.record_layout, e.record_chunk, e.record_index), (0x18, 0x20, 0x30));
        assert_eq!((e.arch_offsets, e.arch_strides), (0x84, 0xA84));
        assert_eq!(e.current_transform.hash, 0x027AC564);
    }

    #[test]
    fn features_are_reads_and_data_holds_only() {
        let p = select(SHA).unwrap();
        assert_eq!(p.features.len(), 23);
        // Каждой функции «держать» соответствует атрибут или «держать слот» профиля.
        for f in p.features.iter().filter(|f| f.kind == "hold") {
            let id = f.id.trim_start_matches("hold.");
            assert!(["fall", "durability", "stacks", "teleport"].contains(&id) || p.ecs.attributes.iter().any(|a| a.id == id) || p.ecs.slot_holds.iter().any(|a| a.id == id), "{}", f.id);
        }
        // Часть 2 проверена в игре 29.11.2026 (пользователь); фокус принят без проверки (решение пользователя 29.11).
        for h in &p.ecs.slot_holds {
            assert!(p.feature(&format!("hold.{}", h.id)).unwrap().verified_in_game, "{}", h.id);
        }
        // «Без урона от падения» — FallDamage своего игрока, проверено в игре 29.11.2026 (прыжки с высоты).
        let fd = p.ecs.fall_damage.as_ref().unwrap();
        assert_eq!((crate::live::ecs::fnv1a32(fd.name.as_bytes()), fd.size), (fd.hash, 16));
        assert!(p.feature("hold.fall").unwrap().verified_in_game);
        assert!(p.features.iter().all(|f| f.kind == "read" || (f.kind == "hold" && f.id.starts_with("hold."))));
        // «Бесконечная выносливость» проверена в игре 29.11.2026 (опыт Э5).
        assert!(p.feature("hold.stamina").unwrap().verified_in_game);
        // Этап 5 (29.11.2026): мана, кислород, Пелена, здоровье проверены; тепло — ещё нет (не было холода).
        for id in ["mana", "oxygen", "fogResistance", "health"] {
            assert!(p.feature(&format!("hold.{id}")).unwrap().verified_in_game, "{id}");
        }
        assert!(p.feature("hold.bodyHeat").unwrap().verified_in_game, "тепло проверено в холоде 29.11.2026");
        // Позиция проверена в живой игре на этапе 1 (29.11.2026, stage1-report.md).
        assert!(p.feature("position").unwrap().verified_in_game);
        // Показатели игрока (этап 3) сверены с экраном игры 29.11.2026 (опыт Э4).
        assert!(p.feature("attributes").unwrap().verified_in_game);
        // Никаких патчей кода в профиле.
        assert!(!PROFILES[0].contains("patched"));
    }

    #[test]
    fn attribute_types_match_reflection_names() {
        let e = select(SHA).unwrap().ecs;
        let ids: Vec<&str> = e.attributes.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["health", "mana", "stamina", "oxygen", "fogResistance", "bodyHeat"]);
        // Хеш типа = FNV-1a полного имени (как у CurrentTransform и PlayerState) — опечатку в профиле поймает.
        for a in &e.attributes {
            assert_eq!(crate::live::ecs::fnv1a32(a.ty.name.as_bytes()), a.ty.hash, "{}", a.id);
            assert_eq!(a.slots[0], a.ty.name.trim_start_matches("keen::ecs::"), "{}: слот 0 — само значение", a.id);
            assert!(a.slots[a.max].contains("Max"), "{}", a.id);
        }
        let n = &e.network_attributes;
        assert_eq!(crate::live::ecs::fnv1a32(n.ty.name.as_bytes()), n.ty.hash);
        assert_eq!(n.ty.size, 256);
        let off = |k: &str| n.u16_fields.iter().find(|(f, _)| f == k).map(|x| x.1);
        assert_eq!((off("health"), off("staminaMax"), off("oxygen")), (Some(0x84), Some(0x8E), Some(0xB2)));
        assert_eq!((off("experience"), off("meleeDamageMod")), (Some(0xA8), Some(0x60)));
        let f = |k: &str| n.f32_fields.iter().find(|(x, _)| x == k).map(|x| x.1);
        assert_eq!((f("critChance"), f("critChanceRanged")), (Some(0x4C), Some(0x58)));
    }

    #[test]
    fn bad_attribute_section_is_error() {
        let good = PROFILES[0];
        for (from, to) in [
            (r#""size": 40, "current": 0, "max": 7"#, r#""size": 44, "current": 0, "max": 7"#),
            (r#""current": 0, "max": 7"#, r#""current": 0, "max": 8"#),
            (r#""level": "0xB8""#, r#""level": "0xFF""#),
        ] {
            assert!(good.contains(from), "{from}");
            assert!(Profile::parse(&good.replacen(from, to, 1)).is_err(), "{to}");
        }
    }

    #[test]
    fn fall_damage_is_optional_and_checked() {
        let good = PROFILES[0];
        let line = r#""fallDamage": { "name": "keen::ecs::FallDamage", "hash": "0xEC76DB63", "size": 16 }"#;
        assert!(good.contains(line));
        // Старый профиль без fallDamage — разбирается, функции нет.
        let old = good.replacen(&format!(",
      {line}"), "", 1);
        assert_ne!(old, good);
        assert!(Profile::parse(&old).unwrap().ecs.fall_damage.is_none());
        // Размер не 16 — профиль отклоняется.
        assert!(Profile::parse(&good.replacen(line, &line.replace("16", "24"), 1)).is_err());
    }

    #[test]
    fn teleport_types_on_current_build_only() {
        // Телепорт есть с 27063612; хотфиксы 27093864 (03.12), 27234833 (09.12) и 27410447 (15.12) — те же числа.
        const WITH_TELEPORT: [u64; 4] = [27063612, 27093864, 27234833, 27410447];
        for build in WITH_TELEPORT {
            let cur = all().into_iter().find(|p| p.steam_build == build).unwrap();
            let t = cur.ecs.teleport.as_ref().expect("телепорт в профиле");
            for ty in [&t.last_transform, &t.teleport_count] {
                assert_eq!(crate::live::ecs::fnv1a32(ty.name.as_bytes()), ty.hash, "{}", ty.name);
            }
            assert_eq!((t.last_transform.size, t.teleport_count.size), (72, 16));
            // Телепорт по карте проверен пользователем в игре (02.12).
            assert!(cur.feature("hold.teleport").unwrap().verified_in_game, "проверено в игре 02.12");
        }
        // Старые сборки — без телепорта.
        assert!(all().iter().filter(|p| !WITH_TELEPORT.contains(&p.steam_build)).all(|p| p.ecs.teleport.is_none()));
        let bad = PROFILES[2].replacen(r#""size": 72"#, r#""size": 64"#, 1);
        assert!(Profile::parse(&bad).is_err());
    }

    #[test]
    fn numbers_and_paths() {
        assert_eq!(num(&Value::String("0x1F".into())), Some(31));
        assert_eq!(num(&Value::String("12".into())), Some(12));
        assert_eq!(num(&Value::Bool(true)), None);
        let v: Value = serde_json::from_str(r#"{"a":[["1","0x2"]],"b":{"c":3}}"#).unwrap();
        assert_eq!(at_path(&v, "a.0.1").and_then(num), Some(2));
        assert_eq!(at_path(&v, "b.c").and_then(num), Some(3));
        assert!(at_path(&v, "b.x").is_none());
    }

    #[test]
    fn broken_profile_is_error() {
        assert!(Profile::parse("{}").is_err());
        assert!(Profile::parse("not json").is_err());
    }
}
