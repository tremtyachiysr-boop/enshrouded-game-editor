//! Блок `player_character` (тип 9, версии 5 и 6).
//!
//! Версия 6 (патч 27063612): хвост 30 байт вместо 22; перед каталогом `05 K tag M` стоит
//! по числу u16 на каждый взведённый бит маски экипировки с 16-го (в версии 5 встречались
//! только «ни одного» и «два» — короткий и длинный каталог).

use crate::bytes::Bytes;
use crate::model::{
    Appearance, Character, Directory, Durability, Effect, Frozen, Gem, Item, KnownItem, SkillNode,
    Upgrades,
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

/// Поля записи эффекта по битам `kind` (это маска полей, как признаки у предмета) и их длины:
/// 0x01 — один байт (у проклятия павших, маска 0x0D; снято с сейва из игры), 0x02 — предмет-источник,
/// 0x04 — f32, 0x08 — один байт (сторона: 7 у своих бафов, 2 у наложенных врагом), 0x10 — время (i64).
const EFFECT_FIELDS: [(u16, usize); 5] = [(0x01, 1), (0x02, 4), (0x04, 4), (0x08, 1), (0x10, 8)];
/// Бит маски, под который поле ещё может найтись (длина неизвестна, подбирается): 0x20.
const EFFECT_SPARE_BITS: u16 = 0x20;
/// Биты, длина поля которых известна только по блокам версии 6: в версии 5 запись с ними не читается.
const EFFECT_V6_ONLY_BITS: u16 = 0x01;

/// Бит маски, длина поля которого неизвестна (младший из таких), или `None`.
fn effect_unknown_bit(kind: u16) -> Option<u16> {
    let known = EFFECT_FIELDS.iter().fold(0, |m, (bit, _)| m | bit);
    let extra = kind & !known;
    (extra != 0).then(|| 1 << extra.trailing_zeros())
}

/// Длина остатка записи эффекта после поля `kind`: сумма длин полей по битам маски. `guess` —
/// длина поля одного бита сверх таблицы. Есть бит без длины — `None`.
fn effect_rest_len_with(kind: u16, guess: Option<(u16, usize)>) -> Option<usize> {
    let mut left = kind;
    let mut len = 0;
    for (bit, n) in EFFECT_FIELDS.into_iter().chain(guess) {
        if left & bit != 0 {
            left &= !bit;
            len += n;
        }
    }
    (left == 0 && kind != 0).then_some(len)
}

fn effect_rest_len(kind: u16) -> Option<usize> {
    effect_rest_len_with(kind, None)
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

    // Уровень, опыт и навыки прочитаны. Остальное — эффекты, экипировка, инвентарь — может не
    // сойтись (незнакомый признак вещи, лишние байты после патча игры, незнакомое поле эффекта).
    // Тогда остаток хранится как есть и не меняется, а начало блока остаётся доступным.
    let rest = c.rest();
    let (effects, tail, frozen) = match read_rest(rest, version) {
        Ok((effects, tail, None)) => (effects, tail, None),
        Ok((effects, tail, Some(why))) => (effects, tail, Some(Frozen { rest: Bytes::from(rest), why })),
        Err(why) => {
            // Начало блока проверено только собственной раскладкой. Чтобы сдвинутое или обрезанное
            // начало не сошло за прочитанное, остаток должен быть целым (не обрываться), а уровень и
            // навыки — правдоподобными. Иначе блок остаётся неразобранным целиком.
            let mut ids = std::collections::HashSet::with_capacity(skills.len());
            let plausible = (1..=MAX_PLAUSIBLE_LEVEL).contains(&level)
                && skills.iter().all(|s| s.id != 0 && s.rank <= MAX_RANK && ids.insert(s.id))
                && !rest.is_empty()
                && !why.contains(CUT_MARK)
                && !why.contains(COUNT_MARK);
            if !plausible {
                return Err(why);
            }
            let empty = Tail { equip_mask: 0, equipment: Vec::new(), inventory: no_inventory(&[]) };
            (Vec::new(), empty, Some(Frozen { rest: Bytes::from(rest), why }))
        }
    };
    let Tail { equip_mask, equipment, inventory } = tail;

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
        frozen,
    })
}

