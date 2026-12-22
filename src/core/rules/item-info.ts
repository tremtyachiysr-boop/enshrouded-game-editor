import { cyr, localNum, type Lang } from '../../i18n/langs';
// Что даёт предмет: общие расчёты вещи для подсказки и для экрана «Характеристики» (computeStats берёт отсюда броню).
// Формулы брони/блока; урон оружия — см. weaponBaseDamage.
import type { Catalog } from '../data/catalog';
import type { InfoRow, StatItemDef, StatsData } from '../data/types';
import type { ItemEntry } from '../save/character-view';
import { itemBlock } from './character-stats';
import { entryRarity, levelBounds, levelCap } from './item-rarity';

const fr = Math.fround;
/** Округление игры: trunc(x ± 0.5). */
const rnd = (x: number): number => Math.trunc(x + (x >= 0 ? 0.5 : -0.5));

/** Типы брони, которые считаются и показываются (физ./маг. и типы урона перков). */
export const ARMOR_TYPES = ['physical', 'magical', 'cut', 'pierce', 'blunt', 'fog', 'fire', 'ice', 'lightning'] as const;
export type ArmorType = (typeof ARMOR_TYPES)[number];
/** Типы брони, которые перки добавляют к физ./маг. броне вещи (physical/magical даёт только сама вещь). */
const PERK_ARMOR = new Set<string>(['cut', 'pierce', 'blunt', 'fog', 'fire', 'ice', 'lightning']);

/** Броня по доле распределения (armorSetup.distribution) на уровне L: round(доля × (offset + gradient × L)). */
export const armorOf = (frac: number, L: number, st: StatsData): number =>
  rnd(fr(fr(frac) * fr(st.armorSetup.offset + st.armorSetup.gradient * L)));

/**
 * Броня одной вещи по типам: собственная (на уровне L) + перки брони на открытых позициях.
 * Перк на позиции i действует, только если i < upgradesApplied, и считается на своём уровне (L − up + 1 + i);
 * каждый перк округляется отдельно. Возвращает только типы из ARMOR_TYPES.
 */
export function itemArmor(si: StatItemDef, L: number, up: number, st: StatsData): Partial<Record<ArmorType, number>> {
  const out: Record<string, number> = {};
  const add = (k: string, a: number) => { out[k] = (out[k] ?? 0) + a; };
  for (const [k, frac] of Object.entries(si.arm ?? {})) if ((ARMOR_TYPES as readonly string[]).includes(k)) add(k, armorOf(frac, L, st));
  const base = L - up;
  si.p?.forEach((p, i) => {
    if (!p || i >= up || !('arm' in p)) return;
    for (const [k, frac] of Object.entries(p.arm)) if (PERK_ARMOR.has(k)) add(k, armorOf(frac, base + 1 + i, st));
  });
  return out;
}

/**
 * Базовый урон оружия на уровне L: genericWeaponSeed × dmgMod × speedMod × (1 + powerCreepWeapon × L).
 * Формула измерена по игре в старом редакторе (Кинжалы Гордости ур. 50: 10 × 1,0 × 0,65 × 8,5 = 55,25) и совпадает с
 * W = genericWeaponSeed × (1 + powerCreepWeapon × L) в расчёте парирования (research.md). Без бонусов атрибутов и навыков.
 */
export function weaponBaseDamage(w: { m: number; s: number }, L: number, st: StatsData): number {
  const seed = st.balancing.genericWeaponSeed as number, creep = st.balancing.powerCreepWeapon as number;
  return seed * w.m * w.s * (1 + creep * L);
}

/** Запись предмета: полная из сейва или «голый» предмет каталога (достаточно itemId и, если известно, level). */
export type ItemRef = { itemId: number } & Partial<Pick<ItemEntry,
  'level' | 'count' | 'durability' | 'durabilityMax' | 'upgradesApplied' | 'upgradesMax' | 'gem' | 'color'>>;

/** Вставленный самоцвет (оружие): поле gem сейва — 5 байт: u32 id предмета-самоцвета (LE) + u8 уровень самоцвета. */
export type GemRef = { itemId: number; level: number };

/**
 * Подстановки %k описания предмета на уровне L (самоцвет — по своему уровню): value + factor × powerCreepWeapon × L.
 * Сверено в игре (Самоцвет сожжения ур. 55): 7,1 с и 43 ед./с. Дробь отбрасывается: секунды — до 0,1, числа — до целого.
 */
export function descriptionValues(itemId: number, L: number, cat: Catalog): InfoLine[] | null {
  const k = cat.itemInfo.items[itemId]?.k;
  if (!k) return null;
  const creep = cat.stats.balancing.powerCreepWeapon as number;
  return k.map(([v, f, fmt]) => {
    const x = v + f * creep * L * (fmt === 2 || fmt === 3 ? 1000 : 1);
    const value = fmt === 2 || fmt === 3 ? Math.trunc(x / 100 + 1e-6) * 100 : fmt === 0 ? Math.trunc(x + 1e-6) : x;
    return { labelKey: 0, value, fmt, signed: false };
  });
}
export function gemOf(gem: Uint8Array | undefined): GemRef | null {
  if (!gem || gem.length < 5) return null;
  const itemId = (gem[0]! | (gem[1]! << 8) | (gem[2]! << 16) | (gem[3]! << 24)) >>> 0;
  return itemId ? { itemId, level: gem[4]! } : null;
}

