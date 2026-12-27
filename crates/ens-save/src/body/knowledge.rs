//! Блоки `player_knowledge` (тип 15, версия 100) и `world_knowledge` (тип 6, версия 100):
//! одно устройство, различается только первое число (1 у игрока, 10 у мира).

use crate::model::{Knowledge, KnowledgeEntry};
use crate::wire::{len_u32, put_u32, Cursor, Parsed};
use std::collections::{HashMap, HashSet};

/// Первое число списка: у знаний игрока 1, у знаний мира 10.
pub(crate) const PLAYER_VERSION: u32 = 1;
pub(crate) const WORLD_VERSION: u32 = 10;
/// Границы значений, встречающихся в данных.
const VALUE_MIN: u32 = 1;
const VALUE_MAX: u32 = 99;
/// Записи идут почти по возрастанию этих бит ключа.
const ORDER_MASK: u32 = 0x7FFF;

pub(crate) fn decode(data: &[u8], expected: u32) -> Parsed<Knowledge> {
    let mut c = Cursor::new(data);
    let version = c.u32()?;
    if version != expected {
        return Err(format!(
            "версия списка знаний {version}, для этого блока известна только {expected}"
        ));
    }
    let n = c.count(8)?;
    let keys = c.take(4 * n)?;
    let values = c.take(4 * n)?;
    c.finish()?;
    let word = |d: &[u8], i: usize| crate::wire::get_u32(d, 4 * i);
    let entries: Vec<KnowledgeEntry> = (0..n)
        .map(|i| KnowledgeEntry {
            key: word(keys, i),
            value: word(values, i),
        })
        .collect();
    Ok(Knowledge { version, entries })
}

pub(crate) fn encode(k: &Knowledge) -> Parsed<Vec<u8>> {
    let mut out = Vec::with_capacity(8 + 8 * k.entries.len());
    put_u32(&mut out, k.version);
    put_u32(&mut out, len_u32(k.entries.len(), "знания")?);
    for e in &k.entries {
        put_u32(&mut out, e.key);
    }
    for e in &k.entries {
        put_u32(&mut out, e.value);
    }
    Ok(out)
}

pub(crate) fn validate(k: &Knowledge, orig: &Knowledge) -> Parsed<()> {
    if k.version != orig.version {
        return Err(format!("версия списка знаний должна быть {}", orig.version));
    }
    // Повтор ключа — отказ, только если его добавила правка: повторы, которые уже были в файле
    // (их может оставить мод или игра), переносятся как есть.
    let count = |list: &[KnowledgeEntry]| {
        let mut m: HashMap<u32, usize> = HashMap::with_capacity(list.len());
        for e in list {
            *m.entry(e.key).or_default() += 1;
        }
        m
    };
    let (now, was) = (count(&k.entries), count(&orig.entries));
    for e in &k.entries {
        let n = now[&e.key];
        if n > 1 && n > was.get(&e.key).copied().unwrap_or(0) {
            return Err(format!(
                "ключ 0x{:08X} повторяется {n} раз (в файле было {})",
                e.key,
                was.get(&e.key).copied().unwrap_or(0)
            ));
        }
    }
    let seen: HashSet<u32> = now.keys().copied().collect();
    // Пределы значений проверяются только у новых и изменённых записей: пара «ключ–значение»,
    // которая уже была в файле (с учётом числа повторов), не перепроверяется.
    let mut pairs: HashMap<(u32, u32), usize> = HashMap::with_capacity(orig.entries.len());
    for e in &orig.entries {
        *pairs.entry((e.key, e.value)).or_default() += 1;
    }
    for e in &k.entries {
        let left = pairs.get_mut(&(e.key, e.value)).filter(|n| **n > 0);
        let untouched = match left {
            Some(n) => {
                *n -= 1;
                true
            }
            None => false,
        };
        if !untouched && !(VALUE_MIN..=VALUE_MAX).contains(&e.value) {
            return Err(format!(
                "ключ 0x{:08X}: значение {} вне пределов {VALUE_MIN}…{VALUE_MAX}",
                e.key, e.value
            ));
        }
    }
    let before: HashSet<u32> = was.keys().copied().collect();

    // Записи, бывшие в исходном блоке, сохраняют взаимный порядок.
    let kept = |list: &[KnowledgeEntry], other: &HashSet<u32>| -> Vec<u32> {
        list.iter()
            .map(|e| e.key)
            .filter(|key| other.contains(key))
            .collect()
    };
    let old_keys = before;
    if kept(&k.entries, &old_keys) != kept(&orig.entries, &seen) {
        return Err("порядок существующих записей менять нельзя".into());
    }
    // Новая запись стоит либо в конце списка, либо на месте по младшим 15 битам ключа.
    let low = |e: &KnowledgeEntry| e.key & ORDER_MASK;
    let mut tail_start = k.entries.len();
    while tail_start > 0 && !old_keys.contains(&k.entries[tail_start - 1].key) {
        tail_start -= 1;
    }
    for (i, e) in k.entries[..tail_start].iter().enumerate() {
        if old_keys.contains(&e.key) {
            continue;
        }
        let after_prev = i == 0 || low(&k.entries[i - 1]) <= low(e);
        let before_next = low(e) <= low(&k.entries[i + 1]);
        if !after_prev || !before_next {
            return Err(format!(
                "ключ 0x{:08X}: новая запись ставится в конец списка или по возрастанию младших 15 бит ключа",
                e.key
            ));
        }
    }
    Ok(())
}