/// Уровень выше этого в блоке, остаток которого не разобран, считаем признаком сдвига раскладки.
const MAX_PLAUSIBLE_LEVEL: u32 = 10_000;
/// Слова ошибки [`Cursor::take`]: данных не хватило — блок обрезан.
const CUT_MARK: &str = "данные обрываются";
/// Слова ошибки [`Cursor::count`]: счётчик записей больше блока.
const COUNT_MARK: &str = "не помещается в блок";

/// Остаток блока после навыков: эффекты и всё за ними. Третье значение — почему разбору нельзя
/// доверять правку (длина поля эффекта подобрана), иначе `None`.
fn read_rest(rest: &[u8], version: u32) -> Parsed<(Vec<Effect>, Tail, Option<String>)> {
    let mut c = Cursor::new(rest);
    let n = c.count(4 + SPAN_LEN + 2)?;
    read_effects(c.rest(), n, version)
}

/// Всё, что идёт в блоке после списка эффектов.
struct Tail {
    equip_mask: u32,
    equipment: Vec<Item>,
    inventory: Inventory,
}

/// Наибольшая длина поля незнакомого бита маски, которую пробуем: с запасом на поле вроде
/// описания урона (около 53 байт).
const MAX_UNKNOWN_FIELD: usize = 80;

/// Список из `n` эффектов и остаток блока.
///
/// Длину записи задают биты её маски. Если встретился один бит без известной длины поля
/// (версия 6, бит из [`EFFECT_SPARE_BITS`]), длина подбирается: годится та единственная, с которой
/// блок сходится до конца — у всех записей с этим битом поле одной длины, дальше маска
/// экипировки, экипировка, каталог, контейнеры и хвост с меткой на своём месте. Ни одна длина,
/// несколько длин, два таких бита или блок без каталога — блок не разобран, как и раньше.
/// Подобранный разбор обязан ещё и соблюдать порядок слотов ([`slots_in_order`]): случайное
/// совпадение при сдвиге на байт его не проходит.
/// Подобранная длина — догадка, а не знание формата: блок с ней показывается, но всё после
/// навыков хранится как есть ([`Frozen`]) и не меняется.
fn read_effects(data: &[u8], n: usize, version: u32) -> Parsed<(Vec<Effect>, Tail, Option<String>)> {
    let first = match read_effects_with(data, n, version, None) {
        Err(EffectsError::UnknownKind(kind)) => kind,
        Err(EffectsError::Other(e)) => return Err(e),
        Ok((effects, tail)) => return Ok((effects, tail, None)),
    };
    let unknown_kind = format!("неизвестный вид записи эффекта 0x{first:02X}");
    let bit = match effect_unknown_bit(first) {
        Some(bit) if version == V6 && bit & EFFECT_SPARE_BITS != 0 => bit,
        _ => return Err(unknown_kind),
    };
    let mut found = None;
    for len in 0..=MAX_UNKNOWN_FIELD {
        if let Ok(done) = read_effects_with(data, n, version, Some((bit, len))) {
            // Без каталога остаток блока — одни нули, метки на своём месте нет: длину такой разбор
            // не подтверждает.
            if done.1.inventory.directory.is_none() || !slots_in_order(&done.1) {
                continue;
            }
            if found.is_some() {
                return Err(format!("{unknown_kind}: длина записи не определяется однозначно"));
            }
            found = Some(done);
        }
    }
    let (effects, tail) = found.ok_or_else(|| unknown_kind.clone())?;
    Ok((effects, tail, Some(format!("{unknown_kind}: длина поля подобрана, а не известна"))))
}

