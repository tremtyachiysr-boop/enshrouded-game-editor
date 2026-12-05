// Этап 3 трейнера: показатели своего игрока (ОЗ, мана, выносливость, кислород, Пелена, тепло). ТОЛЬКО ЧТЕНИЕ.
// Свой игрок в серверном мире — `own_server_player` (id из LocalPlayerData клиентского мира, позиции
// в двух мирах совпадают). У его сущности читаются компоненты-атрибуты целиком: заголовок
// (`rootId` u32 @0, `storageOffset` u16 @4, флаги u8 @6 — бит 0 «активен», `storageCount` u8 @7)
// и все слоты `int32` по `компонент + storageOffset + 4·слот`. Слоты отдаются
// сырыми: какой из них «текущее» и «максимум», решит сверка с HUD (опыт Э4). Те же компоненты
// и `NetworkPlayerAttributes` ищутся и в клиентском мире — чтобы узнать, какой мир что хранит.
// Защита от «рваного» чтения: после компонентов запись сущности перечитывается.
use std::collections::BTreeMap;

use serde::Serialize;

use super::ecs::{self, EcsError, World, KIND_CLIENT};
use super::mem::MemRead;
use super::player::own_server_player;
use super::profile::{AttrType, EcsLayout};

const HEADER: u64 = 8;
const FLAG_ACTIVE: u8 = 1;

/// Заголовок и слоты одного компонента-атрибута.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttrValue {
    pub root_id: u32,
    pub storage_offset: u16,
    pub flags: u8,
    pub storage_count: u8,
    pub active: bool,
    pub slots: Vec<i32>,
}

/// Что нашлось у сущности для одного атрибута.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum AttrRead {
    /// Типа нет в реестре мира или у сущности нет компонента.
    Absent,
    /// Компонент есть, но заголовок неправдоподобен (смещение слотов вне компонента).
    Bad,
    Ok(AttrValue),
}

/// Показатели одной сущности в одном мире: атрибуты в порядке профиля и поля `NetworkPlayerAttributes`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EntityAttrs {
    pub attrs: Vec<AttrRead>,
    /// Поля по именам профиля (`u16` и `f32` — как числа); None — компонента нет.
    pub network: Option<BTreeMap<String, f64>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Attributes {
    pub entity_id: u32,
    pub server: EntityAttrs,
    /// Тот же id в клиентском мире. None — не прочиталось (это не ошибка: компоненты `server_only`).
    pub client: Option<EntityAttrs>,
}

/// Разбор байт компонента: размер известен из профиля, смещение слотов — из заголовка.
pub fn decode_attr(b: &[u8], slots: usize) -> AttrRead {
    let size = b.len() as u64;
    if size < HEADER {
        return AttrRead::Bad;
    }
    let root_id = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let storage_offset = u16::from_le_bytes([b[4], b[5]]);
    let (flags, storage_count) = (b[6], b[7]);
    let end = storage_offset as u64 + 4 * slots as u64;
    if (storage_offset as u64) < HEADER || storage_offset % 4 != 0 || end > size {
        return AttrRead::Bad;
    }
    let slots = (0..slots)
        .map(|i| {
            let o = storage_offset as usize + 4 * i;
            i32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
        })
        .collect();
    AttrRead::Ok(AttrValue { root_id, storage_offset, flags, storage_count, active: flags & FLAG_ACTIVE != 0, slots })
}

/// То же с проверкой подстроенного профиля: у новой версии игры число слотов в заголовке обязано
/// совпасть с числом слотов профиля (в компонент вставили или убрали слот — раскладка чужая).
pub fn decode_attr_for(lay: &EcsLayout, b: &[u8], slots: usize) -> AttrRead {
    match decode_attr(b, slots) {
        AttrRead::Ok(v) if lay.exact_sizes && v.storage_count as usize != slots => AttrRead::Bad,
        r => r,
    }
}

