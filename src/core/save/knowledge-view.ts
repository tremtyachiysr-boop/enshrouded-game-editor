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

/**
 * Знания для сборки файла: число копий каждого ключа (`fileCopies`), затем порядок (`inFileOrder`).
 * Одно место перед записью персонажа и мира.
 */
export function forFile(k: KnowledgeBlock, file: KnowledgeBlock | null): KnowledgeBlock {
  return inFileOrder(fileCopies(k, file), file);
}

/**
 * Число копий ключа, как требует ядро: у ключа из текущего файла — все его копии или ни одной; ключ, которого в
 * файле нет, — одной записью. Повтор ключа оставляет мод; правки и отмена его не учитывают: «Пламя −1» убирает
 * только выполненную копию (значение 2), отмена после записи возвращает все копии из снимка, хотя в файле ключа
 * уже нет. Значение недостающих копий и единственной записи — первой копии правки: её читает программа (и
 * `knowledgeValue`), так что показанное значение не меняется. Ключи, у которых число копий уже верное, не
 * трогаются. Тот же блок, если менять нечего.
 */
export function fileCopies(k: KnowledgeBlock, file: KnowledgeBlock | null): KnowledgeBlock {
  const want = new Map<number, number>();
  for (const e of file?.entries ?? []) want.set(e.id, (want.get(e.id) ?? 0) + 1);
  const have = new Map<number, KnowledgeEntry[]>();
  for (const e of k.entries) {
    const l = have.get(e.id);
    if (l) l.push(e); else have.set(e.id, [e]);
  }
  const fix = new Set<number>();
  for (const [id, l] of have) if (l.length !== (want.get(id) || 1)) fix.add(id);
  if (!fix.size) return k;
  const entries: KnowledgeEntry[] = [];
  const left = new Map<number, number>();
  for (const id of fix) left.set(id, want.get(id) || 1);
  for (const e of k.entries) {
    const n = left.get(e.id);
    if (n === undefined) { entries.push(e); continue; }
    if (n > 0) { entries.push(e); left.set(e.id, n - 1); }
  }
  // недостающие копии ключа из файла — значением первой копии правки; на места их ставит inFileOrder
  for (const [id, n] of left) for (let i = 0; i < n; i++) entries.push({ id, value: have.get(id)![0].value });
  return { ...k, entries };
}

/**
 * Порядок записей для сборки файла. Ядро требует, чтобы записи, которые уже есть в файле, шли в прежнем
 * порядке, а новые стояли в конце. Правки (Пламя «−» → «+», источник выкл → вкл, «Забыть» → «Открыть»,
 * отмена после записи) возвращают убранную запись в конец списка; здесь она встаёт на своё место в файле.
 * `file` — знания текущего файла на диске (модель открытия или последней записи). Значения — текущие;
 * записи, которых в файле нет, идут в конец в прежнем порядке. Тот же блок, если порядок уже верный.
 */
export function inFileOrder(k: KnowledgeBlock, file: KnowledgeBlock | null): KnowledgeBlock {
  if (!file) return k;
  // повторы ключа (моды) разбираются по очереди: n-я запись файла получает n-ю запись правки
  const queue = new Map<number, number[]>();
  k.entries.forEach((e, i) => {
    const q = queue.get(e.id);
    if (q) q.push(i); else queue.set(e.id, [i]);
  });
  const used = new Uint8Array(k.entries.length);
  const order: number[] = [];
  for (const f of file.entries) {
    const i = queue.get(f.id)?.shift();
    if (i === undefined) continue;
    used[i] = 1;
    order.push(i);
  }
  k.entries.forEach((_, i) => { if (!used[i]) order.push(i); });
  if (order.every((v, i) => v === i)) return k;
  return { ...k, entries: order.map((i) => k.entries[i]) };
}

/**
 * Записи, которыми возвращается ключ `id`, убранный правкой (Пламя «+», источник вкл, «Открыть рецепты»).
 * Если ключ был в файле — столько копий, сколько их там (повтор ключа оставляет мод): ядро требует, чтобы у ключа,
 * который остаётся, были все прежние копии, иначе отказ «порядок существующих записей». `value` получает значение
 * копии в файле (0 — ключа в файле нет: тогда одна запись). На места файла записи ставит `inFileOrder` перед записью.
 */
export function returnedEntries(file: KnowledgeBlock | null, id: number, value: (was: number) => number): KnowledgeEntry[] {
  const copies = file ? file.entries.filter((e) => e.id === id) : [];
  return copies.length ? copies.map((c) => ({ id, value: value(c.value) })) : [{ id, value: value(0) }];
}

/** Одинаковые знания без учёта порядка записей (тот же набор пар «id — значение», с повторами). */
export function sameKnowledge(a: KnowledgeBlock | null, b: KnowledgeBlock | null): boolean {
  if (a === b) return true;
  if (!a || !b || a.version !== b.version || a.entries.length !== b.entries.length) return false;
  if (a.entries.every((e, i) => e.id === b.entries[i].id && e.value === b.entries[i].value)) return true;
  const pairs = (k: KnowledgeBlock) => k.entries.map((e) => [e.id, e.value] as const)
    .sort((x, y) => x[0] - y[0] || x[1] - y[1]);
  const pa = pairs(a), pb = pairs(b);
  return pa.every((p, i) => p[0] === pb[i][0] && p[1] === pb[i][1]);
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
