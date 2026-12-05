/** Переключатель в стиле игры: зелёный с галочкой / красный с крестом. */
export function Toggle({ checked, onChange, label, disabled = false }: {
  checked: boolean;
  onChange: (value: boolean) => void;
  label: string;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      className={`kit-toggle ${checked ? 'kit-toggle--on' : 'kit-toggle--off'}`}
      onClick={() => onChange(!checked)}
    >
      <span className="kit-toggle__track" aria-hidden="true"><span className="kit-toggle__glow" /></span>
      <span className="kit-toggle__label">{label}</span>
    </button>
  );
}
