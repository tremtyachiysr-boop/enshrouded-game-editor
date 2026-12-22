// Ядро сейва в WebAssembly (крейт ens-save): разбор файла в модель и сборка файла из модели.
// Используется там, где нет нативных команд приложения: в предпросмотре в браузере и в тестах.
// Само приложение (Tauri) файл не передаёт в интерфейс: его открывает и пишет Rust (platform/tauri.ts).
import init, { build, opaqueReasons, parse, payload, worldApply, worldView } from './wasm/ens_save_wasm.js';
import items from '../../data/items.json';
import { sha256Hex } from '../../platform/sha';
import type { OpenedSave } from '../../platform/types';
import type { SaveModel } from './model.gen';

export type OpenOptions = { payloads?: string[]; model?: boolean };

/** Справочник предметов для ядра: проверки сундуков и красок (как в программе). */
const ITEMS_JSON = JSON.stringify(items);

/**
 * Запуск WASM. В браузере грузит файл рядом с модулем; в тестах модуль уже создан через `initSync`
 * (test/setup.ts), тогда вызов ничего не делает.
 */
export async function initCore(): Promise<void> {
  await init();
}

/** Разобрать байты файла так же, как это делает команда `save_open`. */
export async function openBytes(bytes: Uint8Array, opts: OpenOptions = {}): Promise<OpenedSave> {
  await initCore();
  const model = opts.model === false ? null : (JSON.parse(parse(bytes)) as SaveModel);
  const payloads: Record<string, Uint8Array> = {};
  for (const name of opts.payloads ?? []) {
    const p = payload(bytes, name);
    if (p) payloads[name] = p;
  }
  return {
    sha256: await sha256Hex(bytes),
    model,
    payloads,
    problems: JSON.parse(opaqueReasons(bytes)) as [string, string][],
  };
}

/** Собрать файл: исходные байты и модель дают новые байты (блоки без правок остаются как в исходнике). */
export function buildBytes(bytes: Uint8Array, model: SaveModel): Uint8Array {
  return build(bytes, JSON.stringify(model), ITEMS_JSON);
}

/** Мир: имя и сундуки (как команда `world_chests`, без отпечатка). */
export async function worldViewBytes(bytes: Uint8Array): Promise<unknown> {
  await initCore();
  return JSON.parse(worldView(bytes, ITEMS_JSON));
}

/** Правки мира -> байты нового файла (те же проверки, что у команды `world_write`). */
export async function worldApplyBytes(bytes: Uint8Array, edits: unknown[]): Promise<Uint8Array> {
  await initCore();
  return worldApply(bytes, JSON.stringify(edits), ITEMS_JSON);
}
