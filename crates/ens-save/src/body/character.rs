//! Блок `player_character` (тип 9, версии 5 и 6).
//!
//! Версия 6 (патч 27063612): хвост 30 байт вместо 22; перед каталогом `05 K tag M` стоит
//! по числу u16 на каждый взведённый бит маски экипировки с 16-го (в версии 5 встречались
//! только «ни одного» и «два» — короткий и длинный каталог).

use crate::bytes::Bytes;
use crate::model::{
    Appearance, Character, Directory, Durability, Effect, Gem, Item, KnownItem, SkillNode, Upgrades,
};
use crate::wire::{len_u32, put_u16, put_u32, Cursor, Parsed};

const SLIDERS_LEN: usize = 20;
/// Младшие 16 бит маски экипировки — ячейки куклы.
const LOW16: u32 = 0xFFFF;
const SPAN_LEN: usize = 16;
pub(crate) const V5: u32 = 5;
pub(crate) const V6: u32 = 6;
const TAIL_LEN_V5: usize = 22;
const TAIL_LEN_V6: usize = 30;
const TAIL_START: [u8; 4] = [2, 0, 3, 0];
const DIR_MARK: u8 = 5;
const DIR_TAGS: [u8; 2] = [0x04, 0x10];

const F_LEVEL: u8 = 0x01;
const F_DURABILITY: u8 = 0x02;
const F_PAIR: u8 = 0x04;
const F_COLOR: u8 = 0x08;
const F_UPGRADES: u8 = 0x10;
const F_GEM: u8 = 0x20;
const F_ALL: u8 = F_LEVEL | F_DURABILITY | F_PAIR | F_COLOR | F_UPGRADES | F_GEM;

/// Наибольший уровень предмета, встречающийся в данных.
const MAX_ITEM_LEVEL: u8 = 100;

// Пределы ниже описание формата не задаёт; взяты по известным файлам и применяются
// только к новым и изменённым записям. Количество в записи ограничено только типом u16.
/// Ранг узла навыка: в известных файлах до 3, точный предел задаёт справочник узлов игры.
const MAX_RANK: u8 = 10;
/// Наибольшее число записей экипировки в известных файлах.
const MAX_EQUIPMENT: usize = 16;
/// Наибольший слот контейнера A (слоты 0..39).
const MAX_SLOT_MAIN: u8 = 39;
/// Наибольший слот контейнера B в известных файлах.
const MAX_SLOT_EXTRA: u8 = 31;

/// Длина остатка записи эффекта после поля `kind`.
fn effect_rest_len(kind: u16) -> Option<usize> {
    match kind {
        0x0C => Some(5),
        0x0E => Some(9),
        0x10 => Some(8),
        _ => None,
    }
}

// ------------------------------------------------------------------ разбор

pub(crate) fn decode(data: &[u8], version: u32) -> Parsed<Character> {
    if version != V5 && version != V6 {
        return Err(format!("версия содержимого {version} не описана"));
    }
    let mut c = Cursor::new(data);
    let variant = c.u8()?;
    let appearance = Appearance {
        voice_pack_id: c.u32()?,
        preset_id: c.u32()?,
        hair: c.u32()?,
        beard: c.u32()?,
        hair_color_preset_id: c.u32()?,
        beard_color_preset_id: c.u32()?,
        skin_color_preset_id: c.u32()?,
        eye_brow_color_preset_id: c.u32()?,
        eye_color_preset_id: c.u32()?,
    };
    let marker = c.u8()?;
    let sliders = Bytes::from(c.take(SLIDERS_LEN)?);
    let level = c.u32()?;
    let xp = c.u32()?;

    let n = c.count(5)?;
    let mut skills = Vec::with_capacity(n);
    for _ in 0..n {
        skills.push(SkillNode {
            id: c.u32()?,
            rank: c.u8()?,
        });
    }

    let n = c.count(4 + SPAN_LEN + 2)?;
    let mut effects = Vec::with_capacity(n);
    for _ in 0..n {
        let id = c.u32()?;
        let span = Bytes::from(c.take(SPAN_LEN)?);
        let kind = c.u16()?;
        let len = effect_rest_len(kind)
            .ok_or_else(|| format!("неизвестный вид записи эффекта 0x{kind:02X}"))?;
        effects.push(Effect {
            id,
            span,
            kind,
            rest: Bytes::from(c.take(len)?),
        });
    }

    let equip_mask = c.u32()?;

    let mut equipment = Vec::new();
    let inventory = if version == V6 {
        // Версия 6: число записей экипировки и вид каталога задаёт маска.
        for _ in 0..(equip_mask & LOW16).count_ones() {
            equipment.push(Item::Known(read_item(&mut c)?));
        }
        let rest = c.rest();
        if rest.iter().all(|&b| b == 0) {
            no_inventory(rest)
        } else {
            read_inventory_v6(rest, (equip_mask >> 16).count_ones() as usize)?
        }
    } else {
        // Версия 5: записи экипировки идут до каталога; их число заранее не записано.
        loop {
            let rest = c.rest();
            if looks_short(rest) || looks_long(rest) || rest.iter().all(|&b| b == 0) {
                break;
            }
            equipment.push(Item::Known(read_item(&mut c)?));
        }
        let rest = c.rest();
        if looks_long(rest) {
            // Если оба вида каталога подходят по байтам, годится тот, с которым блок сходится до конца.
            match read_inventory(rest, true) {
                Err(_) if looks_short(rest) => read_inventory(rest, false)?,
                other => other?,
            }
        } else if looks_short(rest) {
            read_inventory(rest, false)?
        } else {
            no_inventory(rest)
        }
    };

    Ok(Character {
        variant,
        appearance,
        marker,
        sliders,
        level,
        xp,
        skills,
        effects,
        equip_mask,
        equipment,
        directory: inventory.directory,
        main: inventory.main,
        extra: inventory.extra,
        tail: inventory.tail,
    })
}

