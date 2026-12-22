// Числа в описании узла дерева навыков: игра подставляет их в «%k» по порядку значений узла.
// Источник: SkillTreeResource.nodes[].configValues (build-data → SkillNodeDef.k); у узлов-атрибутов — BalancingTable.
// Порядок в данных не совпадает с порядком %k в тексте (у «Режь и руби» и «Выявления слабостей» массив одинаков, а тексты разные),
// поэтому место числа определяют подсказки текста: метры («м.») — значение с метками «метры», секунды («с.») — не доля,
// «нажать %k» — кнопка, а не число; остальные %k получают значения по порядку (сначала те, что не читает программа узла).
import type { Catalog } from '../data/catalog';
import type { SkillNodeDef } from '../data/types';

import { cyr, localNum, type Lang } from '../../i18n/langs';
export type { Lang };

/** %k, перед которым стоит глагол про нажатие кнопки: подставить нечего, игра рисует значок клавиши. */
const BUTTON = /(?:нажать|нажми(?:те)?|нажав|удерживая|удерживайте|удерж\.|с помощью|press(?:ing)?(?: the)?|holding(?: the)?|hold(?: down)?(?: the)?|jump(?:ing)? with|using|press)\s*$/i;
const METERS = /^\s*(?:м\.|м(?![а-яa-z])|метр|meters?\b)/i;
const SECONDS = /^\s*(?:с\.|с(?![а-яa-z])|сек|seconds?\b|s\b)/i;

/**
 * Порядок значений узла (индексы в SkillNodeDef.k) для обычных %k — сверено по подсказкам игры (29.11, слот «Тест»).
 * Общего правила в данных нет (проверены порядки массива, configId ↑/↓, «сначала растущие» — по 18 текстам с «м.»/«сек.»
 * ни один не сходится), поэтому неоднозначные узлы (19 из 178) правим по факту игры. Порядок одинаков для всех языков:
 * скрытых номеров у %k в строках нет, игра подставляет числа подряд.
 */
const K_ORDER: Record<number, number[]> = {
  882997635: [0, 2], // Бегун: в игре «5% скорости, 5% затрат» (0,4 — не в подсказке)
  3901216476: [1, 0], // Единство: в игре «вероятностью 10% … 2% маны»
  2346031477: [1, 0], // Отмщение: «на 10% больше вражеского внимания»
  3005573120: [1, 0], // Смертоносная точность: шанс 1%, урон 5%
  3242233909: [1, 0], // Контратака: вероятность 8%, урон 20%
  2517449291: [1, 0], // Атака в прыжке: «Затраты: 35–60»
  // Остальные 12 неоднозначных сверены в игре 29.11 и совпадают без таблицы: Кража духа, Следопыт, Инстинкт выживания,
  // Поглощение Пелены, Кровавая ярость, Аура света, Очищение, Магическая череда, Режь и руби, Узы невзгод,
  // Выявление слабостей, Аура земли; Тихий шаг — тоже.
};

const ATTRIBUTE_PER_POINT: Record<string, string> = {
  constitution: 'playerHealthPerAP',
  spirit: 'playerManaPerAP',
  endurance: 'playerStaminaPerAP',
};

const trim = (x: number, digits: number, lang: Lang): string => {
  const f = 10 ** digits;
  const s = String(Math.round(x * f) / f);
  return localNum(s, lang);
};

/** Формат числа как в игре: доля — проценты, секунды — «3 с» / «1 мин», остальное — число. */
export function formatNodeValue(v: number, fmt: number, lang: Lang, unitInText = false): string {
  if (fmt === 1) return `${trim(v * 100, 1, lang)}%`;
  if (fmt === 2 && !unitInText) {
    const s = cyr(lang) ? 'с' : 's';
    if (v < 60) return `${trim(v, 1, lang)} ${s}`;
    const m = Math.floor(v / 60);
    const rest = Math.round(v - m * 60);
    const mn = lang === 'uk' ? 'хв' : lang === 'ru' ? 'мин' : 'min';
    return rest ? `${m} ${mn} ${rest} ${s}` : `${m} ${mn}`;
  }
  return trim(v, 2, lang);
}

