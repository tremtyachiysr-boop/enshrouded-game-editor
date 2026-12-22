/** Переключатель «одно из двух»: слева и справа — надписи, между ними наш переключатель. Он зелёный в обоих
 *  положениях; ручка стоит у выбранной надписи, выбранная надпись яркая (слова пользователя 21.12). */
export function PairSwitch<T extends string>({ value, left, right, onChange, label }: {
  value: T;
  left: { value: T; label: string };
  right: { value: T; label: string };
  onChange: (value: T) => void;
  /** Что переключаем — для экранных подписей. */
  label: string;
}) {
  const isRight = value === right.value;
  return (
    <div className="kit-pair" role="group" aria-label={label}>
      <button type="button" className="kit-pair__label" aria-pressed={!isRight} onClick={() => onChange(left.value)}>{left.label}</button>
      <button type="button" className={`kit-pair__track${isRight ? ' kit-pair__track--right' : ''}`} aria-label={label}
        title={isRight ? right.label : left.label} onClick={() => onChange(isRight ? left.value : right.value)} />
      <button type="button" className="kit-pair__label" aria-pressed={isRight} onClick={() => onChange(right.value)}>{right.label}</button>
    </div>
  );
}