fn looks_short(d: &[u8]) -> bool {
    d.len() >= 4 && d[0] == DIR_MARK && d[2] == 0 && d[3] == 0
}

fn looks_long(d: &[u8]) -> bool {
    d.len() >= 8
        && d[1] == 0
        && d[3] == 0
        && d[4] == DIR_MARK
        && (DIR_TAGS.contains(&d[6]) || (d[6] == 0 && d[7] == 0))
}

struct Inventory {
    directory: Option<Directory>,
    main: Vec<Item>,
    extra: Vec<Item>,
    tail: Bytes,
}

/// Новый персонаж: каталога нет, только нули до конца блока.
fn no_inventory(rest: &[u8]) -> Inventory {
    Inventory {
        directory: None,
        main: Vec::new(),
        extra: Vec::new(),
        tail: Bytes::from(rest),
    }
}

/// Каталог версии 6: `refs` чисел u16, затем `05 K tag M`.
fn read_inventory_v6(data: &[u8], refs: usize) -> Parsed<Inventory> {
    let mut c = Cursor::new(data);
    let mut list = Vec::with_capacity(refs);
    for _ in 0..refs {
        list.push(c.u16()?);
    }
    let d = c.take(4)?;
    if d[0] != DIR_MARK {
        return Err(format!(
            "каталог контейнеров: ожидается байт 05, найден {:02X}",
            d[0]
        ));
    }
    let (k, tag, m) = (d[1], d[2], d[3]);
    // Один и тот же каталог всегда даёт один и тот же вид в модели.
    let directory = match list[..] {
        [] if tag == 0 && m == 0 => Directory::Short,
        [t, x] if t <= 0xFF && x <= 0xFF => Directory::Long {
            t: t as u8,
            x: x as u8,
            tag,
        },
        _ => Directory::Wide { refs: list, tag },
    };
    read_containers(c, directory, k, m, TAIL_LEN_V6)
}

fn read_inventory(data: &[u8], long: bool) -> Parsed<Inventory> {
    let mut c = Cursor::new(data);
    let (directory, k, m) = if long {
        let d = c.take(8)?;
        let dir = Directory::Long {
            t: d[0],
            x: d[2],
            tag: d[6],
        };
        (dir, d[5], d[7])
    } else {
        let d = c.take(4)?;
        (Directory::Short, d[1], 0)
    };
    read_containers(c, directory, k, m, TAIL_LEN_V5)
}

fn read_containers(
    mut c: Cursor,
    directory: Directory,
    k: u8,
    m: u8,
    tail_len: usize,
) -> Parsed<Inventory> {
    let mut lists = [Vec::new(), Vec::new()];
    for (list, n) in lists.iter_mut().zip([k, m]) {
        for _ in 0..n {
            list.push(Item::Known(read_item(&mut c)?));
        }
    }
    let tail = c.rest();
    if tail.len() != tail_len || tail[..4] != TAIL_START {
        return Err(format!(
            "после контейнеров ожидается хвост {tail_len} байт с началом 02 00 03 00, осталось {} байт",
            tail.len()
        ));
    }
    let [main, extra] = lists;
    Ok(Inventory {
        directory: Some(directory),
        main,
        extra,
        tail: Bytes::from(tail),
    })
}