type Slot = 'button' | 'meters' | 'seconds' | 'generic';
const plain = (s: string): string => s.replace(/<[^>]*>/g, '');

/**
 * Подставляет числа в %k текста описания узла (`<b>…</b>`). rank — ранг узла (0 — берём первый ранг);
 * perLevel — текст «за уровень»: берутся только значения, растущие с рангом, и в них идёт прирост за ранг.
 * Что подставить нечем, остаётся «%k».
 */
export function fillNodeText(
  text: string, n: SkillNodeDef, rank: number, cat: Catalog, lang: Lang,
  opts: { perLevel?: boolean; keyLabel: string },
): string {
  const r = Math.max(rank, 1);
  const found: { at: number; slot: Slot }[] = [];
  for (const m of text.matchAll(/%k/g)) {
    const before = plain(text.slice(0, m.index)).slice(-24);
    const after = plain(text.slice(m.index! + 2));
    const slot: Slot = BUTTON.test(before) ? 'button' : METERS.test(after) ? 'meters' : SECONDS.test(after) ? 'seconds' : 'generic';
    found.push({ at: m.index!, slot });
  }
  const out = new Map<number, string>();
  if (n.type === 'Attribute') {
    const guid = n.attribute;
    const key = Object.entries(cat.stats.attributeGuids).find(([, g]) => g === guid)?.[0];
    const per = key ? (cat.stats.balancing as Record<string, number>)[ATTRIBUTE_PER_POINT[key] ?? ''] : undefined;
    for (const f of found) if (f.slot === 'generic' && per !== undefined) out.set(f.at, formatNodeValue(per, 0, lang));
  } else {
    const order = K_ORDER[n.id];
    const cand = (order ? order.map((i) => n.k?.[i]).filter((c): c is number[] => !!c) : n.k ?? []).filter((c) => !opts.perLevel || c[1] !== 0);
    const free = new Set(cand);
    const value = (c: number[]): number => (opts.perLevel ? c[1]! : c[0]! + c[1]! * r);
    const take = (pred: (c: number[]) => boolean, order: 'tag' | 'scaled' | 'array' = 'array'): number[] | undefined => {
      let list = cand.filter((c) => free.has(c) && pred(c));
      if (order === 'tag') list = [...list.filter((c) => (c[3]! & 2) !== 0), ...list.filter((c) => (c[3]! & 2) === 0)];
      if (order === 'scaled') list = [...list.filter((c) => c[1] !== 0), ...list.filter((c) => c[1] === 0)];
      const c = list[0];
      if (c) free.delete(c);
      return c;
    };
    const put = (at: number, c: number[] | undefined, unitInText: boolean) => {
      if (c) out.set(at, formatNodeValue(value(c), c[2]!, lang, unitInText));
    };
    for (const f of found) if (f.slot === 'meters') put(f.at, take((c) => (c[3]! & 1) !== 0) ?? take(() => true, 'tag'), true);
    for (const f of found) if (f.slot === 'seconds') put(f.at, take((c) => c[2] !== 1 && (c[3]! & 1) === 0, 'scaled'), true);
    for (const f of found) if (f.slot === 'generic') put(f.at, take(() => true, order ? 'array' : 'tag'), false);
  }
  let i = 0;
  const filled = text.replace(/%k/g, (m) => {
    const f = found[i++]!;
    if (f.slot === 'button') return opts.keyLabel;
    return out.get(f.at) ?? m;
  });
  return filled.replace(/%%/g, '%');
}

/** Описание узла с числами: текущий ранг (0 — первый), а у многоуровневого узла ещё строка «за уровень». */
export function nodeDescription(
  n: SkillNodeDef, rank: number, cat: Catalog, lang: Lang, keyLabel: string,
): string {
  const desc = cat.text(n.descKey, lang) ?? '';
  const main = fillNodeText(desc, n, rank, cat, lang, { keyLabel });
  const pl = n.perLevelKey !== undefined && n.maxLevel > 1 ? cat.text(n.perLevelKey, lang)?.trim() : undefined;
  return pl ? `${main.trim()}\n\n${fillNodeText(pl, n, rank, cat, lang, { perLevel: true, keyLabel })}` : main.trim();
}
