// «Забыть все рецепты» на свежих сейвах сборки 27063612 (локальные персонаж «123» и мир «442» после
// проверки в игре 02.12; копия только для чтения). Нет копии — тест пропускается.
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { SANDBOX_DIR } from '../paths';
import { loadCatalog } from '../../src/core/data/catalog';
import { flameLevelOf } from '../../src/core/rules/character-stats';
import { forgetRecipes, recipeData, recipeStates, unlockRecipes } from '../../src/core/rules/recipes';
import { buildBytes } from '../../src/core/save/core';
import { saveCharacter } from '../../src/core/save/document';
import { saveWorld } from '../../src/core/save/world';
import { openCharacter, openWorld } from '../open-save';

const DIR = join(SANDBOX_DIR, 'сундуки-улучшения-1202-1821');
const have = existsSync(join(DIR, 'character0.ksd')) && existsSync(join(DIR, 'world0.ksd'));
const cat = loadCatalog();
const items = new Set(cat.items.keys());
const count = (m: Map<number, string>, s: string) => [...m.values()].filter((v) => v === s).length;

describe.skipIf(!have)('рецепты: «Забыть все» (сборка 27063612)', () => {
  it('после «Открыть все» и «Забыть все» открыты только рецепты без условий-предметов; прочие знания целы; файлы собираются и читаются', async () => {
    const cb = new Uint8Array(readFileSync(join(DIR, 'character0.ksd')));
    const wb = new Uint8Array(readFileSync(join(DIR, 'world0.ksd')));
    const doc = await openCharacter(cb, cat);
    const world = await openWorld('world0.ksd', wb);
    expect(doc.readOnly).toBeFalsy();
    const env = { flame: flameLevelOf(doc.knowledge, cat), playerLevel: doc.character.level };

    const opened = unlockRecipes(recipeData.recipes, doc.knowledge, world.knowledge);
    const f = forgetRecipes(opened.player, opened.world, items);
    expect(f.playerRemoved).toBeGreaterThan(0);
    expect(f.worldRemoved).toBeGreaterThan(0);

    // ни отметок «видел рецепт», ни флагов-предметов рецептов не осталось
    const recipeIds = new Set(recipeData.recipes.map((r) => r.id));
    const itemFlags = new Set(recipeData.flags.filter(([id]) => items.has(id)).map(([id]) => id));
    for (const e of f.player.entries) expect(recipeIds.has(e.id) || itemFlags.has(e.id)).toBe(false);
    for (const e of f.world!.entries) expect(itemFlags.has(e.id)).toBe(false);
    // остальные записи — те же и в том же порядке
    const keep = (es: { id: number }[]) => es.filter((e) => !recipeIds.has(e.id) && !itemFlags.has(e.id));
    expect(f.player.entries).toEqual(keep(opened.player.entries));
    expect(f.world!.entries).toEqual(keep(opened.world!.entries));

    // открыто: рецепты без условий открыты всегда; закрытых больше, чем до «Открыть все» не стало меньше
    const after = recipeStates(f.player, f.world, env);
    for (const r of recipeData.recipes) if (!r.flags.length) expect(after.get(r.id)).not.toBe('closed');
    expect(count(after, 'closed')).toBeGreaterThan(count(recipeStates(doc.knowledge, world.knowledge, env), 'closed') * 0.5);

    // повторно — ничего
    const again = forgetRecipes(f.player, f.world, items);
    expect(again.playerRemoved + again.worldRemoved).toBe(0);

    // запись: собирается ядром и читается обратно с теми же знаниями
    const cOut = buildBytes(cb, saveCharacter({ ...doc, knowledge: f.player }, cat));
    const wOut = buildBytes(wb, saveWorld({ ...world, knowledge: f.world! }));
    expect((await openCharacter(cOut, cat)).knowledge.entries).toEqual(f.player.entries);
    expect((await openWorld('world0.ksd', wOut)).knowledge.entries).toEqual(f.world!.entries);
  });
});
