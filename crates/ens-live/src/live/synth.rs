// Только для тестов: строит в SnapshotMem синтетический мир по раскладке профиля —
// самоссылки, реестр типов, хеш-таблицы (как в коде игры: линейные пробы), синглтоны,
// карта сущностей, запись сущности, архетип, чанк с CurrentTransform.
use super::ecs::{fnv1a32, mix_entity_id};
use super::mem::SnapshotMem;
use super::profile::EcsLayout;

pub const HEAP: u64 = 0x3_0000_0000;
pub const HEAP_SIZE: u64 = 8 << 20;
pub const T_TRANSFORM: u16 = 37;
pub const T_PLAYER_STATE: u16 = 70;
/// Выдуманный ник для проверки, что строки не попадают в фикстуру.
pub const NICK: &str = "Пётр";

pub struct Synth {
    pub mem: SnapshotMem,
    pub lay: EcsLayout,
    heap: u64,
    next: u64,
    /// Типы, добавленные `attach`: (мир, хеш, индекс).
    extra_types: Vec<(u64, u32, u16)>,
    /// Порядок типов для мест строк в чанке (место выдаётся по первому использованию типа).
    blocks: Vec<u16>,
    /// Шаг компонента в архетипе равен его размеру из профиля (как требует подстроенный профиль);
    /// по умолчанию — шаг с запасом (64 / 256 байт).
    pub exact: bool,
    /// Свои синглтоны (имя, байты объекта) — копия в каждом мире, построенном после добавления.
    pub singletons: Vec<(String, Vec<u8>)>,
}

/// Что положить в мир.
pub struct WorldSpec {
    pub kind: u8,
    /// Сущности: (id, позиция в метрах, есть ли PlayerState).
    pub entities: Vec<(u32, [f64; 3], bool)>,
    /// id в LocalPlayerData; None — синглтона нет.
    pub local_player: Option<u32>,
}

/// Адреса построенного мира — чтобы тесты могли его портить.
pub struct Built {
    pub w: u64,
    pub entity_map: u64,
    pub lpd: u64,
    /// (id, адрес записи сущности, адрес CurrentTransform)
    pub records: Vec<(u32, u64, u64)>,
    pub archetype: u64,
    pub type_map_ct: u64,
}

pub fn raw_pos(m: f64) -> i64 {
    (m * 4294967296.0) as i64
}

impl Synth {
    pub fn new(lay: EcsLayout) -> Synth {
        Synth::new_at(lay, HEAP)
    }

    /// То же с кучей по своему адресу (чтобы перенести синтетику в настоящую память процесса).
    pub fn new_at(lay: EcsLayout, heap: u64) -> Synth {
        let mut mem = SnapshotMem::new();
        mem.add_region(heap, HEAP_SIZE);
        mem.put(heap, &vec![0u8; HEAP_SIZE as usize]);
        Synth { mem, lay, heap, next: heap + 0x1000, extra_types: Vec::new(), blocks: Vec::new(), exact: false, singletons: Vec::new() }
    }

    pub fn alloc(&mut self, size: u64) -> u64 {
        let a = self.next;
        self.next = (self.next + size + 0x3F) & !0x3F;
        assert!(self.next < self.heap + HEAP_SIZE,"куча синтетики переполнена");
        a
    }

    /// Хеш-таблица по адресу `at`: ключи с позициями `start`, значения по `vsize` байт.
    pub fn table(&mut self, at: u64, cap: u64, entries: &[(u64, u32, Vec<u8>)], vsize: u64) {
        let h = self.lay.hash_map.clone();
        let occ = self.alloc(cap.div_ceil(64) * 8);
        let keys = self.alloc(cap * 4);
        let vals = self.alloc(cap * vsize);
        let mut used = vec![false; cap as usize];
        for (start, key, val) in entries {
            let mut i = start & (cap - 1);
            while used[i as usize] {
                i = (i + 1) & (cap - 1);
            }
            used[i as usize] = true;
            self.mem.put_u32(keys + i * 4, *key);
            self.mem.put(vals + i * vsize, val);
        }
        for (wi, chunk) in used.chunks(64).enumerate() {
            let word = chunk.iter().enumerate().fold(0u64, |acc, (b, u)| acc | ((*u as u64) << b));
            self.mem.put_u64(occ + wi as u64 * 8, word);
        }
        self.mem.put(at, &[0u8; 0x60]); // весь заголовок читаем одним куском
        self.mem.put_u64(at + h.occupancy, occ);
        self.mem.put_u64(at + h.capacity, cap);
        self.mem.put_u64(at + h.keys, keys);
        self.mem.put_u64(at + h.values, vals);
        self.mem.put_u32(at + h.count, entries.len() as u32);
    }

