//! Сейв мира: сундуки в `entity_chunk00` и имя мира в `world_metadata`.
//!
//! Чтение: [`world_view`] — имя мира и сундуки. Поток сущностей в `entity_chunk00` не разобран,
//! поэтому сундук ищется по образцу, но с жёсткими проверками (см. [`read_chests`]); сундук, который
//! проверки не прошёл однозначно, показывается только для чтения или не показывается вовсе.
//!
//! Запись: [`apply_edits`] — правка количества и уровня предмета на месте (размер тела блока не
//! меняется), новое содержимое сундука целиком ([`WorldEdit::Chest`]: добавить, убрать, переложить,
//! изменить предметы; длина записи сундука меняется, всё после неё сдвигается) и переименование мира.
//!
//! Сдвиг: полей длины и смещений у сущностей `entity_chunk00` нет — игра сама пишет сундуки разной
//! длины подряд (7 сейвов сборки 27063612: 133–185 записей в тех же 36 сундуках, следующая сущность
//! начинается сразу за последней записью; начало потока и таблица GUID от длины не зависят). Длину
//! тела хранит только заголовок кадра, а его пересобирает [`repack`]. Результат — байты файла; на диск их пишет
//! [`crate::io::write_bytes`] (сверка отпечатка, бэкап, разбор записанного файла).
//!
//! Устройство записи сундука (по байтам сейвов, в игре не проверено):
//! `01 | u32 префаб | u8 рядов по 8 ячеек | u8 n | n × запись предмета` — запись та же, что в
//! сумке персонажа: `u8 слот | u32 id | u16 count | u8 flags | поля по flags`.
//!
//! Версии блоков: `entity_chunk00` 21 и 24, `world_metadata` 2 и 3 (24 и 3 пишет сборка игры
//! 27063612). Запись сундука и место имени мира в них одни и те же; отличаются байты перед
//! сундуком ([`anchor_ok`]) и хвост метаданных после имени ([`tail_ok`]). Другая версия — блок
//! не читается и не правится.

use crate::body::{check_item, read_item as read_record, write_known};
use crate::codec::{Codec, FrameMode};
use crate::container;
use crate::error::{Result, SaveError};
use crate::model::KnownItem;
use crate::wire::{get_u32, Cursor};
use std::collections::{HashMap, HashSet};

/// Блок сущностей мира.
pub const ENTITY_BLOCK: &str = "entity_chunk00";
/// Блок метаданных мира.
pub const META_BLOCK: &str = "world_metadata";
/// Тип и известные версии содержимого блоков (заголовок S2BH).
const ENTITY_KIND: (u8, &[u32]) = (3, &[ENTITY_V21, ENTITY_V24]);
const META_KIND: (u8, &[u32]) = (11, &[META_V2, META_V3]);
/// `entity_chunk00` до сборки 27063612.
pub const ENTITY_V21: u32 = 21;
/// `entity_chunk00` сборки 27063612: слово признаков сущности — 3 байта вместо 2.
pub const ENTITY_V24: u32 = 24;
const META_V2: u32 = 2;
/// `world_metadata` сборки 27063612: после имени 51 байт вместо 18.
const META_V3: u32 = 3;

/// Имя мира: `u32 длина` по смещению 57, байты UTF-8 с 61.
pub const NAME_LEN_AT: usize = 57;
/// `world_metadata`: уровень Пламени мира (u32) — прямо перед длиной имени. Сверено 14.12 по 60 сейвам мира:
/// растёт 1 → 6 с прохождением; у мира пользователя 2 — столько же показывает игра у алтаря («Пламя 2/3»).
pub const FLAME_AT: usize = NAME_LEN_AT - 4;
/// `miscellaneous`: 37 байт — 4 нуля, два u64, байт уровня Пламени, 16 байт id базы. Игра берёт уровень
/// отсюда (14.12: правка только `world_metadata` игра вернула при сохранении), в `world_metadata` — копия.
const MISC_BLOCK: &str = "miscellaneous";
const MISC_KIND: (u8, &[u32]) = (1, &[3]);
const MISC_LEN: usize = 37;
const MISC_FLAME_AT: usize = 20;
/// Уровни Пламени в игре: 1..=11 (10 ступеней Flame_Level_N_to_N+1).
pub const FLAME_MAX: u32 = 11;
/// Предел длины имени мира в байтах UTF-8 (в образцах 1–15; предел игры неизвестен — берём осторожно).
pub const NAME_MAX_BYTES: usize = 30;


// ---------------------------------------------------------------- справочник

/// Что нужно знать о предметах для разбора и проверок.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    items: HashMap<u32, ItemLimits>,
    /// Префаб сундука -> вместимость (ячеек).
    storage: HashMap<u32, u16>,
    /// Проверки по данным игры: краски — предметы категории `ColorPalette` (как в интерфейсе).
    rules: crate::rules::Rules,
}

#[derive(Clone, Copy, Debug, Default)]
struct ItemLimits {
    max_stack: u32,
    level_min: u32,
    level_max: u32,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ItemRow {
    id: u32,
    #[serde(default)]
    max_stack: u32,
    #[serde(default)]
    level_min: u32,
    #[serde(default)]
    level_max: u32,
    #[serde(default)]
    category: String,
}

/// Категория предметов-красок в справочнике (её же берёт интерфейс: `category === 'ColorPalette'`).
const PAINT_CATEGORY: &str = "ColorPalette";

impl Catalog {
    /// Справочник из `src/data/items.json` программы (массив `{id, debugName, maxStack, levelMin, levelMax}`).
    /// Сундуки и их вместимость — из таблицы сундуков игры [`STORAGE`].
    pub fn from_items_json(json: &str) -> Result<Catalog> {
        let rows: Vec<ItemRow> = serde_json::from_str(json).map_err(|e| SaveError::Json(e.to_string()))?;
        let mut cat = Catalog::default();
        for k in STORAGE {
            cat.storage.insert(k.item, k.slots);
        }
        let paints: Vec<u32> = rows.iter().filter(|r| r.category == PAINT_CATEGORY).map(|r| r.id).collect();
        for r in rows {
            cat.items.insert(r.id, ItemLimits { max_stack: r.max_stack, level_min: r.level_min, level_max: r.level_max });
        }
        cat.rules = crate::rules::Rules::with_paints(paints);
        Ok(cat)
    }

    /// Проверки по данным игры для сборки сейва (краски).
    pub fn rules(&self) -> &crate::rules::Rules {
        &self.rules
    }

    pub fn knows(&self, id: u32) -> bool {
        self.items.contains_key(&id)
    }

    /// Вместимость сундука по префабу; `None` — не сундук (или неизвестный вид).
    pub fn capacity(&self, prefab: u32) -> Option<u16> {
        self.storage.get(&prefab).copied()
    }

    pub fn max_stack(&self, id: u32) -> Option<u32> {
        self.items.get(&id).map(|l| l.max_stack)
    }

    /// Допустимые уровни предмета; `None` — уровня у предмета нет (levelMax = 0) или предмет неизвестен.
    pub fn level_range(&self, id: u32) -> Option<(u8, u8)> {
        let l = self.items.get(&id)?;
        if l.level_max == 0 {
            return None;
        }
        let hi = u8::try_from(l.level_max).unwrap_or(u8::MAX);
        let lo = u8::try_from(l.level_min.max(1)).unwrap_or(hi).min(hi);
        Some((lo, hi))
    }
}

// ---------------------------------------------------------------- сундуки игры

/// Сундук игры: предмет (он же префаб в записи сундука), шаблон сущности, число ячеек, следующий
/// сундук по цепочке «увеличить».
struct StorageKind {
    item: u32,
    /// GUID шаблона (`TemplateResource`), как пишет игра в именах файлов.
    template: &'static str,
    slots: u16,
    next: Option<u32>,
    /// Зачарованный вариант (обычный сундук -> магический того же размера); у магических и прочих нет.
    enchant: Option<u32>,
}

const BOX_24: u32 = 213_939_880;
const BOX_32: u32 = 3_642_338_342;
const BOX_40: u32 = 4_204_849_649;
const BOX_56: u32 = 2_834_235_854;
const MAGIC_24: u32 = 4_044_650_321;
const MAGIC_32: u32 = 2_463_706_463;
const MAGIC_40: u32 = 3_681_207_826;
const MAGIC_56: u32 = 4_157_937_420;
const MAGIC_72: u32 = 30_818_586;

/// Все сундуки игры (сборка 27063612; станции выдачи лута устроены иначе — их нет). Данные игры:
/// `ItemInfo/*.json` (`itemId`, `placedEntity`), `TemplateResource/<шаблон>` (`InventorySetup.genericSlotCount`,
/// `UpgradeStorage.increaseSizeConfig.upgradedEntityTemplate`). Ячеек — из шаблона, не из имени:
/// у `Prop_Storage_32_T2_Chest_Wood` их 24. Зачарование (Box -> Magic того же размера,
/// UpgradeStorage.enchantConfig.upgradedEntityTemplate) — поле enchant; сундук 16 (отключён в игре)
/// не улучшаем; деревянный и серебряный сундуки в игре не улучшаются.
const STORAGE: &[StorageKind] = &[
    // Prop_Storage_16_T0_Box_DISABLED
    StorageKind { item: 49_320_306, template: "669facd1-dc9a-41ab-8fa5-6b9f98c6a382", slots: 16, next: None, enchant: None },
    // Prop_Storage_24_T1_Box -> 32_T2_Box -> 40_T3_Box -> 56_T4_Box
    StorageKind { item: BOX_24, template: "65baa890-022a-454b-9cb7-b92cb8c06cd4", slots: 24, next: Some(BOX_32), enchant: Some(MAGIC_24) },
    StorageKind { item: BOX_32, template: "b0dd7d8a-1e69-4518-b52f-e94cfa769ebc", slots: 32, next: Some(BOX_40), enchant: Some(MAGIC_32) },
    StorageKind { item: BOX_40, template: "bdebd6a9-9e59-4c65-b056-ad0070db97dc", slots: 40, next: Some(BOX_56), enchant: Some(MAGIC_40) },
    StorageKind { item: BOX_56, template: "fae7a62e-bc70-4d64-b55a-8d222c152f3a", slots: 56, next: None, enchant: Some(MAGIC_56) },
    // Prop_Storage_24_T1_Box_Magic -> 32_T2_Box_Magic -> 40_T3_Magic -> 56_T4_Magic -> 72_T6_Magic
    StorageKind { item: MAGIC_24, template: "955ba32f-08ea-414d-bd98-ac75990aef04", slots: 24, next: Some(MAGIC_32), enchant: None },
    StorageKind { item: MAGIC_32, template: "35258d2b-393e-4d04-9392-bd990be5ae61", slots: 32, next: Some(MAGIC_40), enchant: None },
    StorageKind { item: MAGIC_40, template: "439225f1-191d-415c-a335-013419b202e7", slots: 40, next: Some(MAGIC_56), enchant: None },
    StorageKind { item: MAGIC_56, template: "bc9da485-1665-46fa-aa45-c40911719925", slots: 56, next: Some(MAGIC_72), enchant: None },
    StorageKind { item: MAGIC_72, template: "bc834cbd-58f1-494a-97fb-0dc0248eb738", slots: 72, next: None, enchant: None },
    // Prop_Storage_32_T2_Chest_Wood (24 ячейки), Prop_Storage_40_T5_Chest_Silver
    StorageKind { item: 1_302_084_846, template: "d47db835-fe54-44fd-b5b3-d6c340673c41", slots: 24, next: None, enchant: None },
    StorageKind { item: 1_788_793_277, template: "0c667e7e-0fbd-4cb9-b58d-c3a20df7eaec", slots: 40, next: None, enchant: None },
];

fn storage_kind(item: u32) -> Option<&'static StorageKind> {
    STORAGE.iter().find(|k| k.item == item)
}

