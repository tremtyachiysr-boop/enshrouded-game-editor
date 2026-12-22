import type { ReactNode } from 'react';

/** Заголовок блока: капитель между двумя разделителями игры; aside — счётчик или кнопка справа.
 *  size lg — крупный (название сундука); center — по центру, линии тают в обе стороны. */
export function SectionTitle({ children, aside, size = 'normal', center = false }: { children: ReactNode; aside?: ReactNode; size?: 'normal' | 'lg'; center?: boolean }) {
  return (
    <h4 className={`kit-heading${size === 'lg' ? ' kit-heading--lg' : ''}${center ? ' kit-heading--center' : ''}`}>
      <span className="kit-heading__text">{children}</span>
      {aside != null && <span className="kit-heading__aside">{aside}</span>}
    </h4>
  );
}