export type InfoLine = { labelKey: number; value: number; fmt: number; signed: boolean };
const toLine = (r: InfoRow): InfoLine => ({ labelKey: r[0], value: r[1], fmt: r[2], signed: r[3] === 1 });

export type ItemPerkView = {
  /** Позиция перка (с 0); открывается улучшением pos + 1. */
  pos: number;
  /** Номер улучшения, которым открывается перк. */
  unlockAt: number;
  active: boolean;
  /** Уровень вещи на этом улучшении (по нему считается броня перка); null — уровень неизвестен. */
  level: number | null;
  nameKey?: number;
  descKey?: number;
  /** Строки характеристик перка из игры. */
  rows: InfoLine[];
  /** Броня перка (по типам), если уровень известен. */
  armor: { type: ArmorType; value: number }[];
  /** Доп. урон оружия от типа (доля базового урона, шаг 0,1), если оружие и уровень известны. */
  damage: { type: string; labelKey: number | undefined; value: number }[];
  /** «+levels к навыку»: узел дерева; работает, только если узел куплен. */
  skill?: { nodeId: number; levels: number };
};

export type ItemDescription = {
  itemId: number;
  /** Вставленный самоцвет: id, уровень, имя/описание/редкость из каталога. */
  gem: (GemRef & { nameKey?: number; descKey?: number; rarity?: string }) | null;
  /** Предмета нет в каталоге. */
  known: boolean;
  nameKey?: number;
  descKey?: number;
  /** Редкость экземпляра (по upgradesMax записи), иначе каталожная. */
  rarity?: string;
  category?: string;
  slot?: string;
  /** Уровень вещи: из записи, иначе номинальный (если у предмета он один), иначе null. */
  level: number | null;
  /** Потолок уровня экземпляра (maxLevel + upgradesMax); null — у записи нет уровня. */
  levelCap: number | null;
  /** Броня вещи по типам на текущем уровне (с учётом открытых перков); без брони — null. */
  armor: Partial<Record<ArmorType, number>> | null;
  /** Блок щита на текущем уровне. */
  block: number | null;
  /**
   * Урон оружия (до бонусов атрибутов и навыков); без формулы или уровня — null. Как в игре:
   * base — базовый урон (дробь отброшена), total — base + урон открытых перков (меч ур. 55: 92 + 3 × 9,2 = 119,6),
   * parts — по типам: собственная доля (value) и прибавки перков (extra: «46 + 9,2»).
   * power — у оружия нет своего распределения (лук): игра пишет «Сила» и «Свойственный» = base, типы — только от перков.
   */
  damage: {
    base: number; total: number; power: boolean;
    parts: { type: string; labelKey: number | undefined; value: number; extra: number[] }[];
  } | null;
  /** Прямые прибавки вещи (ключи показателей экрана «Характеристики»): здоровье, мана, крит… */
  direct: Record<string, number>;
  /** Характеристики с подписями игры (без «Уровня предмета»). */
  rows: InfoLine[];
  perks: ItemPerkView[];
  upgrades: { applied: number; max: number } | null;
  durability: { value: number; max: number } | null;
  /** Количество — только у складываемых предметов. */
  count: number | null;
  /** Тип пищи: ключи подписи «Тип» и названия («Мясо»); не еда — null. */
  food: { labelKey: number; typeKey: number } | null;
};

/** Одна цифра после запятой, дробь отброшена (как в игре: 9,25 → 9,2). */
const cut1 = (x: number): number => Math.trunc(x * 10 + 1e-6) / 10;

