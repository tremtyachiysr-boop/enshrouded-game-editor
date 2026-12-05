// Строка «u32 длина + UTF-8» внутри тела блока (имя мира в world_metadata).
const MAX_NAME_BYTES = 256;

/** Читает строку «u32 длина + UTF-8» со смещения `at`. `end` — смещение сразу за строкой. */
export function readLenString(payload: Uint8Array, at: number): { value: string; end: number } {
  if (at < 0 || at + 4 > payload.length) throw new Error('Строка выходит за границы блока');
  const len = new DataView(payload.buffer, payload.byteOffset, payload.byteLength).getUint32(at, true);
  if (len > MAX_NAME_BYTES || at + 4 + len > payload.length) throw new Error(`Странная длина строки: ${len}`);
  return { value: new TextDecoder().decode(payload.subarray(at + 4, at + 4 + len)), end: at + 4 + len };
}
