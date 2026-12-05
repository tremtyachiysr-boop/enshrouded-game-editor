import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { SANDBOX_WORLD } from '../paths';
import { loadCatalog } from '../../src/core/data/catalog';
import { flameLevelOf } from '../../src/core/rules/character-stats';
import { recipeData, recipeStates, unlockRecipes } from '../../src/core/rules/recipes';
import type { KnowledgeBlock } from '../../src/core/save/knowledge-view';
import { openCharacter, openWorld } from '../open-save';

const cat = loadCatalog();
const charBytes = new Uint8Array(readFileSync(new URL('../fixtures/preview-character.ksd', import.meta.url)));
const none = (): KnowledgeBlock => ({ version: 0, entries: [] });

async function load() {
  const doc = await openCharacter(charBytes, cat);
  const world = await openWorld('w', new Uint8Array(readFileSync(SANDBOX_WORLD)));
  return { doc, world };
}
const count = (m: Map<number, string>, s: string) => [...m.values()].filter((v) => v === s).length;

describe('рецепты: состояние и открытие', () => {
  it('«Открыть все»: флаги — в игрока и мир, повторно ничего не меняет; закрытых не остаётся', async () => {
    const { doc, world } = await load();
    const env = { flame: flameLevelOf(doc.knowledge, cat), playerLevel: doc.character.level };
    const before = recipeStates(doc.knowledge, world.knowledge, env);
    expect(count(before, 'closed')).toBeGreaterThan(0);
    const r = unlockRecipes(recipeData.recipes, doc.knowledge, world.knowledge);
    expect(r.playerChanged).toBeGreaterThan(0);
    expect(r.worldChanged).toBeGreaterThan(0);
    expect(r.missingWorld).toBe(0);
    expect(count(recipeStates(r.player, r.world, env), 'closed')).toBe(0);
    // старые записи на своих местах, значения только дополнены битами
    const pm = new Map(r.player.entries.map((e) => [e.id, e.value]));
    for (const e of doc.knowledge.entries) expect(((pm.get(e.id) ?? 0) & e.value) >>> 0).toBe(e.value >>> 0);
    expect(r.player.entries.slice(0, doc.knowledge.entries.length).map((e) => e.id)).toEqual(doc.knowledge.entries.map((e) => e.id));
    // флаг — туда, где он определён в игре
    const wm = new Map(r.world!.entries.map((e) => [e.id, e.value]));
    for (const [id, mask, where] of recipeData.flags) {
      if (where & 1) expect(((pm.get(id) ?? 0) & mask) >>> 0).toBe(mask);
      if (where & 2) expect(((wm.get(id) ?? 0) & mask) >>> 0).toBe(mask);
      if (!(where & 1)) expect(pm.has(id) && !doc.knowledge.entries.some((e) => e.id === id)).toBe(false);
    }
    const again = unlockRecipes(recipeData.recipes, r.player, r.world);
    expect([again.playerChanged, again.worldChanged]).toEqual([0, 0]);
    expect(again.player).toBe(r.player);
  });
  it('без мира: флаги, которые есть только в мире, не пишутся и считаются', () => {
    const r = unlockRecipes(recipeData.recipes, none(), null);
    expect(r.world).toBeNull();
    expect(r.missingWorld).toBe(recipeData.flags.filter((f) => f[2] === 2).length);
  });
  it('уровень Пламени: ступень заклинания — flame / open / past', () => {
    const r = recipeData.recipes.find((x) => x.name === 'Ammo_Spell_T1_ManaLeechBeam_Channel_Eternal')!;
    const full = unlockRecipes([r], none(), none());
    const st = (flame: number) => recipeStates(full.player, full.world, { flame, playerLevel: 50 }).get(r.id);
    expect([st(1), st(2), st(3)]).toEqual(['flame', 'open', 'past']);
    expect(recipeStates(none(), null, { flame: 2, playerLevel: 50 }).get(r.id)).toBe('closed');
  });
  it('рецепт, который игра уже видела (id рецепта в знаниях игрока), — открыт', () => {
    const r = recipeData.recipes.find((x) => x.flags.length && !x.flame && !x.flameMax)!;
    const seen = { version: 0, entries: [{ id: r.id, value: 1 }] };
    expect(recipeStates(seen, null, { flame: 1, playerLevel: 1 }).get(r.id)).toBe('open');
  });
});
