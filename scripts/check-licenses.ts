// Проверка лицензий npm-пакетов по package-lock.json.
// Пакеты, попадающие в программу (prod), проверяются строго; инструменты сборки (dev) — шире, но без GPL/AGPL/LGPL/SSPL.
// Запуск: npx tsx scripts/check-licenses.ts   (код выхода 1 при нарушениях)
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const EDITOR = join(dirname(fileURLToPath(import.meta.url)), '..');
const PROD = new Set(['MIT', 'Apache-2.0', 'BSD-2-Clause', 'BSD-3-Clause', 'ISC', 'Zlib', '0BSD', 'CC0-1.0', 'BSL-1.0', 'Unicode-3.0']);
const DEV_EXTRA = new Set(['BlueOak-1.0.0', 'Python-2.0', 'CC-BY-4.0', 'CC-BY-3.0', 'Unlicense', 'MPL-2.0', 'Apache-2.0 WITH LLVM-exception']);
const FORBIDDEN = /\b(A?GPL|LGPL|SSPL)/i;

type Pkg = { version?: string; license?: string | { type?: string }; dev?: boolean; optional?: boolean; link?: boolean };
const lock = JSON.parse(readFileSync(join(EDITOR, 'package-lock.json'), 'utf8')) as { packages: Record<string, Pkg> };

function licenseOf(path: string, p: Pkg): string {
  if (p.license) return typeof p.license === 'string' ? p.license : (p.license.type ?? '');
  const f = join(EDITOR, path, 'package.json');
  if (!existsSync(f)) return '';
  const j = JSON.parse(readFileSync(f, 'utf8')) as { license?: string | { type?: string } };
  return typeof j.license === 'string' ? j.license : (j.license?.type ?? '');
}

// выражение SPDX: «A OR B» — достаточно одной разрешённой; «A AND B» — все
function ok(expr: string, allowed: Set<string>): boolean {
  const e = expr.replace(/[()]/g, ' ').trim();
  if (!e) return false;
  if (/\bOR\b/.test(e)) return e.split(/\s+OR\s+/).some((x) => ok(x, allowed));
  if (/\bAND\b/.test(e)) return e.split(/\s+AND\s+/).every((x) => ok(x, allowed));
  return allowed.has(e) && !FORBIDDEN.test(e);
}

const bad: string[] = [];
let prod = 0, dev = 0;
for (const [path, p] of Object.entries(lock.packages)) {
  if (!path || p.link) continue;
  const name = path.slice(path.lastIndexOf('node_modules/') + 'node_modules/'.length);
  const lic = licenseOf(path, p);
  const isDev = !!p.dev;
  if (isDev) dev++; else prod++;
  const allowed = isDev ? new Set([...PROD, ...DEV_EXTRA]) : PROD;
  if (!ok(lic, allowed)) bad.push(`${isDev ? 'dev ' : 'prod'}  ${name}@${p.version ?? '?'}  лицензия: ${lic || '(нет)'}`);
}
console.log(`пакетов: prod ${prod}, dev ${dev}`);
if (bad.length) { console.error('Нарушения:\n' + bad.join('\n')); process.exit(1); }
console.log('лицензии npm в порядке');
