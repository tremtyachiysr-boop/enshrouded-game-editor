//! ens-kfc: чтение архивов игры формата KFC4 (`enshrouded.kfc`,
//! `enshrouded.kfc_resources`, `enshrouded_NNN.dat`). Только чтение.
//!
//! Формат описан в `форматы/kfc4.md`. Крейт ничего не знает об именах типов:
//! ресурс для него — байты с ключом (GUID, хеш типа, часть).

mod index;
mod reader;

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

pub use reader::Reader;

/// Имя файла индекса в папке игры.
pub const KFC_FILE: &str = "enshrouded.kfc";
/// Имя файла со сжатыми ресурсами в папке игры.
pub const RESOURCES_FILE: &str = "enshrouded.kfc_resources";

#[derive(thiserror::Error, Debug)]
pub enum KfcError {
    #[error("это не архив KFC4: неверная подпись файла")]
    NotKfc4,
    #[error("файл обрезан: {what}")]
    Truncated { what: &'static str },
    #[error("данные архива не согласованы: {what}")]
    Inconsistent { what: String },
    #[error("ошибка чтения файла {}: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("не удалось распаковать: {key}")]
    Unpack { key: String },
}

/// GUID ресурса: 16 байт в том виде, в каком они лежат в ключе.
/// Текст — как в именах файлов эталонной выгрузки: первые три группы
/// читаются как little-endian, последние 8 байт идут как есть.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Guid(pub [u8; 16]);

impl fmt::Display for Guid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let b = &self.0;
        write!(
            f,
            "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            b[3], b[2], b[1], b[0], b[5], b[4], b[7], b[6], b[8], b[9], b[10], b[11], b[12], b[13],
            b[14], b[15]
        )
    }
}

/// Ошибка разбора текста GUID или имени ресурса.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseKeyError;

impl fmt::Display for ParseKeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("неверная запись GUID или имени ресурса")
    }
}

impl std::error::Error for ParseKeyError {}

impl FromStr for Guid {
    type Err = ParseKeyError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let t = s.as_bytes();
        if t.len() != 36 || t[8] != b'-' || t[13] != b'-' || t[18] != b'-' || t[23] != b'-' {
            return Err(ParseKeyError);
        }
        let mut raw = [0u8; 16];
        let mut n = 0;
        let mut i = 0;
        while i < 36 {
            if t[i] == b'-' {
                i += 1;
                continue;
            }
            let hi = (t[i] as char).to_digit(16).ok_or(ParseKeyError)?;
            let lo = (t[i + 1] as char).to_digit(16).ok_or(ParseKeyError)?;
            raw[n] = (hi * 16 + lo) as u8;
            n += 1;
            i += 2;
        }
        Ok(Guid([
            raw[3], raw[2], raw[1], raw[0], raw[5], raw[4], raw[7], raw[6], raw[8], raw[9], raw[10],
            raw[11], raw[12], raw[13], raw[14], raw[15],
        ]))
    }
}

/// Ключ ресурса. Текст: `<guid>_<хеш типа, 8 hex>_<часть>` — имя файла эталона без `.json`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ResourceKey {
    pub guid: Guid,
    pub type_hash: u32,
    pub part: u32,
}

impl fmt::Display for ResourceKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}_{:08x}_{}", self.guid, self.type_hash, self.part)
    }
}

impl FromStr for ResourceKey {
    type Err = ParseKeyError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut parts = s.split('_');
        let (Some(g), Some(h), Some(p), None) = (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(ParseKeyError);
        };
        if h.len() != 8 || p.is_empty() || !p.bytes().all(|c| c.is_ascii_digit()) {
            return Err(ParseKeyError);
        }
        Ok(ResourceKey {
            guid: g.parse()?,
            type_hash: u32::from_str_radix(h, 16).map_err(|_| ParseKeyError)?,
            part: p.parse().map_err(|_| ParseKeyError)?,
        })
    }
}

/// Ключ содержимого `.dat`: размер записи в байтах и три слова хеша.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ContentKey {
    pub size: u32,
    pub hash: [u32; 3],
}

impl fmt::Display for ContentKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "содержимое {}:{:08x}{:08x}{:08x}", self.size, self.hash[0], self.hash[1], self.hash[2])
    }
}