/// Байты компонента типа `hash` у сущности. None — типа или компонента нет.
fn component(mem: &dyn MemRead, lay: &EcsLayout, w: u64, rec: &ecs::EntityRecord, hash: u32, size: u64) -> Result<Option<Vec<u8>>, EcsError> {
    let t = match ecs::type_index(mem, lay, w, hash) {
        Ok(t) => t,
        Err(EcsError::NotFound) => return Ok(None),
        Err(e) => return Err(e),
    };
    match ecs::component_addr(mem, lay, rec, t, size)? {
        Some(a) => Ok(Some(mem.read_vec(a, size as usize)?)),
        None => Ok(None),
    }
}

fn read_one(mem: &dyn MemRead, lay: &EcsLayout, w: u64, rec: &ecs::EntityRecord, a: &AttrType) -> Result<AttrRead, EcsError> {
    Ok(match component(mem, lay, w, rec, a.ty.hash, a.ty.size)? {
        Some(b) => decode_attr_for(lay, &b, a.slots.len()),
        None => AttrRead::Absent,
    })
}

/// Показатели сущности `id` в мире `w`. Запись сущности перечитывается в конце: изменилась — `Torn`.
pub fn read_entity(mem: &dyn MemRead, lay: &EcsLayout, w: u64, id: u32) -> Result<EntityAttrs, EcsError> {
    let p = ecs::entity_record_ptr(mem, lay, w, id)?;
    let rec = ecs::read_record(mem, lay, p)?;
    let attrs = lay.attributes.iter().map(|a| read_one(mem, lay, w, &rec, a)).collect::<Result<Vec<_>, _>>()?;
    let net = &lay.network_attributes;
    let network = component(mem, lay, w, &rec, net.ty.hash, net.ty.size)?.map(|b| {
        let at = |o: u64, n: usize| &b[o as usize..o as usize + n];
        let ints = net.u16_fields.iter().map(|(k, o)| (k.clone(), u16::from_le_bytes(at(*o, 2).try_into().unwrap_or([0; 2])) as f64));
        // f32: не числа (NaN/бесконечность) не отдаём.
        let floats = net.f32_fields.iter().filter_map(|(k, o)| {
            let v = f32::from_le_bytes(at(*o, 4).try_into().unwrap_or([0; 4]));
            v.is_finite().then(|| (k.clone(), v as f64))
        });
        ints.chain(floats).collect()
    });
    if ecs::entity_record_ptr(mem, lay, w, id)? != p || ecs::read_record(mem, lay, p)? != rec {
        return Err(EcsError::Torn);
    }
    Ok(EntityAttrs { attrs, network })
}