/// Запись предмета (4.5): та же в контейнерах персонажа и в сундуках мира.
pub(crate) fn read_item(c: &mut Cursor) -> Parsed<KnownItem> {
    let slot = c.u8()?;
    let id = c.u32()?;
    let count = c.u16()?;
    let flags = c.u8()?;
    if flags & !F_ALL != 0 {
        return Err(format!(
            "запись предмета 0x{id:08X}: неизвестные признаки 0x{flags:02X}"
        ));
    }
    let mut item = KnownItem {
        slot,
        id,
        count,
        level: None,
        durability: None,
        pair: None,
        color: None,
        upgrades: None,
        gem: None,
        rest: Bytes::default(),
    };
    if flags & F_LEVEL != 0 {
        item.level = Some(c.u8()?);
    }
    if flags & F_DURABILITY != 0 {
        item.durability = Some(Durability {
            current: c.u32()?,
            max: c.u32()?,
        });
    }
    if flags & F_PAIR != 0 {
        item.pair = Some([c.u32()?, c.u32()?]);
    }
    if flags & F_COLOR != 0 {
        item.color = Some(c.u32()?);
    }
    if flags & F_UPGRADES != 0 {
        item.upgrades = Some(Upgrades {
            slots: c.u8()?,
            used: c.u8()?,
        });
    }
    if flags & F_GEM != 0 {
        item.gem = Some(Gem {
            id: c.u32()?,
            level: c.u8()?,
        });
    }
    Ok(item)
}

// ------------------------------------------------------------------ запись

/// Собрать тело блока. Правила формата проверяет [`validate`]; здесь только то,
/// без чего байты записать нельзя.
pub(crate) fn encode(ch: &Character) -> Parsed<Vec<u8>> {
    let mut out = Vec::with_capacity(1024);
    out.push(ch.variant);
    let a = &ch.appearance;
    for v in [
        a.voice_pack_id,
        a.preset_id,
        a.hair,
        a.beard,
        a.hair_color_preset_id,
        a.beard_color_preset_id,
        a.skin_color_preset_id,
        a.eye_brow_color_preset_id,
        a.eye_color_preset_id,
    ] {
        put_u32(&mut out, v);
    }
    out.push(ch.marker);
    out.extend_from_slice(ch.sliders.as_slice());
    put_u32(&mut out, ch.level);
    put_u32(&mut out, ch.xp);

    put_u32(&mut out, len_u32(ch.skills.len(), "навыки")?);
    for s in &ch.skills {
        put_u32(&mut out, s.id);
        out.push(s.rank);
    }

    put_u32(&mut out, len_u32(ch.effects.len(), "эффекты")?);
    for e in &ch.effects {
        put_u32(&mut out, e.id);
        out.extend_from_slice(e.span.as_slice());
        put_u16(&mut out, e.kind);
        out.extend_from_slice(e.rest.as_slice());
    }

    put_u32(&mut out, ch.equip_mask);
    for it in &ch.equipment {
        write_item(&mut out, it);
    }

    let small = |n: usize, what: &str| {
        u8::try_from(n).map_err(|_| format!("{what}: {n} записей, в каталоге помещается до 255"))
    };
    match &ch.directory {
        None => {}
        Some(Directory::Short) => {
            out.extend_from_slice(&[DIR_MARK, small(ch.main.len(), "контейнер A")?, 0, 0]);
        }
        Some(Directory::Long { t, x, tag }) => {
            let k = small(ch.main.len(), "контейнер A")?;
            let m = small(ch.extra.len(), "контейнер B")?;
            out.extend_from_slice(&[*t, 0, *x, 0, DIR_MARK, k, *tag, m]);
        }
        Some(Directory::Wide { refs, tag }) => {
            let k = small(ch.main.len(), "контейнер A")?;
            let m = small(ch.extra.len(), "контейнер B")?;
            for &r in refs {
                put_u16(&mut out, r);
            }
            out.extend_from_slice(&[DIR_MARK, k, *tag, m]);
        }
    }
    for it in ch.main.iter().chain(&ch.extra) {
        write_item(&mut out, it);
    }
    out.extend_from_slice(ch.tail.as_slice());
    Ok(out)
}

