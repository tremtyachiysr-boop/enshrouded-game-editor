// Цепочки правок → запись через настоящее ядро (WASM ens-save), как App.doSave: модели персонажа и мира,
// buildBytes, Пламя мира правкой байт, затем действие saved с моделями перечитанных файлов.
// Повод — 1.5.6: отказ «порядок существующих записей менять нельзя» (Пламя «−» → «+», 30.12) и находки
// проверки цепочек 30.12 («Забыть» → «Открыть», запись → Ctrl+Z → запись, ячейка с количеством 0, туман).
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { buildBytes, openBytes, worldApplyBytes } from '../../src/core/save/core';
import { saveCharacter, CHARACTER_PAYLOADS } from '../../src/core/save/document';
import { saveWorld } from '../../src/core/save/world';
import { knowledgeValue, sameKnowledge } from '../../src/core/save/knowledge-view';
import { bodyOf } from '../../src/core/save/model-access';
import { snapshotOf, reducer, initialState, canSave, type Action, type EditorState } from '../../src/ui/state/document-store';
import { worldFlameDirty, worldKnowledgeDirty, describeChanges } from '../../src/ui/shell/save-diff';
import { flameLevelOf, maxFlameLevel } from '../../src/core/rules/character-stats';
import { planGrant } from '../../src/core/rules/skill-points';
import { recipeData } from '../../src/core/rules/recipes';
import type { SaveSlot } from '../../src/platform/types';
import { openCharacter, openWorld } from '../open-save';
import { PROJECT_ROOT, SANDBOX_DIR } from '../paths';

const cat = loadCatalog();
const slot: SaveSlot = { path: 'character0.ksd', source: 'manual', slot: 0, name: 'T', level: 1, modified: 0 };

// Сейвы текущей сборки игры (27410447): песочница после патча, слот пользователя на 30.12, чужой сейв (issue #1)
const SETS: [string, string][] = [
  ['песочница 27410447', join(SANDBOX_DIR, 'patch27410447-2026-12-15')],
  ['слот пользователя 30.12', join(SANDBOX_DIR, 'user-2026-12-30')],
  ['чужой сейв (issue #1)', join(PROJECT_ROOT, 'сейвы-копии', 'чужие', 'issue1-Proxy1Nick', 'files', 'remote')],
  // 1.5.6 Н1а/Н1б: подделки ревьюера с повторами ключей знаний (как мог бы оставить мод), у персонажа и у мира
  ...['dup-value2', 'dup-2and1', 'dup-all-mixed', 'dup-three', 'dup-before', 'world-dup', 'both-dup']
    .map((n): [string, string] => [`повторы ключей: ${n}`, join(SANDBOX_DIR, 'dups-1.5.6', n)]),
];

/** Файлы «на диске» в ходе цепочки. */
type Disk = { char: Uint8Array; world: Uint8Array };
type Run = { st: EditorState; disk: Disk };

const run = (s: EditorState, ...as: Action[]) => as.reduce((st, a) => reducer(st, a, cat), s);
const allRecipes = () => recipeData.recipes.map((r) => r.id);

/** Как App.doSave: обе модели до записи, затем пара; результат — saved с разобранными моделями записанных файлов. */
async function save({ st, disk }: Run): Promise<Run> {
  const doc = st.doc!;
  const base = st.baseline!;
  const cur = snapshotOf(doc);
  const knowledge = doc.world && worldKnowledgeDirty(base, cur) ? doc.world : null;
  const flame = doc.world && doc.world.flame !== null && worldFlameDirty(base, cur) ? [{ kind: 'flameLevel', level: doc.world.flame }] : [];
  const worldModel = knowledge ? saveWorld(knowledge) : null;
  const model = saveCharacter(doc, cat);
  const charOut = buildBytes(disk.char, model);
  let worldOut: Uint8Array | null = null;
  if (knowledge || flame.length) {
    worldOut = worldModel ? buildBytes(disk.world, worldModel) : disk.world;
    if (flame.length) worldOut = await worldApplyBytes(worldOut, flame);
  }
  const co = await openBytes(charOut, { payloads: CHARACTER_PAYLOADS });
  const wo = worldOut ? await openBytes(worldOut) : null;
  const next = reducer(st, {
    type: 'saved', from: doc,
    result: { model: co.model!, sha256: co.sha256, world: wo ? { model: wo.model!, sha256: wo.sha256 } : undefined },
  }, cat);
  return { st: next, disk: { char: charOut, world: worldOut ?? disk.world } };
}