/// Сундуки, в которые улучшается `item`, по порядку цепочки.
fn upgrade_chain(item: u32) -> Vec<&'static StorageKind> {
    let mut out: Vec<&'static StorageKind> = Vec::new();
    let mut at = storage_kind(item).and_then(|k| k.next);
    while let Some(id) = at {
        let Some(k) = storage_kind(id) else { break };
        if out.iter().any(|x| x.item == k.item) {
            break;
        }
        out.push(k);
        at = k.next;
    }
    out
}

/// Цель зачарования item, если есть.
fn enchant_target(item: u32) -> Option<&'static StorageKind> {
    storage_kind(storage_kind(item)?.enchant?)
}

/// Куда можно перевести item одной правкой: цепочка улучшений, зачарованный вариант и цепочка улучшений
/// зачарованного.
fn upgrade_targets(item: u32) -> Vec<&'static StorageKind> {
    let mut out = upgrade_chain(item);
    if let Some(m) = enchant_target(item) {
        out.push(m);
        out.extend(upgrade_chain(m.item));
    }
    out
}

/// GUID шаблона в байтах, как он лежит в таблице шаблонов `entity_chunk00` (первые три поля — младшим
/// байтом вперёд).
fn guid_bytes(g: &str) -> Option<[u8; 16]> {
    let hex: String = g.chars().filter(|&c| c != '-').collect();
    if hex.len() != 32 {
        return None;
    }
    let mut b = [0u8; 16];
    for (i, x) in b.iter_mut().enumerate() {
        *x = u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    b[0..4].reverse();
    b[4..6].reverse();
    b[6..8].reverse();
    Some(b)
}

/// Шаблон сущности `item` в байтах таблицы.
fn template_of(item: u32) -> Option<[u8; 16]> {
    guid_bytes(storage_kind(item)?.template)
}

// ---------------------------------------------------------------- модель для показа

/// Предмет в сундуке.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChestItem {
    pub slot: u8,
    pub id: u32,
    pub count: u16,
    pub flags: u8,
    /// Уровень (есть при `flags & 1`).
    pub level: Option<u8>,
    /// Смещение записи в распакованном теле блока (байт слота).
    #[serde(skip)]
    pub at: usize,
    /// Запись целиком (все поля по флагам) — та же модель, что у предметов персонажа.
    pub item: KnownItem,
}

impl ChestItem {
    fn count_at(&self) -> usize {
        self.at + 5
    }
    fn level_at(&self) -> Option<usize> {
        self.level.map(|_| self.at + 8)
    }
}

/// Сундук мира.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Chest {
    /// Смещение префаба в распакованном теле `entity_chunk00` — адрес сундука для правки.
    pub at: usize,
    pub prefab: u32,
    pub capacity: u16,
    pub items: Vec<ChestItem>,
    /// Конец записи сундука (смещение после последнего предмета).
    #[serde(skip)]
    pub end: usize,
    /// Ключ названия, которое игрок дал сундуку в игре (строка в блоке `custom_strings`); `None` — без названия.
    #[serde(skip)]
    pub name_key: Option<[u8; 8]>,
    /// Название сундука из `custom_strings`; `None` — названия нет или оно не нашлось.
    pub name: Option<String>,
    /// Причина «только чтение»; `None` — сундук найден однозначно, правка на месте разрешена.
    pub read_only: Option<String>,
    /// Во что сундук можно улучшить, по порядку цепочки; пусто — не улучшается (последний в цепочке,
    /// только чтение, блок не той версии или номер шаблона перед записью не сходится).
    pub upgrades: Vec<ChestUpgrade>,
    /// Зачарованный вариант (магический сундук того же размера) со своей цепочкой улучшений; None —
    /// не зачаровывается (в том числе когда пусто upgrades по причинам «только чтение» и т.п.).
    pub enchant: Option<ChestEnchant>,
}

/// Зачарованный вариант сундука.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChestEnchant {
    pub prefab: u32,
    pub capacity: u16,
    /// Улучшения магического сундука (после зачарования).
    pub upgrades: Vec<ChestUpgrade>,
}

/// Следующий сундук цепочки «увеличить».
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChestUpgrade {
    pub prefab: u32,
    pub capacity: u16,
}

impl Chest {
    /// Начало записи сундука (байт признаков `01`/`09` перед префабом).
    fn start(&self) -> usize {
        self.at - 1
    }
    /// Байт рядов: сразу за префабом, у сундука с названием — за префабом и ключом названия.
    fn rows_at(&self) -> usize {
        self.at + 4 + if self.name_key.is_some() { NAME_KEY_LEN } else { 0 }
    }
    /// Байт `n` (число записей предметов).
    fn n_at(&self) -> usize {
        self.rows_at() + 1
    }
    fn overlaps(&self, other: &Chest) -> bool {
        self.start() < other.end && other.start() < self.end
    }
    /// `other` — это запись предмета внутри `self` (предмет-сундук в ячейке 1: байт слота 01,
    /// затем id сундука), а не отдельный сундук.
    fn explains(&self, other: &Chest) -> bool {
        other.items.is_empty() && other.end <= self.end && self.items.iter().any(|it| it.at == other.start() && it.id == other.prefab)
    }
}

/// Что показать о мире.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldView {
    /// Имя мира; `None` — блок метаданных не того вида.
    pub name: Option<String>,
    pub chests: Vec<Chest>,
    /// Почему сундуки не прочитаны (блок не распаковался); `None` — прочитаны.
    pub problem: Option<String>,
    /// Сколько мест похожи на начало сундука, но записи в них не разобрались (незнакомая вещь
    /// после патча или мода, порча байт). Такие сундуки не показываются и не меняются.
    pub unread: usize,
}

// ---------------------------------------------------------------- разбор сундуков

/// Одна запись предмета с позиции `p`: запись и позиция за ней. Разбор — тот же, что у записей
/// персонажа (неизвестные биты `flags` — не запись); слот меньше вместимости, id известен.
fn read_item(b: &[u8], p: usize, capacity: u16, cat: &Catalog) -> Option<(ChestItem, usize)> {
    let rest = b.get(p..)?;
    let mut c = Cursor::new(rest);
    let item = read_record(&mut c).ok()?;
    let q = p + (rest.len() - c.left());
    if u16::from(item.slot) >= capacity || !cat.knows(item.id) {
        return None;
    }
    Some((ChestItem { slot: item.slot, id: item.id, count: item.count, flags: rest[7], level: item.level, at: p, item }, q))
}

/// Байт признаков перед префабом: `01` — сундук без названия, `09` — с названием (бит 3; за префабом
/// стоит `u64` ключ строки в `custom_strings`). Сверено 18.12 по двум сундукам, названным в игре
/// (сборка 27410447, `сейвы-копии/песочница/сундуки-с-названием-2026-12-18`).
const CHEST_PLAIN: u8 = 0x01;
const CHEST_NAMED: u8 = 0x09;
const NAME_KEY_LEN: usize = 8;

/// Вместимость сундука по его записи: байт рядов × 8. Префаб обязан быть сундуком из таблицы
/// [`STORAGE`]; если размер не как в таблице (сундук увеличен модом), дополнительно обязательна
/// привязка [`anchor_ok`] — байты перед записью, как у всех сундуков образцов. Так случайное
/// совпадение байт внутри другой сущности не принимается за сундук «другого размера».
fn capacity_at(b: &[u8], o: usize, rows: usize, cat: &Catalog, version: u32) -> Option<u16> {
    let usual = cat.capacity(get_u32(b, o))?;
    let rows = *b.get(rows)?;
    if rows == 0 {
        return None;
    }
    let capacity = u16::from(rows) * 8;
    (capacity == usual || anchor_ok(b, o, version)).then_some(capacity)
}

/// Сундук с префабом на позиции `o`, если всё сходится:
/// байт перед префабом `01` или `09` (тогда за префабом 8 байт ключа названия); префаб — известный сундук;
/// вместимость — байт рядов × 8 ([`capacity_at`]: размер не как в таблице — только при привязке как у сундуков);
/// `n` не больше вместимости; каждая запись разбирается, id предмета известен, флаги известны;
/// слоты строго по возрастанию и меньше вместимости.
fn chest_at(b: &[u8], o: usize, cat: &Catalog, version: u32) -> Option<Chest> {
    let named = match o.checked_sub(1).map(|i| b[i]) {
        Some(CHEST_PLAIN) => false,
        Some(CHEST_NAMED) => true,
        _ => return None,
    };
    let rows = o + 4 + if named { NAME_KEY_LEN } else { 0 };
    if rows + 2 > b.len() {
        return None;
    }
    let prefab = get_u32(b, o);
    let capacity = capacity_at(b, o, rows, cat, version)?;
    let name_key: Option<[u8; 8]> = if named { Some(b[o + 4..rows].try_into().ok()?) } else { None };
    let n = b[rows + 1];
    if u16::from(n) > capacity {
        return None;
    }
    let mut p = rows + 2;
    let mut items = Vec::with_capacity(n as usize);
    for _ in 0..n {
        let (it, q) = read_item(b, p, capacity, cat)?;
        if items.last().is_some_and(|prev: &ChestItem| prev.slot >= it.slot) {
            return None;
        }
        items.push(it);
        p = q;
    }
    Some(Chest { at: o, prefab, capacity, items, end: p, name_key, name: None, read_only: None, upgrades: vec![], enchant: None })
}

/// Начало сундука на позиции `o` сходится (байт признаков, известный сундук, байт рядов, `n` не больше
/// вместимости, привязка как у сундуков) — без разбора записей.
fn chest_head_at(b: &[u8], o: usize, cat: &Catalog, version: u32) -> bool {
    let named = match o.checked_sub(1).map(|i| b[i]) {
        Some(CHEST_PLAIN) => false,
        Some(CHEST_NAMED) => true,
        _ => return false,
    };
    let rows = o + 4 + if named { NAME_KEY_LEN } else { 0 };
    if rows + 2 > b.len() {
        return false;
    }
    let Some(capacity) = capacity_at(b, o, rows, cat, version) else { return false };
    u16::from(b[rows + 1]) <= capacity && anchor_ok(b, o, version)
}

/// Сколько мест похожи на сундук ([`chest_head_at`]), но не прочитаны [`chest_at`] и не лежат внутри
/// прочитанного сундука.
fn unread_chests(b: &[u8], cat: &Catalog, version: u32, found: &[Chest]) -> usize {
    if !ENTITY_KIND.1.contains(&version) {
        return 0;
    }
    let Some(from) = entities_start(b) else { return 0 };
    (from.max(1)..b.len().saturating_sub(5))
        .filter(|&o| chest_head_at(b, o, cat, version))
        .filter(|&o| !found.iter().any(|c| c.start() <= o && o < c.end))
        .filter(|&o| chest_at(b, o, cat, version).is_none())
        .count()
}

