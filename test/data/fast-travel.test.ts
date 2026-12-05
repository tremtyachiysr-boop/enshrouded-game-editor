import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import type { MapData } from '../../src/core/data/map-types';
const DATA_DIR = join(__dirname, '..', '..', 'src', 'data');

const read = <T>(f: string): T => JSON.parse(readFileSync(join(DATA_DIR, f), 'utf8')) as T;
const map = read<MapData>('map.json');
const ft = read<{ build: number; points: Record<string, { x: number; y: number; z: number; yaw?: number }>; altarPad: { x: number; y: number; z: number } }>('fast-travel.json');

describe('fast-travel.json', () => {
  it('есть точки, сборка и смещение алтаря базы', () => {
    expect(ft.build).toBeGreaterThan(0);
    expect(Object.keys(ft.points).length).toBeGreaterThan(0);
    expect(ft.altarPad).toEqual({ x: 0, y: 1.25, z: 1.25 });
  });
  it('каждая точка — у своей метки шпиля, в пределах мира', () => {
    for (const [id, p] of Object.entries(ft.points)) {
      const m = map.points[Number(id)];
      expect(m, `метка ${id}`).toBeDefined();
      expect(m!.g).toBe('spire');
      expect(Math.abs(p.x - m!.x), `x ${id}`).toBeLessThanOrEqual(6);
      expect(Math.abs(p.z - m!.z), `z ${id}`).toBeLessThanOrEqual(6);
      expect(Number.isFinite(p.y)).toBe(true);
      expect(p.y).toBeGreaterThan(-100);
      expect(p.y).toBeLessThan(3000);
      expect(p.x).toBeGreaterThan(0);
      expect(p.x).toBeLessThan(map.size);
      expect(p.z).toBeGreaterThan(0);
      expect(p.z).toBeLessThan(map.size);
    }
  });
});
