import { createRoot } from 'react-dom/client';
import { App } from './ui/App';
import { Showcase } from './ui/kit/Showcase';
import { tauriPlatform } from './platform/tauri';
import { installAppLike } from './ui/shell/app-like';
import { RevealOnMount } from './ui/shell/reveal';
import { WindowFrame } from './ui/shell/TitleBar';

// В приложении Tauri работаем с настоящими сейвами, в браузере — на предпросмотре.
async function start() {
  const root = createRoot(document.getElementById('root')!);
  // ?minimap=1 — окно миникарты поверх игры (создаёт Rust, src-tauri/src/minimap.rs)
  if (new URLSearchParams(location.search).get('minimap') === '1') {
    installAppLike(window, import.meta.env.DEV);
    const { startMinimap } = await import('./ui/minimap/start');
    startMinimap(root);
    return;
  }
  // ?kit=1 — витрина дизайн-системы
  if (new URLSearchParams(location.search).get('kit') === '1') {
    root.render(<Showcase />);
    return;
  }
  if ('__TAURI_INTERNALS__' in window) {
    // Окно программы — без браузерного меню и клавиш; инструменты разработчика только в отладке.
    installAppLike(window, import.meta.env.DEV);
    const platform = tauriPlatform();
    // Своя рамка окна: заголовок с кнопками — над всеми экранами программы.
    root.render(<WindowFrame><App platform={platform} /><RevealOnMount /></WindowFrame>);
    return;
  }
  // Сборка программы (exe): предпросмотра и тестовых сейвов в ней нет — ветка вырезается при сборке.
  if (!__APP_BUILD__) {
    const { startPreview } = await import('./preview-start');
    // В предпросмотре заголовок тоже виден (кнопки там ничего не делают).
    await startPreview({ render: (node) => root.render(<WindowFrame>{node}</WindowFrame>), unmount: () => root.unmount() });
  }
}
void start();