fn item_flags(it: &KnownItem) -> u8 {
    let mut flags = 0;
    if it.level.is_some() {
        flags |= F_LEVEL;
    }
    if it.durability.is_some() {
        flags |= F_DURABILITY;
    }
    if it.pair.is_some() {
        flags |= F_PAIR;
    }
    if it.color.is_some() {
        flags |= F_COLOR;
    }
    if it.upgrades.is_some() {
        flags |= F_UPGRADES;
    }
    if it.gem.is_some() {
        flags |= F_GEM;
    }
    flags
}

fn write_item(out: &mut Vec<u8>, item: &Item) {
    let it = match item {
        Item::Unknown { raw } => {
            out.extend_from_slice(raw.as_slice());
            return;
        }
        Item::Known(it) => it,
    };
    write_known(out, it);
}

/// Запись известного предмета (4.5); признаки — по заданным полям.
pub(crate) fn write_known(out: &mut Vec<u8>, it: &KnownItem) {
    out.push(it.slot);
    put_u32(out, it.id);
    put_u16(out, it.count);
    out.push(item_flags(it));
    if let Some(level) = it.level {
        out.push(level);
    }
    if let Some(d) = &it.durability {
        put_u32(out, d.current);
        put_u32(out, d.max);
    }
    if let Some(pair) = it.pair {
        put_u32(out, pair[0]);
        put_u32(out, pair[1]);
    }
    if let Some(color) = it.color {
        put_u32(out, color);
    }
    if let Some(u) = &it.upgrades {
        out.push(u.slots);
        out.push(u.used);
    }
    if let Some(g) = &it.gem {
        put_u32(out, g.id);
        out.push(g.level);
    }
    out.extend_from_slice(it.rest.as_slice());
}

// ------------------------------------------------------------------ проверки

