// Общая подготовка тестов: стартовая страница «Что умеет» при запуске не показывается, чтобы App сразу
// открывал режим (многие тесты подменяют localStorage сами). Показ при запуске проверяет test/ui/home-page.test.tsx.
// Ядро сейва (WASM) создаётся синхронно, до первого теста.
import { readFileSync } from 'node:fs';
import { vi } from 'vitest';
import { initSync } from '../src/core/save/wasm/ens_save_wasm.js';

initSync({ module: readFileSync('src/core/save/wasm/ens_save_wasm_bg.wasm') });

vi.mock('../src/ui/shell/HomePage', async (orig) => ({
  ...(await orig<typeof import('../src/ui/shell/HomePage')>()),
  loadHomeAtStart: () => false,
}));
