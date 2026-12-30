import { pairText } from '../../core/data/game-text';
// Вкладка «Рецепты»: слева сводка, «Открыть все рецепты» и станции; справа — список рецептов станции:
// иконка результата и ингредиенты с количеством (подсказка предмета — как у инвентаря), состояние, «Открыть».
// Открытие — обычная правка документа (отмена Ctrl+Z); в файлы попадает при «Сохранить» (персонаж и мир).
import { useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type Dispatch } from 'react';
import type { Catalog } from '../../core/data/catalog';
import type { RecipeDef, RecipeInput } from '../../core/data/types';
import { flameLevelOf, maxFlameLevel } from '../../core/rules/character-stats';
import { recipeData, recipeStates, stationOf, forgetRecipes, unlockRecipes, type RecipeState } from '../../core/rules/recipes';
import { t, type Lang } from '../../i18n';
import { Button, ConfirmDialog, Marquee, Panel, Tabs } from '../kit';
import { LevelMedal } from '../character/LevelMedal';
import type { Action, EditorState } from '../state/document-store';
import { ItemHover } from '../item/ItemTooltip';
import { itemIcon, itemName, rarityColor } from '../character/item-view';
import './recipes.css';

type Filter = 'all' | 'open' | 'closed' | 'flame';
const PAGE = 120;
const ALL = -1;
/** Значок «Все станции» — открытая книга (8kLoreText_OpenBook_Item). */
const ALL_ICON = 4043331491;

const stationName = (id: number, lang: Lang) => { const s = stationOf(id); return s ? pairText(s, lang) : String(id); };