/// Проверки формата для изменённого блока. `orig` — тот же блок из исходного файла.
pub(crate) fn validate(ch: &Character, orig: &Character) -> Parsed<()> {
    if ch.sliders.len() != SLIDERS_LEN {
        return Err(format!(
            "ползунки внешности: нужно {SLIDERS_LEN} байт, получено {}",
            ch.sliders.len()
        ));
    }
    for (i, e) in ch.effects.iter().enumerate() {
        let want = effect_rest_len(e.kind)
            .ok_or_else(|| format!("эффект {i}: неизвестный вид 0x{:02X}", e.kind))?;
        if e.span.len() != SPAN_LEN || e.rest.len() != want {
            return Err(format!("эффект {i}: неверная длина полей записи"));
        }
    }

    let mut seen = std::collections::HashSet::with_capacity(ch.skills.len());
    for s in &ch.skills {
        if !seen.insert(s.id) {
            return Err(format!("навык 0x{:08X} повторяется", s.id));
        }
        // Узлы, не менявшиеся относительно исходного файла, не перепроверяются.
        if s.rank > MAX_RANK && !orig.skills.contains(s) {
            return Err(format!(
                "навык 0x{:08X}: ранг {} больше {MAX_RANK}",
                s.id, s.rank
            ));
        }
    }
    if ch.equipment.len() > orig.equipment.len().max(MAX_EQUIPMENT) {
        return Err(format!(
            "экипировка: {} записей, допустимо до {MAX_EQUIPMENT}",
            ch.equipment.len()
        ));
    }

    let lists = [
        ("экипировка", &ch.equipment, &orig.equipment, u8::MAX),
        ("контейнер A", &ch.main, &orig.main, MAX_SLOT_MAIN),
        ("контейнер B", &ch.extra, &orig.extra, MAX_SLOT_EXTRA),
    ];
    for (what, list, before, max_slot) in lists {
        if !list
            .iter()
            .filter(|i| is_unknown(i))
            .eq(before.iter().filter(|i| is_unknown(i)))
        {
            return Err(format!(
                "{what}: неразобранные записи предметов нельзя менять, добавлять и удалять"
            ));
        }
        for (i, item) in list.iter().enumerate() {
            // Записи, которые уже были в исходном файле, не перепроверяются.
            if before.contains(item) {
                continue;
            }
            if let Item::Known(it) = item {
                let place = |e: String| format!("{what}, запись {i} (слот {}): {e}", it.slot);
                check_item(it).map_err(place)?;
                // Количество 0 игра пишет сама (в известных файлах 878 таких записей), поэтому
                // запись с нулём можно переставить, но нельзя завести новую или обнулить другую.
                let zero_before = |b: &Item| matches!(b, Item::Known(o) if o.id == it.id && o.count == 0);
                if it.count == 0 && !before.iter().any(zero_before) {
                    return Err(place("количество не может быть 0".into()));
                }
                if it.slot > max_slot {
                    return Err(place(format!("слот больше {max_slot}")));
                }
            }
        }
    }
    let known_slots = |list: &[Item]| -> Vec<u8> {
        list.iter()
            .filter_map(|i| match i {
                Item::Known(it) => Some(it.slot),
                Item::Unknown { .. } => None,
            })
            .collect()
    };
    if ch.equipment.iter().all(|i| !is_unknown(i)) {
        let slots = known_slots(&ch.equipment);
        if !slots.iter().copied().map(usize::from).eq(0..slots.len()) {
            return Err("экипировка: слоты должны идти подряд 0, 1, 2, …".into());
        }
    }
    for (what, list) in [("контейнер A", &ch.main), ("контейнер B", &ch.extra)] {
        let slots = known_slots(list);
        if slots.windows(2).any(|w| w[0] >= w[1]) {
            return Err(format!("{what}: слоты должны возрастать и не повторяться"));
        }
    }

    // Маска экипировки: младшие 16 бит — ячейки куклы, по взведённому биту на запись
    // экипировки (k-я запись лежит в ячейке k-го взведённого бита; во всех 216 известных
    // блоках число бит равно числу записей). Старшие биты (оружие в руках) менять нельзя.
    let doll = |c: &Character| (c.equip_mask & LOW16).count_ones() as usize == c.equipment.len();
    // Блок, где число бит не равно числу записей, устроен иначе: его экипировку не трогаем вовсе.
    if !doll(orig) && ch.equipment != orig.equipment {
        return Err(
            "экипировку этого блока менять нельзя: число бит маски не равно числу записей".into(),
        );
    }
    if ch.equip_mask != orig.equip_mask {
        if ch.equip_mask & !LOW16 != orig.equip_mask & !LOW16 {
            return Err("маска экипировки: старшие 16 бит менять нельзя".into());
        }
        if !doll(orig) {
            return Err(
                "маску экипировки этого блока менять нельзя: число бит не равно числу записей".into(),
            );
        }
        if !doll(ch) {
            return Err(format!(
                "маска экипировки: взведено {} младших бит, а записей экипировки {}",
                (ch.equip_mask & LOW16).count_ones(),
                ch.equipment.len()
            ));
        }
    } else if ch.equipment.len() != orig.equipment.len() {
        return Err("экипировка: число записей изменилось, а маска — нет".into());
    }
    if ch.directory != orig.directory {
        return Err("каталог контейнеров (вид и поля t, x, refs, tag) менять нельзя".into());
    }
    if ch.tail != orig.tail {
        return Err("хвост блока менять нельзя".into());
    }
    match &ch.directory {
        None if !ch.main.is_empty() || !ch.extra.is_empty() => Err(
            "у персонажа нет каталога контейнеров: добавлять предметы в инвентарь нельзя".into(),
        ),
        Some(Directory::Short)
        | Some(Directory::Long { tag: 0, .. })
        | Some(Directory::Wide { tag: 0, .. })
            if !ch.extra.is_empty() =>
        {
            Err("в каталоге нет контейнера B: предметы в него добавить нельзя".into())
        }
        _ => Ok(()),
    }
}

fn is_unknown(item: &Item) -> bool {
    matches!(item, Item::Unknown { .. })
}

/// Поля записи в допустимых пределах (id не 0, rest пуст, уровень, прочность, улучшения).
pub(crate) fn check_item(it: &KnownItem) -> Parsed<()> {
    if it.id == 0 {
        return Err("id предмета не может быть 0".into());
    }
    if !it.rest.is_empty() {
        return Err("поле rest должно быть пустым".into());
    }
    if let Some(level) = it.level {
        if level > MAX_ITEM_LEVEL {
            return Err(format!("уровень {level} больше {MAX_ITEM_LEVEL}"));
        }
    }
    if let Some(d) = &it.durability {
        if d.current > d.max {
            return Err(format!(
                "прочность {} больше наибольшей {}",
                d.current, d.max
            ));
        }
    }
    if let Some(u) = &it.upgrades {
        if u.used > u.slots {
            return Err(format!(
                "улучшений {} больше числа слотов {}",
                u.used, u.slots
            ));
        }
    }
    Ok(())
}
