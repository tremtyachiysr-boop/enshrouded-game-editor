import { localNum } from '../../i18n/langs';
// Подсказка предмета: что он даёт (урон, броня, блок, характеристики, перки по улучшениям, описание).
// Принимает запись из сейва (ItemEntry) или «голый» предмет каталога ({ itemId, level? }): расчёты — core/rules/item-info.ts.
import { plainText } from '../../core/data/plain-text';
import type { ReactNode } from 'react';
import type { Catalog } from '../../core/data/catalog';
import { describeItem, descriptionValues, formatInfoValue, type ArmorType, type InfoLine, type ItemPerkView, type ItemRef } from '../../core/rules/item-info';
import { itemIcon } from '../character/item-view';
import statsUi from '../../data/stats-ui.json';
import { t, type Lang, type MessageKey } from '../../i18n';
import { Tooltip } from '../kit';
import { GameText } from '../kit/GameText';
import { rarityColor } from '../character/item-view';
import './item-tooltip.css';

type UiId = keyof typeof statsUi;

const num = (x: number, lang: Lang): string => {
  const s = String(Math.round(x * 10) / 10);
  return localNum(s, lang);
};

/** Подписи брони по типам — официальные строки игры («Физическая броня», «+ режущий урон»…). */
const ARMOR_LABEL: Record<ArmorType, UiId> = {
  physical: 'armorPhysical', magical: 'armorMagical',
  cut: 'resistancePhysicalCut', pierce: 'resistancePhysicalPierce', blunt: 'resistancePhysicalBlunt',
  fire: 'resistanceMagicalFire', ice: 'resistanceMagicalIce', lightning: 'resistanceMagicalLightning', fog: 'resistanceMagicalFog',
};
const ARMOR_ORDER: ArmorType[] = ['physical', 'magical', 'cut', 'pierce', 'blunt', 'fire', 'ice', 'lightning', 'fog'];

/** Строка интерфейса по динамическому ключу; нет подписи — undefined. */
const opt = (key: string, lang: Lang): string | undefined => t(key as MessageKey, lang) as string | undefined;

const Row = ({ label, value, dim }: { label: string; value: string; dim?: boolean }) => (
  <div className={`itip__row${dim ? ' itip__row--dim' : ''}`}><span>{label}</span><b>{value}</b></div>
);

function Perk({ p, cat, lang }: { p: ItemPerkView; cat: Catalog; lang: Lang }) {
  const tx = (key: number | undefined): string | undefined => (key === undefined ? undefined : cat.text(key, lang)?.trim());
  const title = tx(p.nameKey) ?? (p.rows[0] ? tx(p.rows[0].labelKey) : undefined) ?? '';
  // Строка перка с тем же названием, что и сам перк, — значение выводим рядом с названием, без повтора подписи.
  const inline = p.rows.find((r) => tx(r.labelKey) === title);
  const rest = p.rows.filter((r) => r !== inline);
  const values = [...p.armor.map((a) => `+${a.value}`), ...(inline ? [formatInfoValue(inline, lang)] : [])];
  const node = p.skill ? cat.skillNodes.get(p.skill.nodeId) : undefined;
  const nodeName = node ? tx(node.nameKey) : undefined;
  const desc = p.skill ? undefined : tx(p.descKey);
  return (
    <span className={`itip__perk${p.active ? '' : ' itip__perk--off'}`} data-active={p.active ? 'true' : 'false'}>
      <span className="itip__perk-line">
        <i className="itip__dot" aria-hidden>{p.active ? '✓' : ''}</i>
        {p.level != null && <span className="itip__perk-lv">{t('tip.perk.level', lang, { n: p.level })}</span>}
        <span className="itip__perk-name">{title}</span>
        {values.length > 0 && <b>{values.join(' ')}</b>}
      </span>
      {p.damage.map((x) => (
        <span key={x.type} className="itip__perk-sub">{`+${num(x.value, lang)} ${tx(x.labelKey) ?? x.type}`}</span>
      ))}
      {rest.map((r, i) => (
        <span key={i} className="itip__perk-sub">{`${tx(r.labelKey) ?? ''} ${formatInfoValue(r, lang)}`.trim()}</span>
      ))}
      {p.skill && (
        <span className="itip__perk-sub">
          {t('tip.perk.skill', lang, { n: p.skill.levels, name: nodeName ?? `#${p.skill.nodeId}` })}
        </span>
      )}
      {desc && <span className="itip__perk-sub itip__perk-desc"><GameText text={desc} /></span>}
      {!p.active && <span className="itip__perk-sub itip__perk-lock">{t('tip.perk.locked', lang, { n: p.unlockAt })}</span>}
    </span>
  );
}

