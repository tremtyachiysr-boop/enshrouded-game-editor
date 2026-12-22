import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { SANDBOX_WORLD } from '../paths';
import { buildBytes, openBytes } from '../../src/core/save/core';
import { bodyOf } from '../../src/core/save/model-access';
import { isWorldPath, pickWorld, saveWorld, worldChanged, worldPathFor } from '../../src/core/save/world';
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

describe('pickWorld: мир для персонажа (issue #3)', () => {
  const dir = 'C:\\Steam\\userdata\\1\\1203620\\remote\\';
  const ch = `${dir}character0.ksd`;
  it('мир с тем же номером, если он есть', () => {
    expect(pickWorld(ch, [`${dir}world0.ksd`, `${dir}world1.ksd`])).toBe(`${dir}world0.ksd`);
  });
  it('нет мира с тем же номером — единственный мир в папке', () => {
    expect(pickWorld(ch, [`${dir}world1.ksd`])).toBe(`${dir}world1.ksd`);
  });
  it('несколько миров и ни одного с тем же номером — не угадываем', () => {
    expect(pickWorld(ch, [`${dir}world1.ksd`, `${dir}world2.ksd`])).toBeNull();
  });
  it('выбранный игроком мир — первым, пока файл есть в папке', () => {
    const worlds = [`${dir}world0.ksd`, `${dir}world2.ksd`];
    expect(pickWorld(ch, worlds, `${dir}world2.ksd`)).toBe(`${dir}world2.ksd`);
    expect(pickWorld(ch, worlds, `${dir}world5.ksd`)).toBe(`${dir}world0.ksd`);
    expect(pickWorld(ch, worlds, 'D:\\other\\world2.ksd')).toBe(`${dir}world0.ksd`);
  });
  it('мир из другой папки сейвов (персонаж Steam в локальном мире): выбор игрока берётся, сам не угадывается', () => {
    const local = 'C:\\Users\\u\\Saved Games\\keen games\\Enshrouded\\default\\';
    const worlds = [`${local}world0.ksd`, `${local}world1.ksd`];
    expect(pickWorld(ch, worlds, `${local}world1.ksd`)).toBe(`${local}world1.ksd`);
    expect(pickWorld(ch, worlds)).toBeNull();
    // свой мир с тем же номером — раньше чужих
    expect(pickWorld(ch, [`${dir}world0.ksd`, ...worlds])).toBe(`${dir}world0.ksd`);
    expect(pickWorld(ch, [`${dir}world3.ksd`, ...worlds])).toBe(`${dir}world3.ksd`);
  });
  it('список недоступен — только мир с тем же номером', () => {
    expect(pickWorld(ch, null)).toBe(`${dir}world0.ksd`);
  });
  it('isWorldPath', () => {
    expect([isWorldPath(`${dir}world3.ksd`), isWorldPath(`${dir}World.KSD`), isWorldPath(ch), isWorldPath(`${dir}world1.ksd.bak`)]).toEqual([true, true, false, false]);
  });
});
