/** true — сборка фронтенда для exe (`tauri build`): предпросмотр в браузере вырезается. См. vite.config.ts. */
declare const __APP_BUILD__: boolean;

/** true — сборка exe (выпуск «1.0»): данные из установленной игры, см. src/boot/; false — разработка и тесты (эталон с диска). */
declare const __GAME_DATA__: boolean;
