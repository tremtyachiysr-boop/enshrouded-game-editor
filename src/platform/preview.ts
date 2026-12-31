// Платформа для предпросмотра в браузере: один слот из фикстуры, всё хранится в памяти.
import { errorCode } from '../i18n/errors';
import { buildBytes, openBytes, worldApplyBytes, worldViewBytes } from '../core/save/core';
import type { WorldView } from '../ui/world/world-api';
import { bodyOf } from '../core/save/model-access';
import type { LoadoutSet } from '../core/rules/skill-loadout';
import { sha256Hex } from './sha';
import type { SaveModel } from '../core/save/model.gen';
import type { BackupInfo, LiveAttr, LiveAttributes, LiveAttrId, LiveGame, LiveHandlers, LivePlatform, LiveStatus, Platform, SaveSlot, TrainerState } from './types';

export type PreviewOptions = {
  fixture: Uint8Array;
  /** Файл мира того же слота (preview/world0.ksd) — для вкладки «Рецепты». */
  worldFixture?: Uint8Array;
  /** Имя и уровень в списке слотов (в предпросмотре — заглушка, настоящие читает ядро при открытии). */
  name?: string;
  level?: number;
  /** Сборка «установленной» игры для проверки сверки версий (в браузере игры нет — по умолчанию null). */
  gameBuild?: number | null;
};

const PREVIEW_PATH = 'preview/character0.ksd';
const PREVIEW_WORLD_PATH = 'preview/world0.ksd';

const LIVE_TICK_MS = 250;
const LIVE_CIRCLE = { x: 3734, z: 1450, radius: 120, seconds: 90 };

const ATTR_IDS: LiveAttrId[] = ['health', 'mana', 'stamina', 'oxygen', 'fogResistance', 'bodyHeat'];
const ATTR_MAX: Record<LiveAttrId, number> = { health: 400, mana: 120, stamina: 150, oxygen: 100, fogResistance: 200, bodyHeat: 100 };

/** Выдуманные показатели: игрок «бегает» (выносливость уходит и возвращается), «колдует» (мана), всё плавно меняется. */
export function previewAttributes(ticks: number, held: ReadonlySet<string> = new Set()): LiveAttributes {
  const sec = ticks * LIVE_TICK_MS / 1000;
  const wave = (period: number, phase = 0) => (1 + Math.sin((sec / period + phase) * 2 * Math.PI)) / 2; // 0..1
  const level: Record<LiveAttrId, number> = {
    health: 0.75 + 0.25 * wave(40), mana: 0.2 + 0.8 * wave(15, 0.3), stamina: 0.1 + 0.9 * wave(8),
    oxygen: 1, fogResistance: 0.9 + 0.1 * wave(60), bodyHeat: 0.85 + 0.15 * wave(30),
  };
  const networkServer: Record<string, number> = {
    level: 12, experience: 6112, experienceRequired: 7325, critChanceMelee: 0.05, critChanceRanged: 0.08, critChanceMagic: 0.05,
    critDamageMod: 150, meleeDamageMod: 130, rangedDamageMod: 130, magicDamageMod: 130,
  };
  const attrs: LiveAttr[] = ATTR_IDS.map((id, i) => {
    const max = ATTR_MAX[id];
    const cur = held.has(id) ? max : Math.round(max * level[id]);
    const slots = [cur, 0, max, max];
    const read = { state: 'ok' as const, rootId: 100 + i, storageOffset: 16 * i, flags: 1, storageCount: 4, active: true, slots };
    networkServer[id] = cur;
    networkServer[`${id}Max`] = max;
    return { id, slots: ['Value', 'Min', 'Base', 'Max'], current: 0, max: 3, server: read, client: read };
  });
  return { state: 'ok', verified: false, attrs, networkServer, networkClient: { ...networkServer }, t: ticks * LIVE_TICK_MS };
}

