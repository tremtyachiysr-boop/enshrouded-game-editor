// Автоподстройка под новую версию игры: SHA-256 exe не совпал ни с одним профилем — выводим числа
// раздела `ecs` из кода exe по правилам `derive` последнего известного профиля. Только чтение файла.
// Принимаем, только если каждая сигнатура нашлась ровно один раз, все правила сработали, повторные
// выводы одного поля совпали и выведено всё, кроме объявленного в `NOT_FROM_CODE`. Иначе — отказ
// (неизвестная сборка, всё выключено: почти все числа нужны, чтобы найти мир и своего игрока).
// Правило для подстроенного профиля: подстройка не удалась — всё выключено (трейнеру не к чему
// подключиться); удалась — работают все функции профиля, без
// предупреждений и без ожидания самопроверок (`ADAPTED_OFF` и `ADAPTED_SELF_CHECKED` пусты).
// Общие проверки подстроенного профиля (`EcsLayout::exact_sizes`): размер компонента равен шагу в
// архетипе, число слотов в заголовке равно числу слотов профиля, «тип не найден» — не «молча пропустить».
// У здоровья/маны/выносливости дополнительно живая самопроверка (`ADAPTED_HOLDS`: max = Max_Base +
// Max_Adder, current ≤ max, тот же rootId).
use std::collections::BTreeMap;

use serde_json::{json, Value};

use super::ecs::fnv1a32;
use super::pe::{sha256_hex, PeFile};
use super::profile::{self, at_path, Derive, Profile};
use super::sig::{extract, Extract, Pattern};

/// Поля `ecs`, которые из кода не выводятся, — с причиной. Всё остальное обязано иметь правило derive.
pub const NOT_FROM_CODE: &[(&str, &str)] = &[
    ("daytime.settings.dayLength", "GameSettings.dayTimeDuration — из рефлексии; сверяется самопроверкой с кодом-выведенным dayLength"),
    ("daytime.settings.nightLength", "GameSettings.nightTimeDuration — из рефлексии; так же"),
    ("daytime.settings.singleton", "имя синглтона настроек мира; нужно только самопроверке"),
    ("daytime.singleton", "имя синглтона — строка типа; не нашёлся по имени — функции недоступны"),
    ("types.currentTransform.name", "имя типа — из рефлексии; хеш от него выводится из кода"),
    ("types.currentTransform.size", "размер — из рефлексии (сверяется с reflection_data.json)"),
    ("types.dynamicGrowth.hash", "FNV-1a имени; рост растений, живая игра 18.12.2026"),
    ("types.dynamicGrowth.name", "имя — из рефлексии (nextLevelTime +0, customGrowthLimit +8)"),
    ("types.dynamicGrowth.size", "размер — из рефлексии, 16 байт"),
    ("types.factoryStation.hash", "FNV-1a имени; станции производства, живая игра 18.12.2026"),
    ("types.factoryStation.name", "имя — из рефлексии (state +0, recipeStart +0x50)"),
    ("types.factoryStation.size", "размер — из рефлексии, 104 байта"),
    ("types.fallDamage.hash", "FNV-1a имени (тест профиля); компонент найден в живой игре 29.11.2026, не в коде"),
    ("types.fallDamage.name", "имя — из рефлексии; смысл полей — проба comp в живой игре (stage3-report.md)"),
    ("types.fallDamage.size", "шаг 16 байт — живая игра (в выгрузке 24 байта настроек, это другое)"),
    ("types.lastTransform.hash", "FNV-1a имени; телепорт по карте, живая игра 02.12.2026"),
    ("types.lastTransform.name", "имя — из рефлексии 1314962"),
    ("types.lastTransform.size", "размер — из рефлексии 1314962 (позиция +0, скорость +0x38)"),
    ("types.playerState.name", "имя типа — из рефлексии; хеш от него выводится из кода"),
    ("types.playerState.size", "размер — из рефлексии (сверяется с reflection_data.json)"),
    ("types.serverFishing.hash", "FNV-1a имени; рыбалка своего игрока, живая игра 23.12.2026"),
    ("types.serverFishing.name", "имя — из рефлексии (состояние +0, раунды +0x50/+0x51, рыба +0x5c/+0x60)"),
    ("types.serverFishing.size", "размер — из рефлексии, 248 байт"),
    ("types.teleportCount.hash", "FNV-1a имени; телепорт по карте, живая игра 02.12.2026"),
    ("types.teleportCount.name", "имя — из рефлексии 1314962"),
    ("types.teleportCount.size", "размер — из рефлексии 1314962 (счётчик u8 +0)"),
];

