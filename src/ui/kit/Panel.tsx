import type { ReactNode } from 'react';

export type PanelVariant = 'full' | 'simple' | 'minimal';

/** Панель: full — золотая рамка на тёмном узоре, simple/minimal — только линии сверху и снизу. */
export function Panel({ title, variant = 'full', children }: { title?: string; variant?: PanelVariant; children: ReactNode }) {
  return (
    <section className={`kit-panel kit-panel--${variant}`}>
      {title && <h3 className="kit-panel__title">{title}</h3>}
      <div className="kit-panel__body">{children}</div>
    </section>
  );
}
