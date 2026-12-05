// Сборка exe (выпуск «1.0»): данные, картинки, шрифт Harmonique и карта игры не вшиты — программа считает их
// из установленной игры при первом запуске (кэш в %LOCALAPPDATA%). После сборки — проверка, что в exe нет
// материалов игры и закрытых ключей.
//   npm run dist        → src-tauri/target/release/enshrouded-save-editor.exe
//   npm run dist:test   → src-tauri/target-test/release/… (тестовый exe для проверки в игре: функции «держать»,
//                         ещё не проверенные в игре, включены — признак trainer-unverified; никуда не выкладывать)
import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { resolve } from 'node:path';
import { checkNoPrivateKeys } from './lib/check-keys.mjs';
import { checkNoGameFiles } from './lib/check-game-files.mjs';

const test = process.argv.includes('--test');
const target = resolve(test ? 'src-tauri/target-test' : 'src-tauri/target');
const exe = resolve(target, 'release/enshrouded-save-editor.exe');
const env = { ...process.env, CARGO_TARGET_DIR: target };
const run = (cmd, args) => {
  const r = spawnSync(cmd, args, { stdio: 'inherit', env, shell: true });
  if (r.status !== 0) process.exit(r.status ?? 1);
};
run('npx', ['tauri', 'build', '--no-bundle', ...(test ? ['--', '--features', 'trainer-unverified'] : [])]);
if (!existsSync(exe)) {
  console.error(`Сборка прошла, но exe не найден: ${exe}`);
  process.exit(1);
}
checkNoPrivateKeys(exe);
checkNoGameFiles(exe);
console.log(`Готово: ${exe}`);
