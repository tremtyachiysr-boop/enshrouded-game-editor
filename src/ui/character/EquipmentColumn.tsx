// Колонка экипировки: «Броня» (5–9 и щит 12), «Аксессуары» (кольца 10–11), «Снаряжение» (крюк, планер, рюкзак 13–15)
// и свёртываемый ряд «Внешний вид» (0–4). Названия групп — как в локализации игры.
// С edit ячейки правятся (ключи `equipment:N`): клик — окно «Предмет» или выбор подходящего, перетаскивание — как в инвентаре.
import type { PointerEvent as ReactPointerEvent } from 'react';
import type { Catalog } from '../../core/data/catalog';
import type { CharacterData } from '../../core/save/character-view';
import { keyOf } from '../../core/save/inventory-cells';
import { t, type Lang } from '../../i18n';
import { Panel, SectionTitle } from '../kit';
import { cellEditable, type CellEdit } from './cell-edit';
import { ItemSlot } from './ItemSlot';
import { ARMOR_SLOTS, GEAR_SLOTS, JEWELRY_SLOTS, VANITY_SLOTS, hasItem, type SlotKind } from './item-view';
import './inventory.css';

export function EquipmentColumn({ character, cat, lang, size, edit }: {
  character: Pick<CharacterData, 'equipment'>; cat: Catalog; lang: Lang; size?: number; edit?: CellEdit;
}) {
  const at = (slot: number) => character.equipment.find((e) => e.slot === slot && hasItem(e)) ?? null;
  const count = (slots: SlotKind[]) => `${slots.filter((s) => at(s.slot)).length}/${slots.length}`;
  const slotProps = (slot: number) => {
    const key = keyOf('equipment', slot);
    const entry = at(slot);
    const on = edit && cellEditable(entry);
    return {
      cellKey: key, entry,
      onClick: on ? () => edit.open(key) : undefined,
      onPointerDown: on && entry ? (e: ReactPointerEvent<HTMLElement>) => edit.drag.start(key, e) : undefined,
      dragging: edit?.drag.dragging === key,
    };
  };
  const cards = (slots: SlotKind[]) => (
    <div className="equip__cards">
      {slots.map((s) => (
        <div key={s.slot} data-worn={s.slot} className="equip__cell">
          <ItemSlot {...slotProps(s.slot)} cat={cat} lang={lang} size={size} silhouette={s.silhouette} label={t(s.label, lang)} caption />
        </div>
      ))}
    </div>
  );
  return (
    <Panel>
      <div className="equip">
        <section className="equip__group" data-group="armor">
          <SectionTitle aside={count(ARMOR_SLOTS)}>{t('equip.armor', lang)}</SectionTitle>
          {cards(ARMOR_SLOTS)}
        </section>
        <section className="equip__group" data-group="jewelry">
          <SectionTitle aside={count(JEWELRY_SLOTS)}>{t('equip.jewelry', lang)}</SectionTitle>
          {cards(JEWELRY_SLOTS)}
        </section>
        <section className="equip__group" data-group="gear">
          <SectionTitle aside={count(GEAR_SLOTS)}>{t('equip.gear', lang)}</SectionTitle>
          {cards(GEAR_SLOTS)}
        </section>
        <details className="equip__group equip__vanity" data-group="vanity" open>
          <summary><SectionTitle aside={count(VANITY_SLOTS)}>{t('equip.vanity', lang)}</SectionTitle></summary>
          <div className="equip__vanity-row">
            {VANITY_SLOTS.map((s) => (
              <div key={s.slot} data-vanity={s.slot} className="equip__cell">
                <ItemSlot {...slotProps(s.slot)} cat={cat} lang={lang} silhouette={s.silhouette}
                  label={`${t('equip.vanity', lang)}: ${t(s.label, lang)}`} />
              </div>
            ))}
          </div>
        </details>
      </div>
    </Panel>
  );
}
