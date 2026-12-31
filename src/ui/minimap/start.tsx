// Запуск окна миникарты (`index.html?minimap=1`): своя страница без окна программы и её рамки.
import type { Root } from 'react-dom/client';
import { MinimapWindow } from './MinimapWindow';

export function startMinimap(root: Root): void {
  document.documentElement.classList.add('mm-root');
  root.render(<MinimapWindow />);
}
