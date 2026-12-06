// Представление персонажа для интерфейса и правил правок. Модель ядра (model.gen.ts) описывает блок
// как есть; здесь она переводится в плоские записи, с которыми работают окна и чистые функции правок,
// и обратно. Всё, чего интерфейс не трогает (внешность, эффекты, каталог контейнеров, хвост), при
// обратном переводе берётся из исходной модели.
import type { Catalog } from '../data/catalog';
import type { Character, Item, KnownItem } from './model.gen';

export type SkillEntry = { id: number; rank: number };

export type ItemEntry = {
  slot: number;
  itemId: number;
  count: number;
  /** Какие поля заполнены (0x01 уровень, 0x02 прочность, 0x04 жидкость, 0x08 краска, 0x10 улучшения, 0x20 камень); считается из полей. */
  flags: number;
  level?: number;
  durability?: number;
  durabilityMax?: number;
  liquid?: number;
  liquidMax?: number;
  upgradesMax?: number;
  upgradesApplied?: number;
  /** Краска (признак 0x08): id предмета палитры; переносится без изменений. */
  color?: number;
  /** Гнездо камня, 5 байт: u32 id (LE) и u8 уровень. */
  gem?: Uint8Array;
  /** Предмета нет в каталоге: запись переносится без изменений. */
  unknown?: boolean;
};

export type CharacterData = {
  level: number;
  xp: number;
  skills: SkillEntry[];
  /** Надетое. Если `_equipDoll`, поле slot — ячейка куклы 0–15, иначе — номер записи в сейве (менять нельзя). */
  equipment: ItemEntry[];
  main: ItemEntry[];
  extra: ItemEntry[];
  /** Ячейки куклы известны (по взведённому биту маски на запись, все предметы из каталога): экипировку можно править. */
  _equipDoll: boolean;
  /** В сейве нет контейнера рюкзака (игра заводит его, когда персонаж впервые надевает рюкзак): ячеек рюкзака нет,
   *  класть в рюкзак нельзя, даже если рюкзак надет в редакторе. */
  _noBag?: boolean;
  /** Всё после навыков в сейве прочитано не полностью или по догадке (незнакомый эффект, признак вещи, новые
   *  байты после патча): надетое и инвентарь менять нельзя, в файл они вернутся как были. */
  _itemsLocked?: boolean;
  /** При этом надетое и инвентарь прочитать не удалось вовсе: показывать нечего. */
  _itemsUnread?: boolean;
};

export type CharacterView = {
  character: CharacterData;
  /** Записей предметов, которые ядро не разобрало (их в представлении нет, менять такого персонажа нельзя). */
  unreadable: number;
};

const FLAG_LEVEL = 0x01, FLAG_DURABILITY = 0x02, FLAG_LIQUID = 0x04, FLAG_COLOR = 0x08, FLAG_UPGRADES = 0x10, FLAG_GEM = 0x20;
const LOW_CELLS = 0xffff;
const DOLL_CELLS = 16;

/** Номера взведённых младших бит маски — ячейки куклы по возрастанию. */
const dollCells = (mask: number): number[] => {
  const cells: number[] = [];
  for (let i = 0; i < DOLL_CELLS; i++) if (mask & (1 << i)) cells.push(i);
  return cells;
};

type Known = { kind: 'known' } & KnownItem;
const isKnown = (i: Item): i is Known => i.kind === 'known';

/** Гнездо камня как 5 байт интерфейса. */
export function gemToBytes(g: { id: number; level: number }): Uint8Array {
  const b = new Uint8Array(5);
  new DataView(b.buffer).setUint32(0, g.id >>> 0, true);
  b[4] = g.level;
  return b;
}

export function gemFromBytes(b: Uint8Array): { id: number; level: number } {
  return { id: new DataView(b.buffer, b.byteOffset, b.byteLength).getUint32(0, true), level: b[4] };
}

/** Флаги записи по заполненным полям. */
export function flagsOf(e: Omit<ItemEntry, 'flags'>): number {
  return (e.level !== undefined ? FLAG_LEVEL : 0) | (e.durability !== undefined ? FLAG_DURABILITY : 0) |
    (e.liquid !== undefined ? FLAG_LIQUID : 0) | (e.color !== undefined ? FLAG_COLOR : 0) | (e.upgradesMax !== undefined ? FLAG_UPGRADES : 0) |
    (e.gem !== undefined ? FLAG_GEM : 0);
}

export function entryFromItem(it: KnownItem, cat: Catalog): ItemEntry {
  const e: Omit<ItemEntry, 'flags'> = { slot: it.slot, itemId: it.id, count: it.count };
  if (it.level !== null) e.level = it.level;
  if (it.durability) { e.durability = it.durability.current; e.durabilityMax = it.durability.max; }
  if (it.pair) { e.liquid = it.pair[0]; e.liquidMax = it.pair[1]; }
  if (it.color !== null) e.color = it.color;
  if (it.upgrades) { e.upgradesMax = it.upgrades.slots; e.upgradesApplied = it.upgrades.used; }
  if (it.gem) e.gem = gemToBytes(it.gem);
  if (!cat.items.has(it.id)) e.unknown = true;
  return { ...e, flags: flagsOf(e) };
}

/** Запись интерфейса -> запись модели; заполненность полей берётся из самих полей, а не из flags. */
export function itemFromEntry(e: ItemEntry, slot: number): Known {
  return {
    kind: 'known',
    slot,
    id: e.itemId,
    count: e.count,
    level: e.level ?? null,
    durability: e.durability !== undefined ? { current: e.durability, max: e.durabilityMax ?? 0 } : null,
    pair: e.liquid !== undefined ? [e.liquid, e.liquidMax ?? 0] : null,
    color: e.color ?? null,
    upgrades: e.upgradesMax !== undefined ? { slots: e.upgradesMax, used: e.upgradesApplied ?? 0 } : null,
    gem: e.gem !== undefined ? gemFromBytes(e.gem) : null,
    rest: '',
  };
}

