//! Какой файл действует: для каждого exe игры (SHA-256) — файл с наибольшим номером, не отозванный и не старее
//! уже принятого. `state.json` хранит наибольший принятый номер по каждому exe (защита от отката) и все
//! отозванные номера (отзыв действует, даже если отозвавший файл потом удалён).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::schema::SupportFile;

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    /// Наибольший принятый (или встреченный в ошибочной паре) номер по каждому exe игры.
    #[serde(default)]
    pub max_serial: BTreeMap<String, u64>,
    /// Все когда-либо отозванные номера.
    #[serde(default)]
    pub revoked: BTreeSet<u64>,
}

/// Итог выбора: действующие файлы по SHA exe и отказы (номер, причина) — для «О программе».
#[derive(Debug, Default)]
pub struct Choice {
    pub active: BTreeMap<String, SupportFile>,
    pub rejected: Vec<(u64, String)>,
}

/// Выбрать из файлов с верной подписью. `state` пополняется (номера, отзывы); от порядка файлов итог не зависит.
pub fn choose(files: Vec<SupportFile>, state: &mut State) -> Choice {
    state.revoked.extend(files.iter().flat_map(|f| f.revoked.iter().copied()));
    let mut out = Choice::default();
    // Разные файлы с одним номером для одного exe — ошибка выпуска: этот номер и всё старее не берём,
    // а номер запоминаем (старый файл после этого не вернётся).
    let mut by_key: BTreeMap<(String, u64), Option<SupportFile>> = BTreeMap::new();
    for f in files {
        let key = (f.game.exe_sha256.clone(), f.serial);
        match by_key.get_mut(&key) {
            None => {
                by_key.insert(key, Some(f));
            }
            Some(slot) => {
                if slot.as_ref().is_some_and(|old| *old != f) {
                    *slot = None;
                }
            }
        }
    }
    let mut floor: BTreeMap<String, u64> = state.max_serial.clone();
    for ((sha, serial), f) in &by_key {
        if f.is_none() {
            out.rejected.push((*serial, "два разных файла с одним номером".into()));
            let m = floor.entry(sha.clone()).or_default();
            *m = (*m).max(serial + 1);
        }
    }
    for ((sha, serial), f) in by_key {
        let Some(f) = f else { continue };
        if state.revoked.contains(&serial) {
            out.rejected.push((serial, "файл отозван".into()));
        } else if serial < floor.get(&sha).copied().unwrap_or(0) {
            out.rejected.push((serial, "есть более новый файл для этой версии игры".into()));
        } else if out.active.get(&sha).map_or(true, |old| old.serial < serial) {
            out.active.insert(sha, f);
        }
    }
    for (sha, m) in floor {
        let s = state.max_serial.entry(sha).or_default();
        *s = (*s).max(m);
    }
    for (sha, f) in &out.active {
        let m = state.max_serial.entry(sha.clone()).or_default();
        *m = (*m).max(f.serial);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::tests::sample_json;

    fn file(serial: u64, sha: &str, revoked: &[u64]) -> SupportFile {
        let mut f = SupportFile::parse(&sample_json(serial)).unwrap();
        f.game.exe_sha256 = sha.repeat(32);
        f.revoked = revoked.to_vec();
        f
    }

    #[test]
    fn newest_per_exe_wins() {
        let mut st = State::default();
        let c = choose(vec![file(1, "aa", &[]), file(3, "aa", &[]), file(2, "bb", &[])], &mut st);
        assert_eq!(c.active[&"aa".repeat(32)].serial, 3);
        assert_eq!(c.active[&"bb".repeat(32)].serial, 2);
        assert_eq!(st.max_serial[&"aa".repeat(32)], 3);
    }

    #[test]
    fn rollback_rejected() {
        let mut st = State::default();
        st.max_serial.insert("aa".repeat(32), 5);
        let c = choose(vec![file(4, "aa", &[])], &mut st);
        assert!(c.active.is_empty());
        assert_eq!(c.rejected.len(), 1);
        // Тот же номер, что принят раньше, — можно (файл лежит в двух папках).
        let c = choose(vec![file(5, "aa", &[]), file(5, "aa", &[])], &mut st);
        assert_eq!(c.active.len(), 1);
    }

    #[test]
    fn revoked_rejected_even_if_newest_and_after_revoker_removed() {
        let mut st = State::default();
        let c = choose(vec![file(3, "aa", &[]), file(4, "bb", &[3]), file(2, "aa", &[])], &mut st);
        assert!(c.rejected.iter().any(|(n, _)| *n == 3));
        assert!(st.revoked.contains(&3));
        // Отозвавший файл удалён — отзыв помнится.
        let c = choose(vec![file(3, "aa", &[])], &mut st);
        assert!(c.active.is_empty());
    }

    #[test]
    fn same_serial_different_content_blocks_it_and_older_in_any_order() {
        let mut b = file(3, "aa", &[]);
        b.save.verified = false;
        for files in [vec![file(3, "aa", &[]), b.clone(), file(2, "aa", &[])], vec![file(2, "aa", &[]), file(3, "aa", &[]), b.clone()]] {
            let mut st = State::default();
            let c = choose(files, &mut st);
            assert!(c.active.is_empty(), "{:?}", c.active);
            assert!(st.max_serial[&"aa".repeat(32)] >= 4);
        }
        // Более новый правильный файл — принимается.
        let mut st = State::default();
        let c = choose(vec![file(3, "aa", &[]), b, file(4, "aa", &[])], &mut st);
        assert_eq!(c.active[&"aa".repeat(32)].serial, 4);
    }
}