/** Записанный персонаж, открытый заново. */
async function reopen(disk: Disk) {
  const doc = await openCharacter(disk.char, cat);
  doc.world = await openWorld('world0.ksd', disk.world);
  return doc;
}

for (const [name, dir] of SETS) {
  const ok = existsSync(join(dir, 'character0.ksd')) && existsSync(join(dir, 'world0.ksd'));
  describe.skipIf(!ok)(`цепочки знаний → запись: ${name}`, () => {
    const fresh = async (): Promise<Run> => {
      const char = new Uint8Array(readFileSync(join(dir, 'character0.ksd')));
      const world = new Uint8Array(readFileSync(join(dir, 'world0.ksd')));
      const doc = await openCharacter(char, cat);
      doc.world = await openWorld('world0.ksd', world);
      return { st: reducer(initialState, { type: 'loaded', doc, slot }, cat), disk: { char, world } };
    };
    const flameOf = (r: Run) => flameLevelOf(r.st.doc!.knowledge, cat);

    it('Пламя ниже → обратно: «изменено» снято, запись проходит', async () => {
      const r = await fresh();
      const lvl = flameOf(r);
      const low = Math.max(1, lvl - 3);
      if (low === lvl) return;
      const st = run(r.st, { type: 'flameLevel', level: low }, { type: 'flameLevel', level: lvl });
      expect(st.dirty).toBe(false);
      // и с правкой рядом: персонаж записывается с прежними ступенями на их местах
      const s2 = run(st, { type: 'level', level: Math.min(50, st.doc!.character.level + 1) });
      const out = await save({ ...r, st: s2 });
      expect(flameLevelOf((await reopen(out.disk)).knowledge, cat)).toBe(lvl);
    });

    it('Пламя: максимум → 1 → максимум → запись', async () => {
      const r = await fresh();
      const top = maxFlameLevel(cat);
      let st = run(r.st, { type: 'flameLevel', level: top });
      st = run(st, { type: 'flameLevel', level: 1 }, { type: 'flameLevel', level: top });
      if (!st.dirty) return; // уже максимум в файле
      const out = await save({ ...r, st });
      const back = await reopen(out.disk);
      expect(flameLevelOf(back.knowledge, cat)).toBe(top);
      expect(back.world!.flame).toBe(top);
    });

    it('источник очков выкл → вкл: прежнее значение, «изменено» снято, запись проходит', async () => {
      const r = await fresh();
      const found = cat.knowledge.skillPointFlags.filter((f) => knowledgeValue(r.st.doc!.knowledge, f.id) !== 0).slice(0, 6);
      for (const f of found) {
        const was = knowledgeValue(r.st.doc!.knowledge, f.id);
        const st = run(r.st, { type: 'source', id: f.id, on: false }, { type: 'source', id: f.id, on: true });
        if (st.lastRefusal) continue;
        expect(knowledgeValue(st.doc!.knowledge, f.id)).toBe(was);
        expect(st.dirty).toBe(false);
      }
      // выкл → вкл одного и ещё правка: запись
      const f = found[0];
      if (!f) return;
      const st = run(r.st, { type: 'source', id: f.id, on: false }, { type: 'source', id: f.id, on: true }, { type: 'flameLevel', level: flameOf(r) === 1 ? 2 : 1 });
      await save({ ...r, st });
    });

    it('«все Корни» вкл → один выкл → «все Корни» выкл → запись', async () => {
      const r = await fresh();
      let st = run(r.st, { type: 'sourcesAll', which: 'root', on: true });
      const root = cat.knowledge.skillPointFlags.find((f) => f.kind === 'root')!;
      st = run(st, { type: 'source', id: root.id, on: false }, { type: 'sourcesAll', which: 'root', on: false });
      st = run(st, { type: 'sourcesAll', which: 'root', on: true }, { type: 'source', id: root.id, on: false });
      if (!st.dirty) return;
      await save({ ...r, st });
    });

    it('«Забыть все рецепты» → «Открыть рецепты» → запись (персонаж и мир)', async () => {
      const r = await fresh();
      const st = run(r.st, { type: 'recipesForget' }, { type: 'recipesUnlock', ids: allRecipes() });
      if (!st.dirty) return;
      const out = await save({ ...r, st });
      expect(out.st.dirty).toBe(false);
    });

    it('отмена посреди цепочки → запись', async () => {
      const r = await fresh();
      const lvl = flameOf(r);
      const st = run(r.st, { type: 'recipesForget' }, { type: 'flameLevel', level: lvl > 1 ? lvl - 1 : 2 },
        { type: 'recipesUnlock', ids: allRecipes() }, { type: 'undo' }, { type: 'flameLevel', level: lvl });
      if (!st.dirty) return;
      await save({ ...r, st });
    });

    it('запись после неудачной записи', async () => {
      const r = await fresh();
      const lvl = flameOf(r);
      const st = run(r.st, { type: 'flameLevel', level: lvl > 1 ? lvl - 1 : 2 });
      // файл персонажа подменён файлом мира — сборка отказывает, состояние не меняется
      await expect(save({ st, disk: { char: r.disk.world, world: r.disk.world } })).rejects.toThrow();
      await save({ ...r, st });
    });

    it.each([
      ['Пламя ниже', (s: EditorState): Action[] => [{ type: 'flameLevel', level: Math.max(1, flameLevelOf(s.doc!.knowledge, cat) - 2) }]],
      ['«Забыть все рецепты»', (): Action[] => [{ type: 'recipesForget' }]],
      ['«Открыть рецепты» → «Забыть»', (): Action[] => [{ type: 'recipesUnlock', ids: allRecipes() }, { type: 'recipesForget' }]],
      ['источник очков выкл', (s: EditorState): Action[] => {
        const f = cat.knowledge.skillPointFlags.find((x) => knowledgeValue(s.doc!.knowledge, x.id) !== 0);
        return f ? [{ type: 'source', id: f.id, on: false }] : [];
      }],
    ])('%s → запись → Ctrl+Z → запись', async (_n, acts) => {
      let r = await fresh();
      const st = run(r.st, ...acts(r.st));
      if (!st.dirty || st.lastRefusal) return;
      r = await save({ ...r, st });
      r = { ...r, st: run(r.st, { type: 'undo' }) };
      expect(r.st.dirty).toBe(true);
      r = await save(r);
      expect(r.st.dirty).toBe(false);
    });

    it('предмет в ячейку с записью «количество 0» → запись → Ctrl+Z → запись', async () => {
      let r = await fresh();
      const c = r.st.doc!.character;
      const zero = c.main.find((e) => e.count === 0) ? ['main', c.main.find((e) => e.count === 0)!] as const
        : c.extra.find((e) => e.count === 0) ? ['extra', c.extra.find((e) => e.count === 0)!] as const : null;
      if (!zero) return;
      const itemId = [...cat.items.values()].find((d) => d.maxStack > 1)!.id;
      const st = run(r.st, { type: 'itemAdd', key: `${zero[0]}:${zero[1].slot}`, itemId, count: 1 });
      expect(st.dirty).toBe(true);
      r = await save({ ...r, st });
      r = { ...r, st: run(r.st, { type: 'undo' }) };
      r = await save(r);
      expect(r.st.dirty).toBe(false);
    });

    it('«Открыть всю карту» → запись → Ctrl+Z: правки нет', async () => {
      let r = await fresh();
      const st = run(r.st, { type: 'fogOpenAll' });
      if (!st.dirty) return; // тумана нет или он уже открыт
      r = await save({ ...r, st });
      const back = run(r.st, { type: 'undo' });
      expect(back.dirty).toBe(false);
      expect(canSave(back, cat).ok).toBe(false);
    });

    it('окно «Сохранить» называет уровень Пламени', async () => {
      const r = await fresh();
      const lvl = flameOf(r);
      const to = lvl < maxFlameLevel(cat) ? lvl + 1 : lvl - 1;
      const st = run(r.st, { type: 'flameLevel', level: to });
      const from = r.st.doc!.world?.flame ?? lvl;
      expect(describeChanges(st.baseline!, snapshotOf(st.doc!), cat, 'ru', 'world0.ksd').items)
        .toContain(`Уровень Пламени: ${from} → ${to}`);
      expect(describeChanges(st.baseline!, snapshotOf(st.doc!), cat, 'en').items).toContain(`Flame level: ${from} → ${to}`);
    });

    it('другой мир при правках персонажа: правки, история и «изменено» остаются, окно называет источники', async () => {
      const r = await fresh();
      const plan = planGrant(r.st.doc!.knowledge, 3, cat);
      if (!plan.ids.length) return;
      let st = run(r.st, { type: 'grant', ids: plan.ids });
      const other = await openWorld('world1.ksd', r.disk.world);
      st = reducer(st, { type: 'worldAttached', world: other }, cat);
      expect(st.dirty).toBe(true);
      expect(st.history.length).toBe(1);
      expect(st.doc!.world!.path).toBe('world1.ksd');
      const diff = describeChanges(st.baseline!, snapshotOf(st.doc!), cat, 'ru');
      expect(diff.hasFlagChanges).toBe(true);
      // знания нового мира не тронуты: в запись мир не идёт
      expect(worldKnowledgeDirty(st.baseline!, snapshotOf(st.doc!))).toBe(false);
      // отмена возвращает к файлу: правок нет
      expect(run(st, { type: 'undo' }).dirty).toBe(false);
      const out = await save({ ...r, st });
      const kn = bodyOf((await openBytes(out.disk.char)).model!, 'player_knowledge', 'knowledge')!;
      expect(plan.ids.every((id) => kn.entries.some((e) => e.key === id))).toBe(true);
    });
  });
}