/// Функции с живой самопроверкой на новой версии: max = Max_Base + Max_Adder (сверено с игрой
/// 29.11.2026, stage3-report.md).
pub const ADAPTED_HOLDS: &[&str] = &["health", "mana", "stamina"];

/// Функции, выключенные на подстроенном профиле (новая версия игры):
/// таких нет, все функции профиля работают на любой подстроенной сборке.
pub const ADAPTED_OFF: &[&str] = &[];

/// Из `ADAPTED_OFF` те, что включаются обратно после живой самопроверки раскладки. Пусто: условий доступа нет.
pub const ADAPTED_SELF_CHECKED: &[&str] = &[];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Derived {
    Num(u64),
    Str(String),
}

/// RVA начала `.text` и его байты.
fn text(pe: &PeFile) -> Result<(u32, &[u8]), String> {
    let t = pe.section(".text").ok_or("нет .text")?;
    Ok((t.rva, pe.section_data(t)))
}

/// RVA каждой сигнатуры профиля; каждая должна встретиться в `.text` ровно один раз.
pub fn find_sigs(pe: &PeFile, p: &Profile) -> Result<Vec<(String, u32)>, String> {
    let (trva, t) = text(pe)?;
    if p.sigs.is_empty() {
        return Err("в профиле нет сигнатур".into());
    }
    p.sigs
        .iter()
        .map(|(name, s)| {
            let hits = Pattern::parse(s)?.find_all(t);
            match hits.as_slice() {
                [h] => Ok((name.clone(), *h as u32 + trva)),
                _ => Err(format!("сигнатура {name}: совпадений {}", hits.len())),
            }
        })
        .collect()
}

/// Вывести число (или строку) из кода по правилу `derive`.
pub fn run_derive(
    pe: &PeFile,
    p: &Profile,
    d: &Derive,
    sigs: &[(String, u32)],
    done: &dyn Fn(&str) -> Option<u64>,
) -> Result<Derived, String> {
    let (trva, tbytes) = text(pe)?;
    let f = &d.field;
    let off = |rva: u32| rva.checked_sub(trva).map(|x| x as usize).filter(|x| *x < tbytes.len()).ok_or(format!("{f}: адрес вне кода"));
    let mut base = sigs.iter().find(|(k, _)| *k == d.sig).ok_or(format!("{f}: нет сигнатуры {}", d.sig))?.1;
    if let Some(at) = d.follow {
        let target = extract(&tbytes[off(base)?..], at, Extract::Rip, base).ok_or(format!("{f}: переход вне кода"))? as u32;
        let shape = d.shape.as_ref().ok_or(format!("{f}: follow без shape"))?;
        let pat = p.shapes.iter().find(|(n, _)| n == shape).ok_or(format!("{f}: нет shape {shape}"))?;
        if !Pattern::parse(&pat.1)?.matches_at(tbytes, off(target)?) {
            return Err(format!("{f}: по адресу перехода {target:#x} не та функция"));
        }
        base = target;
    }
    let code = &tbytes[off(base)?..];
    let bad = || format!("{f}: число вне кода");
    match d.kind.as_str() {
        "u8" | "u32" => {
            let how = if d.kind == "u8" { Extract::U8 } else { Extract::U32 };
            let mut v = extract(code, d.at, how, base).ok_or_else(bad)?;
            if let Some(a) = &d.add {
                v = v.checked_add(done(a).ok_or(format!("{f}: add `{a}` ещё не выведено"))?).ok_or_else(bad)?;
            }
            if let Some(s) = &d.sub {
                v = v.checked_sub(done(s).ok_or(format!("{f}: sub `{s}` ещё не выведено"))?).ok_or_else(bad)?;
            }
            Ok(Derived::Num(v))
        }
        "ripU32" => {
            let t = extract(code, d.at, Extract::Rip, base).ok_or_else(bad)? as u32;
            let b = pe.read_at_rva(t, 4).ok_or_else(bad)?;
            Ok(Derived::Num(u32::from_le_bytes(b.try_into().map_err(|_| bad())?) as u64))
        }
        "ripStr" => {
            let t = extract(code, d.at, Extract::Rip, base).ok_or_else(bad)? as u32;
            // Строка может стоять у конца секции — читаем, сколько есть (до 256 байт).
            let b = (1..=256).rev().find_map(|n| pe.read_at_rva(t, n)).ok_or_else(bad)?;
            let end = b.iter().position(|&c| c == 0).ok_or(format!("{f}: строка без нуля"))?;
            let s = std::str::from_utf8(&b[..end]).map_err(|_| format!("{f}: строка не UTF-8"))?;
            if s.is_empty() {
                return Err(format!("{f}: пустая строка"));
            }
            Ok(Derived::Str(s.to_string()))
        }
        k => Err(format!("{f}: неизвестный тип derive {k}")),
    }
}

