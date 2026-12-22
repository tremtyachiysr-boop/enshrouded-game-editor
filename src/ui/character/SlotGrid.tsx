// Сетка ячеек предметов: заголовок «занято/всего» и ячейки ItemSlot с правкой (клик, перенос, правая кнопка).
// Общая для инвентаря персонажа и сундуков мира: раскладку (ключи ячеек) и записи даёт вызывающий.
import type { ReactNode } from 'react';
import type { Catalog } from '../../core/data/catalog';
import type { ItemEntry } from '../../core/save/character-view';
import type { Lang } from '../../i18n';
import { SectionTitle } from '../kit';
import { cellEditable, cellMenuHandler, type CellEdit } from './cell-edit';
import type { CellSelect } from './cell-select';
import { ItemSlot } from './ItemSlot';
import './inventory.css';

export function SlotGrid({ title, bigTitle = false, keys, entryOf, cat, lang, size, edit, select, bar, testId, fromOf, after }: {
  title: string;
  /** Крупный заголовок по центру (сундук). */
  bigTitle?: boolean;
  /** Ключи ячеек по порядку показа. */
  keys: string[];
  entryOf: (key: string) => ItemEntry | null;
  cat: Catalog;
  lang: Lang;
  size?: number;
  edit?: CellEdit;
  /** Выделение нескольких ячеек (Ctrl, Shift); только инвентарь и сундуки. */
  select?: CellSelect;
  /** Строка действий над выделенным — под заголовком. */
  bar?: ReactNode;
  testId?: string;
  /** Пометка ячейки (data-from), напр. ячейки рюкзака. */
  fromOf?: (key: string) => string | undefined;
  /** Что показать в сетке после последней ячейки (напр. кнопка улучшения сундука). */
  after?: ReactNode;
}) {
  const used = keys.filter((k) => entryOf(k)).length;
  return (
    <section className="inv">
      <SectionTitle size={bigTitle ? 'lg' : 'normal'} center={bigTitle} aside={`${used}/${keys.length}`}>{title}</SectionTitle>
      {bar}
      <div className="inv__grid" data-testid={testId}>
        {keys.map((key) => {
          const entry = entryOf(key);
          const on = edit && cellEditable(entry);
          return (
            <div key={key} className="inv__cell" data-from={fromOf?.(key)}>
              <ItemSlot
                cellKey={key} entry={entry} cat={cat} lang={lang} size={size}
                onClick={on ? (e) => { if (!select?.click(key, { ctrl: e.ctrlKey || e.metaKey, shift: e.shiftKey })) edit.open(key); } : undefined}
                selected={select?.marked(key)}
                onPointerDown={on && entry ? (e) => edit.drag.start(key, e) : undefined}
                onContextMenu={cellMenuHandler(edit, on, key)}
                emptyLabel={edit?.label} dragging={edit?.drag.dragging === key}
              />
            </div>
          );
        })}
        {after}
      </div>
    </section>
  );
}
