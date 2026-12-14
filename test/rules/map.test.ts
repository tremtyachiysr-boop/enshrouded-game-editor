import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { SANDBOX_WORLD } from '../paths';
import { loadCatalog } from '../../src/core/data/catalog';
import { fogOpen, fogShare, isStateless, mapData, mapStates, pointSeen } from '../../src/core/rules/map';
import { openCharacter, openWorld } from '../open-save';

const cat = loadCatalog();
const charBytes = new Uint8Array(readFileSync(new URL('../fixtures/preview-character.ksd', import.meta.url)));

describe('карта: данные', () => {
  it('точки в пределах мира, у каждой известная группа; регионов 8 (7 + Черная трясина)', () => {
    const groups = new Set(mapData.groups.map((g) => g.id));
    for (const p of mapData.points) {
      expect(groups.has(p.g)).toBe(true);
      expect(p.x).toBeGreaterThan(0);
      expect(p.x).toBeLessThan(mapData.size);
      expect(p.z).toBeGreaterThan(0);
      expect(p.z).toBeLessThan(mapData.size);
    }
    expect(mapData.regions.map((r) => r.ru)).toContain('Нагорья кочевников');
    expect(mapData.regions).toHaveLength(8);
  });

  it('все 78 Корней/Колодцев с флагом, флаги совпадают с каталогом очков навыка', () => {
    const sp = mapData.points.filter((p) => p.g === 'root' || p.g === 'well');
    expect(sp).toHaveLength(78);
    const flags = new Set(cat.knowledge.skillPointFlags.map((f) => f.id));
    for (const p of sp) expect(flags.has(p.done!.id)).toBe(true);
  });

  it('у 286 меток есть флаг «открыто игроком» (visibleStateQuery), у Корней и Колодцев его нет', () => {
    const withVis = mapData.points.filter((p) => p.vis);
    expect(withVis).toHaveLength(286);
    expect(withVis.every((p) => p.vis!.id > 0)).toBe(true);
    expect(withVis.some((p) => p.g === 'root' || p.g === 'well')).toBe(false);
  });

  it('места предметов и боссы: 31 легендарный, 33 эпических, 32 босса; у всех имя, ни флагов, ни состояния', () => {
    const byG = (g: string) => mapData.points.filter((p) => p.g === g);
    expect(byG('legendary')).toHaveLength(31);
    expect(byG('epic')).toHaveLength(33);
    expect(byG('boss')).toHaveLength(32);
    for (const g of ['legendary', 'epic', 'boss']) {
      const def = mapData.groups.find((x) => x.id === g)!;
      expect(def.stateless).toBe(true);
      expect(def.tint).toBeTruthy();
      for (const p of byG(g)) {
        expect(p.ru && p.en).toBeTruthy();
        expect(p.done ?? p.vis).toBeUndefined();
        expect(isStateless(p)).toBe(true);
      }
    }
    // имена предметов — из каталога, а не служебные
    expect(byG('legendary').map((p) => p.ru)).toContain('Призрачный планер');
    expect(byG('boss').map((p) => p.ru)).toContain('Юный дракон павших');
    // фазы одного боя (Воргот) — одна метка
    expect(byG('boss').filter((p) => p.ru!.startsWith('Воргот'))).toHaveLength(1);
    // новые точки — в конце списка: номера прежних меток (ключи быстрого перемещения) не сдвинулись
    const first = mapData.points.findIndex((p) => isStateless(p));
    expect(mapData.points.slice(first).every((p) => isStateless(p))).toBe(true);
  });

  it('у каждой группы есть подпись (строка игры или своя)', () => {
    for (const g of mapData.groups) expect(Boolean(g.name?.ru) || Boolean(g.i18n)).toBe(true);
  });
});

describe('карта: состояние по сейву', () => {
  it('песочница: 4 Корня и 3 Колодца пройдены, все в открытом тумане; открыто ~4.4%', async () => {
    const doc = await openCharacter(charBytes, cat);
    const world = await openWorld('w', new Uint8Array(readFileSync(SANDBOX_WORLD)));
    expect(doc.fog).not.toBeNull();
    expect(doc.fog!.length).toBe(1280 * 1280);
    expect(doc.readOnly).toBeNull(); // распаковка тумана не мешает пересборке
    const { states, stats } = mapStates({ player: doc.knowledge, world: world.knowledge, fog: doc.fog });
    expect(stats.get('root')!.done).toBe(4);
    expect(stats.get('well')!.done).toBe(3);
    mapData.points.forEach((p, i) => {
      if (states[i] === 'done' && (p.g === 'root' || p.g === 'well')) expect(fogOpen(doc.fog!, p.x, p.z)).toBe(true);
    });
    expect(fogShare(doc.fog!)).toBeCloseTo(0.044, 2);
    const hidden = states.filter((s) => s === 'hidden').length;
    expect(hidden).toBeGreaterThan(mapData.points.length / 2);
  });

  it('«найдено» по флагу открытия: флаг стоит — найдено, нет — не найдено, даже если туман рядом открыт', async () => {
    const doc = await openCharacter(charBytes, cat);
    const world = await openWorld('w', new Uint8Array(readFileSync(SANDBOX_WORLD)));
    const save = { player: doc.knowledge, world: world.knowledge, fog: doc.fog };
    const { states } = mapStates(save);
    let seen = 0, unseen = 0;
    mapData.points.forEach((p, i) => {
      if (!p.vis) return;
      if (pointSeen(p, save)) { seen++; expect(states[i]).not.toBe('hidden'); } else { unseen++; if (!p.done || states[i] !== 'done') expect(states[i]).toBe('hidden'); }
    });
    expect(seen).toBeGreaterThan(0);
    expect(unseen).toBeGreaterThan(seen);
    // сверка: у найденных по флагу туман под точкой открыт (проверено на песочнице 02.12: 33 из 33)
    mapData.points.forEach((p) => { if (p.vis && pointSeen(p, save)) expect(fogOpen(doc.fog!, p.x, p.z)).toBe(true); });
  });

  it('места предметов и боссы не входят в «найдено»: всегда как есть, даже в закрытом тумане', async () => {
    const doc = await openCharacter(charBytes, cat);
    const { states, stats } = mapStates({ player: doc.knowledge, world: null, fog: doc.fog });
    mapData.points.forEach((p, i) => { if (isStateless(p)) expect(states[i]).toBe('found'); });
    expect(mapData.points.some((p) => isStateless(p) && !fogOpen(doc.fog!, p.x, p.z))).toBe(true);
    expect(stats.get('boss')!.completable).toBe(0);
  });

  it('без сейва — все точки «открыты», ничего не пройдено', () => {
    const { states } = mapStates(null);
    expect(states.every((s) => s === 'found')).toBe(true);
  });
});
