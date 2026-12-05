// Закрытые ключи подписи файлов поддержки (%USERPROFILE%\.ens-keys\*.key, вне проекта) не должны оказаться
// в exe ни текстом, ни байтами. Проверка сборки (scripts/dist.mjs).
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';

export function checkNoPrivateKeys(exe) {
  const dir = resolve(process.env.USERPROFILE ?? '', '.ens-keys');
  if (!existsSync(dir)) {
    console.log('Проверка ключей пропущена: на этой машине нет папки .ens-keys.');
    return;
  }
  const bin = readFileSync(exe);
  for (const f of readdirSync(dir).filter((n) => n.endsWith('.key'))) {
    const text = readFileSync(resolve(dir, f), 'utf8').trim();
    if (bin.includes(Buffer.from(text)) || bin.includes(Buffer.from(text, 'base64'))) {
      console.error(`В exe найден закрытый ключ ${f}!`);
      process.exit(1);
    }
  }
  console.log('Проверка: закрытых ключей подписи в exe нет.');
}
