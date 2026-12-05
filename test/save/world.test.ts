import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { SANDBOX_WORLD } from '../paths';
import { buildBytes, openBytes } from '../../src/core/save/core';
import { bodyOf } from '../../src/core/save/model-access';
import { saveWorld, worldChanged, worldPathFor } from '../../src/core/save/world';
import { openWorld } from '../open-save';

const bytes = new Uint8Array(readFileSync(SANDBOX_WORLD));
const fixture = new Uint8Array(readFileSync(new URL('../fixtures/preview-world.ksd', import.meta.url)));
const same = (a: Uint8Array, b: Uint8Array) => Buffer.from(a).equals(Buffer.from(b));


describe('мир', () => {
  it('путь мира того же слота', () => {
    expect(worldPathFor('C:\\x\\remote\\character0.ksd')).toBe('C:\\x\\remote\\world0.ksd');
    expect(worldPathFor('a/b/character12.ksd')).toBe('a/b/world12.ksd');
    expect(worldPathFor('a/b/global.ksd')).toBeNull();
  });
  it('открывается: имя и знания читаются, сборка без правок = исходник', async () => {
    for (const b of [bytes, fixture]) {
      const w = await openWorld('w.ksd', b);
      expect(w.readOnly).toBeNull();
      expect(w.knowledge.entries.length).toBeGreaterThan(100);
      expect(w.name).not.toBe('?');
      expect(worldChanged(w)).toBe(false);
      expect(same(buildBytes(b, saveWorld(w)), b)).toBe(true);
    }
  });
  it('правка знаний: пересобирается только world_knowledge, остальные блоки — те же байты', async () => {
    const w = await openWorld('w.ksd', bytes);
    const knowledge = { ...w.knowledge, entries: [...w.knowledge.entries, { id: 123456789, value: 1 }] };
    const edited = { ...w, knowledge };
    expect(worldChanged(edited)).toBe(true);
    const out = buildBytes(bytes, saveWorld(edited));
    const back = (await openBytes(out)).model!;
    expect(bodyOf(back, 'world_knowledge', 'knowledge')!.entries.at(-1)).toEqual({ key: 123456789, value: 1 });
    const orig = (await openBytes(bytes)).model!;
    back.blocks.forEach((b, i) => {
      if (b.name !== 'world_knowledge') expect(b.raw === orig.blocks[i].raw, b.name).toBe(true);
    });
    // перечитанный файл открывается без замечаний
    expect((await openWorld('w.ksd', out)).readOnly).toBeNull();
  });
});