// 1.5.6 Н1 (атака ревьюера на c19686a): ключ знаний повторяется в файле (как мог бы оставить мод). Ядро требует,
// чтобы у ключа, который остаётся, были все прежние копии: возврат ключа (Пламя «+», источник вкл, «Открыть рецепты»,
// «все Корни» выкл) ставит столько копий, сколько было в файле. Подделка ревьюера: у каждой записи со значением 2
// есть вторая копия в конце.
const DUP = join(SANDBOX_DIR, 'dups-1.5.6', 'dup-value2', 'character0.ksd');
describe.skipIf(!existsSync(DUP))('повтор ключа знаний в файле (подделка «мод») → запись', () => {
  const bytes = () => new Uint8Array(readFileSync(DUP));
  const start = async () => reducer(initialState, { type: 'loaded', doc: await openCharacter(bytes(), cat), slot }, cat);
  const copies = (k: { entries: { id: number }[] }, id: number) => k.entries.filter((e) => e.id === id).length;
  /** Запись ядром (не должна отказать; без правок «Сохранить» закрыта — тогда ядро проверяет то же самое);
   *  каждый ключ файла, оставшийся в записи, — тем же числом копий. */
  const writes = async (st: EditorState) => {
    expect(canSave(st, cat).ok || !st.dirty).toBe(true);
    const out = buildBytes(bytes(), saveCharacter(st.doc!, cat));
    const file = (await openCharacter(bytes(), cat)).knowledge, now = (await openCharacter(out, cat)).knowledge;
    for (const id of new Set(file.entries.map((e) => e.id))) {
      if (copies(now, id)) expect(copies(now, id), `ключ ${id}`).toBe(copies(file, id));
    }
    return now;
  };

  it('в подделке есть повторы ступеней Пламени', async () => {
    const st = await start();
    expect(cat.stats.flameFlags.some((id) => copies(st.doc!.knowledge, id) > 1)).toBe(true);
  });

  it('Пламя −1 → +1 и 1 → максимум: запись без отказа, ступени — всеми копиями', async () => {
    const st0 = await start();
    const lvl = flameLevelOf(st0.doc!.knowledge, cat);
    const down = Math.max(1, lvl - 1);
    for (const chain of [[down, lvl], [1, maxFlameLevel(cat)]]) {
      const st = run(st0, ...chain.map((level) => ({ type: 'flameLevel', level }) as Action));
      const now = await writes(st);
      expect(flameLevelOf(now, cat)).toBe(chain[1]);
      if (chain[1] === lvl) expect(st.dirty).toBe(false); // вернулись к файлу: правок нет
    }
  });

  it('источник с повтором: выкл → вкл и выкл → «все» выкл (как в файле) — запись без отказа', async () => {
    const st0 = await start();
    const k = st0.doc!.knowledge;
    const src = cat.knowledge.skillPointFlags.find((f) => copies(k, f.id) > 1 && knowledgeValue(k, f.id) !== 0);
    if (!src) return;
    const off = run(st0, { type: 'source', id: src.id, on: false });
    if (off === st0 || off.lastRefusal) return; // очков не хватит — источник не снять
    expect(copies(off.doc!.knowledge, src.id)).toBe(0);
    const back = run(off, { type: 'source', id: src.id, on: true });
    expect(copies(back.doc!.knowledge, src.id)).toBe(copies(k, src.id));
    expect(back.dirty).toBe(false);
    await writes(back);
    const all = run(off, { type: 'sourcesAll', which: src.kind, on: false });
    expect(copies(all.doc!.knowledge, src.id)).toBe(copies(k, src.id));
    await writes(all);
  });

  it('«Забыть рецепты» → «Открыть все»: запись без отказа', async () => {
    const st = run(await start(), { type: 'recipesForget' }, { type: 'recipesUnlock', ids: allRecipes() });
    await writes(st);
  });
});

