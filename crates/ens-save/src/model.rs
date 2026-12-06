//! Модель сохранения без потерь.
//!
//! Правило: каждый байт тела блока принадлежит либо типизированному полю, либо куску
//! `Bytes`; порядок полей в структурах повторяет порядок байт в файле.

use crate::bytes::Bytes;
use serde::{Deserialize, Serialize};

/// Поле `Option` без значения по умолчанию: ключ в JSON обязателен, «нет поля» — это `null`.
fn required<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d)
}

/// Файл сохранения целиком.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SaveFile {
    /// Заголовок файла, 48 байт. Менять можно только счётчик (28..32) и время (32..36);
    /// размер файла, смещение таблицы и число блоков при сборке вычисляются заново.
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub header: Bytes,
    pub blocks: Vec<Block>,
}

/// То же, что [`SaveFile`]: имя для границы `parse`/`build`.
pub type SaveModel = SaveFile;

/// Блок контейнера.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Block {
    pub name: String,
    /// Заголовок блока (первые 14 байт `raw`). Только для чтения.
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub head: Bytes,
    /// Блок целиком, как лежит в файле (заголовок и тело, возможно сжатое). Только для чтения.
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub raw: Bytes,
    pub body: Body,
}

/// Разобранное тело блока.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Body {
    /// Блок не разбирается: при сборке уходит `raw`.
    Opaque {},
    Character(Character),
    Knowledge(Knowledge),
    CharacterData(CharacterData),
    Voiceover(Voiceover),
}

// ---------------------------------------------------------------- player_character

/// Блок `player_character`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Character {
    /// Байт 0: 0 или 1, смысл не установлен.
    pub variant: u8,
    pub appearance: Appearance,
    /// Байт 37 (в известных файлах 1).
    pub marker: u8,
    /// Пять чисел f32 внешности, 20 байт как есть.
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub sliders: Bytes,
    pub level: u32,
    pub xp: u32,
    pub skills: Vec<SkillNode>,
    pub effects: Vec<Effect>,
    /// Маска экипировки: младшие 16 бит — ячейки куклы, по взведённому биту на запись
    /// экипировки (k-я запись — в ячейке k-го взведённого бита); старшие — оружие в руках.
    pub equip_mask: u32,
    pub equipment: Vec<Item>,
    /// Каталог контейнеров; `None` — каталога нет (новый персонаж).
    #[serde(deserialize_with = "required")]
    pub directory: Option<Directory>,
    /// Контейнер A (основной инвентарь).
    pub main: Vec<Item>,
    /// Контейнер B.
    pub extra: Vec<Item>,
    /// Хвост блока: при наличии каталога 22 байта (версия 5) или 30 байт (версия 6),
    /// иначе нули до конца блока.
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub tail: Bytes,
    /// Часть блока после списка навыков, которую нельзя менять: разобрать её не удалось или
    /// разбор держится на подобранной длине. `None` — блок разобран полностью.
    #[serde(deserialize_with = "required")]
    pub frozen: Option<Frozen>,
}

/// Остаток блока `player_character` после списка навыков, сохранённый как есть.
///
/// При сборке блока в файл идут эти байты, а не поля `effects` … `tail`. Те поля показывают
/// лишь то, что удалось прочитать (пусто, если ничего), и обязаны остаться прежними.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Frozen {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub rest: Bytes,
    /// Почему остаток не разобран (для журнала, не для интерфейса).
    pub why: String,
}

/// Девять ссылок на пресеты внешности.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Appearance {
    pub voice_pack_id: u32,
    pub preset_id: u32,
    pub hair: u32,
    pub beard: u32,
    pub hair_color_preset_id: u32,
    pub beard_color_preset_id: u32,
    pub skin_color_preset_id: u32,
    pub eye_brow_color_preset_id: u32,
    pub eye_color_preset_id: u32,
}

/// Узел дерева навыков.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SkillNode {
    pub id: u32,
    pub rank: u8,
}

/// Запись списка эффектов.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Effect {
    pub id: u32,
    /// Два 64-битных значения, 16 байт как есть.
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub span: Bytes,
    /// Вид записи — маска полей; задаёт длину `rest`: 0x0C — 5, 0x0D — 6, 0x0E — 9, 0x10 — 8 байт.
    pub kind: u16,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub rest: Bytes,
}

