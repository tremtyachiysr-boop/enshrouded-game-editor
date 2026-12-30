// Окно выбора предмета: поиск по имени (ру/англ), вид, редкости и тиры ярлыками, сетка иконок с подсказкой, количество.
// Не знает про инвентарь: отдаёт выбор через onConfirm(itemId, count, rarity) — переиспользуется для сундуков.
// У предмета, который бывает разной редкости, — своя иконка на каждую редкость (решение 30.12): нажатая иконка
// и есть редкость создания. Ярлыки редкости только отбирают иконки; ничего не включено — все.
// allow — строгий фильтр (ячейка экипировки): группы, сеты, тиры, поиск и подсказки строятся только из подходящих.
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type MouseEvent as ReactMouseEvent } from 'react';
import { pairText } from '../../core/data/game-text';
import type { Catalog } from '../../core/data/catalog';
import type { ItemDef } from '../../core/data/types';
import { itemLabel, cellLabel, GROUP_ORDER, SETS_GROUP, buildSets, byRarity, filterCells, filterSets, groupPickable, pickableItems, sectionCells, tierOf, type PickCell, type PickSet, type PickVariant, type RarityCell } from '../../core/data/pickable';
import { describeItem } from '../../core/rules/item-info';
import { RARITY_NAMES, allowedRarities, catalogRarity, createdRarity, creatableRarities } from '../../core/rules/item-rarity';
import type { ItemEntry } from '../../core/save/character-view';
import { t, type Lang, type MessageKey } from '../../i18n';
import { ItemSlot } from '../character/ItemSlot';
import { hasItemIcon, rarityColor } from '../character/item-view';
import { Button, ChipSelect, Modal, NumberField, SectionTitle, Select } from '../kit';
import './item-edit.css';

const SHOWN = 240; // сколько ячеек рисуем: полный каталог — тысячи, остальное доступно через поиск
const SUGGEST = 10; // подсказки под полем поиска — только когда совпадений не больше 10

/** Запись для иконки: рамка — той редкости, с которой предмет встанет (`rarity`; нет — как встанет без выбора). */
const asEntry = (itemId: number, cat: Catalog, rarity?: number): ItemEntry => {
  const def = cat.items.get(itemId);
  const r = def?.tpl ? rarity ?? createdRarity(def) : undefined;
  return { slot: 0, itemId, count: 1, flags: 0, ...(def && r !== undefined && r !== catalogRarity(def) ? { upgradesMax: r + 1 } : {}) };
};

/** Выбранный предмет: id и редкость, с которой его создать (иконка своей редкости). */
export type Pick = { itemId: number; rarity: number };
const samePick = (a: Pick, b: Pick) => a.itemId === b.itemId && a.rarity === b.rarity;
/** Тиры ярлыками: T1…T7, затем «без тира» (0) — решение 30.12. */
const TIER_ORDER = [1, 2, 3, 4, 5, 6, 7, 0];

/** Части сета одного вида: «крафт» — без пометки «добыча», «добыча» — варианты _Loot (нет — обычный). */
export function setPartIds(set: PickSet, mode: 'craft' | 'loot'): number[] {
  return set.parts.map((c) => {
    const vs = c.variants.filter((v) => !set.tier || v.tier === set.tier);
    const pool = vs.length ? vs : c.variants;
    const loot = pool.find((v) => v.kind === 'loot');
    const plain = pool.find((v) => v.kind !== 'loot');
    return (mode === 'loot' ? loot ?? plain : plain ?? loot)!.item.def.id;
  });
}
/** Редкость сета — каталожная редкость его частей (без пометки «добыча»): редкий сет добавляется целиком редким. */
export function rarityOfSet(set: PickSet, cat: Catalog): number {
  return Math.max(0, ...setPartIds(set, 'craft').map((id) => { const d = cat.items.get(id); return d ? catalogRarity(d) : 0; }));
}
/** Можно ли добавить сет этого вида с редкостью r: каждая часть допускает r (у «добычи» редкость бывает запрещена). */
export const setAllows = (set: PickSet, mode: 'craft' | 'loot', r: number, cat: Catalog): boolean =>
  setPartIds(set, mode).every((id) => { const d = cat.items.get(id); return !!d && (!d.tpl || allowedRarities(d).includes(r)); });
