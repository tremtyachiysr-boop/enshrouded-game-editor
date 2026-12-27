import { defineConfig } from 'vitest/config';

export default defineConfig({
  // тесты — всегда личная сборка (вшитые ассеты, трейнер на месте)
  define: { __GAME_DATA__: false, __APP_BUILD__: false },
  test: {
    include: ['test/**/*.test.{ts,tsx}', 'src/**/*.test.{ts,tsx}'],
    // jsdom для компонентов включается директивой @vitest-environment в самом файле
    environment: 'node',
    setupFiles: ['test/setup.ts'],
    // тяжёлые тесты интерфейса при полном прогоне идут дольше 5 с (все файлы сразу)
    testTimeout: 30000,
  },
  esbuild: { jsx: 'automatic' },
});
