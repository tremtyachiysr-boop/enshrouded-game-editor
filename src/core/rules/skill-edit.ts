// Правка списка навыков по правилу записи, подтверждённому в игре:
// одноуровневый узел — запись с рангом 1 или никакой записи (ранг 0 игра считает ошибкой и сбрасывает дерево);
// многоуровневый — ранг 0..max, запись с рангом 0 («известен, не куплен») не удаляется и не переставляется;
// покупка узла без записи занимает самую раннюю освобождённую в этой сессии позицию, иначе идёт в конец.
import type { Catalog } from '../data/catalog';
import type { SkillEntry } from '../save/character-view';
import { MAX_SKILL_ENTRIES, canDecrease, canIncrease, isSingleLevel, spentPoints } from './skill-budget';

export type SkillEditSession = {
  skills: SkillEntry[];
  /** Освобождённые позиции: индекс в текущем списке, куда вставится следующая новая запись. */
  holes: number[];
};

export type SkillEditRefusal =
  | 'unknown-node' | 'root' | 'at-max' | 'no-points' | 'not-connected' | 'too-many' // +1
  | 'no-rank' | 'breaks-tree'; // −1

export type SkillEditResult =
  | { ok: true; session: SkillEditSession }
  | { ok: false; session: SkillEditSession; reason: SkillEditRefusal };

export function startSkillEdit(skills: SkillEntry[]): SkillEditSession {
  return { skills: skills.map((s) => ({ ...s })), holes: [] };
}

/** +1 ранг узлу. При отказе возвращает ту же сессию и причину. */
export function increaseSkill(session: SkillEditSession, nodeId: number, earned: number, cat: Catalog): SkillEditResult {
  const refuse = (reason: SkillEditRefusal): SkillEditResult => ({ ok: false, session, reason });
  const n = cat.skillNodes.get(nodeId);
  if (!n) return refuse('unknown-node');
  if (n.type === 'Root') return refuse('root');
  const idx = session.skills.findIndex((s) => s.id === nodeId);
  const rank = idx >= 0 ? session.skills[idx].rank : 0;
  if (rank >= Math.max(1, n.maxLevel)) return refuse('at-max');
  // сначала связь: узел без связи нельзя купить и с очками — об этом и говорим (замечание пользователя 29.11)
  if (!canIncrease(session.skills, nodeId, Infinity, cat)) return refuse('not-connected');
  if (spentPoints(session.skills, cat) + n.cost > earned) return refuse('no-points');
  if (idx >= 0) {
    // запись уже есть (в т.ч. с рангом 0) — поднимаем на месте
    const skills = session.skills.map((s, i) => (i === idx ? { ...s, rank: s.rank + 1 } : s));
    return { ok: true, session: { skills, holes: session.holes } };
  }
  if (session.skills.length >= MAX_SKILL_ENTRIES) return refuse('too-many');
  const entry: SkillEntry = { id: nodeId, rank: 1 };
  if (!session.holes.length) {
    return { ok: true, session: { skills: [...session.skills, entry], holes: [] } };
  }
  // самая ранняя освобождённая позиция; остальные дыры не левее неё сдвигаются вправо
  const at = Math.min(...session.holes);
  const rest = session.holes.slice();
  rest.splice(rest.indexOf(at), 1);
  const skills = [...session.skills.slice(0, at), entry, ...session.skills.slice(at)];
  return { ok: true, session: { skills, holes: rest.map((h) => (h >= at ? h + 1 : h)) } };
}

/** −1 ранг узлу. Одноуровневый — запись удаляется (позиция запоминается), многоуровневый — ранг падает на месте. */
export function decreaseSkill(session: SkillEditSession, nodeId: number, cat: Catalog): SkillEditResult {
  const refuse = (reason: SkillEditRefusal): SkillEditResult => ({ ok: false, session, reason });
  const n = cat.skillNodes.get(nodeId);
  if (!n) return refuse('unknown-node');
  if (n.type === 'Root') return refuse('root');
  const idx = session.skills.findIndex((s) => s.id === nodeId);
  if (idx < 0 || session.skills[idx].rank <= 0) return refuse('no-rank');
  if (!canDecrease(session.skills, nodeId, cat)) return refuse('breaks-tree');
  if (!isSingleLevel(n.maxLevel)) {
    const skills = session.skills.map((s, i) => (i === idx ? { ...s, rank: s.rank - 1 } : s));
    return { ok: true, session: { skills, holes: session.holes } };
  }
  const skills = session.skills.filter((_, i) => i !== idx);
  // дыры правее удалённой записи сдвигаются влево, новая дыра — на её месте
  const holes = [...session.holes.map((h) => (h > idx ? h - 1 : h)), idx];
  return { ok: true, session: { skills, holes } };
}
