// Сверка сборки WASM на папке сохранений (файлы только читаются):
//   node roundtrip.mjs <папка>
// Для каждого *.ksd и *.ksd.backup-*: parse -> build должен дать исходные байты.
// Дополнительно для файлов персонажа: правка уровня через JSON -> build -> parse.
//
// Перед запуском собрать обвязку (из папки editor; версия wasm-bindgen-cli = версии в Cargo.lock):
//   cargo build -p ens-save-wasm --target wasm32-unknown-unknown --release
//   wasm-bindgen --target nodejs --out-dir crates/ens-save-wasm/pkg <target>/wasm32-unknown-unknown/release/ens_save_wasm.wasm
//   echo '{ "type": "commonjs" }' > crates/ens-save-wasm/pkg/package.json
// Последняя строка нужна, потому что корневой package.json объявляет "type": "module".
import { readdirSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { join } from 'node:path';

const require = createRequire(import.meta.url);
const { parse, build } = require('./pkg/ens_save_wasm.js');

const root = process.argv[2];
if (!root) {
  console.error('использование: node roundtrip.mjs <папка с файлами *.ksd>');
  process.exit(2);
}

function listSaves(dir, out = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) listSaves(path, out);
    else if (entry.name.endsWith('.ksd') || entry.name.includes('.ksd.backup-')) out.push(path);
  }
  return out;
}

const files = listSaves(root).sort();
const failures = [];
let same = 0;
let edited = 0;
let editable = 0;

for (const path of files) {
  try {
    const bytes = readFileSync(path);
    const json = parse(bytes);
    const out = build(bytes, json);
    if (Buffer.compare(bytes, Buffer.from(out)) === 0) same += 1;
    else failures.push(`${path}: parse -> build: байты отличаются`);

    const model = JSON.parse(json);
    const index = model.blocks.findIndex((b) => b.body.kind === 'character');
    if (index >= 0) {
      editable += 1;
      const level = model.blocks[index].body.level + 1;
      model.blocks[index].body.level = level;
      const again = JSON.parse(parse(build(bytes, JSON.stringify(model))));
      const rest = again.blocks.every((b, i) => i === index || b.raw === model.blocks[i].raw);
      if (again.blocks[index].body.level === level && rest) edited += 1;
      else failures.push(`${path}: правка уровня не сохранилась`);
    }
  } catch (e) {
    failures.push(`${path}: ${e.message ?? e}`);
  }
}

console.log(`файлов: ${files.length}`);
console.log(`parse -> build байт в байт: ${same}/${files.length}`);
console.log(`правка уровня -> build -> parse: ${edited}/${editable}`);
for (const line of failures) console.log(`ОШИБКА: ${line}`);
process.exit(failures.length === 0 && files.length > 0 ? 0 : 1);