/// Ресурс: ключ и место в распакованном потоке `.kfc_resources`.
/// Сжатие в архиве идёт чанками, а не по ресурсам, поэтому отдельного
/// «сжатого размера» у ресурса нет.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ResourceInfo {
    pub key: ResourceKey,
    /// Смещение в распакованном потоке.
    pub offset: u64,
    /// Настоящий размер в байтах (распакованный). Обычно равен `table_size`; у ресурсов
    /// больше 2^25 байт в таблице хранится остаток по модулю 2^25, и размер восстанавливается
    /// по началу следующего ресурса (`ресурс.md`, п. 9).
    pub size: u64,
    /// Размер как записан в таблице значений `.kfc`.
    pub table_size: u64,
}

/// Запись содержимого: ключ, номер файла `.dat` и смещение в нём.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ContentInfo {
    pub key: ContentKey,
    pub container: u16,
    pub offset: u64,
}

/// Строка версии из индекса: `<номер сборки>|<ветка>|<время UTC>`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BuildInfo {
    /// Номер сборки игры (первое поле строки); 0, если не разобрался.
    pub game_build: u64,
    pub branch: String,
    pub timestamp: String,
    pub raw: String,
}

/// Файл `.dat` по таблице индекса.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DatInfo {
    pub size: u64,
    pub entries: u64,
}

/// Чанк `.kfc_resources`: отдельный кадр zstd.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ChunkInfo {
    pub file_offset: u64,
    /// Место под кадр в файле (кадр и нулевой хвост).
    pub file_len: u64,
    /// Длина самого кадра zstd.
    pub frame_len: u64,
    /// Смещение распакованных данных в общем потоке.
    pub stream_offset: u64,
    /// Длина распакованных данных.
    pub stream_len: u64,
}

/// Тип ресурсов по таблицам индекса.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TypeInfo {
    pub type_hash: u32,
    pub internal_hash: u32,
    /// Число ресурсов типа по таблице сведений о типах.
    pub count: u32,
}

/// Итог проверки хеш-таблиц индекса (`Archive::check_tables`).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct TableCheck {
    /// Записей содержимого всего / лежащих в корзине `hash0 & (число корзин − 1)`.
    pub content_total: usize,
    pub content_in_bucket: usize,
    /// Корзины содержимого идут подряд и покрывают все ключи.
    pub content_buckets_cover: bool,
    /// Корзины ресурсов идут подряд и покрывают все ключи
    /// (функция хеша ключа ресурса неизвестна, сам хеш не проверяется).
    pub resource_buckets_cover: bool,
    /// Типов всего / лежащих в корзине `хеш типа & (число корзин − 1)`.
    pub type_total: usize,
    pub type_in_bucket: usize,
    pub type_buckets_cover: bool,
    /// Таблица порядка типов — перестановка индексов ресурсов.
    pub order_is_permutation: bool,
    /// Типов, у которых диапазон в таблице порядка содержит ровно ресурсы этого типа.
    pub type_ranges_ok: usize,
    /// Словесные описания первых найденных нарушений.
    pub problems: Vec<String>,
}

impl TableCheck {
    pub fn is_ok(&self) -> bool {
        self.content_in_bucket == self.content_total
            && self.content_buckets_cover
            && self.resource_buckets_cover
            && self.type_in_bucket == self.type_total
            && self.type_buckets_cover
            && self.order_is_permutation
            && self.type_ranges_ok == self.type_total
    }
}

/// Разобранный индекс архива.
pub struct Archive {
    pub(crate) game_dir: PathBuf,
    pub(crate) build: BuildInfo,
    pub(crate) summary_id: u64,
    pub(crate) dats: Vec<DatInfo>,
    pub(crate) chunks: Vec<ChunkInfo>,
    pub(crate) stream_size: u64,
    pub(crate) resources: Vec<ResourceInfo>,
    pub(crate) contents: Vec<ContentInfo>,
    pub(crate) resource_index: HashMap<ResourceKey, u32>,
    pub(crate) content_index: HashMap<ContentKey, u32>,
    pub(crate) type_hashes: Vec<u32>,
    pub(crate) type_infos: Vec<(u32, u32, u32)>,
    pub(crate) type_order: Vec<u32>,
    pub(crate) content_buckets: Vec<(u32, u32)>,
    pub(crate) resource_buckets: Vec<(u32, u32)>,
    pub(crate) type_buckets: Vec<(u32, u32)>,
    pub(crate) warnings: Vec<String>,
}

