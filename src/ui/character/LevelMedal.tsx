// Медальон уровня — он же поле ввода: − и + по бокам, число внутри щита можно набрать с клавиатуры
// (у уровня Пламени — только кнопки: typed={false}, число не поле ввода — решение пользователя 30.12).
// Правила ввода как у NumberField: проверка при blur/Enter, мусор → прежнее значение, ограничение [min, max].
import { useEffect, useId, useState } from 'react';
import { t, type Lang } from '../../i18n';
import { clampInput } from '../kit';
import './character.css';

export function LevelMedal({ value, min, max, onChange, label, lang, disabled = false, testId, flame = false, typed = true }: {
  value: number; min: number; max: number; onChange: (v: number) => void; label: string; lang: Lang; disabled?: boolean; testId?: string;
  /** Значок огня за числом (уровень Пламени) вместо щита уровня персонажа. */
  flame?: boolean;
  /** Число можно набрать с клавиатуры; false — меняется только кнопками − и +. */
  typed?: boolean;
}) {
  const id = useId();
  const [text, setText] = useState(String(value));
  useEffect(() => { setText(String(value)); }, [value]);
  const commit = () => {
    const v = clampInput(text, value, min, max);
    setText(String(v));
    if (v !== value) onChange(v);
  };
  const step = (d: number) => {
    const v = Math.min(max, Math.max(min, value + d));
    if (v !== value) onChange(v);
  };
  return (
    <div className="char-medal-field">
      <button type="button" className="kit-icon-button kit-icon-button--sm kit-icon-button--round char-medal-field__step" title={t('kit.decrease', lang)} aria-label={t('kit.decrease', lang)}
        disabled={disabled || value <= min} onClick={() => step(-1)}><StepIcon plus={false} /></button>
      <div className={flame ? 'char-medal char-medal--flame' : 'char-medal'}>
        <span className="char-medal__ornament" aria-hidden="true" />
        <span className="char-medal__badge" aria-hidden="true" />
        <label className="char-medal__label" htmlFor={id}>{label}</label>
        {typed ? (
          <input
            id={id} className="char-medal__input" type="text" inputMode="numeric" value={text} size={2} disabled={disabled} data-testid={testId}
            onChange={(e) => setText(e.target.value)} onBlur={commit}
            onFocus={(e) => e.currentTarget.select()}
            onKeyDown={(e) => { if (e.key === 'Enter') commit(); }}
          />
        ) : (
          <output id={id} className="char-medal__input char-medal__input--static" data-testid={testId}>{value}</output>
        )}
      </div>
      <button type="button" className="kit-icon-button kit-icon-button--sm kit-icon-button--round char-medal-field__step" title={t('kit.increase', lang)} aria-label={t('kit.increase', lang)}
        disabled={disabled || value >= max} onClick={() => step(1)}><StepIcon plus /></button>
    </div>
  );
}

/** Значок шага: SVG, чтобы минус и плюс стояли ровно по центру кнопки независимо от метрик шрифта. */
function StepIcon({ plus }: { plus: boolean }) {
  return (
    <svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true">
      <path d={plus ? 'M1 6H11M6 1V11' : 'M1 6H11'} stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
    </svg>
  );
}
