//! Тесты на синтетическом мини-архиве: файлы игры не нужны.

use std::path::{Path, PathBuf};

use ens_kfc::{Archive, ContentKey, Guid, KfcError, ResourceKey};

/// Мини-архив: все таблицы в виде, удобном для порчи перед сборкой.
struct Mini {
    version: Vec<u8>,
    dats: Vec<(u64, u64)>,
    summary: (u64, u64, u32),
    chunks: Vec<[u32; 5]>,
    order: Vec<u32>,
    content_buckets: Vec<(u32, u32)>,
    content_keys: Vec<[u32; 4]>,
    content_values: Vec<(u64, u64)>,
    resource_buckets: Vec<(u32, u32)>,
    resource_keys: Vec<([u8; 16], u32, u32)>,
    resource_values: Vec<(u32, u32)>,
    type_buckets: Vec<(u32, u32)>,
    type_hashes: Vec<u32>,
    type_infos: Vec<(u32, u32, u32)>,
    /// Содержимое файлов для папки «игры».
    resources_file: Vec<u8>,
    dat_files: Vec<Vec<u8>>,
    /// Распакованный поток — для сверки в тестах.
    stream: Vec<u8>,
}

const GUID_A: [u8; 16] = [0x44, 0xc2, 0x7f, 0x5c, 0x54, 0x4e, 0x56, 0x4c, 0x83, 0x8f, 0xf8, 0x35, 0x3c, 0x58, 0x89, 0x17];
const GUID_B: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
const TYPE_A: u32 = 0xF257_640C;
const TYPE_B: u32 = 0x0112_52AC;

fn buckets(n: usize, hashes: &[u32]) -> Vec<(u32, u32)> {
    // Записи уже отсортированы по корзине.
    let mut out = vec![(0u32, 0u32); n];
    for h in hashes {
        out[(*h as usize) & (n - 1)].1 += 1;
    }
    let mut start = 0;
    for b in &mut out {
        b.0 = start;
        start += b.1;
    }
    out
}

impl Mini {
    fn new() -> Self {
        // Поток ресурсов: два чанка по 32 байта. Ресурс 0 — [0, 10), ресурс 1 — [16, 56),
        // то есть пересекает границу чанков.
        let stream: Vec<u8> = (0..64u8).map(|i| i.wrapping_mul(7).wrapping_add(3)).collect();
        let mut resources_file = Vec::new();
        let mut chunks = Vec::new();
        for (i, part) in stream.chunks(32).enumerate() {
            let frame = zstd::bulk::compress(part, 3).unwrap();
            let file_off = resources_file.len() as u32;
            resources_file.extend_from_slice(&frame);
            resources_file.resize(resources_file.len().next_multiple_of(4096), 0);
            chunks.push([
                file_off,
                resources_file.len() as u32 - file_off,
                frame.len() as u32,
                i as u32 * 32,
                part.len() as u32,
            ]);
        }

        let dat0: Vec<u8> = (0..4096u32).map(|i| (i % 251) as u8).collect();
        let dat1: Vec<u8> = (0..8192u32).map(|i| (i % 241) as u8).collect();

        // Ключи содержимого: корзина = hash0 & 3; порядок по корзине.
        let content_keys = vec![[5000, 0x11, 0xAAAA, 0xBBBB], [10, 0x12, 0xCCCC, 0xDDDD]];
        let content_values = vec![(1u64 << 48, 0u64), (4000, 0)];
        // Типы: корзина = младший байт; 0x0C < 0xAC.
        let type_hashes = vec![TYPE_A, TYPE_B];

        Mini {
            version: b"777|^/test/branch|2026-01-02T03:04:05Z".to_vec(),
            dats: vec![(4096, 1), (8192, 1)],
            summary: (0xDEAD_BEEF_0BAD_F00D, 2, 2),
            chunks,
            order: vec![1, 0],
            content_buckets: buckets(4, &[0x11, 0x12]),
            content_keys,
            content_values,
            resource_buckets: vec![(0, 1), (1, 0), (1, 1), (2, 0)],
            resource_keys: vec![(GUID_A, TYPE_B, 0), (GUID_B, TYPE_A, 3)],
            resource_values: vec![(0, 10), (16, 40)],
            type_buckets: buckets(256, &type_hashes),
            type_hashes,
            type_infos: vec![(0x1111, 0, 1), (0x2222, 1, 1)],
            resources_file,
            dat_files: vec![dat0, dat1],
            stream,
        }
    }

