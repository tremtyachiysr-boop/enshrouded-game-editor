/** Новый угол стрелки в градусах так, чтобы CSS крутил её к нему коротким путём (359° → 1° — это +2°). */
export function unwrapDegrees(prev: number | null, next: number): number {
  if (prev === null) return next;
  const delta = ((((next - prev) % 360) + 540) % 360) - 180;
  return prev + delta;
}
