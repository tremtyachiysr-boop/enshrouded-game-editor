// Блок знаний (флаги найденного, рецепты, источники очков) в виде, удобном правилам: id -> значение.
// Модель ядра хранит пары key/value; здесь они переводятся туда и обратно.
import type { Knowledge } from './model.gen';

export type KnowledgeEntry = { id: number; value: number };

export type KnowledgeBlock = {
  /** Число версии блока из файла (не менять). */
  version: number;
  entries: KnowledgeEntry[];
};

export function knowledgeFromModel(k: Knowledge): KnowledgeBlock {
  return { version: k.version, entries: k.entries.map((e) => ({ id: e.key, value: e.value })) };
}

const u32 = (v: number, what: string): number => {
  if (!Number.isInteger(v) || v < 0 || v > 0xffffffff) throw new Error(`Знания: ${what} вне диапазона u32: ${v}`);
  return v;
};

export function knowledgeToModel(k: KnowledgeBlock): Knowledge {
  return {
    version: u32(k.version, 'версия'),
    entries: k.entries.map((e) => ({ key: u32(e.id, 'id'), value: u32(e.value, 'значение') })),
  };
}

/** Значение записи по id; 0, если записи нет. */
export function knowledgeValue(k: KnowledgeBlock, id: number): number {
  const entry = k.entries.find((e) => e.id === id);
  return entry ? entry.value : 0;
}

/**
 * Чтение знаний из распакованного тела блока (u32 версия, u32 число записей, затем все id, затем все значения).
 * Нужно только для блоков, которых нет в разобранной модели: результат годится лишь для чтения.
 */
export function knowledgeFromPayload(p: Uint8Array): KnowledgeBlock | null {
  if (p.length < 8) return null;
  const v = new DataView(p.buffer, p.byteOffset, p.byteLength);
  const n = v.getUint32(4, true);
  if (p.length !== 8 + 8 * n) return null;
  const entries: KnowledgeEntry[] = [];
  for (let i = 0; i < n; i++) entries.push({ id: v.getUint32(8 + i * 4, true), value: v.getUint32(8 + n * 4 + i * 4, true) });
  return { version: v.getUint32(0, true), entries };
}
