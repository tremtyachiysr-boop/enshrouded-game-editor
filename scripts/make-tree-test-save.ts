// Делает тестовый сейв для проверки дерева навыков в игре: из песочницы снимается 1 ранг с «листа»
// стоимостью 1 и ставится 1 ранг доступному соседнему узлу той же стоимости (бюджет не меняется).
// Пишет ТОЛЬКО в сейвы-копии/песочница/тест-дерево-1/. Папку Steam не трогает.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { loadCatalog } from '../src/core/data/catalog';
import { buildBytes, openBytes } from '../src/core/save/core';
import { characterDocument, CHARACTER_PAYLOADS, saveCharacter } from '../src/core/save/document';
import { canDecrease, canIncrease, earnedPoints, spentPoints, validateTree } from '../src/core/rules/skill-budget';
import type { SkillEntry } from '../src/core/save/character-view';
import { SANDBOX_CHARACTER, SANDBOX_DIR } from '../test/paths';

const cat = loadCatalog();
const srcBytes = new Uint8Array(readFileSync(SANDBOX_CHARACTER));
const doc = characterDocument(SANDBOX_CHARACTER, await openBytes(srcBytes, { payloads: CHARACTER_PAYLOADS }), cat);
const skills = doc.character.skills;
const earnedBefore = earnedPoints(doc.character.level, doc.knowledge, cat);
const spentBefore = spentPoints(skills, cat);
const rankOf = (list: SkillEntry[], id: number) => list.find((s) => s.id === id)?.rank ?? 0;
const ru = (id: number) => cat.text(cat.skillNodes.get(id)!.nameKey, 'ru') ?? `#${id}`;

// Видимые в интерфейсе узлы: Attribute / PassiveSkill со стоимостью 1 и максимумом ранга 1.
const simple = (id: number) => {
  const n = cat.skillNodes.get(id)!;
  return (n.type === 'Attribute' || n.type === 'PassiveSkill') && n.cost === 1 && Math.max(1, n.maxLevel) === 1;
};

let pick: { remove: number; add: number } | null = null;
const leaves = skills.filter((s) => s.rank === 1 && simple(s.id) && canDecrease(skills, s.id, cat))
  .sort((a, b) => a.id - b.id);
for (const leaf of leaves) {
  const after = skills.map((s) => (s.id === leaf.id ? { ...s, rank: 0 } : s));
  const candidates = [...cat.skillNodes.values()]
    .filter((n) => n.id !== leaf.id && simple(n.id) && rankOf(after, n.id) === 0 && canIncrease(after, n.id, earnedBefore.total, cat))
    .sort((a, b) => a.id - b.id);
  if (candidates.length) { pick = { remove: leaf.id, add: candidates[0].id }; break; }
}
if (!pick) throw new Error('Не нашлось подходящей пары узлов');

doc.character.skills = skills.map((s) => (s.id === pick!.remove ? { ...s, rank: 0 } : s));
if (!doc.character.skills.some((s) => s.id === pick!.add)) doc.character.skills.push({ id: pick.add, rank: 1 });
else doc.character.skills = doc.character.skills.map((s) => (s.id === pick!.add ? { ...s, rank: 1 } : s));

const spentAfter = spentPoints(doc.character.skills, cat);
const issues = validateTree(doc.character.skills, earnedBefore.total, cat);
if (issues.length || spentAfter !== spentBefore) throw new Error(`Дерево нарушено: ${JSON.stringify(issues)}`);

const out = buildBytes(srcBytes, saveCharacter(doc, cat));
const dir = join(SANDBOX_DIR, 'тест-дерево-1');
mkdirSync(dir, { recursive: true });
writeFileSync(join(dir, 'character0.ksd'), out);

const rem = pick.remove, add = pick.add;
const text = `ТЕСТОВЫЙ СЕЙВ ДЛЯ ПРОВЕРКИ ДЕРЕВА НАВЫКОВ В ИГРЕ

Файл character0.ksd сделан из песочницы (персонаж "${doc.name}", уровень ${doc.character.level}).
Изменён только блок player_character: два узла дерева навыков. Остальные блоки — исходные байты.

Что изменено:
  - Узел "${ru(rem)}" (id ${rem}): ранг ${rankOf(skills, rem)} -> ${rankOf(doc.character.skills, rem)} (снят)
  - Узел "${ru(add)}" (id ${add}): ранг ${rankOf(skills, add)} -> ${rankOf(doc.character.skills, add)} (куплен)
  Оба узла стоят по ${cat.skillNodes.get(rem)!.cost} очку, оба видны в дереве (${cat.skillNodes.get(rem)!.type} / ${cat.skillNodes.get(add)!.type}).

Бюджет очков навыков:
  до:    заработано ${earnedBefore.total}, потрачено ${spentBefore}
  после: заработано ${earnedBefore.total}, потрачено ${spentAfter}
  (за уровень ${earnedBefore.fromLevel}, Корни ${earnedBefore.roots}, Колодцы ${earnedBefore.wells})

SkillpointsSpent: в выгрузке игры это не id записи player_knowledge, а предопределённое имя
(predefinedKnowledge) в условиях запросов; его id в GameKnowledgeResource нет. В сейве его нет в
player_knowledge, поэтому не менялся.

Что проверить в игре: дерево не сбросилось, очки на месте (потрачено ${spentAfter} из ${earnedBefore.total}),
узел "${ru(rem)}" не куплен, узел "${ru(add)}" куплен.

Этот файл только для проверки в игре, не для постоянного использования. Копировать в папку Steam
только при закрытой игре и после бэкапа настоящего сейва.
`;
writeFileSync(join(dir, 'ЧТО-ИЗМЕНЕНО.txt'), text, 'utf8');

// Перечитываем результат и проверяем дерево.
const back = characterDocument('back', await openBytes(new Uint8Array(readFileSync(join(dir, 'character0.ksd')))), cat);
const e = earnedPoints(back.character.level, back.knowledge, cat).total;
const re = validateTree(back.character.skills, e, cat);
console.log(text);
console.log('Перечитано: ошибок дерева', re.length, '; потрачено', spentPoints(back.character.skills, cat), 'из', e);
