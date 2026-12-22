// Кнопка «на всё окно» в правом верхнем углу дерева навыков (решение пользователя 05.12):
// дерево разворачивается на всю область окна программы в той же рамке; выход — та же кнопка или Esc.
// Esc не перехватываем, пока открыто меню или окно: сначала закрывается оно.
import { useEffect } from 'react';
import { t, type Lang } from '../../i18n';
import './tree-full.css';

/** Открыто ли сейчас окно или меню поверх программы (их Esc важнее). */
function overlayOpen(): boolean {
  return !!document.querySelector('[role="dialog"], [role="menu"], .kit-modal__backdrop');
}

/** Esc сворачивает развёрнутое дерево, если нет открытых окон и меню. */
export function useTreeFullEsc(full: boolean, close: () => void) {
  useEffect(() => {
    if (!full) return;
    const key = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || e.defaultPrevented || overlayOpen()) return;
      e.preventDefault();
      close();
    };
    document.addEventListener('keydown', key);
    return () => document.removeEventListener('keydown', key);
  }, [full, close]);
}

export function TreeFullButton({ full, onToggle, lang }: { full: boolean; onToggle: () => void; lang: Lang }) {
  const label = t(full ? 'tree.full.close' : 'tree.full.open', lang);
  return (
    <button type="button" className="kit-icon-button tree-full-btn" aria-label={label} title={label} aria-pressed={full}
      onClick={onToggle} onMouseDown={(e) => e.stopPropagation()}>
      {full ? (
        // свернуть: уголки внутрь
        <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
          <path d="M6 1v5H1M10 1v5h5M6 15v-5H1M10 15v-5h5" />
        </svg>
      ) : (
        // развернуть: уголки наружу
        <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
          <path d="M1 6V1h5M15 6V1h-5M1 10v5h5M15 10v5h-5" />
        </svg>
      )}
    </button>
  );
}

// Деление середины «Персонажа» (решение пользователя 21.12): по умолчанию дереву 40 % видимой области, остальное —
// быстрому доступу и инвентарю; кнопка справа внизу дерева возвращает прежнюю высоту дерева и обратно. Выбор запоминается.
const SPLIT_KEY = 'ens.treeSplit';
export type TreeSplit = 'low' | 'tall';
export const loadTreeSplit = (): TreeSplit => { try { return localStorage.getItem(SPLIT_KEY) === 'tall' ? 'tall' : 'low'; } catch { return 'low'; } };
export const saveTreeSplit = (v: TreeSplit) => { try { localStorage.setItem(SPLIT_KEY, v); } catch { /* не страшно */ } };

export function TreeSplitButton({ split, onToggle, lang }: { split: TreeSplit; onToggle: () => void; lang: Lang }) {
  const label = t(split === 'low' ? 'tree.split.tall' : 'tree.split.low', lang);
  return (
    <button type="button" className="kit-icon-button tree-split-btn" aria-label={label} title={label} data-testid="tree-split"
      onClick={onToggle} onMouseDown={(e) => e.stopPropagation()}>
      {/* линия раздела и стрелка: вниз — дерево станет выше, вверх — ниже */}
      <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
        {split === 'low' ? <path d="M1 3h14M8 6v8M4.5 10.5L8 14l3.5-3.5" /> : <path d="M1 13h14M8 10V2M4.5 5.5L8 2l3.5 3.5" />}
      </svg>
    </button>
  );
}
