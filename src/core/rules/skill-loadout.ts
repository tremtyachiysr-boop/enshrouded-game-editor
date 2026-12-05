// Наборы навыков: набор — список купленных узлов {id, rank}. Загрузка не строит список заново,
// а правит текущий на месте по правилу записи, подтверждённому в игре (см. skill-edit.ts):
// одноуровневые узлы вне набора удаляются, многоуровневые остаются с рангом 0, новые узлы встают
// в освободившиеся позиции по возрастанию, остальные — в конец.
import type { Catalog } from '../data/catalog';
import type { SkillEntry } from '../save/character-view';
import { MAX_SKILL_ENTRIES, isSingleLevel, validateTree } from './skill-budget';

/** Название набора: не длиннее 40 знаков. */
export const MAX_LOADOUT_NAME = 40;
/** Наборов в библиотеке — не больше. */
export const MAX_LOADOUTS = 200;

export type LoadoutNode = { id: number; rank: number };
/** Набор навыков. game — версия игры, только для сведения. */
export type LoadoutSet = { name: string; game: number; nodes: LoadoutNode[] };

export type LoadoutNotes = {
  /** Узлов нет в этой версии игры. */
  skipped: number;
  /** Ранг снижен до максимума узла. */
  lowered: number;
  /** Узлы потеряли связь с началом дерева. */
  detached: number;
};
export type LoadoutRefusal = 'corrupt' | 'empty';
export type CheckResult = ({ ok: true; nodes: LoadoutNode[] } & LoadoutNotes) | { ok: false; reason: LoadoutRefusal };

/** Только купленные узлы дерева (ранг > 0, не Root, известные каталогу), по возрастанию id. Записи rank 0 и порядок слотов в набор не идут. */
export function fromSkills(skills: SkillEntry[], cat: Catalog): LoadoutNode[] {
  return skills
    .filter((s) => s.rank > 0 && cat.skillNodes.has(s.id) && cat.skillNodes.get(s.id)!.type !== 'Root')
    .map((s) => ({ id: s.id, rank: s.rank }))
    .sort((a, b) => a.id - b.id);
}

/** Название: без управляющих знаков, до 40 знаков; пусто — запасное. */
/** Одинаковые ли названия наборов: без учёта регистра и лишних пробелов («Маг» = «маг», решение пользователя 03.12). */
export function sameLoadoutName(a: string, b: string): boolean {
  const k = (s: string) => cleanLoadoutName(s, '').replace(/\s+/gu, ' ').toLocaleLowerCase();
  return k(a) === k(b);
}

export function cleanLoadoutName(raw: string, fallback: string): string {
  const s = [...raw.replace(/[\p{Cc}\p{Zl}\p{Zp}]/gu, ' ')].slice(0, MAX_LOADOUT_NAME).join('').trim();
  return s || fallback;
}

/**
 * Проверка содержимого по каталогу игры (чужой файл недоверенный).
 * Отказ «corrupt»: пусто, больше 256, ранг не целый или 0, дубли. Root — пропуск молча;
 * неизвестные — пропуск; ранг выше максимума — снижается; оторванные — снимаются;
 * ничего не осталось — отказ «empty».
 */
export function checkLoadout(nodes: LoadoutNode[], cat: Catalog): CheckResult {
  if (!nodes.length || nodes.length > MAX_SKILL_ENTRIES) return { ok: false, reason: 'corrupt' };
  const seen = new Set<number>();
  for (const n of nodes) {
    if (!Number.isInteger(n.id) || n.id < 0 || n.id > 0xffffffff) return { ok: false, reason: 'corrupt' };
    if (!Number.isInteger(n.rank) || n.rank < 1 || n.rank > 255) return { ok: false, reason: 'corrupt' };
    if (seen.has(n.id)) return { ok: false, reason: 'corrupt' };
    seen.add(n.id);
  }
  let skipped = 0;
  let lowered = 0;
  let kept: LoadoutNode[] = [];
  for (const n of nodes) {
    const def = cat.skillNodes.get(n.id);
    if (def?.type === 'Root') continue;
    if (!def) { skipped++; continue; }
    const max = Math.max(1, def.maxLevel);
    if (n.rank > max) { lowered++; kept.push({ id: n.id, rank: max }); } else kept.push({ id: n.id, rank: n.rank });
  }
  const loose = new Set(
    validateTree(kept, Infinity, cat).filter((i) => i.kind === 'disconnected').map((i) => (i as { nodeId: number }).nodeId),
  );
  kept = kept.filter((n) => !loose.has(n.id));
  if (!kept.length) return { ok: false, reason: 'empty' };
  return { ok: true, nodes: kept, skipped, lowered, detached: loose.size };
}

/** Сколько очков нужно набору: всего и по группам (Сила — warrior, Интеллект — mage, Ловкость — ranger, общие). */
export function loadoutPoints(nodes: LoadoutNode[], cat: Catalog): { total: number; warrior: number; mage: number; ranger: number; general: number } {
  const r = { total: 0, warrior: 0, mage: 0, ranger: 0, general: 0 };
  for (const n of nodes) {
    const def = cat.skillNodes.get(n.id);
    if (!def || n.rank <= 0) continue;
    const p = def.cost * n.rank;
    r.total += p;
    const a = def.classAlignment.toLowerCase();
    if (a === 'warrior' || a === 'mage' || a === 'ranger') r[a] += p; else r.general += p;
  }
  return r;
}

export type ApplyResult =
  | ({ ok: true; skills: SkillEntry[] } & LoadoutNotes)
  | { ok: false; reason: LoadoutRefusal | 'invalid' };

/** Применение набора к текущему списку (правка на месте). Перерасход допустим: запись в игру закрыта проверкой дерева. */
export function applyLoadout(skills: SkillEntry[], nodes: LoadoutNode[], cat: Catalog): ApplyResult {
  const checked = checkLoadout(nodes, cat);
  if (!checked.ok) return checked;
  const want = new Map(checked.nodes.map((n) => [n.id, n.rank]));
  const placed = new Set<number>();
  const out: SkillEntry[] = [];
  const holes: number[] = [];
  for (const s of skills) {
    const def = cat.skillNodes.get(s.id);
    if (!def || def.type === 'Root') { out.push({ ...s }); continue; }
    const rank = want.get(s.id);
    if (rank !== undefined) { out.push({ id: s.id, rank }); placed.add(s.id); continue; }
    if (isSingleLevel(def.maxLevel)) { holes.push(out.length); continue; } // запись удаляется, позиция свободна
    out.push({ id: s.id, rank: 0 });
  }
  for (const n of checked.nodes) {
    if (placed.has(n.id)) continue;
    const entry: SkillEntry = { id: n.id, rank: n.rank };
    if (!holes.length) { out.push(entry); continue; }
    const at = Math.min(...holes);
    holes.splice(holes.indexOf(at), 1);
    out.splice(at, 0, entry);
    for (let i = 0; i < holes.length; i++) if (holes[i] >= at) holes[i]++;
  }
  if (validateTree(out, Infinity, cat).length) return { ok: false, reason: 'invalid' };
  return { ok: true, skills: out, skipped: checked.skipped, lowered: checked.lowered, detached: checked.detached };
}
