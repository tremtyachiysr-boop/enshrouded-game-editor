// Сборщики данных над DumpSource дают те же байты, что лежат в src/data (папка и «память» дают одно и то же).
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { ASSETS, DUMP, EDITOR, LOCA } from '../../scripts/lib/paths';
import { folderSource } from '../../scripts/lib/folder-source';
import { memorySource } from '../../scripts/lib/dump-source';
import { buildEditorData, REQUIRED_TEXTS, REQUIRED_TYPES } from '../../scripts/lib/editor-data';

const has = existsSync(DUMP) && existsSync(LOCA) && existsSync(join(ASSETS, 'manifest.json'));
const d = has ? describe : describe.skip;
const dataDir = join(EDITOR, 'src', 'data');
const meta = () => JSON.parse(readFileSync(join(dataDir, 'game-version.json'), 'utf8'));
const compare = (data: Record<string, unknown>) => {
  expect(Object.keys(data)).toHaveLength(14);
  for (const [name, v] of Object.entries(data)) {
    expect(JSON.stringify(v) === readFileSync(join(dataDir, name), 'utf8'), name).toBe(true);
  }
};

d('сборщики данных (нужна выгрузка игры)', () => {
  it('folderSource даёт байты src/data', () => {
    compare(buildEditorData(folderSource(DUMP, LOCA, ASSETS), meta()));
  }, 180_000);

  it('memorySource из тех же данных даёт тот же результат', () => {
    const f = folderSource(DUMP, LOCA, ASSETS);
    const types: Record<string, any[]> = {};
    for (const t of REQUIRED_TYPES) types[t] = [...f.all(t)];
    const texts: Record<string, string> = {};
    for (const { type, guids } of REQUIRED_TEXTS) for (const g of guids) texts[`${type}/${g}`] = f.text(type, g)!;
    const m = memorySource({ types, texts, loca: { Ru_Ru: f.loca('Ru_Ru'), En_Us: f.loca('En_Us') }, textures: f.textures() });
    // Как в фоновом потоке окна программы: Node-шного Buffer там нет.
    const g = globalThis as { Buffer?: unknown };
    const saved = g.Buffer;
    g.Buffer = undefined;
    let data: Record<string, unknown>;
    try {
      data = buildEditorData(m, meta());
    } finally {
      g.Buffer = saved;
    }
    compare(data);
  }, 180_000);
});