/// Показатели своего игрока. `client` — клиентский мир, где читается позиция; из прочих миров
/// берутся только серверные (призрачный клиентский мир не мешает). Нет серверного мира — `NoServerWorld`.
pub fn read_attributes(mem: &dyn MemRead, lay: &EcsLayout, client: u64, worlds: &[World]) -> Result<Attributes, EcsError> {
    let mut pick = vec![World { base: client, kind: KIND_CLIENT }];
    pick.extend(worlds.iter().filter(|w| w.kind == ecs::KIND_SERVER && w.base != client));
    let own = own_server_player(mem, lay, &pick)?;
    let server = read_entity(mem, lay, own.server_world, own.id)?;
    let client_attrs = read_entity(mem, lay, client, own.id).ok();
    // Свой игрок в серверном мире тот же, что был в начале.
    if ecs::entity_record_ptr(mem, lay, own.server_world, own.id)? != own.record_ptr {
        return Err(EcsError::Torn);
    }
    Ok(Attributes { entity_id: own.id, server, client: client_attrs })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::ecs::tests::layout;
    use crate::live::ecs::{scan_worlds, KIND_SERVER};
    use crate::live::synth::{Synth, WorldSpec};

    fn attr_bytes(size: usize, root: u32, off: u16, flags: u8, slots: &[i32]) -> Vec<u8> {
        let mut b = vec![0u8; size];
        b[0..4].copy_from_slice(&root.to_le_bytes());
        b[4..6].copy_from_slice(&off.to_le_bytes());
        b[6] = flags;
        b[7] = slots.len() as u8;
        for (i, v) in slots.iter().enumerate() {
            let o = off as usize + 4 * i;
            b[o..o + 4].copy_from_slice(&v.to_le_bytes());
        }
        b
    }

    #[test]
    fn adapted_profile_checks_slot_count_in_header() {
        let b = attr_bytes(40, 1, 8, 1, &[1; 8]);
        let mut lay = layout();
        assert!(matches!(decode_attr_for(&lay, &b, 8), AttrRead::Ok(_)));
        // Обычный профиль: число слотов в заголовке не сверяется.
        assert!(matches!(decode_attr_for(&lay, &b, 7), AttrRead::Ok(_)));
        lay.exact_sizes = true;
        assert!(matches!(decode_attr_for(&lay, &b, 8), AttrRead::Ok(_)));
        // Подстроенный: в заголовке 8 слотов, в профиле 7 (или наоборот) — раскладка чужая.
        assert_eq!(decode_attr_for(&lay, &b, 7), AttrRead::Bad);
        let mut c = b.clone();
        c[7] = 9;
        assert_eq!(decode_attr_for(&lay, &c, 8), AttrRead::Bad);
    }

    #[test]
    fn decode_header_and_slots() {
        let b = attr_bytes(40, 0xAABB, 8, 1, &[95, 0, 100, 3, 4, 5, 6, 120]);
        let AttrRead::Ok(v) = decode_attr(&b, 8) else { panic!() };
        assert_eq!((v.root_id, v.storage_offset, v.flags, v.storage_count, v.active), (0xAABB, 8, 1, 8, true));
        assert_eq!(v.slots, [95, 0, 100, 3, 4, 5, 6, 120]);
        // Флаг снят — значения отдаём, но помечаем неактивным.
        let AttrRead::Ok(v) = decode_attr(&attr_bytes(40, 1, 8, 2, &[1; 8]), 8) else { panic!() };
        assert!(!v.active);
        // Смещение слотов внутри заголовка, невыровненное или за концом — мусор.
        for off in [0u16, 4, 9, 12, 0xFFFF] {
            let mut b = attr_bytes(40, 1, 8, 1, &[1; 8]);
            b[4..6].copy_from_slice(&off.to_le_bytes());
            assert_eq!(decode_attr(&b, 8), AttrRead::Bad, "смещение {off}");
        }
        assert_eq!(decode_attr(&[0u8; 4], 8), AttrRead::Bad);
    }

    #[test]
    fn json_for_frontend() {
        let v = AttrRead::Ok(AttrValue { root_id: 5, storage_offset: 8, flags: 1, storage_count: 2, active: true, slots: vec![7, 9] });
        assert_eq!(
            serde_json::to_string(&v).unwrap(),
            r#"{"state":"ok","rootId":5,"storageOffset":8,"flags":1,"storageCount":2,"active":true,"slots":[7,9]}"#
        );
        assert_eq!(serde_json::to_string(&AttrRead::Absent).unwrap(), r#"{"state":"absent"}"#);
    }

    /// Хост: клиентский мир (свой id 2, без атрибутов — они `server_only`) и серверный (игроки 1, 2).
    fn host() -> (Synth, crate::live::synth::Built, crate::live::synth::Built) {
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let c = s.world(0x10_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: Some(2) });
        let sv = s.world(
            0x20_0000_0000,
            ws,
            0,
            &WorldSpec { kind: KIND_SERVER, entities: vec![(1, [10.0, 1.0, 10.0], true), (2, [500.5, 50.0, 500.0], true)], local_player: None },
        );
        (s, c, sv)
    }

    #[test]
    fn own_player_attributes_from_server_world() {
        let (mut s, c, sv) = host();
        let health = attr_bytes(40, 0x11, 8, 1, &[95, 0, 100, 0, 3, 2, 1, 120]);
        let stamina = attr_bytes(40, 0x22, 8, 1, &[40, 0, 80, 0, 0, 0, 0, 0]);
        s.attach(sv.w, &sv.records[1], "health", &health);
        s.attach(sv.w, &sv.records[1], "stamina", &stamina);
        // Чужой игрок (id 1) — другие значения: их взять нельзя.
        s.attach(sv.w, &sv.records[0], "health", &attr_bytes(40, 0x11, 8, 1, &[1; 8]));
        let mut net = vec![0u8; 256];
        net[0x84..0x86].copy_from_slice(&95u16.to_le_bytes());
        net[0x4C..0x50].copy_from_slice(&0.25f32.to_le_bytes());
        net[0x50..0x54].copy_from_slice(&f32::NAN.to_le_bytes());
        s.attach(c.w, &c.records[0], "network", &net);

        let worlds = scan_worlds(&s.mem, &s.lay, 1 << 20).unwrap();
        let a = read_attributes(&s.mem, &s.lay, c.w, &worlds).unwrap();
        assert_eq!(a.entity_id, 2);
        let ids: Vec<&str> = s.lay.attributes.iter().map(|x| x.id.as_str()).collect();
        let at = |e: &EntityAttrs, id: &str| e.attrs[ids.iter().position(|x| *x == id).unwrap()].clone();
        let AttrRead::Ok(h) = at(&a.server, "health") else { panic!() };
        assert_eq!((h.slots[0], h.slots[7], h.root_id), (95, 120, 0x11));
        let AttrRead::Ok(st) = at(&a.server, "stamina") else { panic!() };
        assert_eq!(st.slots[..3], [40, 0, 80]);
        assert_eq!(at(&a.server, "mana"), AttrRead::Absent);
        assert_eq!(a.server.network, None);
        // В клиентском мире атрибутов нет, NetworkPlayerAttributes — есть.
        let cl = a.client.unwrap();
        assert!(cl.attrs.iter().all(|x| *x == AttrRead::Absent));
        assert_eq!(cl.network.as_ref().unwrap()["health"], 95.0);
        assert_eq!(cl.network.as_ref().unwrap()["healthMax"], 0.0);
        assert_eq!(cl.network.as_ref().unwrap()["critChance"], 0.25);
        assert!(!cl.network.as_ref().unwrap().contains_key("critChanceMagic"), "NaN не отдаём");
    }

    #[test]
    fn refusals() {
        // Только клиентский мир (присоединились к чужой игре): серверной копии нет.
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let c = s.world(0x10_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: Some(2) });
        let worlds = scan_worlds(&s.mem, &s.lay, 1 << 20).unwrap();
        assert_eq!(read_attributes(&s.mem, &s.lay, c.w, &worlds), Err(EcsError::NoServerWorld));

        // Испорченный заголовок — этот атрибут Bad, остальные читаются.
        let (mut s, c, sv) = host();
        s.attach(sv.w, &sv.records[1], "health", &attr_bytes(40, 1, 0x40, 1, &[]));
        s.attach(sv.w, &sv.records[1], "mana", &attr_bytes(40, 1, 8, 1, &[7; 8]));
        let worlds = scan_worlds(&s.mem, &s.lay, 1 << 20).unwrap();
        let a = read_attributes(&s.mem, &s.lay, c.w, &worlds).unwrap();
        assert_eq!(a.server.attrs[0], AttrRead::Bad);
        assert!(matches!(&a.server.attrs[1], AttrRead::Ok(v) if v.slots == [7; 8]));

        // Призрачный второй клиентский мир не мешает: берём тот, что передали.
        let (mut s, c, _) = host();
        let ws = s.lay.world_size;
        s.world(0x30_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, [9.0, 9.0, 9.0], true)], local_player: Some(2) });
        let worlds = scan_worlds(&s.mem, &s.lay, 1 << 20).unwrap();
        assert_eq!(read_attributes(&s.mem, &s.lay, c.w, &worlds).map(|a| a.entity_id), Ok(2));
    }
}