/** Экипировка модели ячейками куклы известна, если на каждую запись есть бит и все предметы из каталога. */
function dollKnown(c: Character, cat: Catalog): boolean {
  const items = c.equipment;
  return items.every(isKnown) &&
    dollCells(c.equipMask & LOW_CELLS).length === items.length &&
    items.every((i) => cat.items.has((i as Known).id));
}

/** Есть ли в каталоге контейнеров рюкзак (контейнер B): у короткого каталога и при tag 0 его нет (см. ens-save, validate). */
function hasBag(c: Character): boolean {
  const d = c.directory;
  return !!d && d.kind !== 'short' && d.tag !== 0;
}

export function characterFromModel(c: Character, cat: Catalog): CharacterView {
  const unreadable = [c.equipment, c.main, c.extra].reduce((n, list) => n + list.filter((i) => !isKnown(i)).length, 0);
  const view = (list: Item[]) => list.filter(isKnown).map((i) => entryFromItem(i, cat));
  const doll = dollKnown(c, cat);
  const cells = dollCells(c.equipMask & LOW_CELLS);
  const equipment = view(c.equipment).map((e, k) => (doll ? { ...e, slot: cells[k] } : e));
  return {
    unreadable,
    character: {
      level: c.level,
      xp: c.xp,
      skills: c.skills.map((s) => ({ id: s.id, rank: s.rank })),
      equipment,
      main: view(c.main),
      extra: view(c.extra),
      _equipDoll: doll,
      _noBag: !hasBag(c),
      ...(c.frozen ? { _itemsLocked: true, _itemsUnread: c.directory === null && c.equipment.length === 0 } : {}),
    },
  };
}

const bySlot = (a: ItemEntry, b: ItemEntry) => a.slot - b.slot;

/** Представление -> блок модели. Что интерфейс не трогает, берётся из `orig` (исходный блок). */
export function characterToModel(v: CharacterData, orig: Character, cat: Catalog): Character {
  // остаток блока заморожен: меняются только уровень, опыт и навыки
  if (orig.frozen) return { ...orig, level: v.level, xp: v.xp, skills: v.skills.map((s) => ({ id: s.id, rank: s.rank })) };
  const doll = dollKnown(orig, cat);
  let equipMask = orig.equipMask;
  let equipment: Item[];
  if (doll) {
    const kept = [...v.equipment].sort(bySlot);
    let low = 0;
    for (const e of kept) {
      if (!Number.isInteger(e.slot) || e.slot < 0 || e.slot >= DOLL_CELLS || low & (1 << e.slot)) {
        throw new Error(`equipment-locked|slot ${e.slot}`);
      }
      low |= 1 << e.slot;
    }
    equipMask = ((orig.equipMask & ~LOW_CELLS) | low) >>> 0;
    equipment = kept.map((e, i) => itemFromEntry(e, i));
  } else {
    // ячейки куклы неизвестны: экипировка должна остаться такой, какой была
    const same = v.equipment.length === orig.equipment.length &&
      orig.equipment.every((it, i) => isKnown(it) && signature(entryFromItem(it, cat)) === signature(v.equipment[i]));
    if (!same) throw new Error('equipment-locked|unknown doll slots');
    equipment = orig.equipment;
  }
  // Контейнер, который не меняли, возвращается записями исходника: так сохраняется и порядок, которого
  // интерфейс не строит сам (две вещи в одной ячейке, ячейки не по возрастанию).
  const list = (items: ItemEntry[], was: Item[]): Item[] => {
    const same = was.length === items.length
      && was.every((it, i) => isKnown(it) && signature(entryFromItem(it, cat)) === signature(items[i]));
    return same ? was : [...items].sort(bySlot).map((e) => itemFromEntry(e, e.slot));
  };
  return {
    ...orig,
    level: v.level,
    xp: v.xp,
    skills: v.skills.map((s) => ({ id: s.id, rank: s.rank })),
    equipMask,
    equipment,
    main: list(v.main, orig.main),
    extra: list(v.extra, orig.extra),
  };
}

const signature = (e: ItemEntry) => JSON.stringify([
  e.slot, e.itemId, e.count, e.level, e.durability, e.durabilityMax, e.liquid, e.liquidMax, e.color,
  e.upgradesMax, e.upgradesApplied, e.gem && [...e.gem],
]);

/** Предметы вне каталога менять нельзя: тот же набор записей, те же ячейки и поля, без повторов ячеек. */
export function unknownItemsUnchanged(before: CharacterData, after: CharacterData, isItem: (id: number) => boolean): boolean {
  for (const container of ['equipment', 'main', 'extra'] as const) {
    const was = before[container].filter((e) => !isItem(e.itemId)).map(signature).sort();
    const now = after[container].filter((e) => !isItem(e.itemId)).map(signature).sort();
    if (was.length !== now.length || was.some((s, i) => s !== now[i])) return false;
    const slots = after[container].map((e) => e.slot);
    // две вещи в одной ячейке, пришедшие из игры, остаются как есть; менять такой контейнер нельзя
    const same = () => before[container].length === after[container].length
      && before[container].every((e, i) => signature(e) === signature(after[container][i]));
    if (new Set(slots).size !== slots.length && !same()) return false;
  }
  return true;
}