/** Сет для кнопки «Добавить сет»: id частей и редкость. Вид выбираем сами, без вопроса пользователю: обычные части,
 *  а если они не бывают нужной редкости — «добыча»; ни те ни другие — кнопки нет (null). */
export function setToAdd(set: PickSet, cat: Catalog, wanted?: number): { ids: number[]; rarity: number } | null {
  const r = wanted ?? rarityOfSet(set, cat);
  const mode = setAllows(set, 'craft', r, cat) ? 'craft' : setAllows(set, 'loot', r, cat) ? 'loot' : null;
  return mode ? { ids: setPartIds(set, mode), rarity: r } : null;
}

/** «T7 · Воин / Маг» — тир и классы сета (без тира или класса — только то, что есть); при включённых ярлыках редкости — и редкость. */
const setMeta = (set: PickSet, lang: Lang, rarity?: number): string =>
  [set.tier ? `T${set.tier}` : '', set.classes.map((c) => t(`inv.pick.cls.${c}` as MessageKey, lang)).join(' / '),
    rarity !== undefined ? t(`rarity.${RARITY_NAMES[rarity]}` as MessageKey, lang) : ''].filter(Boolean).join(' · ');

/** Чем вариант отличается от соседей: крафт/добыча, тир, уровень, редкость, ключевые статы (урон/броня из describeItem). */
function variantFacts(v: PickVariant, cat: Catalog, lang: Lang, rarity?: number): string[] {
  const def = v.item.def, out: string[] = [];
  if (v.kind) out.push(t(`inv.pick.kind.${v.kind}` as MessageKey, lang));
  if (v.tier) out.push(`T${v.tier}`);
  const lo = def.levelMin ?? 0, hi = def.levelMax ?? 0;
  if (hi > 0) out.push(t('inv.pick.level', lang, { lv: lo === hi ? String(hi) : `${lo}–${hi}` }));
  out.push(t(`rarity.${RARITY_NAMES[rarity ?? (def.tpl ? createdRarity(def) : catalogRarity(def))]}` as MessageKey, lang) ?? def.rarity);
  if (hi > 0) {
    const d = describeItem({ itemId: def.id, level: hi }, cat);
    if (d.damage) out.push(`${t('inv.pick.dmg', lang)} ${d.damage.base}`);
    if (d.armor && (d.armor.physical || d.armor.magical)) out.push(`${t('inv.pick.armor', lang)} ${d.armor.physical ?? 0}/${d.armor.magical ?? 0}`);
  }
  return out;
}

/** Мультивыбор: клик выбирает или снимает предмет (той редкости, чья иконка нажата); больше limit выбрать нельзя (свободных ячеек). */
export type PickMulti = { limit: number; onConfirm: (items: Pick[]) => void };