/** Имитация «Онлайн» (игры в браузере нет): точка ходит по кругу по часовой стрелке. */
export function previewLive(): LivePlatform {
  const subs = new Set<LiveHandlers>();
  let timer: ReturnType<typeof setInterval> | null = null;
  let game: LiveGame = 'off';
  let ticks = 0;
  let withAttributes = false;
  // Имитация записи: ничего не пишется, просто показываем, как будет выглядеть.
  const trainer = { armed: false, holds: new Set<string>(), values: {} as Record<string, number> };
  const trainerState = (): TrainerState => ({
    armed: trainer.armed, writing: trainer.armed, backup: trainer.armed ? '(имитация)' : null,
    holds: [...trainer.holds], reasons: [], unverified: [...trainer.holds], notice: null,
    values: { ...trainer.values },
  });
  const sendTrainer = () => { const s = trainerState(); subs.forEach((h) => h.trainer?.(s)); };
  const status = (): LiveStatus => ({ game, build: null, foreignPatches: null, problem: null });
  const set = (g: LiveGame) => { game = g; subs.forEach((h) => h.status(status())); };
  const step = () => {
    if (game !== 'ready') set('ready');
    ticks++;
    const a = (ticks * LIVE_TICK_MS / 1000 / LIVE_CIRCLE.seconds) * 2 * Math.PI; // угол от севера по часовой
    const p = {
      x: LIVE_CIRCLE.x + LIVE_CIRCLE.radius * Math.sin(a), y: 840, z: LIVE_CIRCLE.z + LIVE_CIRCLE.radius * Math.cos(a),
      yaw: (a + Math.PI / 2) % (2 * Math.PI), t: ticks * LIVE_TICK_MS,
    };
    subs.forEach((h) => h.player(p));
    if (withAttributes) { const a = previewAttributes(ticks, trainer.holds); subs.forEach((h) => h.attributes?.(a)); }
  };
  return {
    simulated: true,
    trainer: {
      arm: async (on) => { trainer.armed = on; if (!on) trainer.holds.clear(); sendTrainer(); return { backup: on ? '(имитация)' : null }; },
      hold: async (id, on, value) => {
        if (on && !trainer.armed) throw new Error('сначала включите запись');
        if (value !== undefined) trainer.values[id] = value;
        if (on) trainer.holds.add(id); else trainer.holds.delete(id);
        sendTrainer();
      },
      once: async () => {
        if (!trainer.armed) throw new Error('сначала включите запись');
      },
      // Имитация: суша — внутри карты, не у самого края.
      canTeleport: async (x, z) => x > 300 && x < 9940 && z > 300 && z < 9940,
      // Телепорт с карты — без трейнера (решение 31.12.2026); в имитации ничего не переносится.
      teleport: async () => {},
    },
    status: async () => status(),
    start: async (opts) => {
      withAttributes = !!opts?.attributes;
      if (timer !== null) { subs.forEach((h) => h.status(status())); return; }
      ticks = 0;
      set('connecting');
      timer = setInterval(step, LIVE_TICK_MS);
    },
    stop: async () => {
      trainer.armed = false;
      trainer.holds.clear();
      if (timer === null) return;
      clearInterval(timer);
      timer = null;
      set('off');
    },
    subscribe: async (handlers) => { subs.add(handlers); return () => { subs.delete(handlers); }; },
  };
}