    /// Собирает `enshrouded.kfc`; возвращает байты и диапазоны таблиц в порядке их размещения.
    fn build(&self) -> (Vec<u8>, Vec<(usize, usize)>) {
        fn pair(v: &[(u32, u32)]) -> Vec<u8> {
            v.iter().flat_map(|(a, b)| [a.to_le_bytes(), b.to_le_bytes()].concat()).collect()
        }
        fn words(v: &[u32]) -> Vec<u8> {
            v.iter().flat_map(|a| a.to_le_bytes()).collect()
        }
        let mut summary = Vec::new();
        summary.extend_from_slice(&self.summary.0.to_le_bytes());
        summary.extend_from_slice(&self.summary.1.to_le_bytes());
        summary.extend_from_slice(&self.summary.2.to_le_bytes());
        let pair64 = |v: &[(u64, u64)]| -> Vec<u8> {
            v.iter().flat_map(|(a, b)| [a.to_le_bytes(), b.to_le_bytes()].concat()).collect()
        };
        let resource_keys: Vec<u8> = self
            .resource_keys
            .iter()
            .flat_map(|(g, t, p)| {
                let mut k = g.to_vec();
                k.extend_from_slice(&t.to_le_bytes());
                k.extend_from_slice(&p.to_le_bytes());
                k.extend_from_slice(&[0; 8]);
                k
            })
            .collect();
        let type_infos: Vec<u8> = self
            .type_infos
            .iter()
            .flat_map(|(a, b, c)| [a.to_le_bytes(), b.to_le_bytes(), c.to_le_bytes()].concat())
            .collect();

        // (поле заголовка, число записей, байты, выравнивание) в порядке размещения в файле.
        let tables: Vec<(usize, usize, Vec<u8>, usize)> = vec![
            (16, self.version.len(), self.version.clone(), 4),
            (24, self.dats.len(), pair64(&self.dats), 8),
            (48, 1, summary, 8),
            (136, self.chunks.len(), words(&self.chunks.concat()), 4),
            (56, self.order.len(), words(&self.order), 4),
            (64, self.content_buckets.len(), pair(&self.content_buckets), 4),
            (72, self.content_keys.len(), words(&self.content_keys.concat()), 4),
            (80, self.content_values.len(), pair64(&self.content_values), 8),
            (88, self.resource_buckets.len(), pair(&self.resource_buckets), 4),
            (96, self.resource_keys.len(), resource_keys, 4),
            (104, self.resource_values.len(), pair(&self.resource_values), 4),
            (112, self.type_buckets.len(), pair(&self.type_buckets), 4),
            (120, self.type_hashes.len(), words(&self.type_hashes), 4),
            (128, self.type_infos.len(), type_infos, 4),
        ];
        let mut out = vec![0u8; 144];
        out[..4].copy_from_slice(b"KFC4");
        out[8..12].copy_from_slice(&12u32.to_le_bytes());
        let mut ranges = Vec::new();
        for (field, count, bytes, align) in tables {
            out.resize(out.len().next_multiple_of(align), 0);
            let start = out.len();
            out[field..field + 4].copy_from_slice(&((start - field) as u32).to_le_bytes());
            out[field + 4..field + 8].copy_from_slice(&(count as u32).to_le_bytes());
            out.extend_from_slice(&bytes);
            ranges.push((start, out.len()));
        }
        let end = out.len() as u32;
        out[4..8].copy_from_slice(&end.to_le_bytes());
        out.resize(out.len().next_multiple_of(4096), 0);
        (out, ranges)
    }

    fn parse(&self) -> Result<Archive, KfcError> {
        Archive::parse(Path::new("нет-такой-папки"), &self.build().0)
    }