    /// Мир в области [region_base, region_base+region_size), начало мира W = region_base + offset.
    /// Читаемыми делаются все места, куда смотрит скан (первое слово самоссылки на всём протяжении).
    pub fn world(&mut self, region_base: u64, region_size: u64, offset: u64, spec: &WorldSpec) -> Built {
        let lay = self.lay.clone();
        assert!(region_size >= lay.world_size && offset + lay.world_size <= region_size);
        self.mem.add_region(region_base, region_size);
        let (sp_at, _) = lay.self_pointers[0];
        let scan_from = region_base + sp_at;
        let scan_len = region_size - lay.world_size + 8;
        self.mem.put(scan_from, &vec![0u8; scan_len as usize]);
        let w = region_base + offset;
        for &(at, to) in &lay.self_pointers {
            self.mem.put_u64(w + at, w + to);
        }
        self.mem.put_u8(w + lay.kind, spec.kind);

        // Реестр типов: CurrentTransform — в первой карте, PlayerState — во второй.
        let reg = w + lay.self_pointers[0].1;
        let ct = lay.current_transform.hash;
        let ps = lay.player_state.hash;
        let type_map_ct = reg + lay.type_maps[0];
        self.table(type_map_ct, 16, &[(ct as u64, ct, T_TRANSFORM.to_le_bytes().to_vec())], 2);
        let m2 = reg + *lay.type_maps.last().unwrap();
        self.table(m2, 16, &[(ps as u64, ps, T_PLAYER_STATE.to_le_bytes().to_vec())], 2);

        // Архетипы: с PlayerState и без.
        let (tst, pst) = if self.exact { (lay.current_transform.size as u16, lay.player_state.size as u16) } else { (64, 96) };
        let mk_arch = |s: &mut Synth, with_ps: bool| {
            let a = s.alloc(lay.arch_strides + 2 * 1024);
            let mut set = |t: u16, off: u16, stride: u16| {
                let word_at = a + (t as u64 >> 6) * 8;
                let mut b = [0u8; 8];
                b.copy_from_slice(&s_read(&s.mem, word_at));
                let v = u64::from_le_bytes(b) | (1 << (t & 63));
                s.mem.put_u64(word_at, v);
                s.mem.put_u16(a + lay.arch_offsets + 2 * t as u64, off);
                s.mem.put_u16(a + lay.arch_strides + 2 * t as u64, stride);
            };
            set(T_TRANSFORM, 0x40, tst);
            if with_ps {
                set(T_PLAYER_STATE, 0x2000, pst);
            }
            a
        };
        let arch_p = mk_arch(self, true);
        let arch_n = mk_arch(self, false);

        // Чанк и записи сущностей.
        let chunk = self.alloc(CHUNK);
        let mut records = Vec::new();
        let mut map_entries = Vec::new();
        for (i, (id, pos, is_player)) in spec.entities.iter().enumerate() {
            let rec = self.alloc(0x40);
            let arch = if *is_player { arch_p } else { arch_n };
            self.mem.put_u64(rec + lay.record_layout, arch);
            self.mem.put_u64(rec + lay.record_chunk, chunk);
            self.mem.put_u32(rec + lay.record_index, i as u32 + 1);
            let tr = chunk + 0x40 + (i as u64 + 1) * tst as u64;
            for (k, v) in pos.iter().enumerate() {
                self.mem.put(tr + k as u64 * 8, &raw_pos(*v).to_le_bytes());
            }
            // Кватернион: поворот на 90° вокруг Y (x, y, z, w).
            let q = [0.0f32, std::f32::consts::FRAC_1_SQRT_2, 0.0, std::f32::consts::FRAC_1_SQRT_2];
            for (k, v) in q.iter().enumerate() {
                self.mem.put(tr + 24 + k as u64 * 4, &v.to_le_bytes());
            }
            records.push((*id, rec, tr));
            map_entries.push((mix_entity_id(*id, lay.entity_id_mix) as u64, *id, rec.to_le_bytes().to_vec()));
        }
        let entity_map = w + lay.entity_map;
        self.table(entity_map, 64, &map_entries, 8);

        // Синглтоны: пара посторонних и LocalPlayerData.
        // Как в игре (+9E28B9): имя лежит прямо в записи — указатель +0 на буфер +0x20, длина +8,
        // ёмкость +0x10. Рядом с объектом игрока — «ник» кириллицей (его в фикстуре быть не должно).
        let mut lpd = 0;
        let mut singles: Vec<(String, u64)> = vec![("ServerPlayers".into(), self.alloc(0x40)), ("Other".into(), self.alloc(0x40))];
        if let Some(id) = spec.local_player {
            lpd = self.alloc(0x80);
            self.mem.put_u32(lpd + lay.local_player_entity_id, id);
            self.mem.put(lpd + 0x10, NICK.as_bytes());
            singles.insert(1, (lay.local_player_data.clone(), lpd));
        }
        for (name, bytes) in self.singletons.clone() {
            let p = self.alloc(bytes.len() as u64 + 0x40);
            self.mem.put(p, &bytes);
            singles.push((name, p));
        }
        let arr = self.alloc(singles.len() as u64 * lay.singleton_stride);
        for (i, (name, p)) in singles.iter().enumerate() {
            let e = arr + i as u64 * lay.singleton_stride;
            self.mem.put_u64(e, e + 0x20);
            self.mem.put_u64(e + 8, name.len() as u64);
            self.mem.put_u64(e + 0x10, 0x80);
            self.mem.put(e + 0x20, name.as_bytes());
            self.mem.put_u32(e + lay.singleton_hash, fnv1a32(name.as_bytes()));
            self.mem.put_u64(e + lay.singleton_ptr, *p);
        }
        self.mem.put_u64(w + lay.singleton_array, arr);
        self.mem.put_u64(w + lay.singleton_count, singles.len() as u64);

        Built { w, entity_map, lpd, records, archetype: arch_p, type_map_ct }
    }
}

