// Вкладка «Сундуки»: сундуки мира слота (worldN.ksd рядом с персонажем), поиск предмета по всем сундукам, имя мира.
// Сундук устроен как инвентарь: та же сетка ячеек (SlotGrid/ItemSlot), то же окно предмета, тот же выбор предмета,
// то же меню по правой кнопке и перенос мышью; правка — те же функции, что у инвентаря (chest-edit.ts).
// Своей кнопки записи нет (решение 03.12): правки сундуков и имени мира пишет общая «Сохранить» вместе с персонажем
// одной записью (команда save_write_slot: сверка отпечатков, бэкап обоих файлов, все или ни одной). Вкладка
// сообщает свои правки наверх (onEdits); после записи (reloadKey) мир перечитывается и правки сбрасываются.
import { useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import type { Catalog } from '../../core/data/catalog';
import type { ItemEntry } from '../../core/save/character-view';
import { entryAt } from '../../core/save/inventory-cells';
import { t, type Lang } from '../../i18n';
import { chestReadOnlyText, errorText } from '../../i18n/errors';
import { Button, ContextMenu, Marquee, Modal, Panel } from '../kit';
import { ItemEditDialog } from '../item/ItemEditDialog';
import { ItemPickerDialog } from '../item/ItemPickerDialog';
import { ItemHover } from '../item/ItemTooltip';
import { cellEditable, type CellEdit } from '../character/cell-edit';
import { useCellDrag } from '../character/cell-drag';
import { cellMenuItems } from '../character/cell-menu';
import { hasItem, itemIcon, itemName, rarityColor, shownItem } from '../character/item-view';
import { SlotGrid } from '../character/SlotGrid';
import {
  applyChestAction, chestEntries, chestKeys, chestModel, canEnchant, chestNow, editsOf, enchantIn, freeCells, maxAllStacks, nextUpgrade, upgradeIn, type ChestAction, type Drafts, type Upgrades,
} from './chest-edit';
import { tauriWorldApi, type WorldApi, type WorldChest, type WorldEdit, type WorldItem, type WorldOpened } from './world-api';
import { itemKey, nameProblem, searchWorld, totalOf } from './world-edits';
import { fill, worldText } from './world-text';
import { WorldPicker } from './WorldPicker';
import './world.css';

type Load = { kind: 'loading' } | { kind: 'error'; msg: string } | { kind: 'ok'; data: WorldOpened };

/** Несохранённые правки вкладки — для общей «Сохранить». */
export type ChestReport = {
  path: string;
  /** Отпечаток файла мира, от которого считаны сундуки. */
  sha: string;
  edits: WorldEdit[];
  /** Новое имя мира недопустимо: записывать нельзя. */
  badName: boolean;
  chests: number;
  upgraded: number;
  rename: { a: string; b: string } | null;
};

/** Строки окна подтверждения «Сохранить» про сундуки. */
export function chestSaveLines(r: ChestReport, lang: Lang): string[] {
  const tx = worldText(lang);
  return [
    ...(r.upgraded ? [fill(tx.confirm.upgraded, { n: r.upgraded })] : []),
    ...(r.chests ? [fill(tx.confirm.chests, { n: r.chests })] : []),
    ...(r.rename ? [fill(tx.confirm.rename, r.rename)] : []),
  ];
}
type Dialog = { kind: 'edit' | 'add' | 'multi'; key: string } | null;


export function WorldTab({ worldPath, worlds = [], onPickWorld, cat, lang, busy, reloadKey, onEdits, blocked = null, level, api = tauriWorldApi }: {
  /** Файл мира персонажа; null — мир не выбран или в папке нет миров. */
  worldPath: string | null;
  /** Файлы миров в папке сейва — для выбора мира (как выбор сейва). */
  worlds?: string[];
  /** Выбран другой мир. */
  onPickWorld?: (path: string) => void;
  cat: Catalog;
  lang: Lang;
  /** Идёт запись: правка закрыта. */
  busy: boolean;
  /** Меняется после записи или открытия слота: мир перечитывается, правки сбрасываются. */
  reloadKey: string;
  /** Несохранённые правки (null — нет вкладки/мира). */
  onEdits: (r: ChestReport | null) => void;
  /** Почему общая «Сохранить» сейчас закрыта (простыми словами); null — открыта. */
  blocked?: string | null;
  /** Уровень новых предметов (уровень персонажа слота, как при добавлении в инвентарь). */
  level?: number;
  api?: WorldApi;
}) {
  const tx = worldText(lang);
  const [load, setLoad] = useState<Load>({ kind: 'loading' });
  const [selected, setSelected] = useState(0);
  const [query, setQuery] = useState('');
  const [drafts, setDrafts] = useState<Drafts>({});
  const [ups, setUps] = useState<Upgrades>({});
  const [name, setName] = useState<string | null>(null);
  const [dialog, setDialog] = useState<Dialog>(null);
  const [menu, setMenu] = useState<{ key: string; x: number; y: number } | null>(null);
  const [clip, setClip] = useState<ItemEntry | null>(null);
  const [setLeft, setSetLeft] = useState<string[] | null>(null);

  useEffect(() => {
    if (!worldPath) return;
    let off = false;
    setLoad({ kind: 'loading' });
    api.chests(worldPath).then(
      (data) => { if (!off) { setLoad({ kind: 'ok', data }); setDrafts({}); setUps({}); setName(null); } },
      (e) => { if (!off) setLoad({ kind: 'error', msg: errorText(e, lang, 'world') }); },
    );
    return () => { off = true; };
  }, [api, worldPath, reloadKey]);

  // Название для списка и поиска: как в ячейке (посох призыва — «Посох призыва» и имя жителя)
  const nameOf = useMemo(() => (id: number) => {
    const s = shownItem(cat, id);
    const base = itemName(cat, s.id, lang);
    return s.held ? `${base} — ${itemName(cat, s.held.id, lang)}` : base;
  }, [cat, lang]);
  const data = load.kind === 'ok' ? load.data : null;
  const chests = useMemo(() => data?.chests ?? [], [data]);
  const hits = useMemo(() => searchWorld(chests, query, nameOf, cat), [chests, query, nameOf, cat]);
  const chest = chests[selected] ?? null;
  // вид и вместимость с учётом улучшения
  const now = chest ? chestNow(chest, ups) : null;
  const capacity = now?.capacity ?? 0;
  const entries = useMemo(() => (chest ? drafts[chest.at] ?? chestEntries(chest, cat) : []), [chest, drafts, cat]);
  const editable = !!chest && !chest.readOnly && !busy;
  const act = (a: ChestAction): boolean => {
    // идёт запись: правка из уже открытого окна пропала бы после перечитывания мира
    if (!chest || busy) return false;
    const next = applyChestAction(entries, capacity, a, cat, level);
    if (next === entries) return false;
    setDrafts((d) => ({ ...d, [chest.at]: next }));
    return true;
  };
  const accepts = (a: ChestAction) => !!chest && applyChestAction(entries, capacity, a, cat, level) !== entries;
  const loaded = load.kind === 'ok' ? load.data : null;
  const badName = loaded && name !== null && name !== loaded.name ? nameProblem(name) : null;
  const edits = useMemo(
    () => (loaded ? editsOf(chests, drafts, cat, name !== null && !badName ? name : null, loaded.name, ups) : []),
    [loaded, chests, drafts, cat, name, badName, ups],
  );
  // «изменён» — по сравнению с исходным (правки, которые реально уйдут в запись), а не по флагу «трогали»
  const changedAt = useMemo(() => new Set(edits.flatMap((e) => ('chest' in e ? [e.chest] : []))), [edits]);
  // правки — наверх, для общей «Сохранить»
  const onEditsRef = useRef(onEdits);
  onEditsRef.current = onEdits;
  useEffect(() => {
    if (!worldPath || !loaded) { onEditsRef.current(null); return; }
    const renamed = edits.some((e) => e.kind === 'rename');
    onEditsRef.current({
      path: worldPath, sha: loaded.sha256, edits, badName: !!badName,
      chests: edits.filter((e) => e.kind === 'chest').length,
      upgraded: edits.filter((e) => e.kind === 'upgrade').length,
      rename: renamed ? { a: loaded.name ?? '', b: name ?? '' } : null,
    });
  }, [worldPath, loaded, edits, badName, name]);
  useEffect(() => () => onEditsRef.current(null), []);
  const drag = useCellDrag(
    (from, to) => { act({ type: 'itemMove', from, to }); },
    (key) => editable && hasItem(entryAt(chestModel(entries), key)),
    (from, to) => editable && accepts({ type: 'itemMove', from, to }),
  );

  const picker = (label: string) => onPickWorld && worlds.length > 0 && (
    <label className="world-field">
      <span className="world-field__label">{tx.pick}</span>
      <WorldPicker worlds={worlds} current={worldPath} label={label} lang={lang} api={api} onPick={onPickWorld}
        disabled={busy || Object.keys(drafts).length > 0 || Object.keys(ups).length > 0 || name !== null} />
    </label>
  );
  if (!worldPath) {
    return (
      <div className="world-tab">
        {worlds.length > 0 ? (
          <div className="world-body"><aside className="world-pane world-left"><Panel>{picker('—')}<p className="world-note world-note--warn">{tx.chooseWorld}</p></Panel></aside></div>
        )
          : <p className="world-note world-note--warn">{fill(tx.noWorld, { path: '—' })}</p>}
      </div>
    );
  }
  if (load.kind === 'loading') return <div className="world-tab"><p className="world-note">{tx.loading}</p></div>;
  if (load.kind === 'error') return <div className="world-tab"><p className="world-note world-note--warn" role="alert">{load.msg}</p></div>;
  const d = load.data;

  const newName = name ?? d.name ?? '';
  const next = chest && editable ? nextUpgrade(chest, ups) : null;
  const chestLabel = (i: number) => {
    const label = fill(tx.chest, { n: i + 1 });
    const name = chests[i]?.name?.trim();
    return name ? `${label} · ${name}` : label;
  };
  const usedOf = (c: WorldChest) => (drafts[c.at] ?? chestEntries(c, cat)).filter((e) => e.count > 0).length;
  const model = chestModel(entries);
  const entryOf = (key: string) => entryAt(model, key);

  // Ячейки сундука правятся как инвентарь: клик — окно предмета или выбор, правая кнопка — меню
  const edit: CellEdit | undefined = editable ? {
    drag,
    label: t('inv.cell.add', lang),
    open: (key) => {
      const e = entryOf(key);
      if (cellEditable(e)) setDialog({ kind: hasItem(e) ? 'edit' : 'add', key });
    },
    menu: (key, x, y) => setMenu({ key, x, y }),
  } : undefined;
  const menuItems = (key: string) => cellMenuItems(entryOf(key), cat, lang, {
    onAdd: () => setDialog({ kind: 'add', key }),
    onAddMany: () => setDialog({ kind: 'multi', key }),
    canPaste: !!clip && accepts({ type: 'itemPaste', key, entry: clip }),
    onPaste: () => { if (clip) act({ type: 'itemPaste', key, entry: clip }); },
    onCopy: setClip,
    canDuplicate: accepts({ type: 'itemDuplicateMax', key }),
    onDuplicate: () => act({ type: 'itemDuplicateMax', key }),
    onMaxStack: (stack) => act({ type: 'itemEdit', key, count: stack }),
    onRemove: () => act({ type: 'itemRemove', key }),
  });
  const open = dialog?.kind === 'edit' ? entryOf(dialog.key) : null;

  return (
    <div className="world-tab">
      <div className="world-body">
        <aside className="world-pane world-left">
          <Panel>
            {picker(d.name ?? '—')}
            <label className="world-field">
              <span className="world-field__label">{tx.rename}</span>
              <input className="world-input" type="text" value={newName} aria-label={tx.rename} disabled={d.name === null || busy}
                onChange={(e) => setName(e.target.value)} />
            </label>
            {badName && <p className="world-note world-note--warn" role="alert">{tx.name_[badName]}</p>}
            {d.problem && <p className="world-note world-note--warn" role="alert">{errorText(d.problem, lang, 'world')}</p>}
            <label className="world-field">
              <span className="world-field__label">{tx.search}</span>
              <span className="world-search">
                <input className="world-input" type="search" value={query} aria-label={tx.search}
                  onChange={(e) => setQuery(e.target.value)} />
                {/* подсказка — бегущей строкой (длинная не обрезается), видна, пока поле пустое */}
                {!query && <Marquee className="world-search__hint">{t('inv.pick.search', lang)}</Marquee>}
              </span>
            </label>
            {edits.length > 0 && (
              <div className="world-actions">
                <p className="world-note">{fill(tx.pending, { n: edits.length })}</p>
                {blocked && <p className="world-note world-note--warn" role="status">{fill(tx.blocked, { why: blocked })}</p>}
                <Button disabled={busy} onClick={() => { setDrafts({}); setUps({}); setName(null); }}>{tx.reset}</Button>
              </div>
            )}
            <nav className="world-chests" aria-label={tx.title}>
              {!chests.length && <p className="world-note">{tx.noChests}</p>}
              {chests.map((c, i) => (
                <button key={c.at} type="button" className={`world-chest${i === selected && !query ? ' is-active' : ''}${changedAt.has(c.at) ? ' is-changed' : ''}`}
                  aria-pressed={i === selected && !query} onClick={() => { setSelected(i); setQuery(''); }}>
                  <span className="world-chest__icon" aria-hidden>{itemIcon(chestNow(c, ups).prefab) && <img src={itemIcon(chestNow(c, ups).prefab)!} alt="" />}</span>
                  <span className="world-chest__name">{chestLabel(i)}<small>{nameOf(chestNow(c, ups).prefab)}</small></span>
                  <span className="world-chest__count">{fill(tx.slots, { n: usedOf(c), cap: chestNow(c, ups).capacity })}</span>
                </button>
              ))}
            </nav>
          </Panel>
        </aside>
        <section className="world-pane world-right">
          <Panel>
            {query.trim() ? (
              <>
                <p className="world-note world-note--gold">
                  {hits.length ? fill(tx.found, { n: hits.length, c: new Set(hits.map((h) => h.index)).size, t: totalOf(hits) }) : tx.nothing}
                </p>
                <ul className="world-list">
                  {hits.map((h) => (
                    <li key={itemKey(h.chest.at, h.item.slot)} className="world-row kit-line world-row--hit">
                      <ItemCell item={h.item} cat={cat} lang={lang} name={nameOf(h.item.id)} />
                      <button type="button" className="world-link" onClick={() => { setSelected(h.index); setQuery(''); }}>
                        {chestLabel(h.index)} · {fill(tx.cell, { n: h.item.slot + 1 })}
                      </button>
                      <span className="world-num">×{h.item.count}</span>
                      <span className="world-num">{h.item.level !== null ? `${tx.level} ${h.item.level}` : ''}</span>
                    </li>
                  ))}
                </ul>
              </>
            ) : chest ? (
              <div className="world-chest-grid">
                {chest.readOnly && <p className="world-note world-note--warn" role="status" title={chestReadOnlyText(chest.readOnly, lang)}>{tx.readOnlyChest}</p>}
                <SlotGrid
                  title={`${chestLabel(selected)} — ${nameOf(now!.prefab)}`} keys={chestKeys(capacity)} entryOf={entryOf}
                  cat={cat} lang={lang} edit={edit} testId="chest"
                  after={next && (
                    <div className="inv__cell">
                      <button type="button" className="world-upgrade" aria-label={tx.upgrade} title={fill(tx.upgradeHint, { cap: next.capacity })}
                        onClick={() => setUps((u) => upgradeIn(u, chest))}>+</button>
                    </div>
                  )}
                />
                {/* «Зачаровать» — под сеткой, по центру полосы-разделителя, крупная (решение пользователя 03.12) */}
                {editable && canEnchant(chest, ups) && (
                  <div className="world-enchant">
                    <Button title={tx.enchantHint} onClick={() => setUps((u) => enchantIn(u, chest))}>{tx.enchant}</Button>
                  </div>
                )}
                {/* «Максимальный стак» для всего сундука — как «Зачаровать»: по центру полосы, золотая */}
                {editable && (
                  <div className="world-enchant">
                    <Button variant="primary" title={tx.maxStackHint} disabled={maxAllStacks(entries, cat) === entries}
                      onClick={() => { const next = maxAllStacks(entries, cat); if (next !== entries) setDrafts((d) => ({ ...d, [chest.at]: next })); }}>
                      {tx.maxStack}
                    </Button>
                  </div>
                )}
              </div>
            ) : <p className="world-note">{tx.noChests}</p>}
          </Panel>
        </section>
      </div>
      {drag.ghost}
      {menu && edit && (
        <ContextMenu x={menu.x} y={menu.y} label={t('inv.menu.label', lang)} items={menuItems(menu.key)} onClose={() => setMenu(null)} />
      )}
      {dialog?.kind === 'edit' && open && cellEditable(open) && (
        <ItemEditDialog
          open entry={open} cat={cat} lang={lang}
          onEdit={(change) => act({ type: 'itemEdit', key: dialog.key, ...change })}
          onAction={(a) => act({ type: a === 'repair' ? 'itemRepair' : a === 'refill' ? 'itemRefill' : 'itemDuplicate', key: dialog.key })}
          onRemove={() => { act({ type: 'itemRemove', key: dialog.key }); setDialog(null); }}
          onClose={() => setDialog(null)}
        />
      )}
      {dialog?.kind === 'add' && (
        <ItemPickerDialog
          open cat={cat} lang={lang}
          onConfirm={(itemId, count, rarity) => { act({ type: 'itemAdd', key: dialog.key, itemId, count, rarity }); setDialog(null); }}
          onConfirmSet={(itemIds, rarity) => {
            // сет — в эту ячейку и дальше по свободным; что не влезло — списком
            const free = chest ? freeCells(entries, capacity) : 0;
            act({ type: 'itemAddMany', itemIds, rarity, start: dialog.key });
            setDialog(null);
            if (free < itemIds.length) setSetLeft(itemIds.slice(free).map((id) => itemName(cat, id, lang)));
          }}
          onClose={() => setDialog(null)}
        />
      )}
      {dialog?.kind === 'multi' && chest && (
        <ItemPickerDialog
          open cat={cat} lang={lang} onConfirm={() => {}} onClose={() => setDialog(null)}
          multi={{ limit: freeCells(entries, capacity), onConfirm: (itemIds, rarity) => {
            act({ type: 'itemAddMany', itemIds, rarity, full: true, start: dialog.key });
            setDialog(null);
          } }}
        />
      )}
      <Modal open={!!setLeft} onClose={() => setSetLeft(null)} title={t('inv.setAdd.title', lang)} lang={lang}>
        {setLeft && (
          <div className="item-pick__setnote">
            <p>{fill(tx.setLeft, { n: setLeft.length })}</p>
            <ul>{setLeft.map((n, i) => <li key={i}>{n}</li>)}</ul>
            <div className="item-edit__actions"><Button variant="success" autoFocus onClick={() => setSetLeft(null)}>{t('inv.edit.done', lang)}</Button></div>
          </div>
        )}
      </Modal>
    </div>
  );
}

/** Строка поиска: иконка как в ячейке (посох призыва — иконкой посоха) с подсказкой предмета. */
function ItemCell({ item, cat, lang, name }: { item: WorldItem; cat: Catalog; lang: Lang; name: string }) {
  const shown = shownItem(cat, item.id).id;
  const icon = itemIcon(shown);
  const style = { '--slot-rarity': rarityColor(cat.items.get(shown)?.rarity) } as CSSProperties;
  return (
    <span className="world-item">
      <ItemHover entry={{ itemId: shown }} cat={cat} lang={lang}>
        <span className="world-icon" style={style} tabIndex={0} aria-label={name}>
          {icon ? <img src={icon} alt="" draggable={false} /> : <span aria-hidden>{(name[0] ?? '?').toUpperCase()}</span>}
        </span>
      </ItemHover>
      <span className="world-item__name">{name}</span>
    </span>
  );
}
