// Предпросмотр в браузере: тестовые сейвы в памяти и ядро сейва в WebAssembly. В сборку программы (exe) не попадает:
// main.tsx подключает этот модуль только вне сборки Tauri (`__APP_BUILD__`).
import type { Root } from 'react-dom/client';
import { App } from './ui/App';
import { previewPlatform } from './platform/preview';
import fixtureUrl from '../test/fixtures/preview-character.ksd?url';
import worldFixtureUrl from '../test/fixtures/preview-world.ksd?url';

export async function startPreview(root: Root) {
  const load = async (url: string) => new Uint8Array(await (await fetch(url)).arrayBuffer());
  const [fixture, worldFixture] = await Promise.all([load(fixtureUrl), load(worldFixtureUrl)]);
  const platform = previewPlatform({ fixture, worldFixture });
  root.render(<App platform={platform} />);
}