export function RecipesTab({ state, dispatch, cat, lang, worldPath }: {
  state: EditorState; dispatch: Dispatch<Action>; cat: Catalog; lang: Lang; worldPath: string | null;
}) {
  const doc = state.doc;
  const [station, setStation] = useState<number>(ALL);
  const [filter, setFilter] = useState<Filter>('all');
  const [query, setQuery] = useState('');
  const [limit, setLimit] = useState(PAGE);
  const [ask, setAsk] = useState<RecipeDef[] | null>(null);
  const [askForget, setAskForget] = useState(false);

  // уровень Пламени — из мира (его показывает и проверяет игра); мира нет или не прочитан — по ступеням персонажа
  const flame = doc ? (doc.world?.flame ?? flameLevelOf(doc.knowledge, cat)) : 1;
  const world = doc?.world ?? null;
  const states = useMemo(
    () => (doc ? recipeStates(doc.knowledge, world?.knowledge ?? null, { flame, playerLevel: doc.character.level }) : new Map<number, RecipeState>()),
    [doc?.knowledge, world?.knowledge, flame, doc?.character.level], // eslint-disable-line react-hooks/exhaustive-deps
  );
  // Строка поиска рецепта: результат, ингредиенты, станция, debugName
  const haystack = useMemo(() => {
    const m = new Map<number, string>();
    for (const r of recipeData.recipes) {
      const parts = [r.name, stationName(r.station, lang), ...r.out.map((o) => itemName(cat, o.item, lang))];
      for (const i of r.input) if (i.item !== undefined) parts.push(itemName(cat, i.item, lang));
      m.set(r.id, parts.join(' ').toLowerCase());
    }
    return m;
  }, [cat, lang]);

  // Вкладки-фильтры: если в естественном виде не помещаются в строку (длинные надписи на некоторых языках) — поля меньше
  const toolbar = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const bar = toolbar.current;
    const tabs = bar?.querySelector<HTMLElement>('.kit-tabs');
    if (!bar || !tabs) return;
    const fit = () => {
      bar.classList.remove('is-tight');
      if (tabs.getBoundingClientRect().width > bar.clientWidth + 0.5) bar.classList.add('is-tight');
    };
    fit();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(fit);
    ro.observe(bar);
    return () => ro.disconnect();
  }, [lang]);
  if (!doc) return null;
  const st = (r: RecipeDef) => states.get(r.id) ?? 'closed';
  const isClosed = (r: RecipeDef) => st(r) === 'closed';
  const passes = (r: RecipeDef) => filter === 'all' || (filter === 'open' ? st(r) === 'open' || st(r) === 'past' : st(r) === filter);
  const q = query.trim().toLowerCase();
  const inStation = recipeData.recipes.filter((r) => station === ALL || r.station === station);
  const shown = inStation.filter((r) => passes(r) && (!q || haystack.get(r.id)!.includes(q)));
  const total = { open: 0, closed: 0, flame: 0 };
  for (const r of recipeData.recipes) {
    const s = st(r);
    if (s === 'closed') total.closed++; else if (s === 'flame') total.flame++; else total.open++;
  }
  const readOnly = !!doc.readOnly;
  const closedAll = recipeData.recipes.filter(isClosed);
  const closedHere = inStation.filter(isClosed);
  const unlock = (list: RecipeDef[]) => dispatch({ type: 'recipesUnlock', ids: list.map((r) => r.id) });
  const forgetPreview = forgetRecipes(doc.knowledge, world && !world.readOnly ? world.knowledge : null, new Set(cat.items.keys()));
  const preview = ask ? unlockRecipes(ask, doc.knowledge, world && !world.readOnly ? world.knowledge : null) : null;

  return (
    <div className="kit-page">
      <div className="kit-page__body">
        <aside className="recipes-pane recipes-left">
          <Panel>
            {world && (
              <div className="kit-box recipes-world">
                <span className="kit-label">{t('recipes.info.world', lang)}</span>
                <Marquee className="recipes-world__name">{world.name}</Marquee>
              </div>
            )}
            <dl className="kit-stats recipes-summary">
              <div className="kit-stat kit-stat--ok"><dt className="kit-stat__label">{t('recipes.summary.open', lang)}</dt><dd className="kit-stat__value">{total.open}</dd></div>
              <div className="kit-stat kit-stat--dim"><dt className="kit-stat__label">{t('recipes.summary.closed', lang)}</dt><dd className="kit-stat__value">{total.closed}</dd></div>
              <div className="kit-stat kit-stat--warn"><dt className="kit-stat__label">{t('recipes.summary.flame', lang)}</dt><dd className="kit-stat__value">{total.flame}</dd></div>
            </dl>
            {/* Медальон как у уровня персонажа: − и + меняют уровень Пламени (ступени улучшения у алтаря). */}
            <section className="kit-box recipes-flame">
              <span className="kit-label">{t('stats.flame.title', lang)}</span>
              <LevelMedal flame typed={false}
                label={t('stats.flame.title', lang)} lang={lang} testId="recipes-flame"
                value={flame} min={1} max={maxFlameLevel(cat)} disabled={readOnly}
                onChange={(l) => dispatch({ type: 'flameLevel', level: l })}
              />
            </section>
            {world?.readOnly && <p className="kit-note kit-note--warn kit-note--box" role="alert">{t('recipes.world.readOnly', lang, { msg: world.readOnly })}</p>}
            {!world && <p className="kit-note kit-note--warn kit-note--box" role="alert">{t('recipes.world.none', lang, { path: worldPath ?? '—' })}</p>}
            <div className="kit-button-group kit-button-group--center">
              <Button variant="primary" disabled={readOnly || !closedAll.length} onClick={() => setAsk(closedAll)}>{t('recipes.unlockAll', lang)}</Button>
              <Button variant="danger" disabled={readOnly || !forgetPreview.playerRemoved && !forgetPreview.worldRemoved} onClick={() => setAskForget(true)}>{t('recipes.forgetAll', lang)}</Button>
            </div>
            <p className="kit-note kit-note--box">{t('recipes.writesBoth', lang)}</p>
            <nav className="kit-list kit-sep" aria-label={t('tab.recipes', lang)}>
              <StationButton id={ALL} active={station === ALL} label={t('recipes.all', lang)} item={ALL_ICON} list={recipeData.recipes} st={st}
                onPick={() => { setStation(ALL); setLimit(PAGE); }} />
              {recipeData.stations.map((s) => (
                <StationButton key={s.id} id={s.id} active={station === s.id} label={pairText(s, lang)} item={s.item}
                  list={recipeData.recipes.filter((r) => r.station === s.id)} st={st}
                  onPick={() => { setStation(s.id); setLimit(PAGE); }} />
              ))}
            </nav>
          </Panel>
        </aside>
        <section className="recipes-pane recipes-right">
          <Panel>
            <div className="recipes-toolbar" ref={toolbar}>
              <input className="kit-input recipes-search" type="search" value={query} placeholder={t('recipes.search', lang)}
                aria-label={t('recipes.search', lang)} onChange={(e) => { setQuery(e.target.value); setLimit(PAGE); }} />
              <Tabs
                tabs={(['all', 'open', 'flame', 'closed'] as const).map((id) => ({ id, label: t(`recipes.filter.${id}`, lang) }))}
                active={filter} onChange={(id) => { setFilter(id as Filter); setLimit(PAGE); }}
              />
              {station !== ALL && (
                <Button variant="primary" disabled={readOnly || !closedHere.length} onClick={() => setAsk(closedHere)}>
                  {t('recipes.unlockStation', lang)}
                </Button>
              )}
            </div>
            <p className="recipes-count">{t('recipes.count', lang, { n: shown.length })}</p>
            {/* строки дорисовываются при прокрутке к низу (сразу все 2485 с иконками — тяжело) */}
            <ul className="recipes-list" onScroll={(e) => {
              const el = e.currentTarget;
              if (shown.length > limit && el.scrollTop + el.clientHeight > el.scrollHeight - 400) setLimit((n) => n + PAGE);
            }}>
              {shown.slice(0, limit).map((r) => (
                <RecipeRow key={r.id} r={r} state={st(r)} cat={cat} lang={lang} showStation={station === ALL}
                  canUnlock={!readOnly} onUnlock={() => unlock([r])} />
              ))}
            </ul>
            {!shown.length && <p className="recipes-empty">{t('recipes.empty', lang)}</p>}
          </Panel>
        </section>
      </div>
      <ConfirmDialog
        open={!!ask}
        title={t('recipes.confirm.title', lang)}
        items={ask && preview ? [
          t('recipes.confirm.items', lang, { n: ask.length }),
          t('recipes.confirm.flags', lang, { p: preview.playerChanged, w: preview.worldChanged }),
          t('recipes.confirm.flame', lang),
          t('recipes.confirm.note', lang),
        ] : []}
        confirmLabel={t('recipes.confirm.ok', lang)}
        cancelLabel={t('recipes.confirm.cancel', lang)}
        lang={lang}
        onCancel={() => setAsk(null)}
        onConfirm={() => { if (ask) unlock(ask); setAsk(null); }}
      />
      <ConfirmDialog
        open={askForget}
        title={t('recipes.forget.title', lang)}
        items={[
          t('recipes.forget.items', lang),
          t('recipes.forget.count', lang, { p: forgetPreview.playerRemoved, w: forgetPreview.worldRemoved }),
          t('recipes.confirm.note', lang),
        ]}
        confirmLabel={t('recipes.forget.ok', lang)}
        cancelLabel={t('recipes.confirm.cancel', lang)}
        danger
        lang={lang}
        onCancel={() => setAskForget(false)}
        onConfirm={() => { setAskForget(false); dispatch({ type: 'recipesForget' }); }}
      />
    </div>
  );
}