/// Все правила `derive`: поле → значение. Повторный вывод поля обязан совпасть с первым.
pub fn derive_all(pe: &PeFile, p: &Profile) -> Result<BTreeMap<String, Derived>, String> {
    let sigs = find_sigs(pe, p)?;
    let mut out: BTreeMap<String, Derived> = BTreeMap::new();
    for d in &p.derive {
        let got = {
            let done = |n: &str| match out.get(n) {
                Some(Derived::Num(v)) => Some(*v),
                _ => None,
            };
            run_derive(pe, p, d, &sigs, &done)?
        };
        match out.get(&d.field) {
            Some(old) if *old != got => return Err(format!("{}: правила дали разные значения", d.field)),
            Some(_) => {}
            None => {
                out.insert(d.field.clone(), got);
            }
        }
    }
    Ok(out)
}

/// Листья JSON как пути `a.b.0.c`.
pub fn leaves(v: &Value, prefix: String, out: &mut Vec<String>) {
    let join = |k: &str| if prefix.is_empty() { k.to_string() } else { format!("{prefix}.{k}") };
    match v {
        Value::Object(m) => m.iter().for_each(|(k, x)| leaves(x, join(k), out)),
        Value::Array(a) => a.iter().enumerate().for_each(|(i, x)| leaves(x, join(&i.to_string()), out)),
        _ => out.push(prefix),
    }
}

fn set_path(v: &mut Value, path: &str, new: Value) -> Result<(), String> {
    let mut cur = v;
    for part in path.split('.') {
        cur = match part.parse::<usize>() {
            Ok(i) if cur.is_array() => cur.get_mut(i),
            _ => cur.get_mut(part),
        }
        .ok_or(format!("в профиле нет поля {path}"))?;
    }
    *cur = new;
    Ok(())
}

/// Профиль для новой версии из кода exe. `base` — известный профиль, чьи правила применяем.
/// Не нашлось только время суток (его сигнатуры) — профиль без него: выключаются две функции времени,
/// а не весь трейнер.
pub fn adapt(pe: &PeFile, sha256: &str, base: &Profile) -> Result<Profile, String> {
    match adapt_full(pe, sha256, base) {
        Err(e) if base.ecs.daytime.is_some() => adapt_full(pe, sha256, &without_daytime(base)?).map_err(|_| e),
        r => r,
    }
}

/// Тот же профиль без времени суток: раздел ecs.daytime, его правила вывода, сигнатуры, нужные только им,
/// и функция timeOfDay.
fn without_daytime(base: &Profile) -> Result<Profile, String> {
    let mut raw = base.raw().clone();
    let is_day = |d: &Value| d["field"].as_str().is_some_and(|f| f.starts_with("daytime."));
    let derive = raw["derive"].as_array().cloned().unwrap_or_default();
    let used = |keep: bool| derive.iter().filter(|d| is_day(d) != keep).filter_map(|d| d["sig"].as_str().map(String::from)).collect::<Vec<_>>();
    let (day_sigs, other_sigs) = (used(false), used(true));
    if let Some(m) = raw.get_mut("ecs").and_then(Value::as_object_mut) {
        m.remove("daytime");
    }
    if let Some(m) = raw.get_mut("sigs").and_then(Value::as_object_mut) {
        m.retain(|k, _| !day_sigs.contains(k) || other_sigs.contains(k));
    }
    raw["derive"] = Value::Array(derive.into_iter().filter(|d| !is_day(d)).collect());
    if let Some(a) = raw.get_mut("features").and_then(Value::as_array_mut) {
        a.retain(|f| f["id"] != "hold.timeOfDay");
    }
    let mut p = Profile::parse(&raw.to_string())?;
    p.steam_build = base.steam_build;
    Ok(p)
}