    /// Пишет «папку игры» во временный каталог.
    fn write(&self, name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ens-kfc-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("enshrouded.kfc"), self.build().0).unwrap();
        std::fs::write(dir.join("enshrouded.kfc_resources"), &self.resources_file).unwrap();
        for (i, d) in self.dat_files.iter().enumerate() {
            std::fs::write(dir.join(format!("enshrouded_{i:03}.dat")), d).unwrap();
        }
        dir
    }
}

fn key_a() -> ResourceKey {
    ResourceKey { guid: Guid(GUID_A), type_hash: TYPE_B, part: 0 }
}
fn key_b() -> ResourceKey {
    ResourceKey { guid: Guid(GUID_B), type_hash: TYPE_A, part: 3 }
}
fn content_a() -> ContentKey {
    ContentKey { size: 5000, hash: [0x11, 0xAAAA, 0xBBBB] }
}
fn content_b() -> ContentKey {
    ContentKey { size: 10, hash: [0x12, 0xCCCC, 0xDDDD] }
}

fn inconsistent(r: Result<Archive, KfcError>) -> String {
    match r {
        Err(KfcError::Inconsistent { what }) => what,
        Err(e) => panic!("ожидалась Inconsistent, получено {e:?}"),
        Ok(_) => panic!("ожидалась Inconsistent, архив разобрался"),
    }
}

#[test]
fn mini_archive_tables() {
    let mini = Mini::new();
    let a = mini.parse().unwrap();
    assert!(a.warnings().is_empty(), "{:?}", a.warnings());
    let b = a.build();
    assert_eq!(b.game_build, 777);
    assert_eq!(b.branch, "^/test/branch");
    assert_eq!(b.timestamp, "2026-01-02T03:04:05Z");
    assert_eq!(b.raw, "777|^/test/branch|2026-01-02T03:04:05Z");
    assert_eq!(a.resource_types(), &[TYPE_A, TYPE_B]);
    assert_eq!(a.resources().count(), 2);
    assert_eq!(a.contents().count(), 2);
    assert_eq!(a.dat_files().len(), 2);
    assert_eq!(a.chunks().len(), 2);
    assert_eq!(a.stream_size(), 64);
    assert_eq!(a.summary_id(), 0xDEAD_BEEF_0BAD_F00D);
    assert_eq!(a.resources_file_size(), mini.resources_file.len() as u64);

    let r = a.resource(&key_b()).unwrap();
    assert_eq!((r.offset, r.size), (16, 40));
    assert!(a.resource(&ResourceKey { part: 1, ..key_a() }).is_none());
    let c = a.content(&content_a()).unwrap();
    assert_eq!((c.container, c.offset), (1, 0));
    let c = a.content(&content_b()).unwrap();
    assert_eq!((c.container, c.offset), (0, 4000));
    assert!(a.content(&ContentKey { size: 11, ..content_b() }).is_none());

    let types: Vec<_> = a.types().collect();
    assert_eq!((types[1].type_hash, types[1].internal_hash, types[1].count), (TYPE_B, 0x2222, 1));
    assert_eq!(a.resources_by_offset()[0].key, key_a());

    let check = a.check_tables();
    assert!(check.is_ok(), "{check:?}");
    assert_eq!((check.content_in_bucket, check.type_in_bucket, check.type_ranges_ok), (2, 2, 2));
}