export function previewPlatform(opts: PreviewOptions): Platform {
  const files = new Map<string, Uint8Array>([[PREVIEW_PATH, opts.fixture]]);
  if (opts.worldFixture) files.set(PREVIEW_WORLD_PATH, opts.worldFixture);
  const backups = new Map<string, { info: BackupInfo; bytes: Uint8Array }[]>();
  const slot: SaveSlot = {
    path: PREVIEW_PATH, source: 'local', slot: 0,
    name: opts.name ?? '', level: opts.level ?? 0, modified: Date.now(),
  };
  const unchanged = async (path: string, expectSha: string) => {
    const old = files.get(path);
    if (!old || (await sha256Hex(old)) !== expectSha) throw new Error('changed');
  };
  const bytesOf = (path: string) => {
    const b = files.get(path);
    if (!b) throw new Error(`read-failed|${path}`);
    return b;
  };
  /** Записывает собранный файл; без правок файл не трогается и бэкапа нет. */
  const write = async (path: string, model: SaveModel) => {
    const old = bytesOf(path);
    const next = buildBytes(old, model);
    if (next.length === old.length && next.every((x, i) => x === old[i])) return { backup: '', sha256: await sha256Hex(old), model: (await openBytes(old)).model! };
    const list = backups.get(path) ?? [];
    const backup = `${path}.backup-${list.length + 1}`;
    list.push({ info: { path: backup, created: Date.now(), size: old.length, source: 'editor' }, bytes: old });
    backups.set(path, list);
    files.set(path, next);
    return { backup, sha256: await sha256Hex(next), model: (await openBytes(next)).model! };
  };
  return {
    live: previewLive(),
    // Миникарта: в браузере окна поверх игры нет — только настройки (их видно на «Карте»).
    minimap: { config: async () => ({ toggle: null }), online: async () => ({ toggle: null }), send: async () => {}, subscribe: async () => () => {} },
    // имя и уровень — из самого сейва (как в приложении); заданные в опциях (тесты) — главнее
    listSaves: async () => {
      if (opts.name) return [slot];
      try {
        const opened = await openBytes(bytesOf(PREVIEW_PATH));
        const ch = opened.model && bodyOf(opened.model, 'player_character', 'character');
        const data = opened.model && bodyOf(opened.model, 'character_data', 'characterData');
        return [{ ...slot, name: data?.name ?? '?', level: ch ? ch.level : 0 }];
      } catch (e) { return [{ ...slot, problem: errorCode(e) ?? 'unknown' }]; }
    },
    openSave: (path, o) => openBytes(bytesOf(path), o),
    saveSummary: async (path) => {
      const opened = await openBytes(bytesOf(path));
      const ch = opened.model && bodyOf(opened.model, 'player_character', 'character');
      const data = opened.model && bodyOf(opened.model, 'character_data', 'characterData');
      return { name: data?.name ?? '?', level: ch ? ch.level : 0 };
    },
    gameRunning: async () => false,
    saveCheck: async () => {},
    gameBuild: async () => opts.gameBuild ?? null,
    writeSave: async (path, expectSha, model) => {
      await unchanged(path, expectSha);
      return write(path, model);
    },
    writeSavePair: async (c, w) => {
      await unchanged(c.path, c.expectSha);
      await unchanged(w.path, w.expectSha);
      const cr = await write(c.path, c.model);
      const wr = await write(w.path, w.model);
      return { backup: cr.backup, worldBackup: wr.backup, sha256: cr.sha256, worldSha256: wr.sha256, model: cr.model, worldModel: wr.model };
    },
    // вкладка «Мир»: то же ядро (ens-save::world) через WASM, файл — в памяти
    world: {
      chests: async (path) => ({ ...(await worldViewBytes(bytesOf(path)) as WorldView), sha256: await sha256Hex(bytesOf(path)) }),
      // общая «Сохранить»: персонаж и мир (модель и/или правки сундуков); сначала всё собирается, потом пишется
      writeSlot: async (c, w) => {
        await unchanged(c.path, c.expectSha);
        await unchanged(w.path, w.expectSha);
        const old = bytesOf(w.path);
        let next = w.model ? buildBytes(old, w.model) : old;
        if (w.edits.length) next = await worldApplyBytes(next, w.edits);
        const cr = await write(c.path, c.model);
        const same = next.length === old.length && next.every((x, i) => x === old[i]);
        let worldBackup = '';
        if (!same) {
          const list = backups.get(w.path) ?? [];
          worldBackup = `${w.path}.backup-${list.length + 1}`;
          list.push({ info: { path: worldBackup, created: Date.now(), size: old.length, source: 'editor' }, bytes: old });
          backups.set(w.path, list);
          files.set(w.path, next);
        }
        return { backup: cr.backup, worldBackup, sha256: cr.sha256, worldSha256: await sha256Hex(next), model: cr.model, worldModel: (await openBytes(next)).model! };
      },
    },
    // наборы навыков: библиотека в памяти; окон выбора файла в браузере нет — заглушки
    loadouts: (() => {
      let sets: LoadoutSet[] = [];
      return {
        load: async () => ({ sets: sets.map((s) => ({ ...s, nodes: s.nodes.map((n) => ({ ...n })) })), repaired: false }),
        save: async (next: LoadoutSet[]) => { sets = next.map((s) => ({ ...s, nodes: s.nodes.map((n) => ({ ...n })) })); },
        importFile: async () => null,
        exportFile: async () => false,
      };
    })(),
    listBackups: async (path) => (backups.get(path) ?? []).map((b) => b.info),
    restoreBackup: async (backup, target) => {
      for (const list of backups.values()) {
        const hit = list.find((b) => b.info.path === backup);
        if (hit) { files.set(target, hit.bytes); return; }
      }
      throw new Error('restore-foreign');
    },
    openFolder: async () => {},
    openDonate: async () => { window.open('https://ko-fi.com/sergeiromanovi4', '_blank', 'noopener'); },
    pickFile: async () => null,
    listWorlds: async () => [...files.keys()].filter((k) => /(^|\/)world\d*\.ksd$/i.test(k)).sort(),
  };
}
