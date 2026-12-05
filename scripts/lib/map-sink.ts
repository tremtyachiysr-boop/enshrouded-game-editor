// Приёмник картинок для Node: пишет WebP в src/assets через `ens image` (ImageQueue).
import { join } from 'node:path';
import { ImageQueue, runImages } from './images';
import type { ImageSink } from './map-source';

/** Копит картинки; `queue.run()` сжимает их одним вызовом `ens image`. Итоговые байты — как у прежних сборщиков. */
export function queueSink(outRoot: string): { sink: ImageSink; queue: ImageQueue } {
  const queue = new ImageQueue();
  const sink: ImageSink = (rel, px, quality, alphaQuality) => {
    queue.add({ src: px, out: join(outRoot, rel), quality, ...(px.channels === 4 ? { alphaQuality } : {}) });
  };
  return { sink, queue };
}

/** Каждая картинка сразу отдельным вызовом `ens image` (плитки: потоков и так по числу ядер). */
export function immediateSink(outRoot: string, after?: (out: string) => void): ImageSink {
  return (rel, px, quality, alphaQuality) => {
    const out = join(outRoot, rel);
    runImages([{ src: px, out, quality, ...(px.channels === 4 ? { alphaQuality } : {}) }]);
    after?.(out);
  };
}
