import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { altarFromBase, altarsOf, BASE_BLOCKS } from '../../src/core/save/bases';
import { openBytes } from '../../src/core/save/core';

/** Начало блока базы: 16 байт id, затем min(x,y,z) и max(x,y,z) области в полуметрах. */
function base(min: [number, number, number], max: [number, number, number], length = 64): Uint8Array {
  const p = new Uint8Array(length);
  const v = new DataView(p.buffer);
  [...min, ...max].forEach((n, i) => { if (16 + i * 4 + 4 <= length) v.setInt32(16 + i * 4, n, true); });
  return p;
}

describe('алтари Пламени из сейва мира', () => {
  it('мир-фикстура: один алтарь там же, где игрок стоял на базе в живой игре (3733 / 843 / 1463)', async () => {
    const bytes = new Uint8Array(readFileSync('test/fixtures/preview-world.ksd'));
    expect(altarsOf(await openBytes(bytes, { payloads: BASE_BLOCKS, model: false }))).toEqual([{ x: 3733.5, y: 842, z: 1462 }]);
  });

  it('центр области строительства — это алтарь', () => {
    expect(altarFromBase(base([7307, 1524, 2764], [7627, 1844, 3084]))).toEqual({ x: 3733.5, y: 842, z: 1462 });
  });

  it('всё сомнительное — не алтарь', () => {
    const bad: [string, Uint8Array][] = [
      ['короткий блок', base([7307, 1524, 2764], [7627, 1844, 3084], 39)],
      ['нули', base([0, 0, 0], [0, 0, 0])],
      ['пустая область', base([100, 100, 100], [100, 420, 420])],
      ['перевёрнутая', base([7627, 1844, 3084], [7307, 1524, 2764])],
      ['слишком большая', base([0, 0, 0], [20000, 320, 20000])],
      ['стороны по горизонтали разные', base([7307, 1524, 2764], [7627, 1844, 3400])],
      ['за краем карты', base([40000, 1524, 2764], [40320, 1844, 3084])],
      ['высота неправдоподобна', base([7307, 90000, 2764], [7627, 90320, 3084])],
    ];
    for (const [name, p] of bad) expect(altarFromBase(p), name).toBeNull();
  });
});
