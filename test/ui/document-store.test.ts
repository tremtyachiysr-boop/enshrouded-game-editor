import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { beforeAll, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { type CharacterDocument } from '../../src/core/save/document';
import { earnedPoints } from '../../src/core/rules/skill-budget';
import { knowledgeValue } from '../../src/core/save/knowledge-view';
import { budget, canSave, reducer, initialState, type Action, type EditorState } from '../../src/ui/state/document-store';
import type { SaveSlot } from '../../src/platform/types';
import { openCharacter } from '../open-save';
import { applyLoadout, fromSkills, loadoutPoints } from '../../src/core/rules/skill-loadout';

const cat = loadCatalog();
const FIX = join(__dirname, '..', 'fixtures');
const slot: SaveSlot = { path: 'x', source: 'manual', slot: 0, name: 'T', level: 1, modified: 0 };
let doc: CharacterDocument;
let resetDoc: CharacterDocument;

const load = (d: CharacterDocument) => reducer(initialState, { type: 'loaded', doc: d, slot }, cat);
const run = (s: EditorState, ...as: Parameters<typeof reducer>[1][]) => as.reduce((st, a) => reducer(st, a, cat), s);

beforeAll(async () => {
  doc = await openCharacter(new Uint8Array(readFileSync(join(FIX, 'preview-character.ksd'))), cat);
  resetDoc = await openCharacter(new Uint8Array(readFileSync(join(FIX, 'game-reset-37.ksd'))), cat);
});

describe('состояние документа', () => {
  it('loaded: чистое состояние', () => {
    const s = load(doc);
    expect(s.dirty).toBe(false);
    expect(s.session!.skills).toEqual(doc.character.skills);
    expect(s.history).toEqual([]);
  });

  it('worldReloaded: меняется только мир, правок нет; с несохранёнными правками — не применяется', () => {
    const s = load(doc);
    const world = null;
    const r = run(s, { type: 'worldReloaded', world });
    expect(r.doc!.world).toBeNull();
    expect(r.doc!.model).toBe(s.doc!.model);
    expect(r.dirty).toBe(false);
    const edited = run(s, { type: 'skill-', nodeId: 134064960 });
    expect(run(edited, { type: 'worldReloaded', world })).toBe(edited);
  });

  it('skill- по Телосложению, затем skill+ по Духу: позиция 44 заменена', () => {
    const s = run(load(doc), { type: 'skill-', nodeId: 134064960 }, { type: 'skill+', nodeId: 31613866 });
    const expected = doc.character.skills.map((e, i) => (i === 44 ? { id: 31613866, rank: 1 } : e));
    expect(s.doc!.character.skills).toEqual(expected);
    expect(s.session!.skills).toEqual(expected);
    expect(s.dirty).toBe(true);
    expect(s.history).toHaveLength(2);
    expect(s.lastRefusal).toBeNull();
  });

  it('skill+ без очков: состояние не меняется, причина no-points', () => {
    const s0 = load(doc);
    const s = reducer(s0, { type: 'skill+', nodeId: 31613866 }, cat);
    expect(s.lastRefusal).toEqual({ kind: 'skill', nodeId: 31613866, reason: 'no-points' });
    expect(s.doc).toBe(s0.doc);
    expect(s.history).toEqual([]);
    expect(s.dirty).toBe(false);
  });

  it('undo/redo возвращают снимки и перезапускают сессию', () => {
    const s1 = run(load(doc), { type: 'skill-', nodeId: 134064960 });
    const s2 = reducer(s1, { type: 'skill+', nodeId: 31613866 }, cat);
    const u = run(s2, { type: 'undo' }, { type: 'undo' });
    expect(u.doc!.character.skills).toEqual(doc.character.skills);
    expect(u.session!.skills).toEqual(doc.character.skills);
    expect(u.session!.holes).toEqual([]);
    expect(u.future).toHaveLength(2);
    const r = run(u, { type: 'redo' }, { type: 'redo' });
    expect(r.doc!.character.skills).toEqual(s2.doc!.character.skills);
  });

  it('новая правка очищает future', () => {
    const s = run(load(doc), { type: 'skill-', nodeId: 134064960 }, { type: 'undo' }, { type: 'skill-', nodeId: 134064960 });
    expect(s.future).toEqual([]);
  });

  it('refundAll даёт список, равный сбросу игры', () => {
    const s = run(load(doc), { type: 'refundAll' });
    expect(s.doc!.character.skills).toEqual(resetDoc.character.skills);
    expect(s.session!.skills).toEqual(resetDoc.character.skills);
    expect(budget(s, cat).spent).toBe(0);
  });

  it('source off при перерасходе отклоняется', () => {
    const k = doc.knowledge;
    const id = cat.knowledge.skillPointFlags.find((f) => f.points === 3 && knowledgeValue(k, f.id) !== 0)!.id;
    const s0 = load(doc);
    const s = reducer(s0, { type: 'source', id, on: false }, cat);
    expect(s.doc).toBe(s0.doc);
    expect(s.dirty).toBe(false);
    expect(s.lastRefusal).toEqual({ kind: 'source', id, reason: 'would-overspend' });
  });

  it('source on / off обратимо и меняет заработанное', () => {
    const id = cat.knowledge.skillPointFlags.find((f) => knowledgeValue(doc.knowledge, f.id) === 0)!.id;
    const s = run(load(doc), { type: 'source', id, on: true });
    expect(knowledgeValue(s.doc!.knowledge, id)).not.toBe(0);
    expect(budget(s, cat).earned).toBeGreaterThan(budget(load(doc), cat).earned);
    expect(run(s, { type: 'undo' }).doc!.knowledge).toEqual(doc.knowledge);
  });

  it('grant включает флаги разом (одна запись в history)', () => {
    const ids = cat.knowledge.skillPointFlags.filter((f) => knowledgeValue(doc.knowledge, f.id) === 0).slice(0, 2).map((f) => f.id);
    const s = run(load(doc), { type: 'grant', ids });
    expect(s.history).toHaveLength(1);
    for (const id of ids) expect(knowledgeValue(s.doc!.knowledge, id)).not.toBe(0);
  });

  it('level 999 -> 50, xp=0; undo возвращает уровень и xp', () => {
    const s = run(load(doc), { type: 'level', level: 999 });
    expect(s.doc!.character.level).toBe(50);
    expect(s.doc!.character.xp).toBe(0);
    const u = run(s, { type: 'undo' });
    expect(u.doc!.character.level).toBe(doc.character.level);
    expect(u.doc!.character.xp).toBe(doc.character.xp);
  });

  it('level: мусор игнорируется, нижняя граница 1', () => {
    const s0 = load(doc);
    expect(reducer(s0, { type: 'level', level: NaN }, cat)).toBe(s0);
    expect(run(s0, { type: 'level', level: -5 }).doc!.character.level).toBe(1);
  });

  it('level вниз: перерасход виден в issues, resetToLegal лечит', () => {
    const s = run(load(doc), { type: 'level', level: 1 });
    expect(budget(s, cat).issues.length).toBeGreaterThan(0);
    const fixed = run(s, { type: 'resetToLegal' });
    expect(budget(fixed, cat).issues).toEqual([]);
    expect(fixed.session!.skills).toEqual(fixed.doc!.character.skills);
  });

  it('budget согласован с ядром', () => {
    const b = budget(load(doc), cat);
    expect(b.earned).toBe(earnedPoints(doc.character.level, doc.knowledge, cat).total);
    expect(b.free).toBe(b.earned - b.spent);
  });

  it('undo до исходного не dirty; undo после saved dirty', () => {
    const e = run(load(doc), { type: 'skill-', nodeId: 134064960 });
    expect(run(e, { type: 'undo' }).dirty).toBe(false);
    expect(run(e, { type: 'saved' }, { type: 'undo' }).dirty).toBe(true);
    expect(run(e, { type: 'saved' }, { type: 'undo' }, { type: 'redo' }).dirty).toBe(false);
  });

  it('холостые source/grant не пишут history и не делают dirty', () => {
    const on = cat.knowledge.skillPointFlags.find((f) => knowledgeValue(doc.knowledge, f.id) !== 0)!.id;
    const off = cat.knowledge.skillPointFlags.find((f) => !doc.knowledge.entries.some((e) => e.id === f.id))!.id;
    const s0 = load(doc);
    const acts: Action[] = [{ type: 'source', id: on, on: true }, { type: 'source', id: off, on: false }, { type: 'grant', ids: [on] }, { type: 'grant', ids: [] }];
    for (const a of acts) {
      const s = reducer(s0, a, cat);
      expect(s.history).toEqual([]);
      expect(s.dirty).toBe(false);
    }
  });

  it('readOnly: правки игнорируются', () => {
    const ro = load({ ...doc, readOnly: 'x' });
    for (const a of [{ type: 'skill-', nodeId: 134064960 }, { type: 'level', level: 5 }, { type: 'refundAll' }] as const) {
      expect(reducer(ro, a, cat)).toBe(ro);
    }
  });

  it('resetToLegal затем undo возвращает прежний список', () => {
    const low = run(load(doc), { type: 'level', level: 1 });
    const fixed = run(low, { type: 'resetToLegal' }, { type: 'undo' });
    expect(fixed.doc!.character.skills).toEqual(doc.character.skills);
    expect(fixed.doc!.character.level).toBe(1);
  });

  it('дыры сессии переживают source', () => {
    const id = cat.knowledge.skillPointFlags.find((f) => knowledgeValue(doc.knowledge, f.id) === 0)!.id;
    const a = run(load(doc), { type: 'skill-', nodeId: 134064960 });
    expect(a.session!.holes.length).toBeGreaterThan(0);
    expect(run(a, { type: 'source', id, on: true }).session!.holes).toEqual(a.session!.holes);
  });

  it('saved: правка отменена во время записи — файл расходится с документом, «изменено» остаётся', () => {
    const edited = run(load(doc), { type: 'level', level: 50 });
    const written = edited.doc!; // его и записали
    const result = { model: written.model, sha256: 'new' };
    const undone = run(edited, { type: 'undo' }); // Ctrl+Z, пока шла запись
    expect(undone.dirty).toBe(false);
    const after = reducer(undone, { type: 'saved', from: written, result }, cat);
    expect(after.dirty).toBe(true);
    expect(after.doc!.sha256).toBe('new');
    // без расхождения — чисто
    const clean = reducer(edited, { type: 'saved', from: written, result }, cat);
    expect(clean.dirty).toBe(false);
  });

  it('fogOpenAll: одна правка, undo снимает; без тумана и при открытом тумане — ничего', () => {
    const fog = new Uint8Array(1280 * 1280);
    const s = load({ ...doc, fog });
    const r = run(s, { type: 'fogOpenAll' });
    expect(r.doc!.fogOpen).toBe(true);
    expect(r.dirty).toBe(true);
    expect(r.history.length).toBe(1);
    expect(run(r, { type: 'fogOpenAll' })).toBe(r);
    const u = run(r, { type: 'undo' });
    expect(u.doc!.fogOpen).toBeFalsy();
    expect(u.dirty).toBe(false);
    const none = load({ ...doc, fog: null });
    expect(run(none, { type: 'fogOpenAll' })).toBe(none);
    const open = load({ ...doc, fog: new Uint8Array(1280 * 1280).fill(255) });
    expect(run(open, { type: 'fogOpenAll' })).toBe(open);
    const ro = load({ ...doc, fog, readOnly: 'x' });
    expect(run(ro, { type: 'fogOpenAll' }).doc!.fogOpen).toBeFalsy();
  });

  it('canSave', () => {
    const edited = run(load(doc), { type: 'skill-', nodeId: 134064960 });
    expect(canSave(edited, cat)).toEqual({ ok: true });
    expect(canSave(load(doc), cat).ok).toBe(false); // не dirty
    expect(canSave(run(edited, { type: 'gameRunning', value: true }), cat).ok).toBe(false);
    const ro = { ...edited, doc: { ...edited.doc!, readOnly: 'x' } };
    expect(canSave(ro, cat)).toEqual({ ok: false, reason: 'save.reason.readOnly' });
    const bad = run(edited, { type: 'level', level: 1 });
    expect(canSave(bad, cat).ok).toBe(false);
    expect(canSave(run(edited, { type: 'saved' }), cat).ok).toBe(false);
    expect(canSave(initialState, cat).ok).toBe(false);
  });

  describe('loadoutApply: наборы навыков', () => {
    const loadedWith = () => {
      const st = load(doc);
      const nodes = [...cat.skillNodes.values()].filter((n) => n.type === 'Root').flatMap((r) => r.links)
        .filter((id) => cat.skillNodes.has(id) && cat.skillNodes.get(id)!.type !== 'Root' && !doc.character.skills.some((e) => e.id === id && e.rank > 0))
        .slice(0, 2).map((id) => ({ id, rank: 1 }));
      const r = applyLoadout(doc.character.skills, [...fromSkills(doc.character.skills, cat), ...nodes], cat);
      if (!r.ok) throw new Error('набор не применился');
      return { st, skills: r.skills, nodes };
    };

    it('один шаг отмены: «Отмена действия» возвращает прежний список и чистое состояние', () => {
      const { st, skills } = loadedWith();
      const a = run(st, { type: 'loadoutApply', skills });
      expect(a.doc!.character.skills).toEqual(skills);
      expect(a.history.length).toBe(1);
      expect(a.dirty).toBe(true);
      const u = run(a, { type: 'undo' });
      expect(u.doc!.character.skills).toEqual(doc.character.skills);
      expect(u.dirty).toBe(false);
      expect(run(u, { type: 'redo' }).doc!.character.skills).toEqual(skills);
    });

    it('тот же список — без изменений и без шага отмены', () => {
      const st = load(doc);
      expect(run(st, { type: 'loadoutApply', skills: doc.character.skills })).toBe(st);
    });

    it('режим «только чтение»: набор не применяется', () => {
      const { skills } = loadedWith();
      const ro = load({ ...doc, readOnly: 'x' });
      expect(run(ro, { type: 'loadoutApply', skills })).toBe(ro);
    });

    it('сессия правки перезапущена: следующий клик работает от нового списка', () => {
      const { st, skills } = loadedWith();
      const a = run(st, { type: 'loadoutApply', skills });
      expect(a.session!.skills).toEqual(skills);
    });

    it('набор дороже бюджета: применяется, но canSave отказывает', () => {
      // уровень 1 без Корней и Колодцев: очков почти нет, а набор — целое дерево
      const poor = { ...doc, knowledge: { ...doc.knowledge, entries: [] }, character: { ...doc.character, level: 1, skills: [] } };
      const set = fromSkills(doc.character.skills, cat);
      expect(loadoutPoints(set, cat).total).toBeGreaterThan(earnedPoints(1, poor.knowledge, cat).total);
      const r = applyLoadout(poor.character.skills, set, cat);
      if (!r.ok) throw new Error('не применился');
      const a = run(load(poor), { type: 'loadoutApply', skills: r.skills });
      expect(a.doc!.character.skills.length).toBe(set.length);
      expect(budget(a, cat).issues.map((i) => i.kind)).toEqual(['over-budget']);
      expect(canSave(a, cat)).toEqual({ ok: false, reason: 'save.reason.issues' });
    });
  });
});
