// Настройки миникарты (шестерёнка в правом нижнем углу карты, решение 31.12). Хранятся в окне программы;
// окно миникарты получает их событием. Модуль без текстов и данных игры: его грузит и окно миникарты.

export type Corner = 'top-left' | 'top-right' | 'bottom-left' | 'bottom-right';
export const CORNERS: Corner[] = ['top-left', 'top-right', 'bottom-left', 'bottom-right'];

export type MinimapSettings = {
  /** Сочетание показа и скрытия (коды клавиш через «+», например `Ctrl+Shift+KeyM`). */
  toggle: string;
  /** Диаметр, пиксели экрана (логические). */
  size: number;
  corner: Corner;
  /** Отступ от угла экрана по горизонтали и вертикали, пиксели. */
  dx: number;
  dy: number;
  /** Прозрачность, % (0 — непрозрачная). */
  transparency: number;
  /** Масштаб: пикселей экрана на метр мира. Север всегда сверху, мышь проходит сквозь миникарту (решение 31.12). */
  scale: number;
};

export const SIZE_MIN = 120;
export const SIZE_MAX = 600;
export const OFFSET_MAX = 4000;
export const TRANSPARENCY_MAX = 80;
export const SCALE_MIN = 0.1;
export const SCALE_MAX = 3;

/** По умолчанию: справа вверху, где у игры свободно; сочетания с Ctrl+Shift — их в игре нет. */
export const DEFAULT_SETTINGS: MinimapSettings = {
  toggle: 'Ctrl+Shift+KeyM',
  size: 260, corner: 'top-right', dx: 40, dy: 40, transparency: 10, scale: 0.5,
};

const STORE_KEY = 'map.minimap';

const num = (v: unknown, min: number, max: number, def: number, round = true): number => {
  if (typeof v !== 'number' || !Number.isFinite(v)) return def;
  const r = round ? Math.round(v) : v;
  return Math.min(max, Math.max(min, r));
};

export const clampScale = (s: number): number => (Number.isFinite(s) ? Math.min(SCALE_MAX, Math.max(SCALE_MIN, s)) : DEFAULT_SETTINGS.scale);

/** Привести сохранённое к допустимому: чужое и сломанное — значения по умолчанию. */
export function sanitize(v: unknown): MinimapSettings {
  const o = (v && typeof v === 'object' ? v : {}) as Partial<Record<keyof MinimapSettings, unknown>>;
  const d = DEFAULT_SETTINGS;
  const key = (k: unknown, def: string) => (typeof k === 'string' && k.length > 0 && k.length < 64 ? k : def);
  return {
    toggle: key(o.toggle, d.toggle),
    size: num(o.size, SIZE_MIN, SIZE_MAX, d.size),
    corner: CORNERS.includes(o.corner as Corner) ? (o.corner as Corner) : d.corner,
    dx: num(o.dx, 0, OFFSET_MAX, d.dx),
    dy: num(o.dy, 0, OFFSET_MAX, d.dy),
    transparency: num(o.transparency, 0, TRANSPARENCY_MAX, d.transparency),
    scale: typeof o.scale === 'number' ? clampScale(o.scale) : d.scale,
  };
}

export function loadSettings(): MinimapSettings {
  try { return sanitize(JSON.parse(localStorage.getItem(STORE_KEY) ?? 'null')); } catch { return DEFAULT_SETTINGS; }
}
export function saveSettings(s: MinimapSettings): void {
  try { localStorage.setItem(STORE_KEY, JSON.stringify(s)); } catch { /* не страшно: останутся прежние */ }
}

/** Клавиши, которые можно задать без Ctrl и Alt: их нет в обычном наборе текста и в игре. */
const ALONE = /^(F([1-9]|1[0-2])|Pause|ScrollLock)$/;
const MODIFIER = /^(Control|Shift|Alt|Meta|OS)(Left|Right)?$/;
/** Коды клавиш, которые понимает системная регистрация сочетаний. */
const KNOWN = /^(Key[A-Z]|Digit[0-9]|F([1-9]|1[0-2])|Numpad[0-9]|Numpad(Add|Subtract|Multiply|Divide|Decimal)|Arrow(Up|Down|Left|Right)|Home|End|PageUp|PageDown|Insert|Delete|Backquote|Minus|Equal|BracketLeft|BracketRight|Backslash|Semicolon|Quote|Comma|Period|Slash|Pause|ScrollLock|Space|Tab|Enter|Backspace)$/;

export type KeyPress = { code: string; ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean };

/**
 * Сочетание из нажатия: `Ctrl+Alt+Shift+<код>`. null — нажат только модификатор (ждём дальше);
 * 'bad' — так нельзя (клавиша без Ctrl/Alt заняла бы обычную клавишу во всех программах, Win — у системы).
 */
export function shortcutFromKey(e: KeyPress): string | 'bad' | null {
  if (MODIFIER.test(e.code)) return null;
  if (e.metaKey || !KNOWN.test(e.code)) return 'bad';
  if (!e.ctrlKey && !e.altKey && !ALONE.test(e.code)) return 'bad';
  return [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.code].filter(Boolean).join('+');
}

/** Как показать сочетание: `Ctrl + Shift + M`. */
export function shortcutLabel(s: string): string {
  return s.split('+').map((p) => p.replace(/^Key([A-Z])$/, '$1').replace(/^Digit(\d)$/, '$1').replace(/^Numpad(\d)$/, 'Num $1')
    .replace(/^Arrow(\w+)$/, '$1')).join(' + ');
}
