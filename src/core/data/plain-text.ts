// Тексты игры размечены тегами (<lorename>…</lorename>, <keyitem>, <craftingstation>, <b> …). В описаниях их
// рисует GameText, а в названиях (ячейка, подсказка, поиск, списки) нужен чистый текст.
const TAG = /<\/?[a-z][a-z0-9_]*(?:\s[^>]*)?>/gi;

/** Текст без тегов разметки игры; undefined — как есть. */
export function plainText(s: string | undefined): string | undefined {
  return s === undefined ? undefined : s.replace(TAG, '');
}