export function ItemPickerDialog({ open, cat, lang, title, confirmLabel, allow, onConfirm, onConfirmSet, onClose, multi }: {
  open: boolean;
  cat: Catalog;
  lang: Lang;
  title?: string;
  confirmLabel?: string;
  /** Только подходящие предметы (напр. по слоту ячейки экипировки). Передавать стабильную функцию (useMemo/useCallback). */
  allow?: (def: ItemDef) => boolean;
  onConfirm: (itemId: number, count: number, rarity: number) => void;
  /** Сет целиком (только при добавлении в инвентарь): id частей по порядку и редкость набора. */
  onConfirmSet?: (itemIds: number[], rarity: number) => void;
  onClose: () => void;
  /** Окно «Добавить несколько»: вместо количества и одной кнопки — «Добавить: N», «Очистить», «Отмена». */
  multi?: PickMulti;
}) {
  const [query, setQuery] = useState('');
  const [category, setCategory] = useState<string | null>(null);
  const [rarities, setRarities] = useState<number[]>([]);
  const [tiers, setTiers] = useState<number[]>([]);
  const [openCell, setOpenCell] = useState<string | null>(null);
  const [picked, setPicked] = useState<Pick | null>(null);
  const [count, setCount] = useState(1);
  const [chosen, setChosen] = useState<Pick[]>([]);
  const [suggestOpen, setSuggestOpen] = useState(false);
  const [active, setActive] = useState(0);
  const pool = useMemo(() => {
    const all = pickableItems(cat, hasItemIcon);
    return allow ? all.filter((p) => allow(p.def)) : all;
  }, [cat, allow]);
  const cells = useMemo(() => groupPickable(pool, cat), [pool, cat]);
  const sets = useMemo(() => buildSets(cells), [cells]);
  // кнопки групп — в порядке GROUP_ORDER (оружие, снаряжение, сеты …, разное); группа без предметов кнопки не имеет
  const categories = useMemo(() => {
    const present = new Set([...pool.map((p) => p.group), ...(sets.length ? [SETS_GROUP] : [])]);
    return [...GROUP_ORDER.filter((g) => present.has(g)), ...[...present].filter((g) => !GROUP_ORDER.includes(g)).sort()];
  }, [pool, sets]);
  // ярлыки тира — только те, что есть среди предметов окна (у ячейки экипировки их меньше)
  const tierChips = useMemo(() => { const has = new Set(pool.map((p) => tierOf(p.def))); return TIER_ORDER.filter((n) => has.has(n)); }, [pool]);
  const byId = useMemo(() => new Map(pool.map((p) => [p.def.id, p])), [pool]);
  const inSets = category === SETS_GROUP;
  const found = useMemo(() => (inSets ? [] : byRarity(filterCells(cells, { query, group: category, rarities, tiers }, lang), rarities)),
    [cells, query, category, rarities, tiers, lang, inSets]);
  // сет — отдельно для каждой включённой редкости; ничего не включено — своей редкостью (редкий сет — целиком редкий)
  const setHits = useMemo(() => (inSets ? filterSets(sets, { query, rarities, tiers }, lang) : []).flatMap(({ set, parts }) => {
    const own = rarityOfSet(set, cat);
    return (rarities.length ? rarities : [own]).flatMap((r) => {
      const cs = parts.map((c) => {
        const vs = c.variants.filter((v) => creatableRarities(v.item.def).includes(r));
        return vs.length ? { ...c, variants: vs, rarity: r } : rarities.length ? null : { ...c, rarity: creatableRarities(c.variants[0]!.item.def)[0]! };
      }).filter((c): c is RarityCell => c !== null);
      return cs.length ? [{ set, rarity: r, parts: cs.map((c) => ({ ...c, key: `${c.key}@${r}` })) }] : [];
    });
  }), [sets, query, rarities, tiers, lang, inSets, cat]);
  // подразделы-семейства: только в выбранной группе (в «Все» и «Сеты» — сетка/сеты); одно семейство — тоже сетка
  const sections = useMemo(() => (category && !inSets ? sectionCells(found) : []), [category, inSets, found]);
  const visible = useMemo<RarityCell[]>(() => (inSets ? setHits.flatMap((h) => h.parts) : found), [inSets, setHits, found]);
  const opened = visible.find((c) => c.key === openCell);
  const def = picked ? cat.items.get(picked.itemId) : undefined;
  const maxStack = def?.maxStack || 1;
  const name = (p: Pick) => {
    const it = byId.get(p.itemId);
    const label = it ? itemLabel(it, lang) : `#${p.itemId}`;
    // у предмета разной редкости — и редкость: иначе не видно, какая иконка выбрана
    return it && creatableRarities(it.def).length > 1 ? `${label} (${t(`rarity.${RARITY_NAMES[p.rarity]}` as MessageKey, lang)})` : label;
  };

  const rootRef = useRef<HTMLDivElement>(null);
  const isPicked = (p: Pick) => (multi ? chosen.some((c) => samePick(c, p)) : !!picked && samePick(picked, p));
  const full = !!multi && chosen.length >= multi.limit;
  const pick = (p: Pick) => {
    if (multi) {
      setChosen((cs) => (cs.some((c) => samePick(c, p)) ? cs.filter((c) => !samePick(c, p)) : cs.length < multi.limit ? [...cs, p] : cs));
      return;
    }
    setPicked(p);
    setCount((c) => Math.min(Math.max(1, c), cat.items.get(p.itemId)?.maxStack || 1));
  };
  // ярлык: щелчок включает или выключает, правый щелчок оставляет только его
  // выпадающие подсказки при вводе: имя на обоих языках или id; больше 10 совпадений — не показываем
  // каждый вариант — отдельная строка (видны id и отличия), поэтому считаем строки, а не ячейки
  const rows = useMemo(() => visible.flatMap((c) => c.variants.map((v) => ({ cell: c, v }))), [visible]);
  const suggestions = suggestOpen && query.trim() && rows.length <= SUGGEST ? rows : [];
  const choose = (p: Pick) => { pick(p); setSuggestOpen(false); };
  const renderCell = (c: RarityCell) => {
    const many = c.variants.length > 1;
    const shown = c.variants.find((v) => isPicked({ itemId: v.item.def.id, rarity: c.rarity })) ?? c.variants[0]!;
    return (
      <div key={c.key} className="item-pick__cell" data-selected={c.variants.some((v) => isPicked({ itemId: v.item.def.id, rarity: c.rarity })) ? 'true' : undefined}
        data-open={openCell === c.key ? 'true' : undefined}>
        <ItemSlot entry={asEntry(shown.item.def.id, cat, c.rarity)} cat={cat} lang={lang}
          onClick={() => (many ? setOpenCell(openCell === c.key ? null : c.key) : pick({ itemId: shown.item.def.id, rarity: c.rarity }))} />
        {many && <span className="item-pick__badge" data-testid="pick-badge" aria-label={t('inv.pick.variants', lang, { n: c.variants.length })}>{c.variants.length}</span>}
      </div>
    );
  };
  // «Ничего не найдено» — внутри области списка: её высота постоянная, и окно не прыгает от числа найденного
  const empty = visible.length === 0 && <div className="item-pick__note">{t('inv.pick.empty', lang)}</div>;
  return (
    <Modal open={open} onClose={onClose} title={title ?? t(multi ? 'inv.pick.multiTitle' : 'inv.pick.title', lang)} lang={lang} wide>
      <div className="item-pick" ref={rootRef}>
        <div className="item-pick__searchbox">
          <input
            className="kit-input" type="search" data-autofocus value={query} placeholder={t('inv.pick.search', lang)}
            aria-label={t('inv.pick.search', lang)} role="combobox" aria-expanded={suggestions.length > 0} aria-controls="item-pick-suggest"
            onChange={(e) => { setQuery(e.target.value); setSuggestOpen(true); setActive(0); }}
            onBlur={() => setSuggestOpen(false)}
            onKeyDown={(e) => {
              if (!suggestions.length) return;
              if (e.key === 'ArrowDown') { e.preventDefault(); setActive((i) => (i + 1) % suggestions.length); }
              else if (e.key === 'ArrowUp') { e.preventDefault(); setActive((i) => (i - 1 + suggestions.length) % suggestions.length); }
              else if (e.key === 'Enter') { e.preventDefault(); const s = suggestions[active]!; choose({ itemId: s.v.item.def.id, rarity: s.cell.rarity }); }
              else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); setSuggestOpen(false); }
            }}
          />
          {suggestions.length > 0 && (
            <ul className="item-pick__suggest" id="item-pick-suggest" role="listbox">
              {suggestions.map(({ cell, v }, i) => {
                const facts = cell.variants.length > 1 ? variantFacts(v, cat, lang, cell.rarity)
                  : creatableRarities(v.item.def).length > 1 ? [t(`rarity.${RARITY_NAMES[cell.rarity]}` as MessageKey, lang)] : [];
                return (
                  <li key={`${v.item.def.id}#${cell.rarity}`} role="option" aria-selected={i === active} className="item-pick__sugg" data-item={v.item.def.id}
                    onMouseEnter={() => setActive(i)} onMouseDown={(e) => { e.preventDefault(); choose({ itemId: v.item.def.id, rarity: cell.rarity }); }}>
                    <ItemSlot entry={asEntry(v.item.def.id, cat, cell.rarity)} cat={cat} lang={lang} size={34} />
                    <span className="item-pick__sugg-names">
                      <b>{cellLabel(cell, lang)}</b>
                      <span>{lang === 'en' ? cell.ru : cell.en}{facts.length ? ` · ${facts.join(' · ')}` : ''}</span>
                    </span>
                  </li>
                );
              })}
            </ul>
          )}
        </div>
        {/* Вид — список набора; редкость и тир — списки с ярлыками внутри, можно включить несколько (решения 30.12) */}
        <div className="item-pick__filters">
          <Select<string>
            label={t('inv.pick.category', lang)} testId="pick-category" className="item-pick__category" value={category ?? ''}
            options={[{ value: '', label: t('inv.pick.allCategories', lang) },
              ...categories.map((c) => ({ value: c, label: t(`pgroup.${c}` as MessageKey, lang) ?? c }))]}
            onChange={(v) => setCategory(v || null)}
          />
          <ChipSelect
            label={t('inv.pick.rarity', lang)} allLabel={t('inv.pick.allCategories', lang)} testId="pick-rarity" value={rarities} onChange={setRarities}
            options={RARITY_NAMES.map((r, i) => ({ value: i, text: t(`rarity.${r}` as MessageKey, lang), label: t(`rarity.${r}` as MessageKey, lang), color: rarityColor(r) }))}
          />
          <ChipSelect
            label={t('inv.pick.tier', lang)} allLabel={t('inv.pick.allCategories', lang)} testId="pick-tier" value={tiers} onChange={setTiers}
            options={tierChips.map((n) => { const text = n === 0 ? t('inv.pick.noTier', lang) : `T${n}`; return { value: n, text, label: text }; })}
          />
        </div>
        {inSets ? (
          <div className="item-pick__sets" data-testid="pick-sets">
            {empty}
            {setHits.map(({ set, rarity: r, parts }) => (
              <section key={`${set.key}@${r}`} className="item-pick__set" data-testid="pick-set" data-rarity={RARITY_NAMES[r]}>
                <SectionTitle aside={setMeta(set, lang, rarities.length ? r : undefined)}>{t('inv.pick.setName', lang, { name: pairText(set, lang) })}</SectionTitle>
                <div className="item-pick__setparts">{parts.map(renderCell)}</div>
                {onConfirmSet && (() => {
                  const add = setToAdd(set, cat, r);
                  return add && (
                    <div className="item-pick__setadd">
                      <Button variant="primary" onClick={() => onConfirmSet(add.ids, add.rarity)}>{t('inv.pick.addSet', lang)}</Button>
                    </div>
                  );
                })()}
              </section>
            ))}
          </div>
        ) : sections.length > 0 ? (
          <div className="item-pick__sections" data-testid="pick-sections">
            {empty}
            {sections.map(({ family, cells: cs }) => {
              const f = family === null ? undefined : cat.families[family];
              const title = f ? pairText(f, lang) : t('inv.pick.other', lang);
              const parent = f && (f.parentRu || f.parentEn) ? pairText({ ru: f.parentRu, en: f.parentEn }, lang) : undefined;
              return (
                <section key={family ?? 'other'} className="item-pick__set" data-testid="pick-section">
                  <SectionTitle aside={parent || undefined}>{title}</SectionTitle>
                  <div className="item-pick__setparts">{cs.map(renderCell)}</div>
                </section>
              );
            })}
          </div>
        ) : (
          <div className="item-pick__grid" data-testid="pick-grid">{empty}{found.slice(0, SHOWN).map(renderCell)}</div>
        )}
        {opened && (
          <VariantList cell={opened} cat={cat} lang={lang} isPicked={(id) => isPicked({ itemId: id, rarity: opened.rarity })}
            anchor={() => rootRef.current?.querySelector<HTMLElement>('.item-pick__cell[data-open="true"]') ?? null}
            onPick={(id) => { pick({ itemId: id, rarity: opened.rarity }); setOpenCell(null); }} onClose={() => setOpenCell(null)} />
        )}
        {multi ? (
          <div className="item-pick__foot" data-testid="pick-multi">
            <span className="item-pick__chosen">
              {t('inv.pick.multiChosen', lang, { n: chosen.length, max: multi.limit })}
              {full && <> · {t('inv.pick.multiFull', lang)}</>}
            </span>
            <div className="kit-button-group kit-button-group--row item-pick__actions">
              <Button variant="secondary" disabled={chosen.length === 0} onClick={() => setChosen([])}>{t('inv.pick.clear', lang)}</Button>
              <Button variant="secondary" onClick={onClose}>{t('inv.pick.cancel', lang)}</Button>
              <Button variant="primary" disabled={chosen.length === 0}
                onClick={() => { if (chosen.length) multi.onConfirm(chosen); }}>
                {t('inv.pick.addN', lang, { n: chosen.length })}
              </Button>
            </div>
          </div>
        ) : (
        <div className="item-pick__foot">
          <span className="item-pick__chosen">
            {picked ? t('inv.pick.selected', lang, { name: name(picked) }) : t('inv.pick.none', lang)}
          </span>
          {maxStack > 1 && <NumberField label={t('inv.pick.count', lang)} lang={lang} value={count} min={1} max={maxStack} maxButton onChange={setCount} />}
          <div className="kit-button-group kit-button-group--row item-pick__actions">
            <Button variant="secondary" onClick={onClose}>{t('inv.pick.cancel', lang)}</Button>
            <Button variant="primary" disabled={!picked} onClick={() => { if (picked) onConfirm(picked.itemId, Math.min(count, maxStack), picked.rarity); }}>
              {confirmLabel ?? t('inv.pick.add', lang)}
            </Button>
          </div>
        </div>
        )}
      </div>
    </Modal>
  );
}