const gemIcon = (itemId: number): string | null => itemIcon(itemId);
/** Число с одной цифрой после запятой, как в игре (119,6), целое — без дроби. */
const dec = (x: number, lang: Lang): string => {
  const s = String(Math.round(x * 10) / 10);
  return localNum(s, lang);
};
/** Подставляет значения в %k описания по порядку: время — секунды (7,1), числа — как есть (43). Без значений — текст как есть. */
function fillK(text: string | undefined, values: InfoLine[] | null, lang: Lang): string | undefined {
  if (!text || !values) return text;
  let i = 0;
  return text.replace(/%k/g, (m) => {
    const v = values[i++];
    if (!v) return m;
    return `<b>${v.fmt === 2 || v.fmt === 3 ? dec(v.value / 1000, lang) : dec(v.value, lang)}</b>`;
  });
}

export function ItemTooltip({ entry, cat, lang, extra }: { entry: ItemRef; cat: Catalog; lang: Lang; extra?: ReactNode }) {
  const d = describeItem(entry, cat);
  const text = (key: number | undefined): string | undefined => (key === undefined ? undefined : cat.text(key, lang)?.trim());
  const stat = (id: UiId): string => text(statsUi[id]) ?? id;
  const name = plainText(text(d.nameKey)) ?? cat.items.get(entry.itemId)?.debugName ?? `#${entry.itemId}`;
  const desc = fillK(text(d.descKey), descriptionValues(entry.itemId, d.level ?? 0, cat), lang);
  const gemDesc = d.gem ? fillK(text(d.gem.descKey), descriptionValues(d.gem.itemId, d.gem.level, cat), lang) : undefined;
  const rarity = d.rarity ? opt(`rarity.${d.rarity}`, lang) : undefined;
  const type = opt(`itype.${d.slot}`, lang) ?? opt(`icat.${d.category}`, lang);
  // Как в игре: «Уровень N/потолок», под ним редкость экземпляра и тип
  const levelLine = d.level != null && d.level > 0
    ? (d.levelCap != null ? t('item.levelCap', lang, { n: d.level, cap: d.levelCap }) : t('item.level', lang, { n: d.level }))
    : undefined;
  const meta = [rarity, type].filter(Boolean).join(' · ');
  const rowOf = (r: InfoLine, i: number) => <Row key={`${r.labelKey}:${i}`} label={text(r.labelKey) ?? ''} value={formatInfoValue(r, lang)} />;

  const armor = d.armor;
  const armorRows = armor ? ARMOR_ORDER.filter((k) => armor[k]).map((k) => (
    <Row key={k} label={stat(ARMOR_LABEL[k])} value={String(armor[k])} dim={k !== 'physical' && k !== 'magical'} />
  )) : [];
  const food = d.food ? { label: text(d.food.labelKey), type: text(d.food.typeKey) } : null;
  const showStats = !!food?.type || !!d.damage || armorRows.length > 0 || d.block != null || d.rows.length > 0;
  const upgradesLine = d.upgrades ? <span className="itip__sub">{t('tip.upgrades', lang, { a: d.upgrades.applied, m: d.upgrades.max })}</span> : null;
  const showFoot = !!d.durability || d.count != null || !!extra || !d.known || (!!d.upgrades && d.perks.length === 0);

  return (
    <span className="itip">
      <span className="itip__head">
        <b className="itip__name" style={{ color: rarityColor(d.rarity) }}>{name}</b>
        {levelLine && <span className="itip__meta itip__level">{levelLine}</span>}
        {meta && <span className="itip__meta">{meta}</span>}
      </span>
      {desc && <span className="itip__desc"><GameText text={desc} /></span>}
      {showStats && (
        <span className="itip__block">
          {/* Тип пищи (бафф игры): две еды одного типа не действуют вместе */}
          {food?.type && <Row label={food.label ?? ''} value={food.type} />}
          {d.damage && (
            <>
              {/* Как в игре: «Урон 119,6» / у лука «Сила 89,7» + «Свойственный 69»; по типам — «46 + 9,2» */}
              <Row label={t(d.damage.power ? 'tip.power' : 'tip.damage', lang)} value={dec(d.damage.total, lang)} />
              {d.damage.power && <Row label={t('tip.inherent', lang)} value={String(d.damage.base)} dim />}
              {d.damage.parts.map((p) => (
                <Row
                  key={p.type} label={text(p.labelKey) ?? p.type} dim
                  value={p.value || !p.extra.length
                    ? [String(p.value), ...p.extra.map((x) => dec(x, lang))].join(' + ')
                    : `+${p.extra.map((x) => dec(x, lang)).join(' + ')}`}
                />
              ))}
            </>
          )}
          {armorRows}
          {d.block != null && <Row label={stat('blockAttribute')} value={String(d.block)} />}
          {d.rows.map(rowOf)}
        </span>
      )}
      {d.gem && (
        <span className="itip__block itip__gem">
          {gemIcon(d.gem.itemId) && <img className="itip__gem-icon" src={gemIcon(d.gem.itemId)!} alt="" draggable={false} />}
          <span className="itip__gem-text">
            <span className="itip__sub">{t('tip.gem', lang)}</span>
            <b style={{ color: rarityColor(d.gem.rarity) }}>{plainText(text(d.gem.nameKey)) ?? `#${d.gem.itemId}`}</b>
            {d.gem.level > 0 && <span className="itip__meta">{t('item.level', lang, { n: d.gem.level })}</span>}
          </span>
          {gemDesc && <span className="itip__desc itip__gem-desc"><GameText text={gemDesc} /></span>}
        </span>
      )}
      {entry.color !== undefined && (
        <span className="itip__block">
          <span className="itip__sub">{t('inv.edit.color', lang)}</span>{' '}
          <b>{plainText(text(cat.items.get(entry.color)?.nameKey)) ?? `#${entry.color}`}</b>
        </span>
      )}
      {d.perks.length > 0 && (
        <span className="itip__block">
          {upgradesLine}
          {d.perks.map((p) => <Perk key={p.pos} p={p} cat={cat} lang={lang} />)}
        </span>
      )}
      {showFoot && (
        <span className="itip__block">
          {d.perks.length === 0 && upgradesLine}
          {d.durability && <Row label={t('tip.durability', lang)} value={`${Math.round(d.durability.value)} / ${Math.round(d.durability.max)}`} />}
          {d.count != null && <span>{t('item.count', lang, { n: d.count })}</span>}
          {extra}
          {!d.known && <span className="itip__warn">{t('item.unknown', lang, { id: entry.itemId })}</span>}
        </span>
      )}
    </span>
  );
}

/** Подсказка предмета при наведении/фокусе на children. Для рецептов и сундуков: <ItemHover entry={{ itemId }} …>. */
export function ItemHover({ entry, cat, lang, extra, children }: {
  entry: ItemRef; cat: Catalog; lang: Lang; extra?: ReactNode; children: ReactNode;
}) {
  return <Tooltip text={<ItemTooltip entry={entry} cat={cat} lang={lang} extra={extra} />} bubbleClassName="itip-bubble">{children}</Tooltip>;
}
