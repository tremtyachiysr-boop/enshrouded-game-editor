// @vitest-environment node
// Все команды, которые интерфейс вызывает через invoke, есть в списке команд публичной сборки (src-tauri/src/main.rs).
// Иначе в публичном exe функция видна, но молча не работает (так было с телепортом в 1.0.0).
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

const ROOT = join(__dirname, '..', '..');

function sources(dir: string): string[] {
  return readdirSync(dir).flatMap((n) => {
    const p = join(dir, n);
    if (statSync(p).isDirectory()) return sources(p);
    return /\.tsx?$/.test(n) && !/\.test\.tsx?$/.test(n) ? [p] : [];
  });
}

function invoked(): Set<string> {
  const out = new Set<string>();
  for (const f of sources(join(ROOT, 'src'))) {
    for (const m of readFileSync(f, 'utf8').matchAll(/invoke(?:<[^(]*>)?\('([a-z_]+)'/g)) out.add(m[1]);
  }
  return out;
}

/** Команды из всех списков generate_handler! (общий + списки признаков сборки «public» и «game-data»). */
function publicCommands(): Set<string> {
  const main = readFileSync(join(ROOT, 'src-tauri', 'src', 'main.rs'), 'utf8');
  const out = new Set<string>();
  for (const block of main.matchAll(/generate_handler!\[([^\]]*)\]/g)) {
    for (const m of block[1]!.matchAll(/::([a-z_]+)\s*(?:,|$)/g)) out.add(m[1]!);
  }
  return out;
}

describe('команды публичной сборки', () => {
  it('всё, что вызывает интерфейс, зарегистрировано', () => {
    const pub = publicCommands();
    expect(pub.size).toBeGreaterThan(10);
    const missing = [...invoked()].filter((c) => !pub.has(c));
    expect(missing).toEqual([]);
  });
});
