// Платформа для приложения Tauri: файлы, разбор и сборку сейвов, бэкапы делает Rust; в интерфейс приходит модель.
import { invoke } from '@tauri-apps/api/core';
import { emitTo, listen } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import { errorCode } from '../i18n/errors';
import type { SaveModel } from '../core/save/model.gen';
import type { LoadoutSet } from '../core/rules/skill-loadout';
import type { BackupInfo, GameExit, LiveAttributes, OpenedSave, PendingPair, TrainerState, LivePlatform, LivePlayer, LiveStatus, MinimapApi, MinimapKeysCheck, MinimapWindowState, Platform, SaveSlot, SupportStatus } from './types';

type RawSlot = { path: string; source: 'steam' | 'local'; slot: number; modified: number };
type RawOpened = { sha256: string; model: SaveModel | null; payloads: Record<string, string>; problems: [string, string][] };

function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

const fromBase64 = (b64: string): Uint8Array => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));

/** Имя и уровень слота; если сейв не открылся (игра запущена, файл битый) — имя файла и уровень 0. */
async function describe(raw: RawSlot): Promise<SaveSlot> {
  try {
    const s = await invoke<{ name: string; level: number; unread: boolean }>('save_summary', { path: raw.path });
    // имя не прочитано — показываем имя файла
    return { ...raw, name: s.name || baseName(raw.path), level: s.level, ...(s.unread ? { unread: true } : {}) };
  } catch (e) {
    return { ...raw, name: baseName(raw.path), level: 0, problem: errorCode(e) ?? 'unknown' };
  }
}

const live: LivePlatform = {
  status: () => invoke<LiveStatus>('live_status'),
  start: (opts) => invoke<void>('live_start', opts?.attributes ? { attributes: true } : undefined),
  stop: () => invoke<void>('live_stop'),
  subscribe: async (handlers) => {
    const offs = await Promise.all([
      listen<LiveStatus>('live://status', (e) => handlers.status(e.payload)),
      listen<LivePlayer>('live://player', (e) => handlers.player(e.payload)),
      ...(handlers.attributes ? [listen<LiveAttributes>('live://attributes', (e) => handlers.attributes?.(e.payload))] : []),
      ...(handlers.trainer ? [listen<TrainerState>('trainer://state', (e) => handlers.trainer?.(e.payload))] : []),
      ...(handlers.exit ? [listen<GameExit>('live://game-exit', (e) => handlers.exit?.(e.payload))] : []),
    ]);
    return () => offs.forEach((off) => off());
  },
  trainer: {
    arm: (on, risk) => invoke<{ backup: string | null }>('trainer_arm', { on, risk: risk ?? null }),
    hold: (id, on, value) => invoke<void>('trainer_hold', { id, on, value: value ?? null }),
    once: (id, value) => invoke<void>('trainer_once', { id, value }),
    refresh: () => invoke<void>('trainer_refresh'),
    canTeleport: (x, z, y) => invoke<boolean>('trainer_teleport_check', { x, z, y: y ?? null }),
    teleport: (x, z, y, risk) => invoke<void>('trainer_teleport', { x, z, y: y ?? null, risk: risk ?? null }),
  },
};

const minimap: MinimapApi = {
  config: (cfg) => invoke<MinimapKeysCheck>('minimap_config', { cfg }),
  online: (on) => invoke<MinimapKeysCheck>('minimap_online', { on }),
  send: (feed) => emitTo('minimap', 'minimap://feed', feed),
  subscribe: async (h) => {
    const offs = await Promise.all([
      listen('minimap://ready', () => h.ready()),
      listen<MinimapWindowState>('minimap://state', (e) => h.state(e.payload)),
    ]);
    return () => offs.forEach((off) => off());
  },
};

export function tauriPlatform(): Platform {
  return {
    live,
    minimap,
    listSaves: async () => Promise.all((await invoke<RawSlot[]>('list_saves')).map(describe)),
    openSave: async (path, opts) => {
      const r = await invoke<RawOpened>('save_open', { path, payloads: opts?.payloads ?? [], model: opts?.model ?? true });
      const payloads: OpenedSave['payloads'] = {};
      for (const [name, b64] of Object.entries(r.payloads)) payloads[name] = fromBase64(b64);
      return { sha256: r.sha256, model: r.model, payloads, problems: r.problems };
    },
    saveSummary: (path) => invoke<{ name: string; level: number; unread: boolean }>('save_summary', { path }),
    gameRunning: () => invoke<boolean>('game_running'),
    saveCheck: (world) => invoke<void>('save_check', { world }),
    gameBuild: () => invoke<number | null>('game_build'),
    writeSave: (path, expectSha256, model, opts) =>
      invoke<{ backup: string; sha256: string; model: SaveModel }>('save_write', { path, expectSha256, model, revealFog: !!opts?.revealFog }),
    writeSavePair: (character, world) =>
      invoke<{ backup: string; worldBackup: string; sha256: string; worldSha256: string; model: SaveModel; worldModel: SaveModel }>('save_write_pair', {
        character: { path: character.path, expectSha256: character.expectSha, model: character.model, revealFog: !!character.revealFog },
        world: { path: world.path, expectSha256: world.expectSha, model: world.model },
      }),
    support: {
      status: () => invoke<SupportStatus>('support_status'),
      add: async () => {
        const r = await open({ multiple: false, directory: false, filters: [{ name: 'Enshrouded Game Editor', extensions: ['ens-support'] }] });
        return typeof r === 'string' ? invoke<SupportStatus>('support_add', { path: r }) : null;
      },
    },
    loadouts: {
      load: () => invoke<{ sets: LoadoutSet[]; repaired: boolean }>('loadouts_load'),
      save: (sets) => invoke<void>('loadouts_save', { sets }),
      importFile: () => invoke<LoadoutSet | null>('loadout_import'),
      exportFile: (set) => invoke<boolean>('loadout_export', { set }),
    },
    pairs: {
      pending: () => invoke<PendingPair[]>('pair_pending'),
      restore: (marker) => invoke<void>('pair_restore', { marker }),
      dismiss: (marker) => invoke<void>('pair_dismiss', { marker }),
    },
    listBackups: (path) => invoke<BackupInfo[]>('list_backups', { path }),
    restoreBackup: (backup, target) => invoke<void>('restore_backup', { backup, target }),
    openFolder: (path) => invoke<void>('open_folder', { path }),
    openDonate: () => invoke<void>('open_donate'),
    pickFile: async () => {
      const r = await open({ multiple: false, directory: false, filters: [{ name: 'Enshrouded', extensions: ['ksd'] }] });
      return typeof r === 'string' ? r : null;
    },
    listWorlds: (character) => invoke<string[]>('list_worlds', { character }),
  };
}