function StationButton({ active, label, item, list, st, onPick }: {
  id: number; active: boolean; label: string; item?: number; list: RecipeDef[]; st: (r: RecipeDef) => RecipeState; onPick: () => void;
}) {
  const open = list.filter((r) => st(r) !== 'closed').length;
  const icon = item ? itemIcon(item) : null;
  return (
    <button type="button" className={`kit-list-item${active ? ' is-active' : ''}`} aria-pressed={active} onClick={onPick}>
      <span className="kit-list-item__icon" aria-hidden>{icon && <img src={icon} alt="" />}</span>
      <Marquee className="kit-list-item__name">{label}</Marquee>
      <span className={`kit-list-item__count${open === list.length ? ' is-full' : ''}`}>{open}/{list.length}</span>
    </button>
  );
}

/** Иконка предмета на подложке редкости с количеством; подсказка — та же, что у инвентаря. */
function ItemIcon({ itemId, count, cat, lang, extra, big = false }: {
  itemId: number; count: number; cat: Catalog; lang: Lang; extra?: string; big?: boolean;
}) {
  const icon = itemIcon(itemId);
  const name = itemName(cat, itemId, lang);
  const style = { '--slot-rarity': rarityColor(cat.items.get(itemId)?.rarity) } as CSSProperties;
  return (
    <ItemHover entry={{ itemId }} cat={cat} lang={lang} extra={extra ? <p className="recipes-any">{extra}</p> : undefined}>
      <span className={`recipe-icon${big ? ' recipe-icon--big' : ''}`} style={style} tabIndex={0} aria-label={count > 1 ? `${name} ×${count}` : name}>
        {icon ? <img src={icon} alt="" draggable={false} /> : <span className="recipe-icon__letter" aria-hidden>{(name[0] ?? '?').toUpperCase()}</span>}
        {count > 1 && <span className="recipe-icon__count">{count}</span>}
        {extra && <span className="recipe-icon__any" aria-hidden>∗</span>}
      </span>
    </ItemHover>
  );
}

