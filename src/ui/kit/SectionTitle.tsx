import type { ReactNode } from 'react';

/** Заголовок группы: капитель между двумя разделителями игры; aside — счётчик или кнопка справа. */
export function SectionTitle({ children, aside }: { children: ReactNode; aside?: ReactNode }) {
  return (
    <h4 className="kit-heading">
      <span className="kit-heading__text">{children}</span>
      {aside != null && <span className="kit-heading__aside">{aside}</span>}
    </h4>
  );
}
