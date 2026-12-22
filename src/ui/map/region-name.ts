// Подписи регионов на карте: перенос длинного названия на две строки и список мест, где подпись не помещается.
// Названия не сокращаем: переносим по пробелу или дефису; у слитных слов место переноса задано здесь («|»).
import type { Lang } from '../../i18n/langs';

/** Слитные названия, которые иначе не разделить: ключ — английское название региона из данных, «|» — место переноса. */
const BREAKS: Partial<Record<Lang, Record<string, string>>> = {
  de: { Revelwood: 'Düster|dickicht', Blackmire: 'Schwarz|moor', "Cinder's Cradle": 'Glimm|kessel' },
  it: { Revelwood: 'Bosco|festante' },
};

/** Короче этого переносить незачем. */
const SHORT = 11;

/** Строки подписи: одна или две. После переноса по слитному слову первая строка кончается дефисом. */
export function nameLines(name: string, lang: Lang, en: string | null | undefined): string[] {
  const manual = en ? BREAKS[lang]?.[en] : undefined;
  if (manual) { const [a, b] = manual.split('|') as [string, string]; return [`${a}-`, b]; }
  if (name.length <= SHORT) return [name];
  const parts = name.split(/(?<=-)|\s+/).filter(Boolean); // дефис остаётся в конце первой строки
  if (parts.length < 2) return [name];
  let best: string[] = [name], bestW = Infinity;
  for (let i = 1; i < parts.length; i++) {
    const a = parts.slice(0, i).join(parts[i - 1]!.endsWith('-') ? '' : ' ').trim();
    const b = parts.slice(i).join(' ').trim();
    const w = Math.max(a.length, b.length);
    if (w < bestW) { bestW = w; best = [a, b]; }
  }
  return best;
}

export type LabelBox = { key: string; x: number; y: number; w: number; h: number };

/** Подписи в порядке важности: если подпись пересекает уже поставленную (более важную), она скрывается.
 *  x, y — центр подписи в экранных пикселях, w, h — размер. Возвращает ключи скрытых. */
export function hiddenLabels(boxes: LabelBox[], gap = 6): Set<string> {
  const placed: LabelBox[] = [];
  const hidden = new Set<string>();
  for (const b of boxes) {
    const hit = placed.some((p) => Math.abs(p.x - b.x) < (p.w + b.w) / 2 + gap && Math.abs(p.y - b.y) < (p.h + b.h) / 2 + gap);
    if (hit) hidden.add(b.key); else placed.push(b);
  }
  return hidden;
}
