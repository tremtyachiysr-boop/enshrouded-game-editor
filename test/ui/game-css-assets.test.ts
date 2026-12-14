// В exe картинки `assets/ui/*.webp` из CSS берутся из кэша, извлечённого из игры (vite.config.ts,
// GAME_CSS_URL). Своя картинка в этой папке в exe не попадёт: значок Пламени и контур плашек рецептов
// пропали в тестовой 1.4 (14.12). Свои картинки держим рядом со стилем вкладки (`src/ui/<вкладка>/img`).
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { describe, expect, it } from 'vitest';

function files(dir: string): string[] {
  return readdirSync(dir).flatMap((n) => {
    const p = join(dir, n);
    return statSync(p).isDirectory() ? files(p) : [p];
  });
}

// Список извлечения есть только в рабочей копии (в публичном репозитории картинок игры нет).
const MANIFEST = resolve(__dirname, '../../src/assets/manifest.json');

describe('картинки интерфейса из игры', () => {
  it.skipIf(!existsSync(MANIFEST))('каждая assets/ui/*.webp из стилей есть в списке извлечения из игры', () => {
    const extracted = new Set(Object.keys(JSON.parse(readFileSync(MANIFEST, 'utf8')).ui as Record<string, unknown>));
    const missing = new Set<string>();
    for (const f of files(resolve(__dirname, '../../src')).filter((p) => p.endsWith('.css'))) {
      for (const m of readFileSync(f, 'utf8').matchAll(/assets\/ui\/([\w.-]+)\.webp/g)) {
        if (!extracted.has(m[1])) missing.add(`${m[1]} (${f})`);
      }
    }
    expect([...missing]).toEqual([]);
  });
});
