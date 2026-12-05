/**
 * Разбор числового ввода: пусто или не число → прежнее значение,
 * дробная часть отбрасывается, результат ограничен [min, max].
 */
export function clampInput(raw: string, prev: number, min: number, max: number): number {
  const s = raw.trim();
  if (s === '') return prev;
  const n = Number(s);
  if (!Number.isFinite(n)) return prev;
  return Math.min(max, Math.max(min, Math.trunc(n)));
}