export function describeItem(entry: ItemRef, cat: Catalog): ItemDescription {
  const st = cat.stats;
  const def = cat.items.get(entry.itemId);
  const si = st.items[entry.itemId];
  const info = cat.itemInfo.items[entry.itemId];
  const level = entry.level ?? (def?.levelMin !== undefined && def.levelMin === def.levelMax ? def.levelMin : null);
  const up = entry.upgradesApplied ?? 0;
  const L = level ?? 0;

  let armor: ItemDescription['armor'] = null;
  if (si && level !== null && (si.arm || si.p?.some((p) => p && 'arm' in p))) {
    const a = itemArmor(si, L, up, st);
    if (Object.keys(a).length) armor = a;
  }
  const block = si?.q !== undefined && level !== null ? itemBlock(si.q, L, cat) : null;

  // Игра отбрасывает дробную часть урона (trunc, как W в коде парирования). Сверено в игре 28.11:
  // Взрывная стрела IV ур. 50 — 10 × 0,5 × 8,5 = 42,5 → «Урон 42»; Клинок пылающего сердца ур. 55 — 92,5 → 46 + 46;
  // Лук огненного пера ур. 55 — 10 × 0,5 × 1,5 × 9,25 = 69,375 → «Свойственный 69». Эпсилон — от погрешности float.
  const cut = (x: number) => Math.trunc(x + 1e-6);
  const raw = info?.w && level !== null ? weaponBaseDamage(info.w, L, st) : null;
  const base = raw !== null ? cut(raw) : null;
  const perks: ItemPerkView[] = [];
  info?.p?.forEach((id, pos) => {
    const meta = id ? cat.itemInfo.perks[id] : undefined;
    if (!meta) return;
    const sp = si?.p?.[pos];
    const perkLevel = level !== null ? L - up + 1 + pos : null;
    const pa: ItemPerkView['armor'] = [];
    if (sp && 'arm' in sp && perkLevel !== null) {
      for (const [k, frac] of Object.entries(sp.arm)) if (PERK_ARMOR.has(k)) pa.push({ type: k as ArmorType, value: armorOf(frac, perkLevel, st) });
    }
    // Урон перка — доля от базового урона (уже без дроби) по уровню самого оружия: 10% от 92 = 9,2 (меч), от 69 = 6,9 (лук)
    const pd: ItemPerkView['damage'] = meta.dm && base !== null
      ? Object.entries(meta.dm).map(([type, frac]) => ({ type, labelKey: cat.itemInfo.dmgTypes[type], value: cut1(base * frac) }))
      : [];
    perks.push({
      pos, unlockAt: pos + 1, active: pos < up, level: perkLevel,
      nameKey: meta.n, descKey: meta.d,
      rows: (meta.u ?? []).map(toLine), armor: pa, damage: pd,
      ...(sp && 'n' in sp ? { skill: { nodeId: sp.n, levels: sp.v } } : {}),
    });
  });

  let damage: ItemDescription['damage'] = null;
  if (info?.w && base !== null) {
    const parts = new Map<string, { type: string; labelKey: number | undefined; value: number; extra: number[] }>();
    for (const [type, frac] of Object.entries(info.w.d)) parts.set(type, { type, labelKey: cat.itemInfo.dmgTypes[type], value: cut(raw! * frac), extra: [] });
    let bonus = 0;
    for (const p of perks) {
      if (!p.active) continue;
      for (const x of p.damage) {
        if (!parts.has(x.type)) parts.set(x.type, { type: x.type, labelKey: x.labelKey, value: 0, extra: [] });
        parts.get(x.type)!.extra.push(x.value);
        bonus += x.value;
      }
    }
    const power = Object.keys(info.w.d).length === 0;
    const own = power ? base : [...parts.values()].reduce((s, p) => s + p.value, 0);
    damage = { base: own, total: Math.round((own + bonus) * 10) / 10, power, parts: [...parts.values()] };
  }

  const stack = def ? def.maxStack > 1 : (entry.count ?? 0) > 1;
  const g = gemOf(entry.gem);
  const gdef = g ? cat.items.get(g.itemId) : undefined;
  return {
    itemId: entry.itemId,
    gem: g ? { ...g, nameKey: gdef?.nameKey, descKey: gdef?.descKey, rarity: gdef?.rarity } : null,
    known: !!def,
    nameKey: def?.nameKey,
    descKey: def?.descKey,
    rarity: entryRarity(def, entry.upgradesMax),
    category: def?.category,
    slot: def?.slot,
    level,
    levelCap: def && entry.level !== undefined && levelBounds(def) ? levelCap(entry.level, entry.upgradesApplied, entry.upgradesMax) : null,
    armor, block, damage,
    direct: { ...(si?.d ?? {}) },
    rows: (info?.u ?? []).map(toLine),
    perks,
    upgrades: entry.upgradesMax ? { applied: up, max: entry.upgradesMax } : null,
    durability: entry.durabilityMax ? { value: entry.durability ?? entry.durabilityMax, max: entry.durabilityMax } : null,
    count: stack && (entry.count ?? 0) > 0 ? entry.count! : null,
    food: info?.f ? { labelKey: cat.itemInfo.foodTypeLabel, typeKey: info.f } : null,
  };
}

/** Значение строки характеристики как в игре: 0 число, 1 проценты, 2/3 длительность (мс -> «0,6 с», «1:30 м»), 4 дробное. */
export function formatInfoValue(r: { value: number; fmt: number; signed: boolean }, lang: Lang): string {
  const num = (x: number, d = 2) => {
    const s = String(Math.round(x * 10 ** d) / 10 ** d);
    return localNum(s, lang);
  };
  const sign = r.signed && r.value >= 0 ? '+' : '';
  if (r.fmt === 1) return `${sign}${num(r.value)}%`;
  if (r.fmt === 2 || r.fmt === 3) {
    const ms = r.value;
    const sec = cyr(lang) ? 'с' : 's', min = lang === 'uk' ? 'хв' : lang === 'ru' ? 'м' : 'm';
    if (Math.abs(ms) < 60000) return `${sign}${num(ms / 1000, 1)} ${sec}`;
    const total = Math.round(Math.abs(ms) / 1000);
    return `${ms < 0 ? '-' : sign}${Math.floor(total / 60)}:${String(total % 60).padStart(2, '0')} ${min}`;
  }
  return `${sign}${num(r.value)}`;
}
