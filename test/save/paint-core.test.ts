// Ядро (то же, что пишет сейв в программе) принимает только краску из красок игры: интерфейс даёт выбрать
// только палитру, но запись проверяется и в ядре (замечание ревью 1.1).
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { buildBytes, openBytes } from '../../src/core/save/core';
import type { SaveModel } from '../../src/core/save/model.gen';
import { errorText } from '../../src/i18n/errors';

const bytes = new Uint8Array(readFileSync('test/fixtures/preview-character.ksd'));

/** Первая известная вещь экипировки получает краску `color`. */
function painted(model: SaveModel, color: number): SaveModel {
  const m = structuredClone(model);
  for (const b of m.blocks) {
    if (b.body.kind !== 'character') continue;
    const it = b.body.equipment.find((e) => e.kind === 'known');
    if (!it || it.kind !== 'known') break;
    it.color = color;
    return m;
  }
  throw new Error('нет персонажа');
}

describe('краска: проверка в ядре', () => {
  it('краска игры пишется, значение не из красок игры — отказ с понятным текстом', async () => {
    const cat = loadCatalog();
    const paint = [...cat.items.values()].find((x) => x.category === 'ColorPalette')!.id;
    const model = (await openBytes(bytes)).model!;
    const ok = buildBytes(bytes, painted(model, paint));
    expect(ok.length).toBeGreaterThan(0);
    let err: unknown = null;
    try { buildBytes(bytes, painted(model, 0xdeadbeef)); } catch (e) { err = e; }
    expect(String((err as Error).message)).toMatch(/bad-paint\|/);
    expect(errorText('bad-paint|подробности', 'ru', 'save')).toBe('Такой краски нет среди красок игры, поэтому ничего не записано.');
  });
});