fn adapt_full(pe: &PeFile, sha256: &str, base: &Profile) -> Result<Profile, String> {
    let got = derive_all(pe, base)?;
    let ecs = base.ecs_raw().ok_or("нет раздела ecs")?;
    let mut all = Vec::new();
    leaves(ecs, String::new(), &mut all);
    let allowed: Vec<&str> = NOT_FROM_CODE.iter().map(|x| x.0).collect();
    if let Some(f) = all.iter().find(|f| !got.contains_key(*f) && !allowed.contains(&f.as_str())) {
        return Err(format!("{f}: не выведено из кода"));
    }
    let mut raw = base.raw().clone();
    for (field, v) in &got {
        let new = match v {
            Derived::Num(n) => Value::String(format!("{n:#x}")),
            Derived::Str(s) => Value::String(s.clone()),
        };
        set_path(raw.get_mut("ecs").ok_or("нет ecs")?, field, new)?;
    }
    // Имена типов берём из рефлексии старой версии — хеш из нового кода обязан с ними сойтись.
    for key in ["currentTransform", "playerState"] {
        let name = at_path(ecs, &format!("types.{key}.name")).and_then(|x| x.as_str()).ok_or("нет имени типа")?;
        let hash = at_path(&raw["ecs"], &format!("types.{key}.hash")).and_then(profile::num);
        if hash != Some(fnv1a32(name.as_bytes()) as u64) {
            return Err(format!("types.{key}: хеш типа из кода не сходится с именем"));
        }
    }
    raw["build"] = json!({
        "steam": 0,
        "internal": 0,
        "exeSha256": sha256,
        "timeDateStamp": pe.time_date_stamp,
        "sizeOfImage": format!("{:#x}", pe.size_of_image),
    });
    let mut features = vec![
        json!({"id": "position", "kind": "read", "verifiedInGame": true}),
        json!({"id": "attributes", "kind": "read", "verifiedInGame": true}),
    ];
    let mut p = Profile::parse(&raw.to_string())?;
    for a in p.ecs.attributes.iter_mut() {
        let slot = |suffix: &str| a.slots.iter().position(|s| s.ends_with(suffix));
        a.max_sum = match (ADAPTED_HOLDS.contains(&a.id.as_str()), slot("_Max_Base"), slot("_Max_Adder")) {
            (true, Some(b), Some(d)) if b != a.max && d != a.max && b != d => Some((b, d)),
            _ => None,
        };
    }
    // Функции записи — как в последнем известном профиле (проверенные там остаются проверенными).
    features.extend(base.raw()["features"].as_array().into_iter().flatten().filter(|f| f["kind"] == "hold").cloned());
    raw["features"] = Value::Array(features);
    let attrs = p.ecs.attributes.clone();
    p = Profile::parse(&raw.to_string())?;
    p.ecs.attributes = attrs;
    // Таблица стопок: у новой версии своей нет — берём из последнего известного профиля:
    // «максимальный стак» работает и на новой версии игры.
    if let (Some(inv), Some(base_inv)) = (p.ecs.inventory.as_mut(), base.ecs.inventory.as_ref()) {
        if inv.max_stack.is_empty() {
            inv.max_stack = base_inv.max_stack.clone();
        }
    }
    p.adapted = true;
    p.ecs.exact_sizes = true;
    Ok(p)
}