/// Начало потока сущностей: `u16 N`, затем N GUID по 16 байт.
fn entities_start(b: &[u8]) -> Option<usize> {
    let n = u16::from_le_bytes([*b.first()?, *b.get(1)?]) as usize;
    let start = 2 + 16 * n;
    (start <= b.len()).then_some(start)
}

/// Сундуки распакованного тела `entity_chunk00` версии 21 (см. [`read_chests_of`]).
pub fn read_chests(b: &[u8], cat: &Catalog) -> Vec<Chest> {
    read_chests_of(b, cat, ENTITY_V21)
}

/// Сундуки распакованного тела `entity_chunk00` версии `version` (21 или 24; для другой — пусто).
///
/// Все позиции после таблицы GUID проверяются образцом [`chest_at`]. Совпадение, которое целиком
/// лежит внутри другого сундука ровно на месте его записи предмета с тем же id (предмет-сундук в
/// ячейке 1), — это не сундук, а предмет, и отбрасывается. Любое другое пересечение двух совпадений
/// делает оба «только для чтения»: какое из них настоящее, по байтам не решить.
pub fn read_chests_of(b: &[u8], cat: &Catalog, version: u32) -> Vec<Chest> {
    if !ENTITY_KIND.1.contains(&version) {
        return vec![];
    }
    let Some(from) = entities_start(b) else { return vec![] };
    let mut found: Vec<Chest> = (from.max(1)..b.len().saturating_sub(5)).filter_map(|o| chest_at(b, o, cat, version)).collect();
    let explained: HashSet<usize> = found
        .iter()
        .flat_map(|outer| found.iter().filter(move |inner| outer.explains(inner)).map(|inner| inner.at))
        .collect();
    found.retain(|c| !explained.contains(&c.at));
    let clash: HashSet<usize> = found
        .iter()
        .enumerate()
        .flat_map(|(i, a)| found[i + 1..].iter().filter(move |c| a.overlaps(c)).flat_map(move |c| [a.at, c.at]))
        .collect();
    for c in &mut found {
        if clash.contains(&c.at) {
            c.read_only = Some("chest-overlap".into());
        } else if !anchor_ok(b, c.at, version) || (version == ENTITY_V21 && c.name_key.is_some()) {
            // сундук с названием видели только в версии 24
            c.read_only = Some("chest-odd".into());
        } else if c.items.iter().any(|i| u32::from(i.count) > cat.max_stack(i.id).unwrap_or(0).max(1)) {
            c.read_only = Some("chest-big-stack".into());
        }
        // сундук другого размера (мод): таблица о нём ничего не знает — «увеличить» и «зачаровать» не предлагаются
        if c.read_only.is_none() && version == ENTITY_V24 && template_ok(b, c.at, c.prefab) && usual_size(c) {
            let up = |v: Vec<&StorageKind>| v.iter().map(|k| ChestUpgrade { prefab: k.item, capacity: k.slots }).collect::<Vec<_>>();
            c.upgrades = up(upgrade_chain(c.prefab));
            c.enchant = enchant_target(c.prefab).map(|m| ChestEnchant { prefab: m.item, capacity: m.slots, upgrades: up(upgrade_chain(m.item)) });
        }
    }
    found
}

/// Размер сундука как в таблице [`STORAGE`] (не увеличен модом).
fn usual_size(c: &Chest) -> bool {
    storage_kind(c.prefab).is_some_and(|k| k.slots == c.capacity)
}

/// Таблица шаблонов в начале тела: `u16 N`, затем N GUID по 16 байт.
fn templates(b: &[u8]) -> Option<Vec<[u8; 16]>> {
    let n = usize::from(u16::from_le_bytes([*b.first()?, *b.get(1)?]));
    (0..n).map(|i| b.get(2 + 16 * i..18 + 16 * i)?.try_into().ok()).collect()
}

/// Номер шаблона сущности сундука (версия 24): `u16` перед байтом `01` записи сундука.
fn template_index(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(at.checked_sub(3)?)?, *b.get(at - 2)?]))
}

/// Номер шаблона перед сундуком указывает в таблице на шаблон его префаба (так у всех 270 сундуков
/// образцов сборки 27063612 — мир «SR», 7 файлов, и мир «442» до и после улучшения в игре).
fn template_ok(b: &[u8], at: usize, prefab: u32) -> bool {
    let (Some(table), Some(i), Some(want)) = (templates(b), template_index(b, at), template_of(prefab)) else { return false };
    table.get(usize::from(i)) == Some(&want)
}

/// Байты перед `01 | префаб` у всех сундуков образцов. Смысл не известен; другой вид — сундук
/// только для чтения.
///
/// - версия 21 (74 из 74, два мира): `[40|C0] 80 | [00|01] 00`;
/// - версия 24: `[40|60|C0] 00 20 | [00|01] 00` — слово перед чертой выросло с 2 до 3 байт
///   (`80` -> `00 20`). Мир «SR» (7 файлов): `40` у 252 из 252; мир «442», созданный после патча
///   (`локальные-27063612-1202-1720`): `C0` у 5 и `60` у 4 из 9. Первый байт — признаки сущности;
///   другие его значения у сундуков не встречались — такой сундук только для чтения.
///
/// Два байта после черты (`at-3`, `at-2`) — `u16` номер шаблона сущности в таблице шаблонов в начале
/// тела ([`template_ok`]); при улучшении сундука игра дописывает новый шаблон в таблицу и меняет номер
/// (`сейвы-копии/песочница/сундуки-улучшения-1202-1821`). Для разбора значение не проверяем.
fn anchor_ok(b: &[u8], at: usize, version: u32) -> bool {
    match version {
        ENTITY_V21 => at >= 5 && matches!(b[at - 5], 0x40 | 0xC0) && b[at - 4] == 0x80 && matches!(b[at - 3], 0 | 1) && b[at - 2] == 0,
        ENTITY_V24 => at >= 6 && matches!(b[at - 6], 0x40 | 0x60 | 0xC0) && b[at - 5] == 0x00 && b[at - 4] == 0x20,
        _ => false,
    }
}

// ---------------------------------------------------------------- блоки файла

/// Сырой блок по имени: ровно один такой блок, заголовок нужного вида. Отдаёт номер блока,
/// его байты и версию содержимого.
fn find_block<'a>(layout: &container::Layout<'a>, name: &str, kind: (u8, &[u32])) -> Result<(usize, &'a [u8], u32)> {
    let mut hits = layout.blocks.iter().enumerate().filter(|(_, (n, _))| n == name);
    let (i, (_, raw)) = hits.next().ok_or_else(|| block_err(name, "блока нет в файле"))?;
    if hits.next().is_some() {
        return Err(block_err(name, "блок встречается в файле больше одного раза"));
    }
    let head = raw.get(..crate::body::HEAD_LEN).ok_or_else(|| block_err(name, "блок короче заголовка"))?;
    let version = get_u32(head, 10);
    if crate::body::packed_flag(head).is_none() || head[8] != kind.0 {
        return Err(block_err(name, "заголовок блока не того вида, который описан"));
    }
    if !kind.1.contains(&version) {
        return Err(block_err(name, format!("версия блока {version} не описана (известны {:?})", kind.1)));
    }
    Ok((i, raw, version))
}

fn block_err(block: &str, reason: impl Into<String>) -> SaveError {
    SaveError::Block { block: block.into(), reason: reason.into() }
}

pub(crate) fn unpack(raw: &[u8], codec: &dyn Codec) -> Result<Vec<u8>> {
    let (head, data) = raw.split_at(crate::body::HEAD_LEN);
    match crate::body::packed_flag(head) {
        Some(true) => codec.decompress(data),
        _ => Ok(data.to_vec()),
    }
}

/// Тело блока собрать обратно: заголовок исходного блока, сжатие как у исходного кадра.
pub(crate) fn repack(raw: &[u8], data: &[u8], codec: &dyn Codec, name: &str) -> Result<Vec<u8>> {
    let (head, old) = raw.split_at(crate::body::HEAD_LEN);
    let mut out = head.to_vec();
    if crate::body::packed_flag(head) == Some(true) {
        let frame = codec.compress(data, FrameMode::of_frame(old))?;
        if FrameMode::of_frame(&frame) != FrameMode::of_frame(old) {
            return Err(block_err(name, "кадр zstd другого вида, чем у исходного блока"));
        }
        if codec.decompress(&frame)? != data {
            return Err(block_err(name, "сжатое тело распаковывается в другие байты"));
        }
        out.extend_from_slice(&frame);
    } else {
        out.extend_from_slice(data);
    }
    Ok(out)
}

/// Имя мира из тела `world_metadata`: имя и конец имени.
fn read_name(meta: &[u8]) -> Option<(String, usize)> {
    let len = get_u32(meta.get(NAME_LEN_AT..NAME_LEN_AT + 4)?, 0) as usize;
    let from = NAME_LEN_AT + 4;
    let bytes = meta.get(from..from.checked_add(len)?)?;
    Some((String::from_utf8(bytes.to_vec()).ok()?, from + len))
}

/// Хвост `world_metadata` после имени — того вида, что в образцах (иначе имя не меняем):
/// версия 2 — 18 байт (берём с запасом 9..=32); версия 3 — ровно 51 байт: 8 меняющихся, 1 байт,
/// 40 байт `FF`, 2 байта.
fn tail_ok(version: u32, tail: &[u8]) -> bool {
    match version {
        META_V2 => (9..=32).contains(&tail.len()),
        META_V3 => tail.len() == 51 && tail[9..49].iter().all(|&x| x == 0xFF),
        _ => false,
    }
}

/// Имя мира и сундуки из байт файла мира. Ошибка — только если испорчен сам контейнер.
pub fn world_view(file: &[u8], cat: &Catalog, codec: &dyn Codec) -> Result<WorldView> {
    let layout = container::read(file)?;
    let name = find_block(&layout, META_BLOCK, META_KIND)
        .and_then(|(_, raw, _)| unpack(raw, codec))
        .ok()
        .and_then(|m| read_name(&m))
        .map(|(n, _)| n);
    // Мира без блока сущностей (только что созданный мир, часть бэкапов) — это мир без построек и
    // сундуков, а не испорченный файл.
    let has_entities = layout.blocks.iter().any(|(n, _)| n == ENTITY_BLOCK);
    let (mut chests, problem, unread) = match find_block(&layout, ENTITY_BLOCK, ENTITY_KIND).and_then(|(_, raw, v)| Ok((unpack(raw, codec)?, v))) {
        Ok((b, v)) => {
            let chests = read_chests_of(&b, cat, v);
            let unread = unread_chests(&b, cat, v, &chests);
            (chests, None, unread)
        }
        Err(_) if !has_entities => (vec![], None, 0),
        Err(e) => (vec![], Some(format!("world-unreadable|{e}")), 0),
    };
    if chests.iter().any(|c| c.name_key.is_some()) {
        let names = find_block(&layout, STRINGS_BLOCK, STRINGS_KIND)
            .and_then(|(_, raw, _)| unpack(raw, codec))
            .ok()
            .and_then(|b| read_strings(&b))
            .unwrap_or_default();
        for c in &mut chests {
            c.name = c.name_key.and_then(|k| names.get(&k).cloned());
        }
    }
    Ok(WorldView { name, chests, problem, unread })
}