/// Порядок слотов, как во всех известных файлах: экипировка — 0, 1, 2, …; в контейнерах слоты
/// возрастают и не выходят за предел.
fn slots_in_order(tail: &Tail) -> bool {
    let slots = |list: &[Item]| -> Vec<u8> {
        list.iter()
            .filter_map(|i| match i {
                Item::Known(it) => Some(it.slot),
                Item::Unknown { .. } => None,
            })
            .collect()
    };
    let rising = |list: &[Item], max: u8| {
        let s = slots(list);
        s.windows(2).all(|w| w[0] < w[1]) && s.last().is_none_or(|&last| last <= max)
    };
    let worn = slots(&tail.equipment);
    worn.iter().copied().map(usize::from).eq(0..worn.len())
        && rising(&tail.inventory.main, MAX_SLOT_MAIN)
        && rising(&tail.inventory.extra, MAX_SLOT_EXTRA)
}

enum EffectsError {
    /// Маска записи с битом, длины поля которого нет в таблице.
    UnknownKind(u16),
    Other(String),
}

/// Один проход по списку эффектов и остатку блока. `guess` — длина поля одного бита маски сверх
/// таблицы.
fn read_effects_with(
    data: &[u8],
    n: usize,
    version: u32,
    guess: Option<(u16, usize)>,
) -> Result<(Vec<Effect>, Tail), EffectsError> {
    let mut c = Cursor::new(data);
    let mut effects = Vec::with_capacity(n);
    for _ in 0..n {
        let id = c.u32().map_err(EffectsError::Other)?;
        let span = Bytes::from(c.take(SPAN_LEN).map_err(EffectsError::Other)?);
        let kind = c.u16().map_err(EffectsError::Other)?;
        // Длина поля бита 0x01 снята с блока версии 6; в версии 5 она не проверена.
        if version != V6 && kind & EFFECT_V6_ONLY_BITS != 0 {
            return Err(EffectsError::UnknownKind(kind));
        }
        let len = effect_rest_len_with(kind, guess).ok_or(EffectsError::UnknownKind(kind))?;
        let rest = Bytes::from(c.take(len).map_err(EffectsError::Other)?);
        effects.push(Effect { id, span, kind, rest });
    }
    let tail = read_tail(c, version).map_err(EffectsError::Other)?;
    Ok((effects, tail))
}