/// Профиль из файла поддержки не принимается на веру: всё, что выводится из кода exe по его же правилам
/// `derive`, должно совпасть с числами профиля; не выводимое из кода — только `NOT_FROM_CODE`;
/// заголовки exe и SHA-256 — те же.
pub fn check_against_code(pe: &PeFile, sha256: &str, p: &Profile) -> Result<(), String> {
    if p.exe_sha256 != sha256.to_ascii_lowercase() {
        return Err("профиль для другого exe".into());
    }
    if p.time_date_stamp != pe.time_date_stamp || p.size_of_image != pe.size_of_image {
        return Err("заголовки exe не сходятся с профилем".into());
    }
    // Раздел reflection (номера слотов атрибутов, раскладка инвентаря) из кода не выводится: он обязан
    // совпасть с самым новым вшитым профилем. Изменился в патче — нужна новая версия программы.
    let newest = profile::all().into_iter().max_by_key(|b| b.steam_build).ok_or("нет вшитых профилей")?;
    if p.raw().get("reflection") != newest.raw().get("reflection") {
        return Err("раздел reflection отличается от программы".into());
    }
    // Хеш каждого типа — fnv1a32 его имени (как проверяет adapt для currentTransform и playerState).
    for (key, ty) in p.ecs_raw().and_then(|e| e.get("types")).and_then(Value::as_object).ok_or("нет ecs.types")? {
        let name = ty.get("name").and_then(Value::as_str).ok_or(format!("types.{key}: нет имени"))?;
        if let Some(h) = ty.get("hash") {
            if profile::num(h) != Some(fnv1a32(name.as_bytes()) as u64) {
                return Err(format!("types.{key}: хеш не сходится с именем"));
            }
        }
    }
    let got = derive_all(pe, p)?;
    for (f, v) in &got {
        let want = p.ecs_value(f).ok_or(format!("в профиле нет поля {f}"))?;
        let same = match v {
            Derived::Num(n) => profile::num(want) == Some(*n),
            Derived::Str(s) => want.as_str() == Some(s.as_str()),
        };
        if !same {
            return Err(format!("{f}: число профиля не сходится с кодом игры"));
        }
    }
    let mut all = Vec::new();
    leaves(p.ecs_raw().ok_or("нет раздела ecs")?, String::new(), &mut all);
    let allowed: Vec<&str> = NOT_FROM_CODE.iter().map(|x| x.0).collect();
    if let Some(f) = all.iter().find(|f| !got.contains_key(*f) && !allowed.contains(&f.as_str())) {
        return Err(format!("{f}: не выведено из кода"));
    }
    Ok(())
}

