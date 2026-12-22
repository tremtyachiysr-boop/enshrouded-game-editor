import { useEffect, useRef, useState } from 'react';
import { LANGS, langInfo, type Lang } from '../../i18n/langs';

/**
 * Выбор языка: квадратная кнопка с кодом языка, список раскрывается ВВЕРХ (решение пользователя 21.12 —
 * единственный такой список: он стоит у нижнего края окна). Закрывается выбором, щелчком мимо и Esc.
 */
export function LangSelect({ lang, onLang, label }: { lang: Lang; onLang: (l: Lang) => void; label: string }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    if (!open) return;
    const shut = () => setOpen(false);
    const down = (e: PointerEvent) => { if (!ref.current?.contains(e.target as Node)) shut(); };
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); shut(); } };
    document.addEventListener('pointerdown', down, true);
    document.addEventListener('keydown', key, true);
    window.addEventListener('blur', shut);
    return () => {
      document.removeEventListener('pointerdown', down, true);
      document.removeEventListener('keydown', key, true);
      window.removeEventListener('blur', shut);
    };
  }, [open]);

  return (
    <span ref={ref} className="kit-lang">
      <button
        type="button" className="kit-lang__button" data-testid="lang-button" data-open={open ? 'true' : undefined}
        aria-haspopup="listbox" aria-expanded={open} aria-label={`${label}: ${langInfo(lang).name}`}
        onClick={() => setOpen((v) => !v)}
      >
        {langInfo(lang).short}
      </button>
      {open && (
        <ul className="kit-lang__list" role="listbox" aria-label={label} data-testid="lang-list">
          {LANGS.map((l) => (
            <li
              key={l.code} role="option" aria-selected={l.code === lang} lang={l.code} className="kit-lang__item"
              onClick={() => { setOpen(false); if (l.code !== lang) onLang(l.code); }}
            >
              <span className="kit-lang__code" aria-hidden="true">{l.short}</span>{l.name}
            </li>
          ))}
        </ul>
      )}
    </span>
  );
}
