// Ячейка предмета: иконка на подложке цвета редкости, количество, уровень; пустая — силуэт или пусто.
// caption — карточка с подписью под иконкой (экипировка, быстрый доступ); без неё — плитка (инвентарь).
import type { CSSProperties, MouseEvent as ReactMouseEvent, PointerEvent as ReactPointerEvent } from 'react';
import type { Catalog } from '../../core/data/catalog';
import type { ItemEntry } from '../../core/save/character-view';
import { t, type Lang } from '../../i18n';
import { Marquee, Tooltip } from '../kit';
import { ItemTooltip } from '../item/ItemTooltip';
import { gemOf } from '../../core/rules/item-info';
import { entryRarity } from '../../core/rules/item-rarity';
import { hasItem, heldKey, itemIcon, itemName, rarityColor, shownItem, uiImage } from './item-view';
import './inventory.css';

export function ItemSlot({ entry, cat, lang, size, silhouette, label, cellKey, caption = false, onClick, onPointerDown, onContextMenu, emptyLabel, dragging = false, selected = false }: {
  entry: ItemEntry | null;
  cat: Catalog;
  lang: Lang;
  /** Сторона иконки в px; без неё размер берётся из CSS (--slot-size контейнера). */
  size?: number;
  /** Имя текстуры силуэта для пустого слота (manifest.ui). */
  silhouette?: string;
  /** Подпись слота для подсказки пустой ячейки. */
  label?: string;
  cellKey?: string;
  /** Карточка с подписью: название предмета, у пустой — название слота. */
  caption?: boolean;
  /** Щелчок; событие — чтобы узнать Ctrl и Shift (выделение нескольких ячеек). */
  onClick?: (e: ReactMouseEvent<HTMLElement>) => void;
  /** Начало перетаскивания (инвентарь): pointer events, см. cell-drag.ts. */
  onPointerDown?: (e: ReactPointerEvent<HTMLElement>) => void;
  /** Правая кнопка: контекстное меню ячейки. */
  onContextMenu?: (e: ReactMouseEvent<HTMLElement>) => void;
  /** Подпись для кнопки пустой ячейки (без подсказки). */
  emptyLabel?: string;
  /** Ячейка-источник идущего перетаскивания. */
  dragging?: boolean;
  /** Ячейка выделена (Ctrl, Shift): золотая рамка и галочка. */
  selected?: boolean;
}) {
  const filled = hasItem(entry);
  // Чертёж блока показываем как строительный молот с выбранным блоком, жителя — как посох призыва с ним (так в игре)
  const shown: ReturnType<typeof shownItem> = filled ? shownItem(cat, entry.itemId) : { id: 0 };
  const held = shown.held;
  const shownId = shown.id;
  const def = filled ? cat.items.get(shownId) : undefined;
  const unknown = filled && !def;
  const rarityName = filled ? entryRarity(def, entry.upgradesMax) : undefined; // редкость экземпляра, не каталожная
  const name = filled ? itemName(cat, shownId, lang) : '';
  const heldName = held ? itemName(cat, held.id, lang) : '';
  const icon = filled ? itemIcon(shownId) : null;
  const gem = filled ? gemOf(entry.gem) : null;
  const gemIconSrc = gem ? itemIcon(gem.itemId) : null;
  const ariaName = held ? `${name} — ${heldName}` : name;
  const style = {
    ...(size ? { '--slot-size': `${size}px` } : {}),
    '--slot-rarity': rarityColor(rarityName),
  } as CSSProperties;
  const body = (
    <>
      <span className="item-slot__art">
        {filled && icon && <img className="item-slot__icon" src={icon} alt="" draggable={false} />}
        {filled && !icon && <span className="item-slot__letter" aria-hidden>{unknown ? '?' : (name[0] ?? '?').toUpperCase()}</span>}
        {!filled && silhouette && <img className="item-slot__silhouette" src={uiImage(silhouette)} alt="" draggable={false} />}
        {/* пустая ячейка, которую можно заполнить, — плюсик в центре (половина ячейки) */}
        {!filled && onClick && <span className="item-slot__plus" aria-hidden />}
        {filled && <span className="item-slot__stripe" aria-hidden />}        {filled && entry.count > 1 && <span className="item-slot__count">{entry.count}</span>}
        {filled && entry.level != null && entry.level > 0 && <span className="item-slot__level">{entry.level}</span>}
        {unknown && <span className="item-slot__unknown" aria-hidden>?</span>}
        {selected && <span className="item-slot__check" aria-hidden />}
        {/* Вставленный самоцвет — значок в углу, как в игре */}
        {filled && gem && gemIconSrc && <img className="item-slot__gem" src={gemIconSrc} alt="" draggable={false} />}
      </span>
      {caption && <span className="item-slot__caption" aria-hidden><Marquee>{filled ? name : label}</Marquee></span>}
    </>
  );
  const common = {
    className: `item-slot${caption ? ' item-slot--card' : ''}`, style, 'data-filled': filled ? 'true' : 'false',
    'data-unknown': unknown ? 'true' : undefined, 'data-cell': cellKey, 'data-rarity': rarityName,
    'data-dragging': dragging ? 'true' : undefined, 'data-selected': selected ? 'true' : undefined, 'data-draggable': onPointerDown && filled ? 'true' : undefined,
  };
  const inner = onClick
    ? <button type="button" {...common} aria-pressed={selected || undefined} aria-label={filled ? ariaName : (label ?? emptyLabel)} onClick={onClick} onPointerDown={onPointerDown} onContextMenu={onContextMenu}>{body}</button>
    : <div {...common} role="img" aria-label={filled ? ariaName : label}>{body}</div>;
  // Подсказка «что даёт вещь»: общий компонент ItemTooltip (молот + «Выбран блок», посох + «Призывает»)
  const text = filled ? (
    <ItemTooltip
      entry={{ ...entry, itemId: shownId }} cat={cat} lang={lang}
      extra={held ? <span>{t(heldKey(held.kind), lang, { name: heldName })}</span> : undefined}
    />
  ) : label;
  return text ? <Tooltip text={text} bubbleClassName={filled ? 'itip-bubble' : undefined}>{inner}</Tooltip> : inner;
}