impl Archive {
    /// Открывает архив в папке игры. Читает только `enshrouded.kfc`.
    pub fn open(game_dir: &Path) -> Result<Self, KfcError> {
        let path = game_dir.join(KFC_FILE);
        let data = std::fs::read(&path).map_err(|source| KfcError::Io { path, source })?;
        Self::parse(game_dir, &data)
    }

    /// Разбирает байты `enshrouded.kfc`. Папка игры запоминается для чтения
    /// `.kfc_resources` и `.dat`; сама она здесь не читается.
    pub fn parse(game_dir: &Path, kfc: &[u8]) -> Result<Self, KfcError> {
        index::parse(game_dir, kfc)
    }

    pub fn game_dir(&self) -> &Path {
        &self.game_dir
    }

    pub fn build(&self) -> &BuildInfo {
        &self.build
    }

    /// Хеши типов ресурсов в порядке таблицы индекса.
    pub fn resource_types(&self) -> &[u32] {
        &self.type_hashes
    }

    /// Типы со сведениями из индекса (в том же порядке, что `resource_types`).
    pub fn types(&self) -> impl Iterator<Item = TypeInfo> + '_ {
        self.type_hashes
            .iter()
            .zip(&self.type_infos)
            .map(|(&type_hash, &(internal_hash, _, count))| TypeInfo { type_hash, internal_hash, count })
    }

    /// Ресурсы в порядке таблицы ключей.
    pub fn resources(&self) -> impl Iterator<Item = &ResourceInfo> {
        self.resources.iter()
    }

    /// Ресурсы в порядке смещений в потоке. Для прохода по всем ресурсам
    /// читать нужно в этом порядке: каждый чанк распаковывается один раз.
    pub fn resources_by_offset(&self) -> Vec<&ResourceInfo> {
        let mut v: Vec<&ResourceInfo> = self.resources.iter().collect();
        v.sort_by_key(|r| r.offset);
        v
    }

    pub fn contents(&self) -> impl Iterator<Item = &ContentInfo> {
        self.contents.iter()
    }

    pub fn resource(&self, key: &ResourceKey) -> Option<&ResourceInfo> {
        self.resource_index.get(key).map(|&i| &self.resources[i as usize])
    }

    pub fn content(&self, key: &ContentKey) -> Option<&ContentInfo> {
        self.content_index.get(key).map(|&i| &self.contents[i as usize])
    }

    pub fn dat_files(&self) -> &[DatInfo] {
        &self.dats
    }

    pub fn chunks(&self) -> &[ChunkInfo] {
        &self.chunks
    }

    /// Длина распакованного потока ресурсов.
    pub fn stream_size(&self) -> u64 {
        self.stream_size
    }

    /// Размер `.kfc_resources` по таблице чанков.
    pub fn resources_file_size(&self) -> u64 {
        self.chunks.iter().map(|c| c.file_offset + c.file_len).max().unwrap_or(0)
    }

    /// Первое число сводной записи (смысл неизвестен; идентификатор набора).
    pub fn summary_id(&self) -> u64 {
        self.summary_id
    }

    /// Отклонения от описанного формата, не мешающие чтению
    /// (новая таблица в пустом поле, нарушенное выравнивание и т.п.).
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    pub fn resources_path(&self) -> PathBuf {
        self.game_dir.join(RESOURCES_FILE)
    }

    pub fn dat_path(&self, container: u16) -> PathBuf {
        self.game_dir.join(format!("enshrouded_{container:03}.dat"))
    }

    /// Читатель байт ресурсов и содержимого. Файлы открываются при первом обращении.
    pub fn reader(&self) -> Reader<'_> {
        Reader::new(self)
    }

    /// Проверяет хеш-таблицы индекса по описанным правилам.
    pub fn check_tables(&self) -> TableCheck {
        index::check_tables(self)
    }
}

/// FNV-1a, 32 бита: хеш типа = `fnv1a32(qualifiedName)`.
pub fn fnv1a32(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    for &b in bytes {
        h = (h ^ b as u32).wrapping_mul(0x0100_0193);
    }
    h
}