/// Индексы типов атрибутов в синтетике: 80 + номер в профиле; NetworkPlayerAttributes — 86.
pub const T_ATTR_BASE: u16 = 80;
pub const T_NETWORK: u16 = 86;
/// FallDamage — 87.
pub const T_FALL: u16 = 87;
/// Функции «держать слот» — 88 + номер в профиле.
pub const T_SLOT_BASE: u16 = 88;
/// Инвентари: InventorySetup, Inventory, Durability — 100, 101, 102.
pub const T_INV: u16 = 100;
/// ServerFishing («Моментальный улов») — 103.
pub const T_FISH: u16 = 103;
/// Телепорт: LastTransform, TeleportCount — 104, 105.
pub const T_TP: u16 = 104;

impl Synth {
    /// Положить сущности `record` (из `Built::records`) компонент: `what` — id атрибута профиля
    /// или "network". Тип регистрируется во второй карте реестра мира, в архетип сущности ставится бит,
    /// смещение и шаг 256; байты кладутся в её строку чанка.
    pub fn attach(&mut self, w: u64, record: &(u32, u64, u64), what: &str, bytes: &[u8]) {
        use super::mem::MemRead;
        let lay = self.lay.clone();
        let (t, ty) = if what == "network" {
            (T_NETWORK, lay.network_attributes.ty.clone())
        } else if what == "lastTransform" {
            (T_TP, lay.teleport.clone().expect("нет teleport в профиле").last_transform)
        } else if what == "teleportCount" {
            (T_TP + 1, lay.teleport.clone().expect("нет teleport в профиле").teleport_count)
        } else if what == "fallDamage" {
            (T_FALL, lay.fall_damage.clone().expect("нет fallDamage в профиле"))
        } else if what == "serverFishing" {
            (T_FISH, lay.server_fishing.clone().expect("нет serverFishing в профиле"))
        } else if let Some(k) = lay.attributes.iter().position(|a| a.id == what) {
            (T_ATTR_BASE + k as u16, lay.attributes[k].ty.clone())
        } else if let Some(k) = lay.slot_holds.iter().position(|a| a.id == what) {
            (T_SLOT_BASE + k as u16, lay.slot_holds[k].ty.clone())
        } else {
            let inv = lay.inventory.as_ref().expect("нет такого атрибута");
            match what {
                "inventorySetup" => (T_INV, inv.setup.clone()),
                "inventory" => (T_INV + 1, inv.inventory.clone()),
                "durability" => (T_INV + 2, inv.durability.clone()),
                _ => panic!("нет такого атрибута"),
            }
        };
        // Один тип на мир: у нескольких функций может быть общий компонент (опыт).
        let t = self.extra_types.iter().find(|&&(ww, h, _)| ww == w && h == ty.hash).map_or(t, |x| x.2);
        assert!(bytes.len() <= 256);
        // Реестр: пересобрать вторую карту со всеми типами этого мира.
        if !self.extra_types.iter().any(|&(ww, h, _)| ww == w && h == ty.hash) {
            self.extra_types.push((w, ty.hash, t));
        }
        let ps = lay.player_state.hash;
        let mut entries = vec![(ps as u64, ps, T_PLAYER_STATE.to_le_bytes().to_vec())];
        for &(ww, h, tt) in &self.extra_types {
            if ww == w {
                entries.push((h as u64, h, tt.to_le_bytes().to_vec()));
            }
        }
        let m2 = w + lay.self_pointers[0].1 + *lay.type_maps.last().unwrap();
        self.table(m2, 64, &entries, 2);
        // Архетип и строка чанка сущности.
        let arch = self.mem.read_u64(record.1 + lay.record_layout).unwrap();
        let chunk = self.mem.read_u64(record.1 + lay.record_chunk).unwrap();
        let index = self.mem.read_u32(record.1 + lay.record_index).unwrap() as u64;
        let word_at = arch + (t as u64 >> 6) * 8;
        let v = self.mem.read_u64(word_at).unwrap() | (1 << (t & 63));
        self.mem.put_u64(word_at, v);
        let block = match self.blocks.iter().position(|&b| b == t) {
            Some(i) => i,
            None => {
                self.blocks.push(t);
                self.blocks.len() - 1
            }
        };
        let off = 0x1000 + block as u64 * ROW_BLOCK;
        assert!(off + ROW_BLOCK <= 0x10000, "смещение в архетипе — u16");
        self.mem.put_u16(arch + lay.arch_offsets + 2 * t as u64, off as u16);
        let stride = if self.exact { ty.size } else { 256 };
        self.mem.put_u16(arch + lay.arch_strides + 2 * t as u64, stride as u16);
        let at = chunk + off + index * stride;
        assert!(index < ROW_BLOCK / 256 && at + 256 <= chunk + CHUNK, "чанк синтетики мал");
        self.mem.put(at, bytes);
    }
}

/// Размер чанка синтетики: строки всех атрибутов и функций «держать слот».
const CHUNK: u64 = 0x40000;
/// Место под строки одного типа в чанке: 16 сущностей по 256 байт (типов в одной синтетике — до 15).
const ROW_BLOCK: u64 = 0x1000;

fn s_read(m: &SnapshotMem, a: u64) -> [u8; 8] {
    use super::mem::MemRead;
    m.read_u64(a).unwrap_or(0).to_le_bytes()
}
