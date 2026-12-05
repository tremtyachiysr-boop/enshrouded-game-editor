// Телепорт «как в игре»: щелчок рядом со шпилем — точка приземления из данных игры; у своего алтаря — над ним.
import { describe, expect, it } from 'vitest';
import { landingNear, SNAP_M, SPIRES } from '../../src/ui/map/fast-travel';

describe('точка быстрого перемещения', () => {
  it('у каждого шпиля с данными — его точка приземления; далеко — нет', () => {
    expect(SPIRES.length).toBeGreaterThanOrEqual(7);
    for (const s of SPIRES) {
      const l = landingNear(s.mx + 5, s.mz - 5, null)!;
      expect(l).toEqual({ ...s.land, kind: 'spire' });
      expect(l.y).toBeGreaterThan(500);
    }
    const s = SPIRES[0]!;
    expect(landingNear(s.mx + SNAP_M + 1, s.mz, null)).toBeNull();
  });
  it('свой алтарь: над ним, высота — по земле; ближайшее побеждает', () => {
    expect(landingNear(1000, 1000, [{ x: 1010, y: 300, z: 1000 }])).toEqual({ x: 1010, y: null, z: 1000, kind: 'altar' });
    const s = SPIRES[0]!;
    expect(landingNear(s.mx, s.mz, [{ x: s.mx + 30, y: 0, z: s.mz }])!.kind).toBe('spire');
    expect(landingNear(s.mx + 25, s.mz, [{ x: s.mx + 30, y: 0, z: s.mz }])!.kind).toBe('altar');
  });
});
