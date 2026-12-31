// Расчёты миникарты: игрок всегда в центре круга, карта движется вокруг него, север всегда сверху
// (решение 31.12). Мир: x — восток, z — север, метры; экран: x вправо, y вниз.
import { SCALE_MAX, SCALE_MIN, clampScale } from './settings';

/** Угол стрелки игрока на экране, градусы по часовой: по курсу (север сверху). */
export function arrowAngleDeg(yaw: number): number {
  return (yaw * 180) / Math.PI;
}

/** Точка мира на экране относительно центра круга (пиксели), при масштабе `scale` пикс/м и повороте `angleDeg`. */
export function toScreen(player: { x: number; z: number }, p: { x: number; z: number }, scale: number, angleDeg: number): { x: number; y: number } {
  const dx = (p.x - player.x) * scale;
  const dy = -(p.z - player.z) * scale;
  const a = (angleDeg * Math.PI) / 180;
  const c = Math.cos(a), s = Math.sin(a);
  return { x: dx * c - dy * s, y: dx * s + dy * c };
}

/**
 * CSS-преобразование слоя карты (в пикселях фона, `w2p` — пикселей фона на метр): игрок — в центре круга
 * радиуса `r`. Порядок функций постоянный, чтобы плавный переход шёл по каждой отдельно (сдвиг и поворот).
 */
export function layerTransform(player: { x: number; z: number }, size: number, w2p: number, scale: number, angleDeg: number, r: number): string {
  const k = scale / w2p; // экранных пикселей на пиксель фона
  const px = player.x * w2p * k, py = (size - player.z) * w2p * k;
  return `translate(${r}px, ${r}px) rotate(${angleDeg}deg) translate(${-px}px, ${-py}px)`;
}

/** Попадает ли точка в круг обзора (с запасом `margin` — доля радиуса). */
export function inView(player: { x: number; z: number }, p: { x: number; z: number }, scale: number, r: number, margin = 1.25): boolean {
  const lim = (r * margin) / scale;
  const dx = p.x - player.x, dz = p.z - player.z;
  return dx * dx + dz * dz <= lim * lim;
}

/** Шаг поля «Масштаб, м» в настройках. */
export const METERS_STEP = 50;

/** Сколько метров видно поперёк круга (поле «Масштаб, м»), округлено до 10 м. */
export function viewMeters(size: number, scale: number): number {
  return Math.round(size / scale / 10) * 10;
}

/** Пределы поля «Масштаб, м» при этом размере миникарты. */
export function metersRange(size: number): { min: number; max: number } {
  return { min: Math.ceil(size / SCALE_MAX / 10) * 10, max: Math.floor(size / SCALE_MIN / 10) * 10 };
}

/** Масштаб из метров поперёк круга. */
export function scaleFromMeters(size: number, meters: number): number {
  return clampScale(size / Math.max(1, meters));
}

export { SCALE_MIN, SCALE_MAX };

/** Положение для показа: x, z — метры, yaw — курс в радианах (без скачков через 2π). */
export type Pose = { x: number; z: number; yaw: number };

/** Дальше этого за один шаг — переезд (телепорт, загрузка): ставим сразу, без проезда через полкарты. */
const JUMP_M = 80;

/**
 * Плавное движение между позициями «Онлайн». Позиция приходит раз в ~¼ с и неровно; карта едет от того места,
 * где она сейчас на экране, к новой точке за время, равное среднему промежутку между точками (с запасом 10 %),
 * поэтому между точками не стоит и не дёргается. Курс — коротким путём.
 */
export class Glide {
  private from: Pose | null = null;
  private to: Pose | null = null;
  private t0 = 0;
  private dur = 250;
  private lastAt: number | null = null;
  /** Средний промежуток между точками, мс. */
  avg = 250;

  private raw: { x: number; z: number; yaw: number } | null = null;

  push(p: { x: number; z: number; yaw: number }, now: number): void {
    // та же точка ещё раз (повтор события) — не новый шаг: иначе средний промежуток сбивается к нулю
    if (this.raw && this.raw.x === p.x && this.raw.z === p.z && this.raw.yaw === p.yaw) return;
    this.raw = { x: p.x, z: p.z, yaw: p.yaw };
    if (this.lastAt !== null) this.avg = Math.min(600, Math.max(60, this.avg * 0.7 + (now - this.lastAt) * 0.3));
    this.lastAt = now;
    const cur = this.at(now);
    if (!cur || Math.hypot(p.x - cur.x, p.z - cur.z) > JUMP_M) {
      const yaw = cur ? cur.yaw + wrapRad(p.yaw - cur.yaw) : p.yaw;
      this.from = this.to = { x: p.x, z: p.z, yaw };
      this.t0 = now;
      return;
    }
    this.from = cur;
    this.to = { x: p.x, z: p.z, yaw: cur.yaw + wrapRad(p.yaw - cur.yaw) };
    this.t0 = now;
    this.dur = this.avg * 1.1;
  }

  at(now: number): Pose | null {
    const { from, to } = this;
    if (!from || !to) return null;
    const u = Math.min(1, Math.max(0, (now - this.t0) / this.dur));
    return { x: from.x + (to.x - from.x) * u, z: from.z + (to.z - from.z) * u, yaw: from.yaw + (to.yaw - from.yaw) * u };
  }

  /** Ещё в пути (нужны кадры). */
  moving(now: number): boolean {
    return !!this.from && !!this.to && now - this.t0 < this.dur && (this.from.x !== this.to.x || this.from.z !== this.to.z || this.from.yaw !== this.to.yaw);
  }

  reset(): void {
    this.from = this.to = this.raw = null;
    this.lastAt = null;
  }
}

/** Разница углов в (−π, π]. */
function wrapRad(a: number): number {
  const t = 2 * Math.PI;
  return ((((a + Math.PI) % t) + t) % t) - Math.PI;
}