/// Каталог контейнеров.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Directory {
    /// 4 байта: `05 K 00 00`. Контейнера B нет.
    Short,
    /// 8 байт: `T 00 X 00 05 K tag M`. При `tag == 0` контейнера B нет.
    Long { t: u8, x: u8, tag: u8 },
    /// Версия 6, когда не подходят `Short` и `Long`: числа u16 по одному на каждый
    /// взведённый бит маски экипировки с 16-го, затем `05 K tag M`.
    Wide { refs: Vec<u16>, tag: u8 },
}

/// Запись предмета.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Item {
    Known(KnownItem),
    /// Запись, которую разобрать не удалось. Менять, добавлять и удалять нельзя.
    Unknown {
        #[cfg_attr(feature = "ts", ts(type = "string"))]
        raw: Bytes,
    },
}

/// Разобранная запись предмета. Байт признаков в модели не хранится:
/// он вычисляется по тому, какие необязательные поля заданы.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KnownItem {
    pub slot: u8,
    pub id: u32,
    pub count: u16,
    /// Признак 0x01.
    #[serde(deserialize_with = "required")]
    pub level: Option<u8>,
    /// Признак 0x02.
    #[serde(deserialize_with = "required")]
    pub durability: Option<Durability>,
    /// Признак 0x04: два числа, смысл не установлен.
    #[serde(deserialize_with = "required")]
    pub pair: Option<[u32; 2]>,
    /// Признак 0x08: краска, id предмета палитры (`ColorPalette_*`).
    #[serde(deserialize_with = "required")]
    pub color: Option<u32>,
    /// Признак 0x10.
    #[serde(deserialize_with = "required")]
    pub upgrades: Option<Upgrades>,
    /// Признак 0x20.
    #[serde(deserialize_with = "required")]
    pub gem: Option<Gem>,
    /// Байты записи после известных полей. Сейчас всегда пусто.
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub rest: Bytes,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Durability {
    pub current: u32,
    pub max: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Upgrades {
    pub slots: u8,
    pub used: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Gem {
    pub id: u32,
    pub level: u8,
}

// ---------------------------------------------------------------- player_knowledge

/// Блок `player_knowledge`. В файле сначала идут все ключи, потом все значения.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Knowledge {
    pub version: u32,
    pub entries: Vec<KnowledgeEntry>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KnowledgeEntry {
    pub key: u32,
    pub value: u32,
}

// ---------------------------------------------------------------- character_data

/// Блок `character_data`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CharacterData {
    /// Байт 0: 0 или 1, смысл не установлен.
    pub variant: u8,
    pub k1: u32,
    pub name: String,
    /// GUID персонажа, 16 байт; равен идентификатору слота в заголовке файла.
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub guid: Bytes,
    /// 24 байта после GUID (в известных файлах нули).
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub reserved: Bytes,
    /// Время записи, unix-секунды.
    pub time: u32,
    pub flag_a: u32,
    pub flag_b: u8,
    /// Секция бита 0 маски целиком (33 байта, байт длины, строка), как есть.
    #[serde(deserialize_with = "required")]
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub place: Option<Bytes>,
    /// Списки id для битов 1, 2, 3 маски.
    #[serde(deserialize_with = "required")]
    pub list1: Option<Vec<u32>>,
    #[serde(deserialize_with = "required")]
    pub list2: Option<Vec<u32>>,
    #[serde(deserialize_with = "required")]
    pub list3: Option<Vec<u32>>,
    /// Завершающее число.
    pub last: u32,
    /// Байты после завершающего числа: в версии 3 их нет, в версии 4 — один байт
    /// (в известных файлах 0). Менять нельзя.
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub extra: Bytes,
}

// ---------------------------------------------------------------- voiceover

/// Блок `voiceover`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Voiceover {
    pub records: Vec<VoiceRecord>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VoiceRecord {
    pub id: u32,
    pub value: i32,
    /// 16 байт, смысл не установлен.
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub rest: Bytes,
}
