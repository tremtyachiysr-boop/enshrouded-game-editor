//! Чтение байт ресурсов (чанки zstd из `.kfc_resources`) и содержимого (`.dat`).

use std::collections::VecDeque;
use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::{Archive, ContentInfo, ContentKey, KfcError, ResourceInfo, ResourceKey};

/// Сколько распакованных чанков держать в памяти по умолчанию (чанк — около 8 МиБ).
const DEFAULT_CHUNK_CACHE: usize = 4;

/// Читатель байт. Держит открытые файлы и последние распакованные чанки.
///
/// Ресурсы лежат в общем потоке, сжатом чанками. Соседние по смещению ресурсы
/// попадают в один чанк, поэтому проход по многим ресурсам нужно делать в порядке
/// смещений (`Archive::resources_by_offset`).
pub struct Reader<'a> {
    archive: &'a Archive,
    resources: Option<File>,
    dats: Vec<Option<File>>,
    cache: VecDeque<(usize, Vec<u8>)>,
    cache_limit: usize,
    frame: Vec<u8>,
    unpacker: Option<zstd::bulk::Decompressor<'static>>,
}

fn open(path: &Path) -> Result<File, KfcError> {
    File::open(path).map_err(|source| KfcError::Io { path: path.to_path_buf(), source })
}

/// Читает ровно `buf.len()` байт с позиции `offset`. Конец файла раньше срока — `Truncated`.
fn read_at(
    file: &mut File,
    path: impl FnOnce() -> PathBuf,
    offset: u64,
    buf: &mut [u8],
    what: &'static str,
) -> Result<(), KfcError> {
    let result = file.seek(SeekFrom::Start(offset)).and_then(|_| file.read_exact(buf));
    match result {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::UnexpectedEof => Err(KfcError::Truncated { what }),
        Err(source) => Err(KfcError::Io { path: path(), source }),
    }
}

fn buffer(len: u64, what: &str) -> Result<Vec<u8>, KfcError> {
    let len = usize::try_from(len)
        .map_err(|_| KfcError::Inconsistent { what: format!("{what}: размер {len} не помещается в память") })?;
    let mut v = Vec::new();
    v.try_reserve_exact(len)
        .map_err(|_| KfcError::Inconsistent { what: format!("{what}: не хватило памяти на {len} байт") })?;
    Ok(v)
}

impl<'a> Reader<'a> {
    pub(crate) fn new(archive: &'a Archive) -> Self {
        Reader {
            archive,
            resources: None,
            dats: Vec::new(),
            cache: VecDeque::new(),
            cache_limit: DEFAULT_CHUNK_CACHE,
            frame: Vec::new(),
            unpacker: None,
        }
    }

    /// Задаёт число распакованных чанков, которые держатся в памяти (не меньше одного).
    pub fn set_chunk_cache(&mut self, chunks: usize) {
        self.cache_limit = chunks.max(1);
        while self.cache.len() > self.cache_limit {
            self.cache.pop_back();
        }
    }

    /// Распакованные байты ресурса; `None`, если такого ключа нет.
    pub fn read_resource(&mut self, key: &ResourceKey) -> Result<Option<Vec<u8>>, KfcError> {
        match self.archive.resource(key) {
            Some(info) => self.read_resource_info(info).map(Some),
            None => Ok(None),
        }
    }

    /// То же по записи из `Archive::resources` (без поиска по ключу).
    pub fn read_resource_info(&mut self, info: &ResourceInfo) -> Result<Vec<u8>, KfcError> {
        let chunks = &self.archive.chunks;
        let end = info.offset + info.size;
        if end > self.archive.stream_size {
            return Err(KfcError::Inconsistent {
                what: format!("ресурс {} выходит за конец распакованного потока", info.key),
            });
        }
        let mut out = buffer(info.size, "ресурс")?;
        // Первый чанк, который кончается после начала ресурса.
        let mut i = chunks.partition_point(|c| c.stream_offset + c.stream_len <= info.offset);
        let mut pos = info.offset;
        while pos < end {
            let c = chunks[i];
            let from = (pos - c.stream_offset) as usize;
            let to = (end.min(c.stream_offset + c.stream_len) - c.stream_offset) as usize;
            let data = self.chunk(i, &info.key)?;
            out.extend_from_slice(&data[from..to]);
            pos = c.stream_offset + to as u64;
            i += 1;
        }
        Ok(out)
    }

