// Источник выгрузки из папок `ens dump` / `ens assets` (Node).
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { readExportFolder } from './export-reader';
import type { DumpSource } from './dump-source';

export function folderSource(dumpDir: string, locaDir: string, assetsDir: string): DumpSource {
  const loca = new Map<string, Record<string, string>>();
  let textures: { guid: string; name: string }[] | undefined;
  return {
    all: (type) => readExportFolder(dumpDir, type),
    text(type, guid) {
      const dir = join(dumpDir, type);
      const f = readdirSync(dir).find((n) => n.startsWith(guid));
      return f ? readFileSync(join(dir, f), 'utf8') : undefined;
    },
    loca(lang) {
      let l = loca.get(lang);
      if (!l) loca.set(lang, (l = JSON.parse(readFileSync(join(locaDir, `${lang}.json`), 'utf8'))));
      return l!;
    },
    textures() {
      return (textures ??= (JSON.parse(readFileSync(join(assetsDir, 'manifest.json'), 'utf8')) as { textures: { guid: string; name: string }[] }).textures);
    },
  };
}