/// Строки, которые игрок ввёл в игре (названия сундуков, дверей): `u32 n`, затем n × (`u64 ключ`,
/// `u32 длина`, байты UTF-8). Сущность ссылается на строку ключом.
const STRINGS_BLOCK: &str = "custom_strings";
const STRINGS_KIND: (u8, &[u32]) = (4, &[2]);

/// Ключ → строка из тела `custom_strings`; `None` — тело не того вида (тогда названий нет вовсе).
fn read_strings(b: &[u8]) -> Option<HashMap<[u8; 8], String>> {
    let n = usize::try_from(get_u32(b.get(..4)?, 0)).ok()?;
    let mut p = 4;
    let mut out = HashMap::new();
    for _ in 0..n {
        let key: [u8; 8] = b.get(p..p + 8)?.try_into().ok()?;
        let len = usize::try_from(get_u32(b.get(p + 8..p + 12)?, 0)).ok()?;
        let text = std::str::from_utf8(b.get(p + 12..p + 12 + len)?).ok()?;
        out.insert(key, text.to_string());
        p += 12 + len;
    }
    (p == b.len()).then_some(out)
}

// ---------------------------------------------------------------- правка

/// Правка файла мира.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum WorldEdit {
    /// Количество предмета: сундук по `chest` (смещение префаба из [`Chest::at`]), запись по слоту;
    /// `prefab` и `item` — то, что там ожидается.
    #[serde(rename_all = "camelCase")]
    Count { chest: usize, prefab: u32, slot: u8, item: u32, count: u16 },
    /// Уровень предмета (только у записи с `flags & 1`).
    #[serde(rename_all = "camelCase")]
    Level { chest: usize, prefab: u32, slot: u8, item: u32, level: u8 },
    /// Новое содержимое сундука целиком: `before` — записи, которые были при открытии (сверяются
    /// с файлом), `after` — записи после правки (по возрастанию ячейки). Добавить, убрать, переложить
    /// и изменить предметы. Вместе с `Count`/`Level` в одной записи не применяется.
    #[serde(rename_all = "camelCase")]
    Chest { chest: usize, prefab: u32, before: Vec<KnownItem>, after: Vec<KnownItem> },
    /// Улучшить сундук до `to` — сундука дальше по цепочке «увеличить» (можно через несколько шагов).
    /// Содержимое остаётся; вместе с `Chest` того же сундука новое содержимое берётся по новой вместимости.
    #[serde(rename_all = "camelCase")]
    Upgrade { chest: usize, prefab: u32, to: u32 },
    /// Новое имя мира.
    Rename { name: String },
    /// Уровень Пламени мира (1..=11).
    FlameLevel { level: u32 },
}

/// Распакованное тело `world_metadata` файла мира.
pub fn metadata_body(file: &[u8], codec: &dyn Codec) -> Result<Vec<u8>> {
    let layout = container::read(file)?;
    let (_, raw, _) = find_block(&layout, META_BLOCK, META_KIND)?;
    unpack(raw, codec)
}

/// Уровень Пламени мира из тела `world_metadata` (None — блок не того вида).
pub fn read_flame(meta: &[u8]) -> Option<u32> {
    let v = get_u32(meta.get(FLAME_AT..FLAME_AT + 4)?, 0);
    (1..=FLAME_MAX).contains(&v).then_some(v)
}

/// Текст ошибки — стабильный код (`код` или `код|подробности`), а не фраза для людей.
pub fn is_code(s: &str) -> bool {
    let c = s.split('|').next().unwrap_or("");
    !c.is_empty() && c.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
}

/// Отказ проверки правки: свой код оставляем, прочее — общий код `edit-invalid` с подробностями.
fn coded(r: String) -> String {
    if is_code(&r) { r } else { format!("edit-invalid|{r}") }
}

/// Проверить новое имя мира: без пробелов по краям, 1..=[`NAME_MAX_BYTES`] байт UTF-8, без управляющих знаков.
pub fn check_name(name: &str) -> std::result::Result<(), String> {
    if name.trim() != name {
        return Err("name-invalid".into());
    }
    if name.is_empty() {
        return Err("name-invalid".into());
    }
    if name.len() > NAME_MAX_BYTES {
        return Err("name-too-long".into());
    }
    if name.chars().any(char::is_control) {
        return Err("name-invalid".into());
    }
    Ok(())
}

/// Новое значение поля записи: где оно лежит в теле и сколько байт.
struct Patch {
    at: usize,
    bytes: Vec<u8>,
}

fn target(chests: &[Chest], chest: usize, prefab: u32, slot: u8, item: u32) -> std::result::Result<&ChestItem, String> {
    let c = chests
        .iter()
        .find(|c| c.at == chest)
        .ok_or_else(|| "chest-missing".to_string())?;
    if c.prefab != prefab {
        return Err("chest-changed".into());
    }
    if let Some(why) = &c.read_only {
        return Err(format!("chest-readonly|{why}"));
    }
    let it = c
        .items
        .iter()
        .find(|i| i.slot == slot)
        .ok_or_else(|| "chest-changed".to_string())?;
    if it.id != item {
        return Err("chest-changed".into());
    }
    Ok(it)
}

fn plan_patch(chests: &[Chest], edit: &WorldEdit, cat: &Catalog) -> std::result::Result<Option<Patch>, String> {
    match *edit {
        WorldEdit::Count { chest, prefab, slot, item, count } => {
            let it = target(chests, chest, prefab, slot, item)?;
            if count == it.count {
                return Ok(None);
            }
            let max = cat.max_stack(item).unwrap_or(0);
            if it.count == 0 {
                return Err("у записи количество 0 (несобираемый предмет): количество не меняется".into());
            }
            if max <= 1 {
                return Err("предмет не складывается: количество не меняется".into());
            }
            if count == 0 || u32::from(count) > max {
                return Err(format!("количество должно быть от 1 до {max}"));
            }
            Ok(Some(Patch { at: it.count_at(), bytes: count.to_le_bytes().to_vec() }))
        }
        WorldEdit::Level { chest, prefab, slot, item, level } => {
            let it = target(chests, chest, prefab, slot, item)?;
            let (Some(at), Some(old)) = (it.level_at(), it.level) else {
                return Err("у записи нет уровня: уровень на месте не добавить".into());
            };
            if level == old {
                return Ok(None);
            }
            let (lo, hi) = cat.level_range(item).ok_or("у предмета нет уровней по справочнику")?;
            // в сейвах уровень бывает выше levelMax справочника: прежний уровень остаётся достижимым
            let hi = hi.max(old);
            if level < lo || level > hi {
                return Err(format!("уровень должен быть от {lo} до {hi}"));
            }
            Ok(Some(Patch { at, bytes: vec![level] }))
        }
        WorldEdit::Rename { .. } | WorldEdit::FlameLevel { .. } | WorldEdit::Chest { .. } | WorldEdit::Upgrade { .. } => Ok(None),
    }
}

/// Проверка нового содержимого сундука `c`. Сверка: в файле сейчас ровно `before`. Записи `after`:
/// не больше вместимости, ячейки по возрастанию без повторов и меньше вместимости. Запись, равная
/// прежней (в той же или другой ячейке), переносится как есть; новая или изменённая — по
/// справочнику: известный предмет, количество в пределах стопки, уровень в пределах предмета (или
/// прежний уровень того же предмета), камень известен, поля в пределах ([`check_item`]).
fn check_contents(c: &Chest, capacity: u16, before: &[KnownItem], after: &[KnownItem], cat: &Catalog) -> std::result::Result<(), String> {
    if c.items.len() != before.len() || c.items.iter().zip(before).any(|(a, b)| a.item != *b) {
        return Err("chest-changed".into());
    }
    if after.len() > usize::from(capacity) || after.len() > usize::from(u8::MAX) {
        return Err("предметов больше, чем ячеек в сундуке".into());
    }
    if after.windows(2).any(|w| w[0].slot >= w[1].slot) {
        return Err("ячейки должны идти по возрастанию без повторов".into());
    }
    // прежняя запись переносится как есть не больше одного раза (копии — как новые записи)
    let mut kept = vec![false; before.len()];
    for it in after {
        let at = format!("ячейка {}", u16::from(it.slot) + 1);
        if u16::from(it.slot) >= capacity {
            return Err(format!("{at}: за пределами сундука"));
        }
        if let Some(k) = (0..before.len()).find(|&k| !kept[k] && KnownItem { slot: it.slot, ..before[k].clone() } == *it) {
            kept[k] = true;
            continue;
        }
        check_item(it).map_err(|e| format!("{at}: {e}"))?;
        // код отказа (краска) остаётся в начале текста
        check_new(it, before, cat).map_err(|e| if is_code(&e) { e.replacen('|', &format!("|{at}: "), 1) } else { format!("{at}: {e}") })?;
    }
    Ok(())
}

/// Новая или изменённая запись — в пределах справочника.
fn check_new(it: &KnownItem, before: &[KnownItem], cat: &Catalog) -> std::result::Result<(), String> {
    if !cat.knows(it.id) {
        return Err(format!("предмета {} нет в справочнике", it.id));
    }
    let max = cat.max_stack(it.id).unwrap_or(0);
    if max > 1 {
        if it.count == 0 || u32::from(it.count) > max {
            return Err(format!("количество должно быть от 1 до {max}"));
        }
    } else if it.count != 1 {
        return Err("предмет не складывается: количество 1".into());
    }
    if let Some(level) = it.level {
        // прежний уровень того же предмета остаётся допустимым (в сейвах бывает выше справочника)
        if !before.iter().any(|b| b.id == it.id && b.level == Some(level)) {
            let (lo, hi) = cat.level_range(it.id).ok_or("у предмета нет уровней по справочнику")?;
            // уровень записи = база + поставленные улучшения
            let hi = hi.saturating_add(it.upgrades.as_ref().map_or(0, |u| u.used));
            if level < lo || level > hi {
                return Err(format!("уровень должен быть от {lo} до {hi}"));
            }
        }
    }
    if it.upgrades.as_ref().is_some_and(|u| u.slots > 5) {
        return Err("слотов улучшений больше 5".into());
    }
    if it.gem.as_ref().is_some_and(|g| g.id != 0 && !cat.knows(g.id)) {
        return Err("камня нет в справочнике".into());
    }
    // краска: из красок игры или та же, что уже лежала в сундуке у того же предмета (чужую не «чиним»)
    if let Some(color) = it.color {
        if !before.iter().any(|b| b.id == it.id && b.color == Some(color)) {
            cat.rules.check_paint(color)?;
        }
    }
    Ok(())
}

/// Участок тела, заменённый правкой: исходные `[old.0, old.1)` и новые `[new.0, new.1)` байты.
struct Region {
    old: (usize, usize),
    new: (usize, usize),
}

impl Region {
    fn delta(&self) -> isize {
        (self.new.1 - self.new.0) as isize - (self.old.1 - self.old.0) as isize
    }
}

/// Что сделать с сундуком: новое содержимое и/или улучшение.
struct Planned<'a> {
    c: &'a Chest,
    /// `before` и `after` правки `Chest`.
    contents: Option<(&'a [KnownItem], &'a [KnownItem])>,
    to: Option<&'static StorageKind>,
}

