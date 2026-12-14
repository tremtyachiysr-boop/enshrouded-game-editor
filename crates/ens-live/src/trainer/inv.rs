// Часть 3 трейнера: инвентари СВОЕГО игрока — запись данных, не патч кода.
// Цепочка (сверено пробой `live_probe inv` 29.11.2026): свой игрок в серверном мире → его `InventorySetup`
// (флаг IsPlayer, 16 ссылок на сущности-инвентари с категориями) → `Inventory` каждой ссылки
// (8 ячеек ItemStack: id, count, pide) → у предмета-сущности (pide) `Durability` (текущая, максимум).
// Только ссылки из InventorySetup своего игрока — чужие сундуки и игроки не затрагиваются.
// - «Бесконечная прочность» (держать): текущая = максимум, 4 байта; сломанные (0) не чиним.
// - «Максимальный стак» (разово): count стакуемых ячеек (pide = 0, 1 ≤ count < max) = максимум из
//   выгрузки ItemInfo; 4 байта на ячейку.
// Перед записью в сущность её запись перечитывается (не переехала), после — ещё раз.
use super::hold::{MemWrite, Refuse};
use crate::live::attrs::{decode_attr_for, AttrRead};
use crate::live::ecs::{self, EcsError, EntityRecord, World, KIND_CLIENT};
use crate::live::mem::MemRead;
use crate::live::player::own_server_player;
use crate::live::profile::{EcsLayout, InvLayout, TypeInfo};

/// Наибольшая прочность и стопка, которым верим.
pub const MAX_PLAUSIBLE: i64 = 1_000_000;
const FLAG_IS_PLAYER: u8 = 1;
const LINKS: usize = 16;
const STACKS: usize = 8;

/// Сущности-инвентари своего игрока: (серверный мир, [(id, категория)]).
fn own_inventories(mem: &dyn MemRead, lay: &EcsLayout, client: u64, worlds: &[World], inv: &InvLayout) -> Result<(u64, Vec<(u32, u8)>), Refuse> {
    let mut pick = vec![World { base: client, kind: KIND_CLIENT }];
    pick.extend(worlds.iter().filter(|x| x.kind == ecs::KIND_SERVER && x.base != client));
    let own = own_server_player(mem, lay, &pick).map_err(Refuse::Ecs)?;
    let b = read_comp(mem, lay, own.server_world, own.id, &inv.setup)?.ok_or(Refuse::NoComponent)?.b;
    if b[0x50] & FLAG_IS_PLAYER == 0 {
        return Err(Refuse::BadHeader);
    }
    let links = |b: &[u8]| (0..LINKS).map(|i| (u32::from_le_bytes(b[4 * i..4 * i + 4].try_into().unwrap()), b[0x40 + i])).filter(|l| l.0 != 0).collect::<Vec<_>>();
    // Ссылка может вести и на самого игрока (его экипировка — опыт в игре 29.11.2026).
    let mut out: Vec<(u32, u8)> = Vec::new();
    for l in links(&b) {
        if !out.iter().any(|x| x.0 == l.0) {
            out.push(l);
        }
    }
    // Надетый рюкзак — предмет со своим InventorySetup (не игрок): его ссылки — ряды сумки. Только на
    // один уровень вглубь и только от ссылок своего игрока. Первый ряд сумки — сам рюкзак: у игрока он
    // в категории 5 (надетый), у себя — в категории 4 (ряд). Поэтому одинаковый id с другой категорией
    // тоже берём (проба 10.12: рюкзак 8210 → 8210:4 8225:4 8226:4 8227:4; без этого «Макс. стак»
    // пропускал первый ряд сумки).
    for (id, _) in out.clone() {
        if id == own.id {
            continue;
        }
        match read_comp(mem, lay, own.server_world, id, &inv.setup) {
            Ok(Some(c)) if c.b[0x50] & FLAG_IS_PLAYER == 0 => {
                for l in links(&c.b) {
                    if l.0 != own.id && !out.contains(&l) {
                        out.push(l);
                    }
                }
            }
            Ok(_) => {}
            Err(e) if skip(&e) => {}
            Err(e) => return Err(e),
        }
    }
    Ok((own.server_world, out))
}