function Ingredient({ input, cat, lang }: { input: RecipeInput; cat: Catalog; lang: Lang }) {
  if (input.item !== undefined) return <ItemIcon itemId={input.item} count={input.count} cat={cat} lang={lang} />;
  const items = recipeData.categories[input.category] ?? [];
  if (!items.length) return null;
  const list = items.map((i) => itemName(cat, i, lang)).join(', ');
  return <ItemIcon itemId={items[0]} count={input.count} cat={cat} lang={lang} extra={t('recipes.any', lang, { list })} />;
}

function RecipeRow({ r, state, cat, lang, showStation, canUnlock, onUnlock }: {
  r: RecipeDef; state: RecipeState; cat: Catalog; lang: Lang; showStation: boolean; canUnlock: boolean; onUnlock: () => void;
}) {
  const main = r.out[0];
  const name = main ? itemName(cat, main.item, lang) : r.name;
  const notes: string[] = [];
  if (showStation) notes.push(stationName(r.station, lang));
  if (r.playerLevel) notes.push(t('recipes.playerLevel', lang, { n: r.playerLevel }));
  if (r.altars) notes.push(t('recipes.altars', lang, { n: r.altars }));
  return (
    <li className={`recipe-row kit-line recipe-row--${state}`}>
      <span className="recipe-row__out">
        {r.out.map((o) => <ItemIcon key={o.item} itemId={o.item} count={o.count} cat={cat} lang={lang} big />)}
      </span>
      <span className="recipe-row__main">
        <span className="recipe-row__name">{name}{main && main.count > 1 && <span className="recipe-row__times"> ×{main.count}</span>}</span>
        <span className="recipe-row__meta">
          {notes.join(' · ')}
          {r.event && <span className="kit-badge kit-badge--accent" title={t('recipes.event.hint', lang)}>{t('recipes.event', lang)}</span>}
        </span>
      </span>
      <span className="recipe-row__inputs">
        {r.input.map((i, n) => <Ingredient key={n} input={i} cat={cat} lang={lang} />)}
      </span>
      <span className="recipe-row__state">
        {state === 'closed' && canUnlock ? <Button size="small" variant="success" onClick={onUnlock}>{t('recipes.unlock', lang)}</Button>
          : <span className={`kit-state${state === 'flame' ? ' kit-state--warn' : state === 'closed' ? ' kit-state--dim' : ''}`} data-testid="recipe-state"
              title={state === 'past' ? t('recipes.state.past', lang) : undefined}>{stateLabel(r, state, lang)}</span>}
      </span>
    </li>
  );
}

function stateLabel(r: RecipeDef, s: RecipeState, lang: Lang): string {
  if (s === 'flame') return t('recipes.state.flame', lang, { n: r.flame ?? 1 });
  // «past»: рецепт открыт, но под текущий уровень Пламени игра показывает его следующую ступень — для игрока это «Открыт»
  return t(s === 'open' || s === 'past' ? 'recipes.state.open' : 'recipes.state.closed', lang);
}
