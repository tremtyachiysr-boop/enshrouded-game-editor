// Сборка каталогов из выгрузки игры в src/data/*.json (компактно, коммитятся). Логика — scripts/lib/editor-data.ts.
import { mkdirSync, writeFileSync, statSync, openSync, readSync, closeSync } from 'node:fs';
import { join } from 'node:path';
import { ASSETS, DUMP, LOCA, OUT_DATA as OUT, steamBuild } from './lib/paths';
import { folderSource } from './lib/folder-source';
import { buildEditorData, VERIFIED_BUILD } from './lib/editor-data';

/** «Версия сборки» из первых 4 КБ enshrouded.kfc: число перед `|^/`. Без папки игры данные не собираем. */
function kfcVersion(game: string | undefined): number {
  if (!game) throw new Error('Нет ENS_GAME (папка игры): номер «Версия сборки» берётся из enshrouded.kfc');
  const fd = openSync(join(game, 'enshrouded.kfc'), 'r');
  const head = Buffer.alloc(4096);
  const n = readSync(fd, head, 0, head.length, 0);
  closeSync(fd);
  const m = /(\d+)\|\^\//.exec(head.subarray(0, n).toString('latin1'));
  if (!m) throw new Error(`В заголовке ${join(game, 'enshrouded.kfc')} нет номера сборки`);
  return Number(m[1]);
}
// build — версия игры, как в главном меню («Версия сборки»): число из заголовка enshrouded.kfc папки игры ENS_GAME
// (её передаёт `ens patch`; руками — ENS_GAME=<папка игры>); steamBuild — buildid Steam (ENS_BUILD, иначе из имени
// папки выгрузки); verifiedBuild — версия, на которой сейвы редактора проверены в игре (вручную).
const data = buildEditorData(
  folderSource(DUMP, LOCA, ASSETS),
  { build: kfcVersion(process.env.ENS_GAME), steamBuild: steamBuild(), verifiedBuild: VERIFIED_BUILD },
  console.log,
);
mkdirSync(OUT, { recursive: true });
for (const [name, d] of Object.entries(data)) {
  const p = join(OUT, name);
  writeFileSync(p, JSON.stringify(d));
  console.log(`${name}: ${(statSync(p).size / 1024).toFixed(0)} КБ`);
}
const items = data['items.json'] as unknown[], nodes = data['skilltree.json'] as unknown[];
const flags = (data['knowledge.json'] as { skillPointFlags: unknown[] }).skillPointFlags;
console.log(`предметов ${items.length}, узлов ${nodes.length}, флагов ${flags.length}`);
