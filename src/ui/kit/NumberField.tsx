import { useEffect, useId, useState } from 'react';
import { t, type Lang } from '../../i18n';
import { clampInput } from './clamp';

/** Числовое поле: текст редактируется свободно, значение проверяется при blur/Enter. */
export function NumberField({ value, min, max, onChange, label, lang = 'ru', maxButton = false, step: by = 1 }: {
  /** Кнопка «Макс.» — сразу поставить максимум (например, полная стопка). */
  maxButton?: boolean;
  /** Шаг кнопок «−»/«+» (по умолчанию 1). */
  step?: number;
  value: number;
  min: number;
  max: number;
  onChange: (value: number) => void;
  label: string;
  lang?: Lang;
}) {
  const id = useId();
  const [text, setText] = useState(String(value));
  useEffect(() => { setText(String(value)); }, [value]);

  const commit = () => {
    const v = clampInput(text, value, min, max);
    setText(String(v));
    if (v !== value) onChange(v); // Enter, затем blur не должны вызвать onChange дважды
  };
  const step = (d: number) => {
    const v = Math.min(max, Math.max(min, value + d * by));
    if (v !== value) onChange(v);
  };

  return (
    <div className="kit-number">
      <label className="kit-number__label" htmlFor={id}>{label}</label>
      <div className="kit-number__row">
        <button type="button" className="kit-number__step" title={t('kit.decrease', lang)} disabled={value <= min} onClick={() => step(-1)}>−</button>
        <input
          id={id}
          className="kit-number__input"
          type="text"
          inputMode="numeric"
          value={text}
          onChange={(e) => setText(e.target.value)}
          onBlur={commit}
          onKeyDown={(e) => { if (e.key === 'Enter') commit(); }}
        />
        <button type="button" className="kit-number__step" title={t('kit.increase', lang)} disabled={value >= max} onClick={() => step(1)}>+</button>
        {maxButton && (
          <button type="button" className="kit-number__max" title={t('kit.toMax', lang)} disabled={value >= max} onClick={() => onChange(max)}>
            {t('kit.max', lang)}
          </button>
        )}
      </div>
    </div>
  );
}
