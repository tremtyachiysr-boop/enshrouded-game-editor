/* tslint:disable */
/* eslint-disable */

/**
 * Исходные байты файла и модель (строка JSON) -> байты нового файла. `items` — справочник предметов
 * программы (`src/data/items.json`): по нему проверяются краски, как в программе.
 */
export function build(bytes: Uint8Array | number[], json: string, items: string): Uint8Array;

/**
 * Почему блоки с разбором остались неразобранными: JSON-массив пар `[имя, причина]`.
 */
export function opaqueReasons(bytes: Uint8Array | number[]): string;

/**
 * Байты файла -> модель в виде строки JSON.
 */
export function parse(bytes: Uint8Array | number[]): string;

/**
 * Тело блока `name` без заголовка блока (распакованное); `undefined` — блока нет.
 */
export function payload(bytes: Uint8Array | number[], name: string): Uint8Array | undefined;

/**
 * Правки мира (JSON-массив `WorldEdit`) -> байты нового файла; те же проверки, что у команды `world_write`.
 */
export function worldApply(bytes: Uint8Array | number[], edits: string, items: string): Uint8Array;

/**
 * Мир для предпросмотра: имя и сундуки (`ens_save::world::world_view`) в виде строки JSON.
 * `items` — справочник предметов программы (`src/data/items.json`).
 */
export function worldView(bytes: Uint8Array | number[], items: string): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly build: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly opaqueReasons: (a: number, b: number, c: number) => void;
    readonly parse: (a: number, b: number, c: number) => void;
    readonly payload: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly worldApply: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly worldView: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_add_to_stack_pointer: (a: number) => number;
    readonly __wbindgen_export: (a: number, b: number) => number;
    readonly __wbindgen_export2: (a: number, b: number, c: number) => void;
    readonly __wbindgen_export3: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_export4: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