/// Маска экипировки, экипировка и инвентарь — до конца блока.
fn read_tail(mut c: Cursor, version: u32) -> Parsed<Tail> {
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
    Ok(Tail { equip_mask, equipment, inventory })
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

    if let Some(frozen) = &ch.frozen {
        out.extend_from_slice(frozen.rest.as_slice());
        return Ok(out);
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
pub(crate) fn validate(ch: &Character, orig: &Character, rules: &crate::rules::Rules) -> Parsed<()> {
    if ch.sliders.len() != SLIDERS_LEN {
        return Err(format!(
            "ползунки внешности: нужно {SLIDERS_LEN} байт, получено {}",
            ch.sliders.len()
        ));
    }
    // Замороженный остаток: всё после навыков обязано остаться таким, каким было в исходном файле.
    if orig.frozen.is_some() || ch.frozen.is_some() {
        let same = ch.frozen == orig.frozen
            && ch.effects == orig.effects
            && ch.equip_mask == orig.equip_mask
            && ch.equipment == orig.equipment
            && ch.directory == orig.directory
            && ch.main == orig.main
            && ch.extra == orig.extra
            && ch.tail == orig.tail;
        if !same {
            return Err("эффекты, экипировку и инвентарь этого блока менять нельзя: они прочитаны не полностью".to_string());
        }
    }
    for (i, e) in ch.effects.iter().enumerate() {
        let Some(want) = effect_rest_len(e.kind) else {
            // запись с подобранной длиной поля: блок заморожен, она та же, что в исходнике
            if orig.frozen.is_some() {
                continue;
            }
            return Err(format!("эффект {i}: неизвестный вид 0x{:02X}", e.kind));
        };
        if e.span.len() != SPAN_LEN || e.rest.len() != want {
            return Err(format!("эффект {i}: неверная длина полей записи"));
        }
    }

    // Повтор узла навыка — отказ, только если его добавила правка: повтор из файла (мод, игра)
    // переносится как есть.
    let times = |list: &[SkillNode], id: u32| list.iter().filter(|s| s.id == id).count();
    for s in &ch.skills {
        let n = times(&ch.skills, s.id);
        if n > 1 && n > times(&orig.skills, s.id) {
            return Err(format!(
                "навык 0x{:08X} повторяется {n} раз (в файле было {})",
                s.id,
                times(&orig.skills, s.id)
            ));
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

    // Число записей контейнера — до порядка ячеек: иначе 256 записей отказывали бы неточным
    // «слоты должны возрастать».
    for (what, list) in [("контейнер A", &ch.main), ("контейнер B", &ch.extra)] {
        if list.len() > usize::from(u8::MAX) {
            return Err(format!("{what}: {} записей, в каталоге помещается до 255", list.len()));
        }
    }

    let lists = [
        ("экипировка", &ch.equipment, &orig.equipment, u8::MAX),
        ("контейнер A", &ch.main, &orig.main, MAX_SLOT_MAIN),
        ("контейнер B", &ch.extra, &orig.extra, MAX_SLOT_EXTRA),
    ];
    for (what, list, before, max_slot) in lists {
        // Игра (с модом на инвентарь) уже положила вещь дальше обычного предела — такие ячейки есть,
        // предел — наибольшая ячейка исходника.
        let max_slot = before
            .iter()
            .filter_map(|i| match i {
                Item::Known(it) => Some(it.slot),
                Item::Unknown { .. } => None,
            })
            .fold(max_slot, u8::max);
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
                // Прежняя запись той же вещи в той же ячейке: проверяются только изменённые поля —
                // значение, оставленное в файле (например, модом), переносится как есть.
                let prev = before.iter().find_map(|b| match b {
                    Item::Known(o) if o.slot == it.slot && o.id == it.id => Some(o),
                    _ => None,
                });
                check_item_changed(it, prev).map_err(place)?;
                // краска: код отказа остаётся в начале текста (интерфейс показывает свой текст)
                check_paint(it, orig, rules).map_err(|e| e.replacen('|', &format!("|{what}, запись {i} (слот {}): ", it.slot), 1))?;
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
        // Порядок, который уже был в исходном файле, не перепроверяется.
        if ch.equipment != orig.equipment && !slots.iter().copied().map(usize::from).eq(0..slots.len()) {
            return Err("экипировка: слоты должны идти подряд 0, 1, 2, …".into());
        }
    }
    for (what, list, before) in [("контейнер A", &ch.main, &orig.main), ("контейнер B", &ch.extra, &orig.extra)] {
        let slots = known_slots(list);
        // Две вещи в одной ячейке или иной порядок, пришедшие из игры, остаются как есть; менять
        // такой контейнер нельзя вовсе.
        if list != before && slots.windows(2).any(|w| w[0] >= w[1]) {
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
/// Краска новой или изменённой записи: из красок игры ([`crate::rules::Rules`]) или та же, что уже
/// лежала в исходном файле у того же предмета (чужое значение не трогаем и не «чиним»).
pub(crate) fn check_paint(it: &KnownItem, orig: &Character, rules: &crate::rules::Rules) -> Parsed<()> {
    let Some(color) = it.color else { return Ok(()) };
    let had = orig
        .equipment
        .iter()
        .chain(&orig.main)
        .chain(&orig.extra)
        .any(|i| matches!(i, Item::Known(o) if o.id == it.id && o.color == Some(color)));
    if had {
        return Ok(());
    }
    rules.check_paint(color)
}

/// Как [`check_item`], но у записи, которая уже была в файле (`prev` — та же вещь в той же ячейке),
/// проверяются только поля, которые правка изменила. `prev = None` — новая запись, проверка целиком.
pub(crate) fn check_item_changed(it: &KnownItem, prev: Option<&KnownItem>) -> Parsed<()> {
    let Some(p) = prev else { return check_item(it) };
    if it.id == 0 {
        return Err("id предмета не может быть 0".into());
    }
    if !it.rest.is_empty() && it.rest != p.rest {
        return Err("поле rest должно быть пустым".into());
    }
    if it.level != p.level {
        if let Some(level) = it.level {
            if level > MAX_ITEM_LEVEL {
                return Err(format!("уровень {level} больше {MAX_ITEM_LEVEL} (в файле был {})", opt(p.level)));
            }
        }
    }
    if it.durability != p.durability {
        if let Some(d) = &it.durability {
            if d.current > d.max {
                return Err(format!("прочность {} больше наибольшей {}", d.current, d.max));
            }
        }
    }
    if it.upgrades != p.upgrades {
        if let Some(u) = &it.upgrades {
            if u.used > u.slots {
                return Err(format!("улучшений {} больше числа слотов {}", u.used, u.slots));
            }
        }
    }
    Ok(())
}

fn opt(v: Option<u8>) -> String {
    v.map_or_else(|| "не задан".to_string(), |v| v.to_string())
}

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

#[cfg(test)]
mod guess_tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn ksd_files(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                ksd_files(&p, out);
            } else if p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("character"))
                && p.extension().is_some_and(|x| x == "ksd")
            {
                out.push(p);
            }
        }
    }

    /// На копиях настоящих сейвов (`ENS_SAVE_SAMPLES` или `сейвы-копии`; нет папки — пропуск):
    /// в список эффектов вставляется запись с битом 0x20 и полем разной длины, первой и
    /// последней. Подбор обязан либо показать ровно вставленное, либо не показать ничего после
    /// навыков — но не разобрать блок иначе. В обоих случаях остаток заморожен.
    #[test]
    fn guessed_field_is_exact_or_refused_on_real_saves() {
        let dir = std::env::var_os("ENS_SAVE_SAMPLES")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../сейвы-копии"));
        let mut files = Vec::new();
        ksd_files(&dir, &mut files);
        if files.is_empty() {
            eprintln!("пропуск: нет образцов в {}", dir.display());
            return;
        }
        let (mut blocks, mut exact, mut refused) = (0, 0, 0);
        let mut seen = std::collections::HashSet::new();
        for f in files {
            let Ok(bytes) = std::fs::read(&f) else { continue };
            let Ok(Some(body)) = crate::payload(&bytes, "player_character") else { continue };
            let Ok(ch) = decode(&body, V6) else { continue };
            if ch.directory.is_none() || !seen.insert(body.clone()) {
                continue;
            }
            blocks += 1;
            for field in [0usize, 1, 4, 8, 52, 53, 80, 81, 82, 85, 90, 104, 120, 200] {
                for (first, kind) in [(true, 0x2Cu16), (false, 0x2C), (false, 0x30), (true, 0x24)] {
                    let known = effect_rest_len(kind & !EFFECT_SPARE_BITS).unwrap();
                    // поле — непостоянные байты, чтобы сдвиг не был заведомо заметен
                    let rest: Vec<u8> = (0..field + known).map(|i| (i as u8).wrapping_mul(37) ^ field as u8).collect();
                    let extra = Effect { id: 0x87A7_6A91, span: Bytes::from(vec![3u8; SPAN_LEN]), kind, rest: Bytes::from(rest) };
                    let mut want = ch.clone();
                    if first {
                        want.effects.insert(0, extra);
                    } else {
                        want.effects.push(extra);
                    }
                    let packed = encode(&want).unwrap();
                    let mut got = decode(&packed, V6).unwrap();
                    // остаток после навыков заморожен и возвращается байт в байт
                    assert_eq!(encode(&got).unwrap(), packed);
                    let frozen = got.frozen.take().expect("подобранный разбор заморожен");
                    assert!(packed.ends_with(frozen.rest.as_slice()));
                    if got.directory.is_none() && got.effects.is_empty() {
                        refused += 1;
                    } else {
                        assert!(got == want, "{}: поле {field}, маска {kind:#X}: разбор не тот", f.display());
                        exact += 1;
                    }
                }
            }
        }
        eprintln!("блоков {blocks}: разобрано точно {exact}, отказов {refused}");
        assert!(blocks == 0 || exact > 0);
    }
}