// 1.5.6 Н2: после выбора другого мира (без вопроса) отмена и повтор не меняют Пламя и знания нового мира;
// правки персонажа отменяются как прежде; ступени Пламени персонажа остаются текущими (в лад с миром).
const USER = join(SANDBOX_DIR, 'user-2026-12-30');
const HAS_WORLDS = ['character0.ksd', 'world0.ksd', 'world1.ksd', 'world2.ksd'].every((f) => existsSync(join(USER, f)));
describe.skipIf(!HAS_WORLDS)('смена мира и история отмены (слот пользователя, три мира)', () => {
  const rd = (f: string) => new Uint8Array(readFileSync(join(USER, f)));
  const start = async (): Promise<Run> => {
    const doc = await openCharacter(rd('character0.ksd'), cat);
    doc.world = await openWorld('world0.ksd', rd('world0.ksd'));
    return { st: reducer(initialState, { type: 'loaded', doc, slot }, cat), disk: { char: rd('character0.ksd'), world: rd('world0.ksd') } };
  };
  const attach = async (r: Run, f: string): Promise<Run> =>
    ({ st: reducer(r.st, { type: 'worldAttached', world: await openWorld(f, rd(f)) }, cat), disk: { char: r.disk.char, world: rd(f) } });
  const steps = (st: EditorState) => flameLevelOf(st.doc!.knowledge, cat);

  it('Пламя ± → назад → другой мир → Ctrl+Z: Пламя нового мира и ступени не меняются, правок нет', async () => {
    const r = await start();
    const L0 = r.st.doc!.world!.flame!;
    const up = L0 < maxFlameLevel(cat) ? L0 + 1 : L0 - 1;
    const r1 = await attach({ ...r, st: run(r.st, { type: 'flameLevel', level: up }, { type: 'flameLevel', level: L0 }) }, 'world1.ksd');
    const F1 = r1.st.doc!.world!.flame;
    expect(F1).not.toBe(up);
    const s = steps(r1.st);
    for (const st of [run(r1.st, { type: 'undo' }), run(r1.st, { type: 'undo' }, { type: 'undo' })]) {
      expect(st.doc!.world!.flame).toBe(F1);
      expect(steps(st)).toBe(s);
      expect(st.dirty).toBe(false);
    }
  });

  it('Пламя → Ctrl+Z → другой мир → Ctrl+Y: Пламя нового мира не меняется', async () => {
    const r = await start();
    const L0 = r.st.doc!.world!.flame!;
    const up = L0 < maxFlameLevel(cat) ? L0 + 1 : L0 - 1;
    const r2 = await attach({ ...r, st: run(r.st, { type: 'flameLevel', level: up }, { type: 'undo' }) }, 'world2.ksd');
    const st = run(r2.st, { type: 'redo' });
    expect(st.doc!.world!.flame).toBe(r2.st.doc!.world!.flame);
    expect(steps(st)).toBe(steps(r2.st));
    expect(st.dirty).toBe(false);
  });

  it('правка персонажа отменяется и после смены мира; рецепты Ctrl+Y — только у персонажа, запись без отказа', async () => {
    const r = await start();
    const lvl = r.st.doc!.character.level;
    const to = lvl > 1 ? lvl - 1 : lvl + 1;
    const r1 = await attach({ ...r, st: run(r.st, { type: 'level', level: to }) }, 'world1.ksd');
    expect(r1.st.dirty).toBe(true);
    const back = run(r1.st, { type: 'undo' });
    expect(back.doc!.character.level).toBe(lvl);
    expect(back.doc!.world!.flame).toBe(r1.st.doc!.world!.flame);
    expect(back.dirty).toBe(false);
    // «Открыть все рецепты» → Ctrl+Z → другой мир → Ctrl+Y
    const r3 = await attach({ ...r, st: run(r.st, { type: 'recipesUnlock', ids: allRecipes() }, { type: 'undo' }) }, 'world1.ksd');
    const w1 = r3.st.doc!.world!.knowledge;
    const st = run(r3.st, { type: 'redo' });
    expect(st.doc!.world!.knowledge).toBe(w1);
    expect(st.dirty).toBe(true);
    expect(worldKnowledgeDirty(st.baseline!, snapshotOf(st.doc!))).toBe(false);
    const out = await save({ ...r3, st });
    expect(out.st.dirty).toBe(false);
  });
});