impl Planned<'_> {
    fn capacity(&self) -> u16 {
        self.to.map_or(self.c.capacity, |k| k.slots)
    }
    fn prefab(&self) -> u32 {
        self.to.map_or(self.c.prefab, |k| k.item)
    }
}

/// Правки сундуков (`Chest`, `Upgrade`) по сундукам, с проверками; по возрастанию адреса.
fn plan_contents<'a>(body: &[u8], version: u32, chests: &'a [Chest], edits: &[&'a WorldEdit], cat: &Catalog) -> std::result::Result<Vec<Planned<'a>>, String> {
    let mut plan: Vec<Planned<'a>> = Vec::new();
    for &e in edits {
        let (chest, prefab) = match e {
            WorldEdit::Chest { chest, prefab, .. } | WorldEdit::Upgrade { chest, prefab, .. } => (*chest, *prefab),
            _ => continue,
        };
        let c = chests.iter().find(|c| c.at == chest).ok_or_else(|| "chest-missing".to_string())?;
        if c.prefab != prefab {
            return Err("chest-changed".into());
        }
        if let Some(why) = &c.read_only {
            return Err(format!("chest-readonly|{why}"));
        }
        let k = match plan.iter().position(|p| p.c.at == c.at) {
            Some(k) => k,
            None => {
                plan.push(Planned { c, contents: None, to: None });
                plan.len() - 1
            }
        };
        match e {
            WorldEdit::Chest { before, after, .. } => {
                if plan[k].contents.replace((before, after)).is_some() {
                    return Err(format!("сундук @{chest} задан больше одного раза"));
                }
            }
            WorldEdit::Upgrade { to, .. } => {
                if version != ENTITY_V24 || !template_ok(body, c.at, c.prefab) {
                    return Err(format!("сундук @{chest}: этот сундук не улучшить"));
                }
                if !usual_size(c) {
                    return Err(format!("сундук @{chest}: размер {} ячеек не как у этого сундука в игре (изменён модом) — улучшить нельзя", c.capacity));
                }
                let target = upgrade_targets(c.prefab)
                    .into_iter()
                    .find(|t| t.item == *to)
                    .ok_or_else(|| format!("сундук @{chest}: в такой сундук не улучшить"))?;
                if plan[k].to.replace(target).is_some() {
                    return Err(format!("сундук @{chest}: улучшение задано больше одного раза"));
                }
            }
            _ => {}
        }
    }
    for p in &plan {
        if let Some((before, after)) = p.contents {
            check_contents(p.c, p.capacity(), before, after, cat).map_err(|r| if is_code(&r) { r } else { format!("edit-invalid|сундук @{}: {r}", p.c.at) })?;
        }
    }
    plan.sort_by_key(|p| p.c.at);
    Ok(plan)
}

/// Новые содержимые и улучшения сундуков: тело, где у правленых сундуков заменены `n` и записи
/// предметов, у улучшенных — номер шаблона, префаб и байт рядов, а всё остальное перенесено как есть
/// (со сдвигом).
///
/// Улучшение: префаб и байт рядов — нового сундука, номер шаблона — шаблона нового сундука в таблице
/// в начале тела. Шаблона в таблице нет — он дописывается в конец таблицы (`N` + 1): номера шаблонов
/// других сущностей при этом не меняются. Так делает и игра (новый шаблон в таблице, номер у сундука,
/// префаб и ряды, содержимое то же), только порядок таблицы у неё свой. Прежний шаблон остаётся в
/// таблице, даже если им больше никто не пользуется: кто ещё на него ссылается, по байтам не узнать.
///
/// Проверки после сборки: прежняя таблица шаблонов — начало новой, дописаны только нужные шаблоны и
/// без повторов; байты вне правленых участков — исходные, со сдвигом; при повторном разборе сундуков
/// столько же; неправленые — те же записи на сдвинутых местах, тот же вид и признак «только чтение»;
/// правленые — заданный вид и вместимость, ровно `after` (или прежние записи), не «только чтение»;
/// у улучшенных номер шаблона указывает на шаблон нового вида.
fn apply_contents(body: &[u8], version: u32, chests: &[Chest], edits: &[&WorldEdit], cat: &Catalog) -> std::result::Result<Vec<u8>, String> {
    let plan = plan_contents(body, version, chests, edits, cat)?;

    // таблица шаблонов: прежняя и дописанные в конец шаблоны новых сундуков
    let table = templates(body).ok_or("таблица шаблонов не читается")?;
    let mut added: Vec<[u8; 16]> = Vec::new();
    let mut index_of: HashMap<u32, u16> = HashMap::new();
    for to in plan.iter().filter_map(|p| p.to) {
        let g = template_of(to.item).ok_or("шаблон сундука неизвестен")?;
        let i = match table.iter().chain(&added).position(|x| *x == g) {
            Some(i) => i,
            None => {
                added.push(g);
                table.len() + added.len() - 1
            }
        };
        index_of.insert(to.item, u16::try_from(i).map_err(|_| "таблица шаблонов переполнена")?);
    }
    let n = u16::try_from(table.len() + added.len()).map_err(|_| "таблица шаблонов переполнена")?;
    let table_end = 2 + 16 * table.len();

    // сборка: таблица, исходные байты между сундуками как есть, у правленых — новые поля
    let mut out = Vec::with_capacity(body.len() + 16 * added.len() + 64);
    let mut regions: Vec<Region> = Vec::new();
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(&body[2..table_end]);
    for g in &added {
        out.extend_from_slice(g);
    }
    regions.push(Region { old: (0, table_end), new: (0, out.len()) });
    let mut from = table_end;
    for p in &plan {
        let c = p.c;
        let head = c.n_at(); // байт n (после префаба, ключа названия и байта рядов)
        let start = if p.to.is_some() { c.at.checked_sub(3).ok_or("записи сундуков пересекаются")? } else { head };
        let end = if p.contents.is_some() { c.end } else { head };
        if start < from || end > body.len() {
            return Err("записи сундуков пересекаются".into());
        }
        out.extend_from_slice(&body[from..start]);
        // два участка: поля улучшения (той же длины, адрес сундука не сдвигают) и содержимое
        if let Some(to) = p.to {
            let new_start = out.len();
            if to.slots % 8 != 0 {
                return Err("вместимость сундука не кратна ряду".into());
            }
            let rows = u8::try_from(to.slots / 8).map_err(|_| "слишком много ячеек")?;
            out.extend_from_slice(&index_of[&to.item].to_le_bytes());
            out.push(body[c.start()]); // признаки: с названием или без — как было
            out.extend_from_slice(&to.item.to_le_bytes());
            out.extend_from_slice(&body[c.at + 4..c.rows_at()]); // ключ названия — как был
            out.push(rows);
            regions.push(Region { old: (start, head), new: (new_start, out.len()) });
        }
        if let Some((_, after)) = p.contents {
            let new_start = out.len();
            out.push(u8::try_from(after.len()).map_err(|_| "слишком много предметов")?);
            for it in after {
                write_known(&mut out, it);
            }
            regions.push(Region { old: (head, end), new: (new_start, out.len()) });
        }
        from = end;
    }
    out.extend_from_slice(&body[from..]);

    // таблица: прежняя — начало новой, дописанные — без повторов
    let new_table = templates(&out).ok_or("новая таблица шаблонов не читается")?;
    if new_table.len() != table.len() + added.len() || new_table[..table.len()] != table[..] {
        return Err("таблица шаблонов собрана неверно".into());
    }
    if added.iter().enumerate().any(|(i, g)| table.contains(g) || added[..i].contains(g)) {
        return Err("в таблице шаблонов повтор".into());
    }

    // байты вне правленых участков — исходные, со сдвигом (самопроверка сборки по тем же участкам;
    // ошибку в границах участков ловит только повторный разбор ниже)
    let mut shift: isize = 0;
    let mut prev: usize = 0;
    for r in &regions {
        let at = prev.checked_add_signed(shift).ok_or("сдвиг вне тела")?;
        if out.get(at..r.new.0) != body.get(prev..r.old.0) {
            return Err("изменились байты вне правленых сундуков".into());
        }
        shift += r.delta();
        prev = r.old.1;
    }
    let at = prev.checked_add_signed(shift).ok_or("сдвиг вне тела")?;
    if out.get(at..) != body.get(prev..) {
        return Err("изменились байты после правленых сундуков".into());
    }

    // повторный разбор
    let moved = |at: usize| at.checked_add_signed(regions.iter().filter(|r| r.old.0 < at).map(Region::delta).sum());
    let again = read_chests_of(&out, cat, version);
    if again.len() != chests.len() {
        return Err("после правки читается другое число сундуков".into());
    }
    for (old, new) in chests.iter().zip(&again) {
        if Some(new.at) != moved(old.at) {
            return Err("после правки сундуки читаются не на своих местах".into());
        }
        if new.name_key != old.name_key {
            return Err(format!("после правки у сундука @{} другое название", old.at));
        }
        let want: Vec<&KnownItem> = match plan.iter().find(|p| p.c.at == old.at) {
            Some(p) => {
                if new.read_only.is_some() {
                    return Err(format!("после правки сундук @{} читается неоднозначно", old.at));
                }
                if new.prefab != p.prefab() || new.capacity != p.capacity() {
                    return Err(format!("после правки сундук @{} читается другим видом", old.at));
                }
                if p.to.is_some() && !template_ok(&out, new.at, new.prefab) {
                    return Err(format!("после правки у сундука @{} не тот шаблон", old.at));
                }
                match p.contents {
                    Some((_, after)) => after.iter().collect(),
                    None => old.items.iter().map(|i| &i.item).collect(),
                }
            }
            None => {
                if new.read_only != old.read_only || new.prefab != old.prefab || new.capacity != old.capacity {
                    return Err("после правки у другого сундука изменился вид или признак «только чтение»".into());
                }
                old.items.iter().map(|i| &i.item).collect()
            }
        };
        if new.items.len() != want.len() || new.items.iter().zip(&want).any(|(a, b)| a.item != **b) {
            return Err(format!("после правки сундук @{} читается иначе, чем задано", old.at));
        }
    }
    Ok(out)
}


/// Сундуки в том же месте, тех же видов, с теми же предметами и флагами — значения могут отличаться.
fn same_layout(a: &[Chest], b: &[Chest]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.at == y.at
                && x.end == y.end
                && x.prefab == y.prefab
                && x.name_key == y.name_key
                && x.read_only == y.read_only
                && x.items.len() == y.items.len()
                && x.items.iter().zip(&y.items).all(|(i, j)| i.at == j.at && i.slot == j.slot && i.id == j.id && i.flags == j.flags)
        })
}

