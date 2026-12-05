// Точка входа сборки exe (vite.config.ts подставляет её вместо src/main.tsx; разработка — src/main.tsx на эталоне).
// Сначала окно первого запуска готовит данные из игры, и только потом загружаются модули редактора:
// их данные (`src/data/*.json`) в этой сборке берутся из `globalThis.__ENS_DATA__`.
import { createRoot } from 'react-dom/client';
import { installAppLike } from '../ui/shell/app-like';
import { RevealOnMount } from '../ui/shell/reveal';
import { WindowFrame } from '../ui/shell/TitleBar';
import { FirstRun } from './FirstRun';
import { drawMissingTiles, loadTileList } from './tiles';
import '../ui/fonts.css';
import '../ui/theme.css';
import '../ui/kit/kit.css';
import '../ui/kit/ornament.css';

async function start() {
  const root = createRoot(document.getElementById('root')!);
  installAppLike(window, import.meta.env.DEV);
  await new Promise<void>((ready) => root.render(<WindowFrame><FirstRun onReady={ready} /></WindowFrame>));
  const [{ App }, { tauriPlatform }] = await Promise.all([import('../ui/App'), import('../platform/tauri')]);
  const tiles = await loadTileList();
  // Окно скрыто, пока данные грузятся из готового кэша: показываем сразу редактор.
  root.render(<WindowFrame><App platform={tauriPlatform()} /><RevealOnMount /></WindowFrame>);
  // Плитки подробной карты — в фоне, когда редактор уже открыт.
  if (tiles) setTimeout(() => void drawMissingTiles(tiles), 5000);
}
void start();
