import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

// Читает по одному файлу за раз (без загрузки всей папки в память).
export function* readExportFolder(exportDir: string, folder: string): Generator<any> {
  const dir = join(exportDir, folder);
  for (const name of readdirSync(dir)) {
    if (!name.endsWith('.json')) continue;
    yield JSON.parse(readFileSync(join(dir, name), 'utf8'));
  }
}