/// Применить правки к байтам файла мира. Без изменений (пустой список или те же значения) —
/// возвращаются исходные байты как есть. Любая ошибка — правки не применяются вовсе.
///
/// Проверки: правки сундуков — только в записях однозначно найденных сундуков, только поля
/// количества и уровня, в пределах справочника; после правки сундуки читаются в те же места с
/// новыми значениями и другие байты тела не изменились; имя — [`check_name`], остальное
/// содержимое `world_metadata` прежнее. Затем [`verify_patched`].
pub fn apply_edits(file: &[u8], edits: &[WorldEdit], cat: &Catalog, codec: &dyn Codec) -> Result<Vec<u8>> {
    let layout = container::read(file)?;
    let mut replaced: HashMap<usize, Vec<u8>> = HashMap::new();
    let mut expect_bodies: HashMap<usize, Vec<u8>> = HashMap::new();

    let content_edits: Vec<&WorldEdit> = edits.iter().filter(|e| matches!(e, WorldEdit::Chest { .. } | WorldEdit::Upgrade { .. })).collect();
    let chest_edits: Vec<&WorldEdit> = edits.iter().filter(|e| matches!(e, WorldEdit::Count { .. } | WorldEdit::Level { .. })).collect();
    if !content_edits.is_empty() && !chest_edits.is_empty() {
        return Err(block_err(ENTITY_BLOCK, "правки на месте и содержимое или улучшение сундука в одной записи не смешиваются"));
    }
    if !content_edits.is_empty() {
        let (i, raw, version) = find_block(&layout, ENTITY_BLOCK, ENTITY_KIND)?;
        // сдвиг проверен на сейвах текущей сборки (версия 24); у прежней версии — только правка на месте
        if version != ENTITY_V24 {
            return Err(block_err(ENTITY_BLOCK, format!("содержимое сундука меняется только в блоке версии {ENTITY_V24}")));
        }
        let body = unpack(raw, codec)?;
        let chests = read_chests_of(&body, cat, version);
        let patched = apply_contents(&body, version, &chests, &content_edits, cat).map_err(|r| block_err(ENTITY_BLOCK, coded(r)))?;
        if patched != body {
            replaced.insert(i, repack(raw, &patched, codec, ENTITY_BLOCK)?);
            expect_bodies.insert(i, patched);
        }
    }
    if !chest_edits.is_empty() {
        let (i, raw, version) = find_block(&layout, ENTITY_BLOCK, ENTITY_KIND)?;
        let body = unpack(raw, codec)?;
        let chests = read_chests_of(&body, cat, version);
        let mut patched = body.clone();
        let mut touched: HashMap<usize, usize> = HashMap::new();
        for e in &chest_edits {
            let Some(p) = plan_patch(&chests, e, cat).map_err(|r| block_err(ENTITY_BLOCK, coded(r)))? else { continue };
            for k in 0..p.bytes.len() {
                if touched.insert(p.at + k, k).is_some() {
                    return Err(block_err(ENTITY_BLOCK, "две правки одного поля"));
                }
            }
            patched[p.at..p.at + p.bytes.len()].copy_from_slice(&p.bytes);
        }
        if patched != body {
            let after = read_chests_of(&patched, cat, version);
            if !same_layout(&chests, &after) {
                return Err(block_err(ENTITY_BLOCK, "после правки сундуки читаются иначе"));
            }
            if body.iter().zip(&patched).enumerate().any(|(k, (x, y))| x != y && !touched.contains_key(&k)) {
                return Err(block_err(ENTITY_BLOCK, "изменились байты вне правленых полей"));
            }
            replaced.insert(i, repack(raw, &patched, codec, ENTITY_BLOCK)?);
            expect_bodies.insert(i, patched);
        }
    }

    let names: Vec<&str> = edits
        .iter()
        .filter_map(|e| match e {
            WorldEdit::Rename { name } => Some(name.as_str()),
            _ => None,
        })
        .collect();
    if names.len() > 1 {
        return Err(block_err(META_BLOCK, "имя мира задано больше одного раза"));
    }
    let flames: Vec<u32> = edits
        .iter()
        .filter_map(|e| match e {
            WorldEdit::FlameLevel { level } => Some(*level),
            _ => None,
        })
        .collect();
    if flames.len() > 1 {
        return Err(block_err(META_BLOCK, "уровень Пламени задан больше одного раза"));
    }
    if !names.is_empty() || !flames.is_empty() {
        let (i, raw, version) = find_block(&layout, META_BLOCK, META_KIND)?;
        let original = unpack(raw, codec)?;
        let mut meta = original.clone();
        // уровень Пламени: u32 на своём месте, длина блока не меняется
        if let Some(&level) = flames.first() {
            let old = read_flame(&meta).ok_or_else(|| block_err(META_BLOCK, "уровень Пламени мира не читается"))?;
            if !(1..=FLAME_MAX).contains(&level) {
                return Err(block_err(META_BLOCK, "уровень Пламени должен быть от 1 до 11"));
            }
            if level != old {
                let (_, name_end) = read_name(&meta).ok_or_else(|| block_err(META_BLOCK, "имя мира не читается"))?;
                if !tail_ok(version, &meta[name_end..]) {
                    return Err(block_err(META_BLOCK, "блок не того вида, что в образцах: Пламя не меняем"));
                }
                meta[FLAME_AT..FLAME_AT + 4].copy_from_slice(&level.to_le_bytes());
                // главное место — miscellaneous: тот же уровень, иначе не трогаем ничего
                let (mi, mraw, _) = find_block(&layout, MISC_BLOCK, MISC_KIND)?;
                let misc = unpack(mraw, codec)?;
                if misc.len() != MISC_LEN || misc[..4] != [0; 4] || u32::from(misc[MISC_FLAME_AT]) != old {
                    return Err(block_err(MISC_BLOCK, "блок не того вида, что в образцах: Пламя не меняем"));
                }
                let mut m = misc.clone();
                m[MISC_FLAME_AT] = level as u8;
                replaced.insert(mi, repack(mraw, &m, codec, MISC_BLOCK)?);
                expect_bodies.insert(mi, m);
            }
        }
        let mut out = meta.clone();
        if let Some(&name) = names.first() {
            let (old, name_end) = read_name(&meta).ok_or_else(|| block_err(META_BLOCK, "имя мира не читается"))?;
            // форма блока как в образцах: имя короткое, хвост — по версии блока
            if old.len() > 64 || !tail_ok(version, &meta[name_end..]) {
                return Err(block_err(META_BLOCK, "блок не того вида, что в образцах: имя не меняем"));
            }
            if name != old {
                check_name(name).map_err(|r| block_err(META_BLOCK, r))?;
                out = meta[..NAME_LEN_AT].to_vec();
                out.extend_from_slice(&(name.len() as u32).to_le_bytes());
                out.extend_from_slice(name.as_bytes());
                out.extend_from_slice(&meta[name_end..]);
                match read_name(&out) {
                    Some((back, end)) if back == name && end + (meta.len() - name_end) == out.len() && out.len() + old.len() == meta.len() + name.len() => {}
                    _ => return Err(block_err(META_BLOCK, "новое имя читается иначе")),
                }
            }
        }
        if out != original {
            replaced.insert(i, repack(raw, &out, codec, META_BLOCK)?);
            expect_bodies.insert(i, out);
        }
    }

    if replaced.is_empty() {
        return Ok(file.to_vec());
    }
    let blocks: Vec<(&str, &[u8])> = layout
        .blocks
        .iter()
        .enumerate()
        .map(|(i, (n, raw))| (n.as_str(), replaced.get(&i).map_or(*raw, Vec::as_slice)))
        .collect();
    let built = container::write(layout.header, &blocks, None)?;
    verify_patched(file, &built, &expect_bodies, codec)?;
    Ok(built)
}