/// Инвентари нужных категорий, каждый один раз (один инвентарь может прийти с двумя категориями).
fn of_categories(links: Vec<(u32, u8)>, cats: &[u8]) -> Vec<u32> {
    let mut v: Vec<u32> = Vec::new();
    for (id, c) in links {
        if cats.contains(&c) && !v.contains(&id) {
            v.push(id);
        }
    }
    v
}

/// Прочитанный компонент сущности: адрес, байты, запись сущности (для сверки перед записью).
struct Comp {
    addr: u64,
    b: Vec<u8>,
    world: u64,
    id: u32,
    rec_ptr: u64,
    rec: EntityRecord,
}

/// Компонент сущности `id` в мире `w`. None — нет компонента.
fn read_comp(mem: &dyn MemRead, lay: &EcsLayout, w: u64, id: u32, ty: &TypeInfo) -> Result<Option<Comp>, Refuse> {
    let p = ecs::entity_record_ptr(mem, lay, w, id).map_err(Refuse::Ecs)?;
    let rec = ecs::read_record(mem, lay, p).map_err(Refuse::Ecs)?;
    let t = ecs::type_index(mem, lay, w, ty.hash).map_err(Refuse::Ecs)?;
    let Some(addr) = ecs::component_addr(mem, lay, &rec, t, ty.size).map_err(Refuse::Ecs)? else { return Ok(None) };
    let b = mem.read_vec(addr, ty.size as usize).map_err(|e| Refuse::Ecs(e.into()))?;
    if ecs::read_record(mem, lay, p).map_err(Refuse::Ecs)? != rec {
        return Err(Refuse::Torn);
    }
    Ok(Some(Comp { addr, b, world: w, id, rec_ptr: p, rec }))
}

/// Сомнение по одной сущности (исчезла, переезжает, рваное чтение) — пропускаем её, остальные пишем.
fn skip(e: &Refuse) -> bool {
    matches!(e, Refuse::Torn | Refuse::Ecs(EcsError::NotFound | EcsError::BadPointer(_) | EcsError::Torn | EcsError::Mem(_)))
}

/// Записать 4-байтовые значения (смещение от компонента, было, станет): сущность та же, что при чтении
/// (тот же указатель и та же запись — значит, и адрес компонента), и в каждом месте всё ещё «было»
/// (игрок мог переложить предмет). После записи — сущность всё там же.
fn put(mem: &dyn MemRead, w: &dyn MemWrite, lay: &EcsLayout, c: &Comp, writes: &[(u64, u32, u32)]) -> Result<(), Refuse> {
    let same = |m: &dyn MemRead| -> Result<bool, Refuse> {
        Ok(ecs::entity_record_ptr(m, lay, c.world, c.id).map_err(Refuse::Ecs)? == c.rec_ptr && ecs::read_record(m, lay, c.rec_ptr).map_err(Refuse::Ecs)? == c.rec)
    };
    if !same(mem)? {
        return Err(Refuse::Torn);
    }
    for &(off, was, _) in writes {
        if mem.read_vec(c.addr + off, 4).map_err(|e| Refuse::Ecs(e.into()))? != was.to_le_bytes() {
            return Err(Refuse::Torn);
        }
    }
    for &(off, was, v) in writes {
        if v != was {
            w.write(c.addr + off, &v.to_le_bytes()).map_err(Refuse::Write)?;
        }
    }
    if !same(mem)? {
        return Err(Refuse::MovedDuringWrite);
    }
    Ok(())
}

/// Ячейки инвентаря: (номер, id предмета, count, pide).
fn stacks(b: &[u8]) -> impl Iterator<Item = (usize, u32, u32, u32)> + '_ {
    (0..STACKS).map(move |k| {
        let u = |o: usize| u32::from_le_bytes(b[12 * k + o..12 * k + o + 4].try_into().unwrap());
        (k, u(0), u(4), u(8))
    })
}

