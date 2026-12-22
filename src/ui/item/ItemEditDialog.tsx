// Окно «Предмет»: иконка, живая подсказка и поля правки (количество, редкость, уровень, улучшения, прочность, жидкость, самоцвет, краска).
// Показываются только поля, которые есть у записи: набор флагов записи не меняется. Данные приходят целиком
// от хранилища, поэтому подсказка пересчитывается сразу после каждой правки.
import { useMemo } from 'react';
import type { Catalog } from '../../core/data/catalog';
import { gemOf } from '../../core/rules/item-info';
import type { ItemEntry } from '../../core/save/character-view';
import { isPaintable, rarityOptions, upgradesCap, type ItemPatch } from '../../core/save/inventory-edit';
import { levelBounds, RARITY_NAMES, baseBounds, levelCap } from '../../core/rules/item-rarity';
import { t, type Lang, type MessageKey } from '../../i18n';
import { ItemSlot } from '../character/ItemSlot';
import { heldKey, itemName, rarityColor, shownItem } from '../character/item-view';
import { Button, Modal, NumberField } from '../kit';
import { ItemTooltip } from './ItemTooltip';
import './item-edit.css';

/** Для надетого предмета: вместо «Дублировать» — «Снять» (в инвентарь) и «Заменить» (выбор подходящего). */
export type EquipActions = { onUnequip: () => void; canUnequip: boolean; onReplace: () => void };