    /// Распакованный чанк `i` (из кэша или с диска).
    fn chunk(&mut self, i: usize, key: &ResourceKey) -> Result<&[u8], KfcError> {
        if let Some(at) = self.cache.iter().position(|(n, _)| *n == i) {
            if at != 0 {
                let hit = self.cache.remove(at).expect("позиция только что найдена");
                self.cache.push_front(hit);
            }
            return Ok(&self.cache[0].1);
        }
        let archive = self.archive;
        let c = archive.chunks[i];
        let path = archive.resources_path();
        let file = match &mut self.resources {
            Some(f) => f,
            slot => slot.insert(open(&path)?),
        };
        self.frame.clear();
        self.frame.resize(c.frame_len as usize, 0);
        read_at(
            file,
            || path,
            c.file_offset,
            &mut self.frame,
            "enshrouded.kfc_resources короче, чем указано в таблице чанков",
        )?;

        // Буфер берём у вытесняемого чанка, чтобы не выделять 8 МиБ заново.
        let mut out = if self.cache.len() >= self.cache_limit {
            let (_, mut old) = self.cache.pop_back().expect("кэш не пуст");
            old.clear();
            old
        } else {
            Vec::new()
        };
        let need = c.stream_len as usize;
        if out.capacity() < need {
            out = buffer(c.stream_len, "чанк")?;
        }
        let unpack_error = |why: String| KfcError::Unpack { key: format!("чанк {i} (ресурс {key}): {why}") };
        let unpacker = match &mut self.unpacker {
            Some(u) => u,
            slot => slot.insert(
                zstd::bulk::Decompressor::new().map_err(|e| unpack_error(e.to_string()))?,
            ),
        };
        // Размер в кадре не записан: распаковываем в буфер длиной по таблице чанков.
        unpacker
            .decompress_to_buffer(&self.frame, &mut out)
            .map_err(|e| unpack_error(e.to_string()))?;
        if out.len() != need {
            return Err(unpack_error(format!("получено {} байт, по таблице {need}", out.len())));
        }
        self.cache.push_front((i, out));
        Ok(&self.cache[0].1)
    }

    /// Байты содержимого из `.dat`; `None`, если такого ключа нет.
    pub fn read_content(&mut self, key: &ContentKey) -> Result<Option<Vec<u8>>, KfcError> {
        match self.archive.content(key) {
            Some(info) => self.read_content_info(info).map(Some),
            None => Ok(None),
        }
    }

    /// То же по записи из `Archive::contents`.
    pub fn read_content_info(&mut self, info: &ContentInfo) -> Result<Vec<u8>, KfcError> {
        let archive = self.archive;
        let n = info.container as usize;
        if n >= archive.dats.len() {
            return Err(KfcError::Inconsistent {
                what: format!("{}: номер файла .dat {n} за пределами списка", info.key),
            });
        }
        if self.dats.len() <= n {
            self.dats.resize_with(n + 1, || None);
        }
        let path = archive.dat_path(info.container);
        let file = match &mut self.dats[n] {
            Some(f) => f,
            slot => slot.insert(open(&path)?),
        };
        let mut out = buffer(info.key.size as u64, "содержимое")?;
        out.resize(info.key.size as usize, 0);
        read_at(file, || path, info.offset, &mut out, "файл .dat короче, чем указано в индексе")?;
        Ok(out)
    }
}