/// Один шаг «бесконечной прочности»: у предметов своих инвентарей нужных категорий текущая = максимум.
/// Возвращает число записанных предметов.
pub fn durability_once(mem: &dyn MemRead, w: &dyn MemWrite, lay: &EcsLayout, client: u64, worlds: &[World], inv: &InvLayout) -> Result<usize, Refuse> {
    let (sw, links) = own_inventories(mem, lay, client, worlds, inv)?;
    let mut n = 0;
    for id in of_categories(links, &inv.durability_categories) {
        let b = match read_comp(mem, lay, sw, id, &inv.inventory) {
            Ok(Some(c)) => c.b,
            Ok(None) => continue,
            Err(e) if skip(&e) => continue,
            Err(e) => return Err(e),
        };
        for (_, item, count, pide) in stacks(&b) {
            if item == 0 || pide == 0 || count != 1 {
                continue;
            }
            // Предмет без прочности — компонента нет; иное — сомнение по этому предмету, пропуск.
            let d = match read_comp(mem, lay, sw, pide, &inv.durability) {
                Ok(Some(d)) => d,
                Ok(None) => continue,
                Err(e) if skip(&e) => continue,
                Err(e) => return Err(e),
            };
            let AttrRead::Ok(v) = decode_attr_for(lay, &d.b, 2) else { continue };
            let (cur, max) = (v.slots[0] as i64, v.slots[1] as i64);
            if !v.active || !(1..=MAX_PLAUSIBLE).contains(&max) || !(1..max).contains(&cur) {
                continue; // полный, сломанный (0) или неправдоподобный — не трогаем
            }
            match put(mem, w, lay, &d, &[(v.storage_offset as u64, cur as u32, max as u32)]) {
                Ok(()) => n += 1,
                Err(e) if skip(&e) => {}
                Err(e) => return Err(e),
            }
        }
    }
    Ok(n)
}

/// Самопроверка раскладки для подстроенного профиля (новая версия игры), только чтение. Цепочка своего
/// игрока читается теми же функциями, что и запись, то есть с точным размером компонентов (InventorySetup,
/// Inventory, Durability) и числом слотов 2 в заголовке `Durability`. Нужен хотя бы один предмет с
/// правдоподобной прочностью (0 ≤ текущая ≤ максимум ≤ 1 000 000); нет такого — проверить нечем, не прошла.
pub fn durability_selfcheck(mem: &dyn MemRead, lay: &EcsLayout, client: u64, worlds: &[World], inv: &InvLayout) -> Result<(), Refuse> {
    let (sw, links) = own_inventories(mem, lay, client, worlds, inv)?;
    let mut seen = false;
    for id in of_categories(links, &inv.durability_categories) {
        let b = match read_comp(mem, lay, sw, id, &inv.inventory) {
            Ok(Some(c)) => c.b,
            Ok(None) => continue,
            Err(e) if skip(&e) => continue,
            Err(e) => return Err(e),
        };
        for (_, item, count, pide) in stacks(&b) {
            if item == 0 || pide == 0 || count != 1 {
                continue;
            }
            let d = match read_comp(mem, lay, sw, pide, &inv.durability) {
                Ok(Some(d)) => d,
                Ok(None) => continue,
                Err(e) if skip(&e) => continue,
                Err(e) => return Err(e),
            };
            let AttrRead::Ok(v) = decode_attr_for(lay, &d.b, 2) else { return Err(Refuse::SelfCheck) };
            let (cur, max) = (v.slots[0] as i64, v.slots[1] as i64);
            if !v.active || !(1..=MAX_PLAUSIBLE).contains(&max) || !(0..=max).contains(&cur) {
                return Err(Refuse::SelfCheck);
            }
            seen = true;
        }
    }
    if seen {
        Ok(())
    } else {
        Err(Refuse::SelfCheck)
    }
}