export function ItemEditDialog({ open, entry, cat, lang, onEdit, onAction, onRemove, onClose, equip }: {
  open: boolean;
  entry: ItemEntry;
  cat: Catalog;
  lang: Lang;
  onEdit: (change: { count?: number; patch?: ItemPatch }) => void;
  /** «Починить», «Наполнить», «Дублировать». */
  onAction: (action: 'repair' | 'refill' | 'duplicate') => void;
  onRemove: () => void;
  onClose: () => void;
  equip?: EquipActions;
}) {
  const def = cat.items.get(entry.itemId);
  const gems = useMemo(() => [...cat.items.values()]
    .filter((d) => d.category === 'WeaponGem' && d.nameKey !== undefined && cat.text(d.nameKey, lang))
    .sort((a, b) => itemName(cat, a.id, lang).localeCompare(itemName(cat, b.id, lang), lang)), [cat, lang]);
  const palettes = useMemo(() => [...cat.items.values()]
    .filter((d) => d.category === 'ColorPalette' && d.nameKey !== undefined && cat.text(d.nameKey, lang))
    .sort((a, b) => itemName(cat, a.id, lang).localeCompare(itemName(cat, b.id, lang), lang)), [cat, lang]);
  if (!def) return null;
  const shown = shownItem(cat, entry.itemId);

  const lv = baseBounds(def, entry.upgradesMax);
  const applied = entry.upgradesApplied ?? 0;
  const rarities = def.tpl ? rarityOptions(entry, cat) : [];
  // Недоступные редкости — серые, с объяснением (игра не делает этот вариант предмета такой редкости).
  const someOff = rarities.some((o) => !o.enabled);
  const loot = /_Loot$/i.test(def.debugName);
  const liquidMax = entry.liquidMax ?? def.liquidMax ?? 0;
  const gem = gemOf(entry.gem);
  const gemDef = gem ? cat.items.get(gem.itemId) : undefined;
  const gemLv = (gemDef && levelBounds(gemDef)) ?? { min: 1, max: 105 };
  const setGem = (id: number, level?: number) =>
    onEdit({ patch: { gem: id ? { itemId: id, level: level ?? gem?.level ?? entry.level ?? 1 } : null } });

  return (
    <Modal open={open} onClose={onClose} title={t('inv.edit.title', lang)} lang={lang} wide>
      <div className="item-edit">
        <div className="item-edit__view">
          <ItemSlot entry={entry} cat={cat} lang={lang} size={72} />
          <div className="item-edit__tip">
            {/* как в ячейке: молот с выбранным блоком, посох с жителем, инструмент с выбранным размером */}
            <ItemTooltip entry={{ ...entry, itemId: shown.id }} cat={cat} lang={lang}
              extra={shown.held ? <span>{t(heldKey(shown.held.kind), lang, { name: itemName(cat, shown.held.id, lang) })}</span> : undefined} />
          </div>
        </div>
        <div className="item-edit__fields">
          {def.maxStack > 1 && (
            <NumberField label={t('inv.edit.count', lang)} lang={lang} value={entry.count} min={1} max={def.maxStack} maxButton
              onChange={(count) => onEdit({ count })} />
          )}
          {entry.upgradesMax !== undefined && rarities.filter((o) => o.enabled).length > 1 && (
            <label className="item-edit__label">
              <span>{t('inv.edit.rarity', lang)}</span>
              <select
                className="kit-input item-edit__select item-edit__rarity" value={rarities.find((o) => o.selected)?.rarity ?? 0}
                style={{ color: rarityColor(RARITY_NAMES[rarities.find((o) => o.selected)?.rarity ?? 0]) }}
                onChange={(e) => onEdit({ patch: { rarity: Number(e.target.value) } })}
              >
                {rarities.map((o) => (
                  <option key={o.rarity} value={o.rarity} disabled={!o.enabled} style={{ color: rarityColor(RARITY_NAMES[o.rarity]) }}>
                    {t(`rarity.${RARITY_NAMES[o.rarity]}` as MessageKey, lang)}{o.enabled ? '' : ` — ${t('inv.edit.rarityOff', lang)}`}
                  </option>
                ))}
              </select>
              {someOff && <span className="item-edit__note">{t(loot ? 'inv.edit.rarityOffLoot' : 'inv.edit.rarityOffHint', lang)}</span>}
            </label>
          )}
          {entry.level !== undefined && (
            <div>
              <NumberField label={t('inv.edit.level', lang)} lang={lang} value={entry.level}
                min={Math.min((lv?.min ?? 1) + applied, entry.level)} max={Math.max((lv?.max ?? 105) + applied, entry.level)}
                onChange={(level) => onEdit({ patch: { level } })} />
              <div className="item-edit__note">
                {t('inv.edit.levelNote', lang, { b: entry.level - applied, u: applied, cap: levelCap(entry.level, applied, entry.upgradesMax) })}
              </div>
            </div>
          )}
          {entry.upgradesApplied !== undefined && (
            <NumberField label={t('inv.edit.upgrades', lang)} lang={lang} value={applied} min={0}
              max={upgradesCap(entry, cat)} onChange={(upgradesApplied) => onEdit({ patch: { upgradesApplied } })} />
          )}
          {entry.durability !== undefined && (
            <div className="item-edit__with-btn">
              <NumberField label={t('inv.edit.durability', lang)} lang={lang} value={entry.durability} min={0}
                max={entry.durabilityMax ?? entry.durability} onChange={(durability) => onEdit({ patch: { durability } })} />
              <button type="button" className="kit-inline-button" disabled={entry.durability >= (entry.durabilityMax ?? entry.durability)} onClick={() => onAction('repair')}>{t('inv.edit.repair', lang)}</button>
            </div>
          )}
          {entry.liquid !== undefined && (
            <div className="item-edit__with-btn">
              <NumberField label={t('inv.edit.liquid', lang)} lang={lang} value={entry.liquid} min={0} max={Math.max(liquidMax, entry.liquid)}
                onChange={(liquid) => onEdit({ patch: { liquid } })} />
              <button type="button" className="kit-inline-button" disabled={entry.liquid >= liquidMax} onClick={() => onAction('refill')}>{t('inv.edit.refill', lang)}</button>
            </div>
          )}
          {entry.gem !== undefined && (
            <div className="item-edit__gem">
              <label className="item-edit__label">
                <span>{t('inv.edit.gem', lang)}</span>
                <select className="kit-input item-edit__select" value={gem?.itemId ?? 0} onChange={(e) => setGem(Number(e.target.value))}>
                  <option value={0}>{t('inv.edit.gemNone', lang)}</option>
                  {/* самоцвет из сейва, которого нет среди камней каталога, остаётся выбранным */}
                  {gem && !gems.some((g) => g.id === gem.itemId) && <option value={gem.itemId}>{itemName(cat, gem.itemId, lang)}</option>}
                  {gems.map((g) => <option key={g.id} value={g.id}>{itemName(cat, g.id, lang)}</option>)}
                </select>
              </label>
              {gem && (
                <NumberField label={t('inv.edit.gemLevel', lang)} lang={lang} value={gem.level}
                  min={Math.min(gemLv.min, gem.level)} max={Math.max(gemLv.max, gem.level)}
                  onChange={(level) => setGem(gem.itemId, level)} />
              )}
            </div>
          )}
          {(isPaintable(def) || entry.color !== undefined) && (
            <label className="item-edit__label">
              <span>{t('inv.edit.color', lang)}</span>
              <select className="kit-input item-edit__select item-edit__color" value={entry.color ?? 0}
                onChange={(e) => onEdit({ patch: { color: Number(e.target.value) || null } })}>
                <option value={0}>{t('inv.edit.colorNone', lang)}</option>
                {/* краска из сейва, которой нет в каталоге, остаётся выбранной */}
                {entry.color !== undefined && !palettes.some((p) => p.id === entry.color) &&
                  <option value={entry.color}>{itemName(cat, entry.color, lang)}</option>}
                {palettes.map((p) => <option key={p.id} value={p.id}>{itemName(cat, p.id, lang)}</option>)}
              </select>
            </label>
          )}
        </div>
      </div>
      <div className="kit-button-group kit-button-group--row item-edit__actions">
        {equip ? (
          <>
            <Button variant="info" disabled={!equip.canUnequip} onClick={equip.onUnequip}
              title={t(equip.canUnequip ? 'inv.edit.unequipHint' : 'inv.edit.unequipNoRoom', lang)}>{t('inv.edit.unequip', lang)}</Button>
            <Button variant="primary" onClick={equip.onReplace}>{t('inv.edit.replace', lang)}</Button>
          </>
        ) : (
          <Button variant="info" onClick={() => onAction('duplicate')}>{t('inv.edit.duplicate', lang)}</Button>
        )}
        <Button variant="danger" onClick={onRemove}>{t('inv.edit.remove', lang)}</Button>
        <Button variant="success" autoFocus onClick={onClose}>{t('inv.edit.done', lang)}</Button>
      </div>
    </Modal>
  );
}