// 1.5.6 Н1а/Н1б: правило копий при каждой записи персонажа и мира — у ключа либо все копии из текущего файла,
// либо ни одной; ключ, которого в файле нет, — не больше одной записи. Прочие ключи и значения не меняются.
const DUPS = ['dup-2and1', 'dup-all-mixed', 'dup-three', 'dup-value2', 'world-dup', 'both-dup'];
for (const n of DUPS) {
  const dir = join(SANDBOX_DIR, 'dups-1.5.6', n);
  describe.skipIf(!existsSync(join(dir, 'world0.ksd')))(`правило копий ключа: ${n}`, () => {
    const start = async (): Promise<Run> => {
      const char = new Uint8Array(readFileSync(join(dir, 'character0.ksd')));
      const world = new Uint8Array(readFileSync(join(dir, 'world0.ksd')));
      const doc = await openCharacter(char, cat);
      doc.world = await openWorld('world0.ksd', world);
      return { st: reducer(initialState, { type: 'loaded', doc, slot }, cat), disk: { char, world } };
    };
    type K = { entries: { id: number; value: number }[] };
    const count = (k: K) => {
      const m = new Map<number, number>();
      for (const e of k.entries) m.set(e.id, (m.get(e.id) ?? 0) + 1);
      return m;
    };
    /** Записанное против прежнего файла: копий у ключа — все или ни одной, новый ключ — одна запись;
     *  ключи, которых правка не касалась (`touched`), — те же копии с теми же значениями. */
    const rule = (before: K, after: K, touched: Set<number>) => {
      const b = count(before), a = count(after);
      for (const [id, na] of a) expect(na, `ключ ${id}`).toBe(b.get(id) ?? 1);
      for (const id of b.keys()) {
        if (touched.has(id)) continue;
        const vb = before.entries.filter((e) => e.id === id).map((e) => e.value);
        const va = after.entries.filter((e) => e.id === id).map((e) => e.value);
        expect(va, `ключ ${id}`).toEqual(vb);
      }
    };
    const changedIds = (x: K, y: K) => {
      const ids = new Set<number>();
      const key = (k: K, id: number) => k.entries.filter((e) => e.id === id).map((e) => e.value).join(',');
      for (const id of new Set([...x.entries, ...y.entries].map((e) => e.id))) if (key(x, id) !== key(y, id)) ids.add(id);
      return ids;
    };
    const check = async (r: Run, out: Run) => {
      const was = await reopen(r.disk), now = await reopen(out.disk);
      // документ после записи — то же, что в файле: «изменено» и окно «Сохранить» не расходятся с файлом
      expect(sameKnowledge(out.st.doc!.knowledge, now.knowledge)).toBe(true);
      if (now.world) expect(sameKnowledge(out.st.doc!.world!.knowledge, now.world.knowledge)).toBe(true);
      expect(out.st.dirty).toBe(false);
      rule(was.knowledge, now.knowledge, changedIds(was.knowledge, out.st.baseline!.knowledge));
      if (was.world && now.world) rule(was.world.knowledge, now.world.knowledge, changedIds(was.world.knowledge, out.st.baseline!.worldKnowledge!));
    };

    it('Пламя −1 → запись (Н1а), затем Пламя +1 → запись', async () => {
      const r = await start();
      const lvl = flameLevelOf(r.st.doc!.knowledge, cat);
      if (lvl === 1) return;
      const out = await save({ ...r, st: run(r.st, { type: 'flameLevel', level: lvl - 1 }) });
      await check(r, out);
      expect(flameLevelOf((await reopen(out.disk)).knowledge, cat)).toBe(lvl - 1);
      const out2 = await save({ ...out, st: run(out.st, { type: 'flameLevel', level: lvl }) });
      await check(out, out2);
      expect(flameLevelOf((await reopen(out2.disk)).knowledge, cat)).toBe(lvl);
    });

    it('Пламя −1 → запись → Ctrl+Z → запись (Н1б)', async () => {
      const r = await start();
      const lvl = flameLevelOf(r.st.doc!.knowledge, cat);
      if (lvl === 1) return;
      const out = await save({ ...r, st: run(r.st, { type: 'flameLevel', level: lvl - 1 }) });
      const out2 = await save({ ...out, st: run(out.st, { type: 'undo' }) });
      await check(out, out2);
      expect(flameLevelOf((await reopen(out2.disk)).knowledge, cat)).toBe(lvl);
    });

    it('«Забыть рецепты» → запись → Ctrl+Z → запись (Н1б, игрок и мир)', async () => {
      const r = await start();
      const out = await save({ ...r, st: run(r.st, { type: 'recipesForget' }) });
      if (!out.st.history.length) return;
      const out2 = await save({ ...out, st: run(out.st, { type: 'undo' }) });
      await check(out, out2);
    });
  });
}