/// «Максимальный стак» (разово): неполные стакуемые ячейки своих инвентарей нужных категорий — до максимума.
/// Пишется сервер и та же ячейка в копии клиентского мира (её показывает экран инвентаря; без неё
/// число обновлялось, только когда в инвентаре что-то сдвинут — опыт в игре 29.11.2026).
/// Возвращает число заполненных ячеек (на сервере).
pub fn stacks_once(mem: &dyn MemRead, w: &dyn MemWrite, lay: &EcsLayout, client: u64, worlds: &[World], inv: &InvLayout) -> Result<usize, Refuse> {
    let (sw, links) = own_inventories(mem, lay, client, worlds, inv)?;
    let mut n = 0;
    // Ячейка: сверка id предмета (не меняется) и количества (было → максимум).
    let cell = |k: usize, item: u32, count: u32, max: u32| [(12 * k as u64, item, item), (12 * k as u64 + 4, count, max)];
    for id in of_categories(links, &inv.stack_categories) {
        let c = match read_comp(mem, lay, sw, id, &inv.inventory) {
            Ok(Some(c)) => c,
            Ok(None) => continue,
            Err(e) if skip(&e) => continue,
            Err(e) => return Err(e),
        };
        let cells: Vec<(usize, u32, u32, u32)> = stacks(&c.b)
            .filter_map(|(k, item, count, pide)| {
                let max = *inv.max_stack.get(&item)?;
                (pide == 0 && count >= 1 && count < max).then_some((k, item, count, max))
            })
            .collect();
        if cells.is_empty() {
            continue;
        }
        let writes: Vec<(u64, u32, u32)> = cells.iter().flat_map(|&(k, i, n, m)| cell(k, i, n, m)).collect();
        match put(mem, w, lay, &c, &writes) {
            Ok(()) => n += cells.len(),
            Err(e) if skip(&e) => continue,
            Err(e) => return Err(e),
        }
        // Копия клиента: только ячейки, где там то же, что было на сервере. Не вышло — не страшно:
        // на сервере значение уже верное, экран обновится при следующем изменении инвентаря.
        if client != sw {
            if let Ok(Some(cc)) = read_comp(mem, lay, client, id, &inv.inventory) {
                let cw: Vec<(u64, u32, u32)> = cells
                    .iter()
                    .filter(|&&(k, item, count, _)| stacks(&cc.b).nth(k).is_some_and(|(_, i, n, p)| i == item && n == count && p == 0))
                    .flat_map(|&(k, i, n, m)| cell(k, i, n, m))
                    .collect();
                if !cw.is_empty() {
                    let _ = put(mem, w, lay, &cc, &cw);
                }
            }
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::ecs::tests::layout;
    use crate::live::ecs::{scan_worlds, KIND_SERVER};
    use crate::live::mem::SnapshotMem;
    use crate::live::synth::{Built, Synth, WorldSpec};
    use crate::trainer::hold::tests::FakeWriter;
    use std::cell::RefCell;

    fn setup(links: &[(u32, u8)], flags: u8) -> Vec<u8> {
        let mut b = vec![0u8; 84];
        for (i, (id, cat)) in links.iter().enumerate() {
            b[4 * i..4 * i + 4].copy_from_slice(&id.to_le_bytes());
            b[0x40 + i] = *cat;
        }
        b[0x50] = flags;
        b
    }
    fn inventory(cells: &[(u32, u32, u32)]) -> Vec<u8> {
        let mut b = vec![0u8; 96];
        for (k, (id, c, p)) in cells.iter().enumerate() {
            for (o, v) in [(0, id), (4, c), (8, p)] {
                b[12 * k + o..12 * k + o + 4].copy_from_slice(&v.to_le_bytes());
            }
        }
        b
    }
    fn durability(cur: i32, max: i32) -> Vec<u8> {
        let mut b = vec![0u8; 16];
        b[0..4].copy_from_slice(&0xed71dc01u32.to_le_bytes());
        b[4] = 8;
        b[6] = 1;
        b[7] = 2;
        b[8..12].copy_from_slice(&cur.to_le_bytes());
        b[12..16].copy_from_slice(&max.to_le_bytes());
        b
    }

    /// Серверный мир: свой игрок 2 (инвентари 10 — экипировка, 11 — сумка; предметы 20, 21), чужой
    /// игрок 3 (инвентарь 12, предмет 22). 4160116201 — стопка до 500, 1782997504 — до 20.
    struct Host {
        mem: RefCell<SnapshotMem>,
        lay: EcsLayout,
        client: u64,
        worlds: Vec<World>,
        sv: Built,
        cl: Built,
        s: Synth,
    }

    fn host(own_flags: u8, bag: &[(u32, u32, u32)]) -> Host {
        host_with(own_flags, bag, false)
    }

    fn host_with(own_flags: u8, bag: &[(u32, u32, u32)], exact: bool) -> Host {
        let mut s = Synth::new(layout());
        s.exact = exact;
        s.lay.exact_sizes = exact;
        let ws = s.lay.world_size;
        let c = s.world(0x10_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, [500.0, 50.0, 500.0], true), (11, [0.0, 0.0, 0.0], false)], local_player: Some(2) });
        let ents = vec![
            (2, [500.0, 50.0, 500.0], true),
            (3, [10.0, 1.0, 10.0], true),
            (10, [0.0, 0.0, 0.0], false),
            (11, [0.0, 0.0, 0.0], false),
            (12, [0.0, 0.0, 0.0], false),
            (20, [0.0, 0.0, 0.0], false),
            (21, [0.0, 0.0, 0.0], false),
            (22, [0.0, 0.0, 0.0], false),
            (13, [0.0, 0.0, 0.0], false),
            (14, [0.0, 0.0, 0.0], false),
            (15, [0.0, 0.0, 0.0], false),
        ];
        let sv = s.world(0x20_0000_0000, ws, 0, &WorldSpec { kind: KIND_SERVER, entities: ents, local_player: None });
        let r = sv.records.clone();
        // Свой игрок: ссылка на себя (броня — Inventory у самого игрока), экипировка 10, сумка 11 и
        // надетый рюкзак 13 — предмет со своим InventorySetup (не игрок) и рядом 14.
        s.attach(sv.w, &r[0], "inventorySetup", &setup(&[(2, 2), (10, 2), (11, 4), (13, 5)], own_flags));
        s.attach(sv.w, &r[0], "inventory", &inventory(&[(3766976818, 1, 15)]));
        // Как в игре (проба 10.12): первый ряд сумки — сам рюкзак, он же в своём InventorySetup с категорией 4.
        s.attach(sv.w, &r[8], "inventorySetup", &setup(&[(13, 4), (14, 4)], 0));
        s.attach(sv.w, &r[8], "inventory", &inventory(&[(1782997504, 5, 0)]));
        s.attach(sv.w, &r[9], "inventory", &inventory(&[(2461980355, 10, 0)]));
        s.attach(sv.w, &r[10], "durability", &durability(100, 200));
        s.attach(sv.w, &r[1], "inventorySetup", &setup(&[(12, 4)], 1));
        s.attach(sv.w, &r[2], "inventory", &inventory(&[(1138406068, 1, 20)]));
        s.attach(sv.w, &r[3], "inventory", &inventory(bag));
        s.attach(sv.w, &r[4], "inventory", &inventory(&[(4160116201, 3, 0), (999, 1, 22)]));
        s.attach(sv.w, &r[5], "durability", &durability(380, 510));
        s.attach(sv.w, &r[6], "durability", &durability(240, 246));
        s.attach(sv.w, &r[7], "durability", &durability(5, 510));
        // Копия сумки в клиентском мире (её показывает экран).
        let cr = c.records.clone();
        s.attach(c.w, &cr[1], "inventory", &inventory(bag));
        let lay = s.lay.clone();
        let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
        Host { mem: RefCell::new(s.mem.clone()), lay, client: c.w, worlds, sv, cl: c, s }
    }

    /// То же, что `host`, на подстроенном профиле: шаги компонентов равны размерам, слоты в заголовках сверяются.
    fn host_exact(own_flags: u8, bag: &[(u32, u32, u32)]) -> Host {
        let mut h = host_with(own_flags, bag, true);
        h.lay.exact_sizes = true;
        h
    }

    impl Host {
        fn addr(&self, k: usize) -> u64 {
            let m = self.mem.borrow();
            read_comp(&*m, &self.lay, self.sv.w, self.sv.records[k].0, &self.lay.inventory.as_ref().unwrap().durability).unwrap().unwrap().addr
        }
        fn comp(&self, k: usize, what: &str) -> Vec<u8> {
            let inv = self.lay.inventory.as_ref().unwrap();
            let ty = match what {
                "inventory" => &inv.inventory,
                _ => &inv.durability,
            };
            let m = self.mem.borrow();
            let id = self.sv.records[k].0;
            read_comp(&*m, &self.lay, self.sv.w, id, ty).unwrap().unwrap().b
        }
        fn run(&self, f: fn(&dyn MemRead, &dyn MemWrite, &EcsLayout, u64, &[World], &InvLayout) -> Result<usize, Refuse>) -> (Result<usize, Refuse>, usize) {
            let snap = self.mem.borrow().clone();
            let w = FakeWriter { mem: &self.mem, log: RefCell::default() };
            let r = f(&snap, &w, &self.lay, self.client, &self.worlds, self.lay.inventory.as_ref().unwrap());
            assert!(w.log.borrow().iter().all(|(_, b)| b.len() == 4));
            let n = w.log.borrow().len();
            (r, n)
        }
    }

    fn cur(b: &[u8]) -> i32 {
        i32::from_le_bytes(b[8..12].try_into().unwrap())
    }
    fn count(b: &[u8], k: usize) -> u32 {
        u32::from_le_bytes(b[12 * k + 4..12 * k + 8].try_into().unwrap())
    }

    #[test]
    fn durability_tops_up_only_own_items() {
        let h = host(1, &[(773245753, 1, 21), (1782997504, 7, 0)]);
        assert_eq!(h.run(durability_once), (Ok(3), 3));
        assert_eq!((cur(&h.comp(5, "d")), cur(&h.comp(6, "d")), cur(&h.comp(10, "d"))), (510, 246, 200), "и броня на самом игроке");
        assert_eq!(cur(&h.comp(7, "d")), 5, "предмет чужого игрока не тронут");
        // Полные — не пишем.
        assert_eq!(h.run(durability_once), (Ok(0), 0));
        let _ = &h.s;
    }

    #[test]
    fn broken_or_odd_items_are_skipped() {
        for (c, m) in [(0, 510), (600, 510), (5, 0), (5, 2_000_000)] {
            let h = host(1, &[(773245753, 1, 21)]);
            let at = h.addr(6);
            h.mem.borrow_mut().put(at + 8, &(c as i32).to_le_bytes());
            h.mem.borrow_mut().put(at + 12, &(m as i32).to_le_bytes());
            let (r, _) = h.run(durability_once);
            assert_eq!(r, Ok(2), "{c}/{m}: пишутся только экипировка (предмет 20) и броня (15)");
            assert_eq!(cur(&h.comp(6, "d")), c);
        }
    }

    #[test]
    fn durability_selfcheck_on_adapted_profile() {
        let sc = |h: &Host| durability_selfcheck(&h.mem.borrow().clone(), &h.lay, h.client, &h.worlds, h.lay.inventory.as_ref().unwrap());
        let h = host_exact(1, &[]);
        assert_eq!(sc(&h), Ok(()));
        // Запись на подстроенном профиле при хорошей раскладке идёт (предмет 21: 240 из 246 — в сумке нет, берём 20).
        let (r, n) = h.run(durability_once);
        assert!(r.is_ok() && n > 0, "{r:?} {n}");
        // В заголовке Durability не 2 слота — вставили или убрали слот: проверка не проходит, запись пропускает предмет.
        let h = host_exact(1, &[]);
        for k in [5usize, 10] {
            let a = h.addr(k);
            h.mem.borrow_mut().put(a + 7, &[3u8]);
        }
        assert_eq!(sc(&h), Err(Refuse::SelfCheck));
        let before = (h.comp(5, "durability"), h.comp(10, "durability"));
        let (r, n) = h.run(durability_once);
        assert_eq!((r, n), (Ok(0), 0), "писать нечего: все прочности с чужим заголовком");
        assert_eq!(before, (h.comp(5, "durability"), h.comp(10, "durability")));
        // Прочность неправдоподобна (текущая больше максимума) — тоже нет.
        let h = host_exact(1, &[]);
        for k in [5usize, 10] {
            let a = h.addr(k);
            h.mem.borrow_mut().put(a + 8, &900i32.to_le_bytes());
        }
        assert_eq!(sc(&h), Err(Refuse::SelfCheck));
        // Чужой игрок вместо своего (флаг IsPlayer не взведён) — отказ.
        assert!(sc(&host_exact(0, &[])).is_err());
    }

    #[test]
    fn max_stack_fills_own_bag_once() {
        // 494/500 → 500; 7/20 → 20; полная 20/20 и count 0 — не трогаем; неизвестный предмет — тоже;
        // ячейка с pide (снаряжение) — нет.
        let h = host(1, &[(4160116201, 494, 0), (1782997504, 7, 0), (2949322768, 20, 0), (814558577, 0, 0), (12345, 3, 0), (4160116201, 1, 21)]);
        assert_eq!(h.run(stacks_once), (Ok(4), 6), "сумка (2) и ряды рюкзака (по 1) на сервере, сумка — и в копии клиента");
        assert_eq!(count(&h.comp(9, "inventory"), 0), 20, "ряд надетого рюкзака заполнен");
        assert_eq!(count(&h.comp(8, "inventory"), 0), 20, "первый ряд сумки — сам рюкзак — заполнен");
        let cb = {
            let m = h.mem.borrow();
            read_comp(&*m, &h.lay, h.cl.w, 11, &h.lay.inventory.as_ref().unwrap().inventory).unwrap().unwrap().b
        };
        assert_eq!((count(&cb, 0), count(&cb, 1)), (500, 20), "копия клиента тоже заполнена");
        let b = h.comp(3, "inventory");
        assert_eq!((0..6).map(|k| count(&b, k)).collect::<Vec<_>>(), [500, 20, 20, 0, 3, 1]);
        assert_eq!(count(&h.comp(4, "inventory"), 0), 3, "чужая сумка не тронута");
        // Экипировка (категория 2) — не стопки.
        assert_eq!(count(&h.comp(2, "inventory"), 0), 1);
        assert_eq!(h.run(stacks_once), (Ok(0), 0));
    }

    #[test]
    fn not_a_player_setup_refused() {
        let h = host(0, &[(4160116201, 494, 0)]);
        assert_eq!(h.run(stacks_once), (Err(Refuse::BadHeader), 0));
        assert_eq!(h.run(durability_once), (Err(Refuse::BadHeader), 0));
    }

    #[test]
    fn profile_inventory_types_match_names() {
        let inv = layout().inventory.unwrap();
        for t in [&inv.setup, &inv.inventory, &inv.durability] {
            assert_eq!(ecs::fnv1a32(t.name.as_bytes()), t.hash, "{}", t.name);
        }
        assert_eq!(inv.max_stack.get(&4160116201), Some(&500));
        assert_eq!(inv.max_stack.get(&1782997504), Some(&20));
        assert_eq!(inv.max_stack.get(&1138406068), None, "снаряжение не стакается");
        assert_eq!(inv.max_stack.len(), 2266);
    }
}
