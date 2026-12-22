import { describe, expect, it } from 'vitest';
import { hiddenLabels, nameLines } from '../../src/ui/map/region-name';

describe('подписи регионов на карте', () => {
  it('длинное название — две строки по дефису или пробелу, слова целые', () => {
    expect(nameLines('Wogschimmer-Grund', 'de', "Veilwater Basin")).toEqual(['Wogschimmer-', 'Grund']);
    expect(nameLines('Nomad Highlands', 'en', 'Nomad Highlands')).toEqual(['Nomad', 'Highlands']);
    expect(nameLines('Sommets de l\'Albaneve', 'fr', 'Albaneve Summits').join(' ').replace('  ', ' ')).toBe("Sommets de l'Albaneve");
  });
  it('слитное слово делится там, где задано, остальные короткие — в одну строку', () => {
    expect(nameLines('Schwarzmoor', 'de', 'Blackmire')).toEqual(['Schwarz-', 'moor']);
    expect(nameLines('Ödland', 'de', 'Kindlewastes')).toEqual(['Ödland']);
    expect(nameLines('ブラックマイア', 'ja', 'Blackmire')).toEqual(['ブラックマイア']);
  });
  it('при наложении прячется менее важная подпись, остальные остаются', () => {
    const hidden = hiddenLabels([
      { key: 'a', x: 100, y: 100, w: 120, h: 40 },
      { key: 'b', x: 150, y: 110, w: 120, h: 40 },
      { key: 'c', x: 600, y: 100, w: 120, h: 40 },
    ]);
    expect([...hidden]).toEqual(['b']);
  });
});

describe('скрытая подпись региона остаётся скрытой на любом масштабе', () => {
  it('правило is-hidden идёт после правила масштаба и не слабее него', async () => {
    const { readFileSync } = await import('node:fs');
    const css = readFileSync('src/ui/map/map.css', 'utf8');
    const zoom = css.indexOf("[data-zoom='near']") >= 0 ? css.indexOf("[data-zoom='near']") : css.indexOf('[data-zoom="near"]');
    const hidden = css.indexOf('.map-view .map-region.is-hidden');
    expect(zoom).toBeGreaterThan(-1);
    expect(hidden).toBeGreaterThan(zoom);
  });
});