const POP_W = 400, POP_GAP = 6, EDGE = 8;

/** Список вариантов выбранной ячейки — всплывает у самой ячейки (снизу, а если не влезает — сверху).
 *  Закрывается кликом мимо, Esc (окно при этом остаётся), прокруткой и изменением размера окна. */
function VariantList({ cell, cat, lang, isPicked, anchor, onPick, onClose }: {
  cell: RarityCell; cat: Catalog; lang: Lang; isPicked: (id: number) => boolean;
  anchor: () => HTMLElement | null; onPick: (id: number) => void; onClose: () => void;
}) {
  const ref = useRef<HTMLUListElement>(null);
  const closeRef = useRef(onClose);
  closeRef.current = onClose;
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);

  useLayoutEffect(() => {
    const a = anchor(), el = ref.current;
    if (!a || !el) return;
    const r = a.getBoundingClientRect(), h = el.offsetHeight;
    const vw = window.innerWidth, vh = window.innerHeight;
    const below = r.bottom + POP_GAP, above = r.top - POP_GAP - h;
    const top = below + h <= vh - EDGE || above < EDGE ? Math.min(below, Math.max(EDGE, vh - EDGE - h)) : above;
    const left = Math.min(Math.max(EDGE, r.left), Math.max(EDGE, vw - EDGE - Math.min(POP_W, vw - 2 * EDGE)));
    setPos({ left, top });
  }, [cell.key]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    const inside = (t: EventTarget | null) => t instanceof Node && (ref.current?.contains(t) || anchor()?.contains(t));
    const onDown = (e: MouseEvent) => { if (!inside(e.target)) closeRef.current(); };
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') { e.stopPropagation(); closeRef.current(); } };
    const onScroll = (e: Event) => { if (!(e.target instanceof Node && ref.current?.contains(e.target))) closeRef.current(); };
    const onResize = () => closeRef.current();
    document.addEventListener('mousedown', onDown, true);
    document.addEventListener('keydown', onKey, true);
    document.addEventListener('scroll', onScroll, true);
    window.addEventListener('resize', onResize);
    return () => {
      document.removeEventListener('mousedown', onDown, true);
      document.removeEventListener('keydown', onKey, true);
      document.removeEventListener('scroll', onScroll, true);
      window.removeEventListener('resize', onResize);
    };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  return (
    <ul ref={ref} className="item-pick__variants" data-testid="pick-variants" role="group"
      style={pos ? { left: pos.left, top: pos.top } : { visibility: 'hidden' }}
      aria-label={t('inv.pick.variantsOf', lang, { name: cellLabel(cell, lang) })}>
      {cell.variants.map((v) => (
        <li key={v.item.def.id}>
          <button type="button" className="item-pick__variant" data-item={v.item.def.id} aria-pressed={isPicked(v.item.def.id)} onClick={() => onPick(v.item.def.id)}>
            <ItemSlot entry={asEntry(v.item.def.id, cat, cell.rarity)} cat={cat} lang={lang} size={34} />
            <span className="item-pick__sugg-names">
              <b>{variantFacts(v, cat, lang, cell.rarity).join(' · ')}</b>
            </span>
          </button>
        </li>
      ))}
    </ul>
  );
}
