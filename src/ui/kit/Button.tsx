import type { ReactNode } from 'react';

export type ButtonVariant = 'primary' | 'secondary' | 'danger' | 'success' | 'info';

/** Кнопка из слоёв: основа, орнамент, свечение при наведении. */
export function Button({ variant = 'secondary', size = 'normal', disabled = false, autoFocus = false, title, onClick, children }: {
  variant?: ButtonVariant;
  /** small — компактная кнопка для узких панелей. */
  size?: 'normal' | 'small';
  disabled?: boolean;
  /** Фокус по умолчанию в модальном окне (Modal ищет [data-autofocus]). */
  autoFocus?: boolean;
  /** Всплывающая подсказка (атрибут title). */
  title?: string;
  onClick?: () => void;
  children: ReactNode;
}) {
  return (
    <button type="button" className={`kit-button kit-button--${variant}${size === 'small' ? ' kit-button--small' : ''}`} disabled={disabled} title={title} data-autofocus={autoFocus || undefined} onClick={disabled ? undefined : onClick}>
      <span className="kit-button__glow" aria-hidden="true" />
      <span className="kit-button__ornament" aria-hidden="true" />
      <span className="kit-button__label">{children}</span>
    </button>
  );
}