#[test]
fn mini_archive_reads() {
    let mini = Mini::new();
    let dir = mini.write("reads");
    let a = Archive::open(&dir).unwrap();
    let mut r = a.reader();
    assert_eq!(r.read_resource(&key_a()).unwrap().unwrap(), &mini.stream[0..10]);
    // Ресурс на границе двух чанков склеивается.
    assert_eq!(r.read_resource(&key_b()).unwrap().unwrap(), &mini.stream[16..56]);
    assert!(r.read_resource(&ResourceKey { part: 9, ..key_a() }).unwrap().is_none());
    // С кэшем на один чанк результат тот же.
    r.set_chunk_cache(1);
    assert_eq!(r.read_resource(&key_b()).unwrap().unwrap(), &mini.stream[16..56]);
    assert_eq!(r.read_resource(&key_a()).unwrap().unwrap(), &mini.stream[0..10]);

    assert_eq!(r.read_content(&content_a()).unwrap().unwrap(), &mini.dat_files[1][..5000]);
    assert_eq!(r.read_content(&content_b()).unwrap().unwrap(), &mini.dat_files[0][4000..4010]);
    assert!(r.read_content(&ContentKey { size: 1, hash: [0; 3] }).unwrap().is_none());
    drop(r);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn resource_larger_than_table_size_is_read_in_full() {
    // Размер в таблице хранит остаток по модулю 2^25 (ресурс.md, п. 9): ресурс A по таблице
    // 10 байт, на деле 2^25 + 10, а следом, через выравнивание, начинается ресурс B.
    let mut mini = Mini::new();
    let wrap = 1usize << 25;
    let stream: Vec<u8> = (0..wrap + 64).map(|i| (i % 251) as u8).collect();
    let frame = zstd::bulk::compress(&stream, 3).unwrap();
    let mut file = frame.clone();
    file.resize(file.len().next_multiple_of(4096), 0);
    mini.chunks = vec![[0, file.len() as u32, frame.len() as u32, 0, stream.len() as u32]];
    mini.resources_file = file;
    mini.summary.2 = 1;
    mini.resource_values = vec![(0, 10), ((wrap + 16) as u32, 40)];
    mini.stream = stream;
    let dir = mini.write("oversized");
    let a = Archive::open(&dir).unwrap();
    let info = *a.resource(&key_a()).unwrap();
    assert_eq!((info.table_size, info.size), (10, wrap as u64 + 10));
    let info_b = *a.resource(&key_b()).unwrap();
    assert_eq!((info_b.table_size, info_b.size), (40, 40), "ресурс с промежутком меньше 16 не меняется");
    assert!(a.warnings().is_empty());
    let mut r = a.reader();
    let data = r.read_resource(&key_a()).unwrap().unwrap();
    assert_eq!(data.len(), wrap + 10);
    assert_eq!(&data[..], &mini.stream[..wrap + 10]);
    assert_eq!(r.read_resource(&key_b()).unwrap().unwrap(), &mini.stream[wrap + 16..wrap + 56]);
    drop(r);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn bad_signature() {
    let (mut kfc, _) = Mini::new().build();
    kfc[3] = b'3';
    assert!(matches!(Archive::parse(Path::new("."), &kfc), Err(KfcError::NotKfc4)));
    assert!(matches!(Archive::parse(Path::new("."), b""), Err(KfcError::NotKfc4)));
    assert!(matches!(Archive::parse(Path::new("."), b"PK\x03\x04 not this file"), Err(KfcError::NotKfc4)));
}

#[test]
fn truncated_at_every_table() {
    let (kfc, ranges) = Mini::new().build();
    let names = [
        "строка версии",
        "таблица файлов .dat",
        "сводная запись",
        "таблица чанков",
        "порядок типов",
        "корзины содержимого",
        "ключи содержимого",
        "значения содержимого",
        "корзины ресурсов",
        "ключи ресурсов",
        "значения ресурсов",
        "корзины типов",
        "хеши типов",
        "сведения о типах",
    ];
    assert_eq!(ranges.len(), names.len());
    for ((start, end), name) in ranges.into_iter().zip(names) {
        for cut in [start, end - 1] {
            match Archive::parse(Path::new("."), &kfc[..cut]) {
                Err(KfcError::Truncated { what }) => assert_eq!(what, name, "обрезка на {cut}"),
                other => panic!("{name}, обрезка на {cut}: ожидалась Truncated, получено {:?}", other.err()),
            }
        }
    }
    // Обрезка внутри заголовка.
    for cut in [2, 4, 100, 143] {
        assert!(matches!(
            Archive::parse(Path::new("."), &kfc[..cut]),
            Err(KfcError::Truncated { what: "заголовок индекса" })
        ));
    }
}

#[test]
fn keys_and_values_count_mismatch() {
    let mut m = Mini::new();
    m.resource_values.pop();
    assert!(inconsistent(m.parse()).contains("ключей ресурсов 2, значений 1"));

    let mut m = Mini::new();
    m.content_values.push((0, 0));
    assert!(inconsistent(m.parse()).contains("ключей содержимого 2, значений 3"));

    let mut m = Mini::new();
    m.type_infos.pop();
    assert!(inconsistent(m.parse()).contains("хешей типов"));

    let mut m = Mini::new();
    m.summary.1 = 3;
    assert!(inconsistent(m.parse()).contains("сводной записи"));

    let mut m = Mini::new();
    m.summary.2 = 5;
    assert!(inconsistent(m.parse()).contains("число чанков"));

    let mut m = Mini::new();
    m.order.push(0);
    assert!(inconsistent(m.parse()).contains("порядка типов"));

    let mut m = Mini::new();
    m.dats[0].1 = 7;
    assert!(inconsistent(m.parse()).contains("сумма записей"));

    let mut m = Mini::new();
    m.resource_keys[1] = m.resource_keys[0];
    assert!(inconsistent(m.parse()).contains("дважды"));
}

#[test]
fn out_of_range_places() {
    // Номер .dat за пределами списка.
    let mut m = Mini::new();
    m.content_values[0].0 = 2u64 << 48;
    assert!(inconsistent(m.parse()).contains("за пределами списка"));

    // Смещение за концом файла .dat (по таблице индекса).
    let mut m = Mini::new();
    m.content_values[1].0 = 4090;
    assert!(inconsistent(m.parse()).contains("выходит за конец enshrouded_000.dat"));

    // Ресурс за концом распакованного потока.
    let mut m = Mini::new();
    m.resource_values[1] = (32, 33);
    assert!(inconsistent(m.parse()).contains("выходит за конец распакованного потока"));

    // Чанки идут не подряд.
    let mut m = Mini::new();
    m.chunks[1][3] = 40;
    assert!(inconsistent(m.parse()).contains("чанк 1"));
}

#[test]
fn files_shorter_than_index_says() {
    // Файл .dat на диске короче, чем записано в индексе.
    let mut m = Mini::new();
    m.dat_files[1].truncate(4999);
    let dir = m.write("short-dat");
    let a = Archive::open(&dir).unwrap();
    let mut r = a.reader();
    assert!(matches!(r.read_content(&content_a()), Err(KfcError::Truncated { .. })));
    assert!(r.read_content(&content_b()).unwrap().is_some());
    drop(r);
    std::fs::remove_dir_all(dir).ok();

    // .kfc_resources обрезан на втором чанке.
    let mut m = Mini::new();
    m.resources_file.truncate(4096 + 5);
    let dir = m.write("short-res");
    let a = Archive::open(&dir).unwrap();
    let mut r = a.reader();
    assert!(r.read_resource(&key_a()).unwrap().is_some());
    assert!(matches!(r.read_resource(&key_b()), Err(KfcError::Truncated { .. })));
    drop(r);
    std::fs::remove_dir_all(dir).ok();

    // Файла .dat нет вовсе.
    let m = Mini::new();
    let dir = m.write("no-dat");
    std::fs::remove_file(dir.join("enshrouded_000.dat")).unwrap();
    let a = Archive::open(&dir).unwrap();
    assert!(matches!(a.reader().read_content(&content_b()), Err(KfcError::Io { .. })));
    std::fs::remove_dir_all(dir).ok();

    // Папки игры нет.
    assert!(matches!(Archive::open(Path::new("нет-такой-папки")), Err(KfcError::Io { .. })));
}

#[test]
fn damaged_chunk_does_not_unpack() {
    // Мусор вместо кадра zstd.
    let mut m = Mini::new();
    for b in &mut m.resources_file[..8] {
        *b = 0x55;
    }
    let dir = m.write("bad-frame");
    let a = Archive::open(&dir).unwrap();
    assert!(matches!(a.reader().read_resource(&key_a()), Err(KfcError::Unpack { .. })));
    std::fs::remove_dir_all(dir).ok();

    // Кадр распаковывается, но даёт не столько байт, сколько в таблице.
    let mut m = Mini::new();
    m.chunks[1][4] = 40;
    m.resource_values[1] = (16, 40);
    let dir = m.write("bad-len");
    let a = Archive::open(&dir).unwrap();
    assert!(matches!(a.reader().read_resource(&key_b()), Err(KfcError::Unpack { .. })));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn format_changes_give_warnings() {
    let m = Mini::new();
    let (mut kfc, _) = m.build();
    // В пустом поле 32 появилась таблица.
    kfc[36..40].copy_from_slice(&3u32.to_le_bytes());
    let a = Archive::parse(Path::new("."), &kfc).unwrap();
    assert!(a.warnings().iter().any(|w| w.contains("поле заголовка 32")), "{:?}", a.warnings());

    // Смещение ресурса не кратно 16.
    let mut m = Mini::new();
    m.resource_values[1] = (17, 39);
    let a = m.parse().unwrap();
    assert!(a.warnings().iter().any(|w| w.contains("не кратно 16")));

    // Запись лежит не в своей корзине — это видит только проверка таблиц.
    let mut m = Mini::new();
    m.content_keys[0][1] = 0x13;
    let a = m.parse().unwrap();
    let check = a.check_tables();
    assert!(!check.is_ok());
    assert_eq!((check.content_in_bucket, check.content_total), (1, 2));
}

#[test]
fn guid_text() {
    // Три GUID из имён файлов эталонной выгрузки (п. 2.2 и п. 5 описания формата).
    let cases: [([u8; 16], &str); 3] = [
        (GUID_A, "5c7fc244-4e54-4c56-838f-f8353c588917"),
        (
            [0xdb, 0xea, 0x9f, 0x50, 0x60, 0x4c, 0x5f, 0x42, 0x9c, 0x7c, 0xde, 0xee, 0xfd, 0x9b, 0x69, 0x20],
            "509feadb-4c60-425f-9c7c-deeefd9b6920",
        ),
        (
            [0x60, 0x60, 0x61, 0x6e, 0xdf, 0x71, 0x67, 0x4a, 0x90, 0x3e, 0xfe, 0x6b, 0x83, 0x19, 0xc5, 0x8f],
            "6e616060-71df-4a67-903e-fe6b8319c58f",
        ),
    ];
    for (bytes, text) in cases {
        assert_eq!(Guid(bytes).to_string(), text);
        assert_eq!(text.parse::<Guid>().unwrap(), Guid(bytes));
        assert_eq!(text.to_uppercase().parse::<Guid>().unwrap(), Guid(bytes));
    }
    for bad in ["", "5c7fc244", "5c7fc244-4e54-4c56-838f-f8353c58891", "5c7fc244-4e54-4c56-838f-f8353c58891g", "5c7fc2444e54-4c56-838f-f8353c5889170-"] {
        assert!(bad.parse::<Guid>().is_err(), "{bad}");
    }

    let key = ResourceKey { guid: Guid(GUID_A), type_hash: 0xF257_640C, part: 0 };
    let name = "5c7fc244-4e54-4c56-838f-f8353c588917_f257640c_0";
    assert_eq!(key.to_string(), name);
    assert_eq!(name.parse::<ResourceKey>().unwrap(), key);
    let key = ResourceKey { guid: Guid(GUID_A), type_hash: 0x21B2_A090, part: 312 };
    assert_eq!(key.to_string().parse::<ResourceKey>().unwrap(), key);
    for bad in ["5c7fc244-4e54-4c56-838f-f8353c588917_f257640c", "5c7fc244-4e54-4c56-838f-f8353c588917_f257640c_x", "5c7fc244-4e54-4c56-838f-f8353c588917_57640c_0", "a_b_c_d"] {
        assert!(bad.parse::<ResourceKey>().is_err(), "{bad}");
    }
}

#[test]
fn type_hash_is_fnv1a32() {
    // Пример из п. 1.7 описания формата.
    assert_eq!(ens_kfc::fnv1a32(b"keen::AchievementDefinitionResource"), 0x0112_52AC);
}

/// В исходниках крейта нет ни одного вызова, который пишет, удаляет или переносит файлы.
#[test]
fn no_write_api() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let banned = ["OpenOptions", "File::create", "fs::write", "remove_", "rename", "create_dir", "set_len", "fs::copy"];
    let mut files = 0;
    let mut stack = vec![src];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                files += 1;
                let text = std::fs::read_to_string(&path).unwrap();
                for word in banned {
                    assert!(!text.contains(word), "{}: найдено «{word}»", path.display());
                }
            }
        }
    }
    assert!(files >= 3, "исходники крейта не найдены");
}