/// Новая версия по байтам exe: правила — самого нового вшитого профиля (по сборке Steam).
pub fn adapt_exe(bytes: &[u8]) -> Result<Profile, String> {
    let base = profile::all().into_iter().max_by_key(|p| p.steam_build).ok_or("нет вшитых профилей")?;
    let pe = PeFile::parse(bytes.to_vec())?;
    adapt(&pe, &sha256_hex(bytes), &base)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::pe::tests::tiny_pe;

    /// Синтетика: профиль, где каждое поле ecs (кроме NOT_FROM_CODE) выводится своей сигнатурой
    /// `CC 0F i i` + u32 значения, а localPlayerData — строкой по rip. Код — tiny PE.
    fn synth(change: impl Fn(&mut Vec<u8>, &mut Value)) -> (PeFile, Profile, Value) {
        synth_from(profile::all().remove(0), change)
    }

    fn synth_from(base: Profile, change: impl Fn(&mut Vec<u8>, &mut Value)) -> (PeFile, Profile, Value) {
        let mut raw = base.raw().clone();
        let mut fields = Vec::new();
        leaves(&raw["ecs"], String::new(), &mut fields);
        fields.retain(|f| !NOT_FROM_CODE.iter().any(|x| x.0 == f));
        let (mut text, mut sigs, mut derive) = (Vec::new(), serde_json::Map::new(), Vec::new());
        let mut str_at = Vec::new();
        for (i, f) in fields.iter().enumerate() {
            let (lo, hi) = ((i & 0xFF) as u8, (i >> 8) as u8 | 0x40);
            let name = format!("s{i}");
            sigs.insert(name.clone(), Value::String(format!("CC 0F {lo:02X} {hi:02X}")));
            let v = at_path(&raw["ecs"], f).unwrap();
            text.extend_from_slice(&[0xCC, 0x0F, lo, hi]);
            if let Some(n) = profile::num(v) {
                text.extend_from_slice(&(n as u32).to_le_bytes());
                derive.push(json!({"field": f, "sig": name, "at": 4, "type": "u32"}));
            } else {
                str_at.push(text.len());
                text.extend_from_slice(&[0; 4]);
                derive.push(json!({"field": f, "sig": name, "at": 4, "type": "ripStr"}));
            }
        }
        let s = text.len();
        text.extend_from_slice(raw["ecs"]["localPlayerData"].as_str().unwrap().as_bytes());
        text.push(0);
        for at in str_at {
            let rel = (s as i64 - (at as i64 + 4)) as i32;
            text[at..at + 4].copy_from_slice(&rel.to_le_bytes());
        }
        raw["sigs"] = Value::Object(sigs);
        raw["shapes"] = json!({});
        raw["derive"] = Value::Array(derive);
        change(&mut text, &mut raw);
        let p = Profile::parse(&raw.to_string()).unwrap();
        (PeFile::parse(tiny_pe(&text)).unwrap(), p, raw)
    }

    /// Профиль из файла поддержки: сошёлся с кодом — принят; подправлено число, заголовок или exe — отказ.
    #[test]
    fn support_profile_checked_against_code() {
        let (pe, _, mut raw) = synth(|_, _| {});
        let sha = "ab".repeat(32);
        let newest = profile::all().into_iter().max_by_key(|b| b.steam_build).unwrap();
        raw["reflection"] = newest.raw()["reflection"].clone();
        raw["build"]["exeSha256"] = Value::String(sha.clone());
        raw["build"]["timeDateStamp"] = json!(pe.time_date_stamp);
        raw["build"]["sizeOfImage"] = Value::String(format!("{:#x}", pe.size_of_image));
        let ok = Profile::parse(&raw.to_string()).unwrap();
        check_against_code(&pe, &sha, &ok).unwrap();
        assert!(check_against_code(&pe, &"cd".repeat(32), &ok).is_err());
        let mut bad = raw.clone();
        let ws = profile::num(&bad["ecs"]["worldSize"]).unwrap();
        bad["ecs"]["worldSize"] = Value::String(format!("{:#x}", ws + 8));
        let e = check_against_code(&pe, &sha, &Profile::parse(&bad.to_string()).unwrap()).unwrap_err();
        assert!(e.contains("worldSize"), "{e}");
        let mut bad = raw.clone();
        bad["build"]["timeDateStamp"] = json!(pe.time_date_stamp + 1);
        assert!(check_against_code(&pe, &sha, &Profile::parse(&bad.to_string()).unwrap()).is_err());
        // Правило вывода убрано — поле «не выведено из кода».
        // reflection не как у программы, хеш типа не от его имени — отказ.
        let mut bad = raw.clone();
        bad["reflection"]["_note"] = Value::String("x".into());
        assert!(check_against_code(&pe, &sha, &Profile::parse(&bad.to_string()).unwrap()).is_err());
        let mut bad = raw.clone();
        bad["ecs"]["types"]["fallDamage"]["hash"] = Value::String("0x12345678".into());
        let e = check_against_code(&pe, &sha, &Profile::parse(&bad.to_string()).unwrap()).unwrap_err();
        assert!(e.contains("fallDamage"), "{e}");
        let mut bad = raw.clone();
        bad["derive"].as_array_mut().unwrap().remove(0);
        assert!(check_against_code(&pe, &sha, &Profile::parse(&bad.to_string()).unwrap()).is_err());
    }

    #[test]
    fn adapts_when_everything_found_once() {
        let (pe, base, _) = synth(|_, _| {});
        let p = adapt(&pe, "ab", &base).unwrap();
        assert!(p.adapted && !base.adapted);
        assert!(p.ecs.exact_sizes && !base.ecs.exact_sizes);
        // Решение 15.12.2026: таблица стопок — из последнего известного профиля, «максимальный стак» работает.
        let stacks = |q: &Profile| q.ecs.inventory.as_ref().map(|i| i.max_stack.clone());
        assert!(stacks(&base).is_some_and(|m| !m.is_empty()));
        assert_eq!(stacks(&p), stacks(&base), "таблица стопок взята из известного профиля");
        assert_eq!(p.ecs.world_size, base.ecs.world_size);
        assert_eq!(p.ecs.self_pointers, base.ecs.self_pointers);
        assert_eq!(p.ecs.local_player_data, "LocalPlayerData");
        assert_eq!((p.exe_sha256.as_str(), p.time_date_stamp, p.steam_build), ("ab", 1234, 0));
        // Все функции записи — как в известном профиле (с той же отметкой проверки), падение — тоже.
        let holds = |q: &Profile| q.features.iter().filter(|f| f.kind == "hold").map(|f| (f.id.clone(), f.verified_in_game)).collect::<Vec<_>>();
        assert_eq!(holds(&p), holds(&base));
        assert_eq!(p.ecs.fall_damage, base.ecs.fall_damage);
        let sum = |id: &str| p.ecs.attributes.iter().find(|a| a.id == id).unwrap().max_sum;
        assert_eq!((sum("health"), sum("mana"), sum("stamina")), (Some((2, 3)), Some((6, 7)), Some((6, 7))));
        assert_eq!((sum("oxygen"), sum("bodyHeat")), (None, None));
        assert!(base.ecs.attributes.iter().all(|a| a.max_sum.is_none()));
    }

    /// Сигнатура времени суток не нашлась — профиль без времени (две функции выключены), остальное есть;
    /// пропала другая сигнатура — отказ, как раньше.
    #[test]
    fn missing_daytime_turns_off_only_time() {
        let newest = || profile::all().into_iter().find(|p| p.ecs.daytime.is_some()).unwrap();
        let (pe, base, _) = synth_from(newest(), |_, _| {});
        assert!(adapt(&pe, "ab", &base).unwrap().ecs.daytime.is_some());
        let break_field = |field: &'static str| {
            move |_: &mut Vec<u8>, raw: &mut Value| {
                let sig = raw["derive"].as_array().unwrap().iter().find(|d| d["field"] == field).unwrap()["sig"].as_str().unwrap().to_string();
                raw["sigs"][sig] = json!("CC 0F FF 7F");
            }
        };
        let (pe, base, _) = synth_from(newest(), break_field("daytime.clock"));
        let p = adapt(&pe, "ab", &base).unwrap();
        assert!(p.ecs.daytime.is_none() && p.ecs.inventory.is_some());
        assert!(p.features.iter().all(|f| !f.id.contains("time")), "функций времени нет");
        assert!(p.features.iter().any(|f| f.id == "hold.durability"));
        let (pe, base, _) = synth_from(newest(), break_field("worldSize"));
        assert!(adapt(&pe, "ab", &base).unwrap_err().contains("совпадений 0"));
    }

    #[test]
    fn new_numbers_come_from_code() {
        // В «новой версии» размер мира другой — профиль берёт число из кода.
        let (pe, base, _) = synth(|text, _| {
            let i = text.windows(4).position(|w| w == 0x15FD3C0u32.to_le_bytes()).unwrap();
            text[i..i + 4].copy_from_slice(&0x1600000u32.to_le_bytes());
        });
        assert_eq!(adapt(&pe, "ab", &base).unwrap().ecs.world_size, 0x1600000);
    }

    #[test]
    fn refuses_missing_duplicate_or_disagreeing() {
        // Сигнатура пропала.
        let (pe, base, _) = synth(|text, _| text[0] = 0x90);
        assert!(adapt(&pe, "ab", &base).unwrap_err().contains("совпадений 0"));
        // Сигнатура дважды.
        let (pe, base, _) = synth(|text, _| {
            let dup = text[0..8].to_vec();
            text.extend_from_slice(&dup);
        });
        assert!(adapt(&pe, "ab", &base).unwrap_err().contains("совпадений 2"));
        // Второе правило для того же поля дало другое число.
        let (pe, base, _) = synth(|text, raw| {
            text.extend_from_slice(&[0xCC, 0x0F, 0xEE, 0x7F, 1, 0, 0, 0]);
            raw["sigs"]["extra"] = json!("CC 0F EE 7F");
            raw["derive"].as_array_mut().unwrap().push(json!({"field": "worldSize", "sig": "extra", "at": 4, "type": "u32"}));
        });
        assert!(adapt(&pe, "ab", &base).unwrap_err().contains("разные значения"));
        // Поле без правила.
        let (pe, base, _) = synth(|_, raw| {
            raw["derive"].as_array_mut().unwrap().retain(|d| d["field"] != "storage");
        });
        assert!(adapt(&pe, "ab", &base).unwrap_err().contains("storage"));
        // Хеш типа из кода не сходится с именем из рефлексии.
        let (pe, base, _) = synth(|text, _| {
            let i = text.windows(4).position(|w| w == 0x027AC564u32.to_le_bytes()).unwrap();
            text[i] ^= 1;
        });
        assert!(adapt(&pe, "ab", &base).unwrap_err().contains("хеш типа"));
    }
}
