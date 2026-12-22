// Быстрый доступ: ячейки main 16–31, две страницы по 8.
// Широкая центральная колонка — обе страницы в один ряд с разделителем; узкая — одна страница и переключатель
// (container query по .char-tab__center, см. inventory.css). Обе страницы всегда в разметке, неактивная помечена data-active="false".
import { useState } from 'react';
import type { Catalog } from '../../core/data/catalog';
import type { CharacterData } from '../../core/save/character-view';
import { entryAt, keyOf } from '../../core/save/inventory-cells';
import { t, type Lang } from '../../i18n';
import { SectionTitle } from '../kit';
import { cellEditable, cellMenuHandler, type CellEdit } from './cell-edit';
import { ItemSlot } from './ItemSlot';
import { uiImage } from './item-view';
import './inventory.css';

const FIRST = 16;
const PER_PAGE = 8;

export function ActionBar({ character, cat, lang, size, edit }: {
  character: Pick<CharacterData, 'equipment' | 'main' | 'extra'>; cat: Catalog; lang: Lang; size?: number; edit?: CellEdit;
}) {
  const [page, setPage] = useState(0);
  return (
    <section className="actionbar">
      <SectionTitle>{t('actionbar.title', lang)}</SectionTitle>
      <div className="actionbar__row">
        <div className="actionbar__cells" aria-label={t('actionbar.title', lang)}>
          {[0, 1].map((p) => (
            <div key={p} className="actionbar__group" data-page={p + 1} data-active={page === p ? 'true' : 'false'}>
              <span className="actionbar__group-label" aria-hidden="true">{p + 1}</span>
              <div className="actionbar__group-cells">
                {Array.from({ length: PER_PAGE }, (_, i) => {
                  const key = keyOf('main', FIRST + p * PER_PAGE + i);
                  const entry = entryAt(character, key);
                  const on = edit && cellEditable(entry);
                  return (
                    <ItemSlot
                      key={key} cellKey={key} entry={entry} cat={cat} lang={lang} size={size} caption
                      onClick={on ? () => edit.open(key) : undefined}
                      onPointerDown={on && entry ? (e) => edit.drag.start(key, e) : undefined}
                      onContextMenu={cellMenuHandler(edit, on, key)}
                      emptyLabel={edit?.label} dragging={edit?.drag.dragging === key}
                    />
                  );
                })}
              </div>
            </div>
          ))}
        </div>
        <div className="actionbar__pages">
          {[0, 1].map((p) => (
            <button
              key={p} type="button" className="kit-icon-button kit-icon-button--sm actionbar__page" aria-pressed={page === p}
              aria-label={t('actionbar.page', lang, { n: p + 1 })} onClick={() => setPage(p)}
            >
              <img src={uiImage(page === p ? 'actionbar_page_active' : 'actionbar_page_inactive')} alt="" draggable={false} />
            </button>
          ))}
        </div>
      </div>
    </section>
  );
}