/// Проверка собранного файла: заголовок файла тот же; те же блоки в том же порядке; неправленые —
/// байт в байт как в исходнике; у правленых заголовок блока прежний, а тело распаковывается ровно
/// в заданное.
pub fn verify_patched(original: &[u8], built: &[u8], bodies: &HashMap<usize, Vec<u8>>, codec: &dyn Codec) -> Result<()> {
    // код `verify-failed`: проверка собранного файла (тот же код, что у сверки персонажа в `io::verify_build`)
    let fail = |what: &str| SaveError::Model(format!("verify-failed|{what}"));
    let old = container::read(original)?;
    let new = container::read(built).map_err(|e| fail(&format!("собранный файл не читается ({e})")))?;
    let free = container::HEADER_FREE;
    if !container::same_fixed_header(old.header, new.header) || old.header[free.clone()] != new.header[free] {
        return Err(fail("заголовок файла изменился"));
    }
    if new.padding.len() >= 16 || new.padding.iter().any(|&x| x != 0) {
        return Err(fail("заполнение перед таблицей блоков не того вида"));
    }
    if old.blocks.len() != new.blocks.len() {
        return Err(fail("число блоков изменилось"));
    }
    for (i, ((on, oraw), (nn, nraw))) in old.blocks.iter().zip(&new.blocks).enumerate() {
        if on != nn {
            return Err(fail("порядок или имена блоков изменились"));
        }
        match bodies.get(&i) {
            None if oraw != nraw => return Err(fail(&format!("блок «{on}» не правили, а его байты изменились"))),
            None => {}
            Some(want) => {
                let hl = crate::body::HEAD_LEN;
                if oraw[..hl] != nraw[..hl] {
                    return Err(fail(&format!("блок «{on}»: изменился заголовок блока")));
                }
                if &unpack(nraw, codec)? != want {
                    return Err(fail(&format!("блок «{on}» читается иначе, чем задано")));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn errors_for_the_interface_are_codes() {
        assert_eq!(check_name(&"я".repeat(NAME_MAX_BYTES)).unwrap_err(), "name-too-long");
        assert_eq!(check_name(" a").unwrap_err(), "name-invalid");
        assert_eq!(check_name("").unwrap_err(), "name-invalid");
        assert!(check_name("Мир").is_ok());
        assert!(is_code("chest-changed") && is_code("edit-invalid|сундук @1: что-то"));
        assert!(!is_code("сундук @1 не найден") && !is_code(""));
        assert_eq!(coded("количество должно быть от 1 до 3".into()), "edit-invalid|количество должно быть от 1 до 3");
        assert_eq!(coded("chest-missing".into()), "chest-missing");
    }

    /// Краска в сундуке: из красок игры (категория ColorPalette справочника) или та же, что уже была у
    /// того же предмета; иначе отказ `bad-paint`.
    #[test]
    fn chest_paint_checked_against_game_paints() {
        let cat = Catalog::from_items_json(r#"[{"id":5,"maxStack":1,"levelMax":0,"category":"Equipment"},{"id":77,"category":"ColorPalette"}]"#).unwrap();
        assert!(cat.rules().is_paint(77) && !cat.rules().is_paint(5));
        let item = |color: Option<u32>| KnownItem { slot: 0, id: 5, count: 1, level: None, durability: None, pair: None, color, upgrades: None, gem: None, rest: Default::default() };
        assert!(check_new(&item(Some(77)), &[], &cat).is_ok());
        assert!(check_new(&item(Some(78)), &[], &cat).unwrap_err().starts_with("bad-paint|"));
        // чужая краска, что уже лежала у того же предмета, остаётся допустимой
        assert!(check_new(&item(Some(78)), &[item(Some(78))], &cat).is_ok());
        assert!(check_new(&item(None), &[], &cat).is_ok());
    }


    const CHEST: u32 = 0x92D9_2D5F; // Prop_Storage_32_T2_Box_Magic
    const WOOD: u32 = 1000;

    fn cat() -> Catalog {
        Catalog::from_items_json(&format!(
            r#"[{{"id":{CHEST},"debugName":"Prop_Storage_32_T2_Box_Magic","maxStack":20,"levelMin":0,"levelMax":0}},
                {{"id":{WOOD},"debugName":"Wood","maxStack":500,"levelMin":0,"levelMax":0}},
                {{"id":7,"debugName":"Prop_Storage_Loot_Drop_Station_24x24","maxStack":1,"levelMin":0,"levelMax":0}}]"#
        ))
        .unwrap()
    }

    fn rec(out: &mut Vec<u8>, slot: u8, id: u32, count: u16) {
        out.push(slot);
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.push(0);
    }

    /// Тело с одним GUID и одним сундуком из записей `recs`; перед сундуком — мусор.
    fn body(recs: &[(u8, u32, u16)]) -> Vec<u8> {
        let mut b = vec![1, 0];
        b.extend_from_slice(&[0xAB; 16]);
        b.extend_from_slice(&[9, 0x40, 0x80, 0, 0, 1]);
        b.extend_from_slice(&CHEST.to_le_bytes());
        b.push(4);
        b.push(recs.len() as u8);
        for &(s, id, c) in recs {
            rec(&mut b, s, id, c);
        }
        b.extend_from_slice(&[0, 0, 0]);
        b
    }

    /// С2: сундук с незнакомой вещью не показывается, но считается «не прочитанным».
    #[test]
    fn chest_with_unknown_item_is_counted_as_unread() {
        let c = cat();
        let ok = body(&[(0, WOOD, 5), (1, WOOD, 7)]);
        let found = read_chests_of(&ok, &c, ENTITY_V21);
        assert_eq!((found.len(), unread_chests(&ok, &c, ENTITY_V21, &found)), (1, 0));
        let odd = body(&[(0, WOOD, 5), (1, 424_242, 7)]);
        let found = read_chests_of(&odd, &c, ENTITY_V21);
        assert_eq!((found.len(), unread_chests(&odd, &c, ENTITY_V21, &found)), (0, 1));
        // без признаков сундука перед префабом — не сундук вовсе, не считается
        let mut junk = odd.clone();
        junk[23] = 0;
        assert_eq!(unread_chests(&junk, &c, ENTITY_V21, &[]), 0);
    }

    #[test]
    fn storage_table_from_game_data() {
        // байты шаблона в таблице — как в сейве «442» (Prop_Decoration_T1_Storage_24)
        let want: Vec<u8> = (0..16).map(|i| u8::from_str_radix(&"90a8ba652a024b459cb7b92cb8c06cd4"[2 * i..2 * i + 2], 16).unwrap()).collect();
        assert_eq!(template_of(BOX_24).unwrap().to_vec(), want);
        for k in STORAGE {
            assert!(guid_bytes(k.template).is_some(), "{}", k.item);
            assert!(k.slots % 8 == 0 && k.slots > 0, "{}", k.item);
            assert!(k.next.is_none_or(|n| storage_kind(n).is_some_and(|t| t.slots > k.slots)), "{}", k.item);
        }
        let c = cat();
        assert_eq!(c.capacity(1_302_084_846), Some(24), "Prop_Storage_32_T2_Chest_Wood — 24 ячейки по шаблону");
        assert_eq!(c.capacity(MAGIC_72), Some(72));
        assert!(c.capacity(7).is_none(), "станция выдачи лута — не сундук");
        let ids = |v: Vec<&StorageKind>| v.iter().map(|k| k.item).collect::<Vec<_>>();
        assert_eq!(ids(upgrade_chain(BOX_24)), [BOX_32, BOX_40, BOX_56]);
        assert_eq!(ids(upgrade_chain(MAGIC_24)), [MAGIC_32, MAGIC_40, MAGIC_56, MAGIC_72]);
        assert!(upgrade_chain(BOX_56).is_empty() && upgrade_chain(MAGIC_72).is_empty());
        assert!(upgrade_chain(1_302_084_846).is_empty() && upgrade_chain(1_788_793_277).is_empty());
    }

    /// Тело версии 24, где таблица шаблонов — шаблон сундука `CHEST` под номером 0.
    fn body24_tpl(recs: &[(u8, u32, u16)]) -> Vec<u8> {
        let mut b = body24(recs);
        b[2..18].copy_from_slice(&template_of(CHEST).unwrap());
        b
    }

    #[test]
    fn upgrade_rewrites_prefab_rows_and_template() {
        let c = cat();
        let b = body24_tpl(&[(0, WOOD, 5), (31, WOOD, 7)]);
        let cs = read_chests_of(&b, &c, ENTITY_V24);
        let ups: Vec<u32> = cs[0].upgrades.iter().map(|u| u.prefab).collect();
        assert_eq!(ups, [MAGIC_40, MAGIC_56, MAGIC_72]);
        let e = WorldEdit::Upgrade { chest: cs[0].at, prefab: CHEST, to: MAGIC_56 };
        let out = apply_contents(&b, ENTITY_V24, &cs, &[&e], &c).unwrap();
        assert_eq!(out.len(), b.len() + 16);
        let t = templates(&out).unwrap();
        assert_eq!(t, [template_of(CHEST).unwrap(), template_of(MAGIC_56).unwrap()]);
        let again = read_chests_of(&out, &c, ENTITY_V24);
        assert_eq!((again[0].prefab, again[0].capacity, again[0].at), (MAGIC_56, 56, cs[0].at + 16));
        assert_eq!(out[again[0].at + 4], 7, "рядов 56 / 8");
        assert_eq!(template_index(&out, again[0].at), Some(1));
        assert_eq!(again[0].items, cs[0].items.iter().map(|i| ChestItem { at: i.at + 16, ..i.clone() }).collect::<Vec<_>>());
        // всё, кроме таблицы и полей улучшения, — прежние байты
        let at = cs[0].at;
        assert_eq!(out[34..at + 16 - 3], b[18..at - 3]);
        assert_eq!(out[at + 16 + 5..], b[at + 5..]);
    }

    /// Тело версии 24 с одним сундуком вида `prefab` (шаблон в таблице — его же).
    fn body24_of(prefab: u32, recs: &[(u8, u32, u16)]) -> Vec<u8> {
        let mut b = body24_tpl(recs);
        let at = read_chests_of(&b, &cat(), ENTITY_V24)[0].at;
        b[at..at + 4].copy_from_slice(&prefab.to_le_bytes());
        b[at + 4] = (storage_kind(prefab).unwrap().slots / 8) as u8;
        b[2..18].copy_from_slice(&template_of(prefab).unwrap());
        b
    }

    #[test]
    fn enchant_targets_from_game_data() {
        let ids = |v: Vec<&StorageKind>| v.iter().map(|k| k.item).collect::<Vec<_>>();
        for (b, m) in [(BOX_24, MAGIC_24), (BOX_32, MAGIC_32), (BOX_40, MAGIC_40), (BOX_56, MAGIC_56)] {
            assert_eq!(enchant_target(b).map(|k| k.item), Some(m));
            assert_eq!(storage_kind(b).unwrap().slots, storage_kind(m).unwrap().slots, "тот же размер");
        }
        for k in [MAGIC_24, MAGIC_32, MAGIC_40, MAGIC_56, MAGIC_72, 1_302_084_846, 1_788_793_277, 49_320_306] {
            assert!(enchant_target(k).is_none(), "{k}");
        }
        assert_eq!(ids(upgrade_targets(BOX_24)), [BOX_32, BOX_40, BOX_56, MAGIC_24, MAGIC_32, MAGIC_40, MAGIC_56, MAGIC_72]);
        assert_eq!(ids(upgrade_targets(BOX_56)), [MAGIC_56, MAGIC_72]);
        assert_eq!(ids(upgrade_targets(MAGIC_24)), [MAGIC_32, MAGIC_40, MAGIC_56, MAGIC_72]);
        assert!(upgrade_targets(1_302_084_846).is_empty() && upgrade_targets(1_788_793_277).is_empty());
    }

    #[test]
    fn enchant_is_offered_and_applied_in_place() {
        let c = cat();
        let b = body24_of(BOX_24, &[(0, WOOD, 5), (23, WOOD, 7)]);
        let cs = read_chests_of(&b, &c, ENTITY_V24);
        assert_eq!(cs[0].prefab, BOX_24);
        let en = cs[0].enchant.as_ref().unwrap();
        assert_eq!((en.prefab, en.capacity), (MAGIC_24, 24));
        assert_eq!(en.upgrades.iter().map(|u| u.prefab).collect::<Vec<_>>(), [MAGIC_32, MAGIC_40, MAGIC_56, MAGIC_72]);
        // только зачарование: тот же размер, предметы те же, шаблон дописан
        let e = WorldEdit::Upgrade { chest: cs[0].at, prefab: BOX_24, to: MAGIC_24 };
        let out = apply_contents(&b, ENTITY_V24, &cs, &[&e], &c).unwrap();
        assert_eq!(templates(&out).unwrap(), [template_of(BOX_24).unwrap(), template_of(MAGIC_24).unwrap()]);
        let again = read_chests_of(&out, &c, ENTITY_V24);
        assert_eq!((again[0].prefab, again[0].capacity), (MAGIC_24, 24));
        assert_eq!(again[0].items, cs[0].items.iter().map(|i| ChestItem { at: i.at + 16, ..i.clone() }).collect::<Vec<_>>());
        assert!(again[0].enchant.is_none());
        // зачарование и увеличение одной правкой
        let e = WorldEdit::Upgrade { chest: cs[0].at, prefab: BOX_24, to: MAGIC_72 };
        let out = apply_contents(&b, ENTITY_V24, &cs, &[&e], &c).unwrap();
        let again = read_chests_of(&out, &c, ENTITY_V24);
        assert_eq!((again[0].prefab, again[0].capacity), (MAGIC_72, 72));
        assert_eq!(again[0].items.iter().map(|i| (i.slot, i.id, i.count)).collect::<Vec<_>>(), [(0, WOOD, 5), (23, WOOD, 7)]);
        assert_eq!(out[again[0].at + 4], 9, "рядов 72 / 8");
    }

    #[test]
    fn enchant_refused_for_magic_wood_silver() {
        let c = cat();
        for kind in [MAGIC_24, MAGIC_56, 1_302_084_846, 1_788_793_277] {
            let b = body24_of(kind, &[(0, WOOD, 5)]);
            let cs = read_chests_of(&b, &c, ENTITY_V24);
            assert!(cs[0].enchant.is_none(), "{kind}");
            for to in [BOX_24, BOX_56, 49_320_306] {
                let e = WorldEdit::Upgrade { chest: cs[0].at, prefab: kind, to };
                assert!(apply_contents(&b, ENTITY_V24, &cs, &[&e], &c).is_err(), "{kind} -> {to}");
            }
        }
        // Box_32 нельзя «зачаровать» в Magic_24 (другой размер)
        let b = body24_of(BOX_32, &[(0, WOOD, 5)]);
        let cs = read_chests_of(&b, &c, ENTITY_V24);
        let e = WorldEdit::Upgrade { chest: cs[0].at, prefab: BOX_32, to: MAGIC_24 };
        assert!(apply_contents(&b, ENTITY_V24, &cs, &[&e], &c).is_err());
    }
    #[test]
    fn upgrade_refused_when_chain_or_template_do_not_match() {
        let c = cat();
        let b = body24_tpl(&[(0, WOOD, 5)]);
        let cs = read_chests_of(&b, &c, ENTITY_V24);
        let up = |to| WorldEdit::Upgrade { chest: cs[0].at, prefab: CHEST, to };
        for to in [CHEST, MAGIC_24, BOX_40, 1_788_793_277] {
            assert!(apply_contents(&b, ENTITY_V24, &cs, &[&up(to)], &c).is_err(), "{to}");
        }
        assert!(apply_contents(&b, ENTITY_V24, &cs, &[&up(MAGIC_40), &up(MAGIC_40)], &c).is_err(), "дважды");
        // номер шаблона указывает не на шаблон сундука — не улучшаем
        let mut odd = b.clone();
        odd[2] ^= 1;
        let cs2 = read_chests_of(&odd, &c, ENTITY_V24);
        assert!(cs2[0].upgrades.is_empty() && cs2[0].read_only.is_none());
        assert!(apply_contents(&odd, ENTITY_V24, &cs2, &[&up(MAGIC_40)], &c).is_err());
        // версия 21 — не улучшаем
        assert!(read_chests_of(&body(&[(0, WOOD, 1)]), &c, ENTITY_V21)[0].upgrades.is_empty());
    }

    #[test]
    fn upgrade_with_new_contents_uses_new_capacity() {
        let c = cat();
        let b = body24_tpl(&[(0, WOOD, 5)]);
        let cs = read_chests_of(&b, &c, ENTITY_V24);
        let before: Vec<KnownItem> = cs[0].items.iter().map(|i| i.item.clone()).collect();
        let mut after = before.clone();
        after.push(KnownItem { slot: 39, ..before[0].clone() });
        let fill = WorldEdit::Chest { chest: cs[0].at, prefab: CHEST, before: before.clone(), after: after.clone() };
        // без улучшения ячейка 40 — за пределами сундука на 32
        assert!(apply_contents(&b, ENTITY_V24, &cs, &[&fill], &c).is_err());
        let up = WorldEdit::Upgrade { chest: cs[0].at, prefab: CHEST, to: MAGIC_40 };
        let out = apply_contents(&b, ENTITY_V24, &cs, &[&fill, &up], &c).unwrap();
        let again = read_chests_of(&out, &c, ENTITY_V24);
        assert_eq!(again[0].capacity, 40);
        assert_eq!(again[0].items.iter().map(|i| i.item.clone()).collect::<Vec<_>>(), after);
    }

    #[test]
    fn chest_item_in_slot_1_is_not_a_chest() {
        // предмет-сундук в ячейке 1 с количеством 4: байты «01 | id сундука | 04 00» похожи на пустой сундук
        let b = body(&[(0, WOOD, 5), (1, CHEST, 4), (2, WOOD, 7)]);
        let cs = read_chests(&b, &cat());
        assert_eq!(cs.len(), 1);
        assert_eq!(cs[0].items.len(), 3);
        assert!(cs[0].read_only.is_none());
    }

    #[test]
    fn overlapping_matches_are_read_only() {
        // запись сундука в ячейке 1 с count = 0x0104: «01 | id | 04 01» — внутри видится сундук с одной
        // записью, которая выходит за пределы внешнего (не объясняется записью предмета: id тот же,
        // но конец дальше). Оба — только чтение.
        let mut b = body(&[(0, WOOD, 5), (1, CHEST, 0x0104)]);
        b.truncate(b.len() - 3);
        // запись внутреннего начинается на байте flags внешней: «00 | WOOD | 09 00 | 00»
        b.extend_from_slice(&WOOD.to_le_bytes());
        b.extend_from_slice(&[9, 0, 0]);
        let cs = read_chests(&b, &cat());
        assert_eq!(cs.len(), 2, "{cs:?}");
        assert!(cs.iter().all(|c| c.read_only.is_some()));
        let e = WorldEdit::Count { chest: cs[0].at, prefab: CHEST, slot: 0, item: WOOD, count: 6 };
        assert!(plan_patch(&cs, &e, &cat()).is_err());
    }

    #[test]
    fn strict_checks_reject_bad_records() {
        let c = cat();
        // слоты не по возрастанию
        assert!(read_chests(&body(&[(2, WOOD, 1), (1, WOOD, 1)]), &c).is_empty());
        // слот за пределами вместимости
        assert!(read_chests(&body(&[(32, WOOD, 1)]), &c).is_empty());
        // неизвестный предмет
        assert!(read_chests(&body(&[(0, 4242, 1)]), &c).is_empty());
        // байт рядов не равен вместимости / 8
        let mut b = body(&[(0, WOOD, 1)]);
        b[26] = 3;
        assert!(read_chests(&b, &c).is_empty());
        // хороший
        let ok = read_chests(&body(&[(0, WOOD, 1), (31, WOOD, 2)]), &c);
        assert_eq!(ok.len(), 1);
        assert!(ok[0].read_only.is_none());
    }

    #[test]
    fn odd_anchor_or_big_stack_is_read_only() {
        let c = cat();
        let mut b = body(&[(0, WOOD, 1)]);
        b[19] = 0x41; // байт перед `80`
        assert!(read_chests(&b, &c)[0].read_only.is_some());
        let big = read_chests(&body(&[(0, WOOD, 501)]), &c);
        assert!(big[0].read_only.is_some());
    }

    #[test]
    fn nested_chest_with_records_makes_outer_read_only() {
        // предмет-сундук в ячейке 1 с count = 0x0104: внутри видится сундук с n = 1; его запись — байт
        // flags внешней записи и следующий предмет, целиком внутри внешнего
        let b = body(&[(0, WOOD, 5), (1, CHEST, 0x0104), (2, WOOD, 7)]);
        let cs = read_chests(&b, &c_cat());
        assert!(cs.iter().any(|x| x.items.len() == 3 && x.read_only.is_some()), "{cs:?}");
    }

    fn c_cat() -> Catalog {
        cat()
    }

    /// То же тело, но байты перед сундуком — как в версии 24: `40 00 20 | 00 00`.
    fn body24(recs: &[(u8, u32, u16)]) -> Vec<u8> {
        let mut b = body(recs);
        b.splice(19..21, [0x40, 0x00, 0x20]);
        b
    }

    /// Тело версии 24 с одним сундуком с названием: байт признаков `09`, за префабом ключ названия.
    fn named24(recs: &[(u8, u32, u16)]) -> Vec<u8> {
        let mut b = body24_tpl(recs);
        let at = read_chests_of(&b, &cat(), ENTITY_V24)[0].at;
        b[at - 1] = CHEST_NAMED;
        b.splice(at + 4..at + 4, [0x16, 0x9a, 0xf6, 0x36, 0x76, 0xd6, 0xd5, 0x82]);
        b
    }

    #[test]
    fn named_chest_reads_edits_and_upgrades_with_its_key() {
        let c = cat();
        let key = [0x16, 0x9a, 0xf6, 0x36, 0x76, 0xd6, 0xd5, 0x82];
        let b = named24(&[(0, WOOD, 5), (31, WOOD, 7)]);
        let cs = read_chests_of(&b, &c, ENTITY_V24);
        assert_eq!(cs.len(), 1);
        assert_eq!(cs[0].name_key, Some(key));
        assert!(cs[0].read_only.is_none());
        assert_eq!(cs[0].items.iter().map(|i| (i.slot, i.count)).collect::<Vec<_>>(), [(0, 5), (31, 7)]);
        // в версии 21 сундук с названием не встречался — только чтение
        let mut b21 = b.clone();
        b21.splice(19..22, [0x40, 0x80]);
        assert_eq!(read_chests_of(&b21, &c, ENTITY_V21)[0].read_only.as_deref(), Some("chest-odd"));
        // новое содержимое: ключ на месте, обратно — те же байты
        let e = WorldEdit::Chest { chest: cs[0].at, prefab: CHEST, before: cs[0].items.iter().map(|i| i.item.clone()).collect(), after: vec![] };
        let out = apply_contents(&b, ENTITY_V24, &cs, &[&e], &c).unwrap();
        let again = read_chests_of(&out, &c, ENTITY_V24);
        assert_eq!((again[0].name_key, again[0].items.len()), (Some(key), 0));
        let back = WorldEdit::Chest { chest: again[0].at, prefab: CHEST, before: vec![], after: cs[0].items.iter().map(|i| i.item.clone()).collect() };
        assert_eq!(apply_contents(&out, ENTITY_V24, &again, &[&back], &c).unwrap(), b);
        // улучшение: байт признаков и ключ остаются, префаб и ряды — нового сундука
        let e = WorldEdit::Upgrade { chest: cs[0].at, prefab: CHEST, to: MAGIC_56 };
        let out = apply_contents(&b, ENTITY_V24, &cs, &[&e], &c).unwrap();
        let again = read_chests_of(&out, &c, ENTITY_V24);
        let at = again[0].at;
        assert_eq!((again[0].prefab, again[0].capacity, again[0].name_key), (MAGIC_56, 56, Some(key)));
        assert_eq!(out[at - 1], CHEST_NAMED);
        assert_eq!(out[at + 12], 7, "рядов 56 / 8 — за ключом названия");
        assert_eq!(out[at + 4 + 8 + 1..], b[cs[0].at + 4 + 8 + 1..], "записи и всё после — прежние");
    }

    #[test]
    fn v24_anchor_is_three_bytes() {
        let c = cat();
        let b = body24(&[(0, WOOD, 1), (3, WOOD, 2)]);
        let ok = read_chests_of(&b, &c, ENTITY_V24);
        assert_eq!(ok.len(), 1);
        assert!(ok[0].read_only.is_none());
        // те же байты как версия 21 и байты версии 21 как версия 24 — только чтение
        assert!(read_chests_of(&b, &c, ENTITY_V21)[0].read_only.is_some());
        assert!(read_chests_of(&body(&[(0, WOOD, 1)]), &c, ENTITY_V24)[0].read_only.is_some());
        // первый байт: `40`, `60`, `C0` — как в образцах; другой — только чтение
        for (byte, ro) in [(0x60, false), (0xC0, false), (0x41, true), (0xE0, true)] {
            let mut odd = b.clone();
            odd[19] = byte;
            assert_eq!(read_chests_of(&odd, &c, ENTITY_V24)[0].read_only.is_some(), ro, "{byte:02X}");
        }
        // номер шаблона после черты (`at-3`, `at-2`) для разбора — любое значение
        for (lo, hi) in [(2u8, 0u8), (3, 0), (0xFF, 0), (0x10, 0x01)] {
            let mut n = b.clone();
            n[22] = lo;
            n[23] = hi;
            assert!(read_chests_of(&n, &c, ENTITY_V24)[0].read_only.is_none(), "{lo:02X} {hi:02X}");
        }
        // неизвестная версия — ничего не читаем
        assert!(read_chests_of(&b, &c, 25).is_empty());
    }

    #[test]
    fn meta_tail_by_version() {
        let mut v3 = vec![0u8; 51];
        v3[9..49].fill(0xFF);
        assert!(tail_ok(META_V3, &v3));
        assert!(!tail_ok(META_V3, &v3[..50]));
        assert!(!tail_ok(META_V3, &[0u8; 51]));
        assert!(!tail_ok(META_V3, &[0u8; 18]));
        assert!(tail_ok(META_V2, &[0u8; 18]));
        assert!(!tail_ok(META_V2, &v3));
        assert!(!tail_ok(4, &v3));
    }
}

#[cfg(all(test, any(feature = "native-zstd", feature = "pure-zstd")))]
mod modded_tests;
