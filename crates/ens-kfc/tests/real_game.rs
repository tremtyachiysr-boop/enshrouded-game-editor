//! Тесты на настоящей игре. Запуск: `cargo test -p ens-kfc -- --ignored`.
//! Папка игры — переменная `ENS_GAME` или обычный путь Steam. Файлы только читаются.

use std::path::PathBuf;
use std::time::Instant;

use ens_kfc::{Archive, ContentKey, ResourceKey};

fn game_dir() -> PathBuf {
    std::env::var_os("ENS_GAME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common\Enshrouded"))
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

#[test]
#[ignore]
fn real_game_counts() {
    let a = Archive::open(&game_dir()).unwrap();
    println!("сборка: {}", a.build().raw);
    assert!(a.build().game_build > 0);
    assert_eq!(a.resources().count(), 92_960);
    assert_eq!(a.contents().count(), 102_341);
    assert_eq!(a.resource_types().len(), 146);
    assert_eq!(a.dat_files().len(), 56);
    assert_eq!(a.chunks().len(), 58);
    assert_eq!(a.stream_size(), 486_875_160);
    assert!(a.warnings().is_empty(), "{:?}", a.warnings());
}

#[test]
#[ignore]
fn real_game_files_match_index() {
    let a = Archive::open(&game_dir()).unwrap();
    let len = std::fs::metadata(a.resources_path()).unwrap().len();
    assert_eq!(len, a.resources_file_size());
    for (i, d) in a.dat_files().iter().enumerate() {
        let len = std::fs::metadata(a.dat_path(i as u16)).unwrap().len();
        assert_eq!(len, d.size, "enshrouded_{i:03}.dat");
    }
}

#[test]
#[ignore]
fn real_game_hash_tables() {
    let a = Archive::open(&game_dir()).unwrap();
    let check = a.check_tables();
    assert!(check.is_ok(), "{check:?}");
    assert_eq!(check.content_in_bucket, 102_341);
    assert_eq!(check.type_in_bucket, 146);
    assert_eq!(check.type_ranges_ok, 146);
}

#[test]
#[ignore]
fn real_game_first_and_last_resource() {
    let a = Archive::open(&game_dir()).unwrap();
    let mut r = a.reader();

    // Первый ключ таблицы — пример из п. 2.2 описания формата.
    let first = *a.resources().next().unwrap();
    assert_eq!(first.key.to_string(), "5c7fc244-4e54-4c56-838f-f8353c588917_f257640c_0");
    let key: ResourceKey = "5c7fc244-4e54-4c56-838f-f8353c588917_f257640c_0".parse().unwrap();
    let data = r.read_resource(&key).unwrap().unwrap();
    assert_eq!(data.len() as u64, first.size);
    assert_eq!(data.len(), 144);
    assert_eq!(&data[..16], &[0x00, 0x00, 0x01, 0x00, 0, 0, 0, 0, 0x00, 0x00, 0x80, 0x3e, 0x0a, 0xd7, 0x23, 0x3c]);
    assert_eq!(crc32(&data), 2_649_024_645);

    // Последний ключ таблицы и последний ресурс потока.
    let last = *a.resources().last().unwrap();
    assert_eq!(r.read_resource_info(&last).unwrap().len() as u64, last.size);
    let tail = **a.resources_by_offset().last().unwrap();
    assert_eq!(tail.offset + tail.size, a.stream_size());
    assert_eq!(r.read_resource(&tail.key).unwrap().unwrap().len() as u64, tail.size);
}

#[test]
#[ignore]
fn real_game_resource_across_chunks() {
    let a = Archive::open(&game_dir()).unwrap();
    let chunks = a.chunks();
    let crossing: Vec<_> = a
        .resources_by_offset()
        .into_iter()
        .filter(|r| {
            let first = chunks.partition_point(|c| c.stream_offset + c.stream_len <= r.offset);
            r.offset + r.size > chunks[first].stream_offset + chunks[first].stream_len
        })
        .copied()
        .collect();
    // По таблице чанков таких ресурсов 53. Счёт «54» в описании формата получен делением
    // на 8 МиБ и захватывает ресурс внутри последнего чанка, который длиннее 8 МиБ.
    println!("ресурсов через границу чанка: {}", crossing.len());
    assert_eq!(crossing.len(), 53);

    // Самый большой из них читается двумя читателями с разным кэшем одинаково.
    let big = crossing.iter().max_by_key(|r| r.size).unwrap();
    let mut wide = a.reader();
    let mut narrow = a.reader();
    narrow.set_chunk_cache(1);
    let x = wide.read_resource(&big.key).unwrap().unwrap();
    let y = narrow.read_resource(&big.key).unwrap().unwrap();
    assert_eq!(x.len() as u64, big.size);
    assert!(x == y);
    for r in crossing.iter().take(10) {
        assert_eq!(wide.read_resource_info(r).unwrap().len() as u64, r.size);
    }
}

#[test]
#[ignore]
fn real_game_all_resources_unpack() {
    let a = Archive::open(&game_dir()).unwrap();
    let mut r = a.reader();
    let started = Instant::now();
    let (mut count, mut bytes) = (0u64, 0u64);
    for info in a.resources_by_offset() {
        let data = r.read_resource_info(info).unwrap();
        assert_eq!(data.len() as u64, info.size, "{}", info.key);
        count += 1;
        bytes += info.size;
    }
    println!("распаковано {count} ресурсов, {bytes} байт за {:.2} с", started.elapsed().as_secs_f64());
    assert_eq!(count, 92_960);
}

#[test]
#[ignore]
fn real_game_content_record() {
    let a = Archive::open(&game_dir()).unwrap();
    let mut r = a.reader();
    // Самые маленькие записи в первом и последнем файле .dat.
    for container in [0u16, a.dat_files().len() as u16 - 1] {
        let info = a.contents().filter(|c| c.container == container).min_by_key(|c| c.key.size).unwrap();
        let data = r.read_content(&info.key).unwrap().unwrap();
        assert_eq!(data.len(), info.key.size as usize);
        assert_eq!(info.offset % 4096, 0);
    }
    assert!(r.read_content(&ContentKey { size: 1, hash: [1, 2, 3] }).unwrap().is_none());
    // Каждая запись лежит внутри своего файла.
    for c in a.contents() {
        assert!(c.offset + c.key.size as u64 <= a.dat_files()[c.container as usize].size);
    }
}

#[test]
#[ignore]
fn real_game_resource_larger_than_table_size() {
    // ресурс.md, п. 9: в таблице 11 105 420, настоящий размер 44 659 852.
    let a = Archive::open(&game_dir()).unwrap();
    let key: ResourceKey = "509feadb-4c60-425f-9c7c-deeefd9b6920_21b2a090_3".parse().unwrap();
    let info = *a.resource(&key).unwrap();
    assert_eq!((info.table_size, info.size), (11_105_420, 44_659_852));
    // Других таких ресурсов нет.
    assert_eq!(a.resources().filter(|r| r.size != r.table_size).count(), 1);
    let mut r = a.reader();
    let data = r.read_resource(&key).unwrap().unwrap();
    assert_eq!(data.len(), 44_659_852);
    // Структура 44 байта + массив voxelData в 44 659 808 байт: счётчик массива в поле count.
    let count = u32::from_le_bytes(data[4..8].try_into().unwrap());
    assert!(count as usize + 44 <= data.len(), "count = {count}");
}
