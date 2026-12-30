// Вкладка «Персонаж»: слева экипировка, в центре дерево навыков, под ним быстрый доступ и инвентарь, справа прогресс и очки.
// Инвентарь, быстрый доступ и экипировка правятся: клик по предмету — окно «Предмет», по пустой ячейке — выбор предмета,
// перетаскивание — перенос/обмен/объединение. В ячейку экипировки — только подходящие по слоту (шлем — в голову,
// кольцо — в кольцо, одно и то же кольцо дважды нельзя): окно выбора отфильтровано, перенос проверяет хранилище.
import { useCallback, useMemo, useState, type Dispatch, type ReactNode } from 'react';
import type { Catalog } from '../../core/data/catalog';
import type { ItemEntry } from '../../core/save/character-view';
import { dollSlotOf, pickFilterFor } from '../../core/save/equipment';
import { entryAt, layoutOf } from '../../core/save/inventory-cells';
import { t, type Lang } from '../../i18n';
import type { LoadoutsApi } from '../../platform/types';
import { ItemEditDialog } from '../item/ItemEditDialog';
import { ItemPickerDialog } from '../item/ItemPickerDialog';
import { Button, ContextMenu, Modal, type MenuItem } from '../kit';
import { itemName } from './item-view';
import { cellsOf, reducer, type Action, type EditorState } from '../state/document-store';
import { SkillTree } from '../tree/SkillTree';
import { ActionBar } from './ActionBar';
import { EquipmentColumn } from './EquipmentColumn';
import { InventoryGrid } from './InventoryGrid';
import { PointSourcesPanel } from './PointSourcesPanel';
import { ProgressPanel } from './ProgressPanel';
import { LoadoutsMenu } from './LoadoutsMenu';
import { TreeFullButton, TreeSplitButton, loadTreeSplit, saveTreeSplit, useTreeFullEsc, type TreeSplit } from './TreeFullButton';
import { cellEditable, type CellEdit } from './cell-edit';
import { cellMenuItems } from './cell-menu';
import { useCellDrag } from './cell-drag';
import { useCellSelection } from './cell-select';
import { SelectionBar } from './SelectionBar';
import { duplicateRoom } from '../../core/save/inventory-edit';
import { WORN_SLOTS, VANITY_SLOTS, hasItem } from './item-view';

/** Подпись ячейки экипировки для заголовка окна выбора: «Голова», «Внешний вид: Голова». */
function slotTitle(slot: number, lang: Lang): string {
  const worn = WORN_SLOTS.find((s) => s.slot === slot);
  if (worn) return t(worn.label, lang);
  const v = VANITY_SLOTS.find((s) => s.slot === slot);
  return v ? `${t('equip.vanity', lang)}: ${t(v.label, lang)}` : '';
}

export function CharacterTab({ state, dispatch, cat, lang, top, loadouts }: {
  state: EditorState; dispatch: Dispatch<Action>; cat: Catalog; lang: Lang;
  /** Верхний блок левой колонки (выбор сохранения) — над экипировкой. */
  top?: ReactNode;
  /** Наборы навыков (библиотека и файл обмена); нет — кнопки наборов нет. */
  loadouts?: LoadoutsApi;
}) {
  const [dialog, setDialog] = useState<{ kind: 'edit' | 'add' | 'replace' | 'multi'; key: string } | null>(null);
  // сет целиком не влез: сколько положено и что осталось
  const [setNote, setSetNote] = useState<{ added: number; total: number; left: string[] } | null>(null);
  // меню правой кнопки у ячейки и внутренний буфер «Копировать» (не системный)
  const [menu, setMenu] = useState<{ key: string; x: number; y: number } | null>(null);
  const [clip, setClip] = useState<ItemEntry | null>(null);
  const [treeFull, setTreeFull] = useState(false);
  const [treeSplit, setTreeSplit] = useState<TreeSplit>(loadTreeSplit);
  const toggleSplit = () => setTreeSplit((v) => { const next = v === 'low' ? 'tall' : 'low'; saveTreeSplit(next); return next; });
  const closeTreeFull = useCallback(() => setTreeFull(false), []);
  useTreeFullEsc(treeFull, closeTreeFull);
  const doc = state.doc;
  const character = doc?.character;
  // Примет ли хранилище действие (без записи): та же проверка, что при отпускании — слот, кольца, рюкзак, неизвестные
  const accepts = (a: Action) => reducer(state, a, cat) !== state;
  const drag = useCellDrag(
    (from, to) => dispatch({ type: 'itemMove', from, to }),
    (key) => !!character && hasItem(entryAt(character, key)) && cellEditable(entryAt(character, key)),
    (from, to) => !!doc && cellsOf(doc, cat).has(to) && accepts({ type: 'itemMove', from, to }),
  );
  // выделение нескольких ячеек — только инвентарь и рюкзак (не быстрый доступ, не экипировка)
  const bagKeys = useMemo(() => (character ? layoutOf(character, cat).bag : []), [character, cat]);
  const select = useCellSelection(
    bagKeys, (k) => !!character && hasItem(entryAt(character, k)) && cellEditable(entryAt(character, k)),
    `${state.slot?.path ?? ''}:${doc?.sha256 ?? ''}`,
  );
  const pickSlot = dialog && (dialog.kind === 'add' || dialog.kind === 'replace') ? dollSlotOf(dialog.key) : undefined;
  // фильтр окна выбора для ячейки экипировки: стабилен, пока не сменились ячейка и надетое
  const allow = useMemo(
    () => (character && pickSlot !== undefined ? pickFilterFor(character, pickSlot, cat) : undefined),
    [character?.equipment, character?.extra, pickSlot, cat], // eslint-disable-line react-hooks/exhaustive-deps
  );
  if (!doc || !character) return null;
  // документ только для чтения: смотреть можно, править нельзя
  const edit: CellEdit | undefined = doc.readOnly || character._itemsLocked ? undefined : {
    drag,
    label: t('inv.cell.add', lang),
    open: (key) => {
      const e = entryAt(character, key);
      if (cellEditable(e)) setDialog({ kind: hasItem(e) ? 'edit' : 'add', key });
    },
    menu: (key, x, y) => setMenu({ key, x, y }),
  };
  // экипировку правим, только если ячейки куклы в сейве известны (бит маски на каждую запись)
  const equipEdit: CellEdit | undefined = edit && character._equipDoll ? { ...edit, label: t('equip.cell.add', lang), menu: undefined } : undefined;
  const entry = dialog?.kind === 'edit' ? entryAt(character, dialog.key) : null;
  const worn = dialog ? dollSlotOf(dialog.key) !== undefined : false;
  const menuItems = (key: string): MenuItem[] => cellMenuItems(entryAt(character, key), cat, lang, {
    onAdd: () => setDialog({ kind: 'add', key }),
    onAddMany: () => setDialog({ kind: 'multi', key }),
    canPaste: !!clip && accepts({ type: 'itemPaste', key, entry: clip }),
    onPaste: () => { if (clip) dispatch({ type: 'itemPaste', key, entry: clip }); },
    onCopy: setClip,
    canDuplicate: accepts({ type: 'itemDuplicateMax', key }),
    onDuplicate: () => dispatch({ type: 'itemDuplicateMax', key }),
    onMaxStack: (stack) => dispatch({ type: 'itemEdit', key, count: stack }),
    onRemove: () => dispatch({ type: 'itemRemove', key }),
  });
  return (
    <div className={`char-tab char-tab--split-${treeSplit}${treeFull ? ' char-tab--tree-full' : ''}`}>
      <aside className="char-tab__col char-tab__left">
        {top}
        <EquipmentColumn character={character} cat={cat} lang={lang} edit={equipEdit} />
      </aside>
      <div className="char-tab__center">
        <div className="char-tab__tree">
          <SkillTree state={state} dispatch={dispatch} cat={cat} lang={lang} />
          {loadouts && <LoadoutsMenu state={state} dispatch={dispatch} cat={cat} lang={lang} api={loadouts} />}
          <TreeFullButton full={treeFull} onToggle={() => setTreeFull((v) => !v)} lang={lang} />
          <TreeSplitButton split={treeSplit} onToggle={toggleSplit} lang={lang} />
        </div>
        <div className="char-tab__bag">
          <ActionBar character={character} cat={cat} lang={lang} edit={edit} />
          <div className="char-tab__inventory">
            <InventoryGrid character={character} cat={cat} lang={lang} edit={edit} select={edit ? select : undefined} bar={edit && (
              <SelectionBar
                count={select.keys.length} lang={lang}
                canMaxStack={accepts({ type: 'itemMany', op: 'maxStack', keys: select.keys })}
                room={duplicateRoom(character, select.keys, bagKeys)}
                onMaxStack={() => dispatch({ type: 'itemMany', op: 'maxStack', keys: select.keys })}
                onDuplicate={() => dispatch({ type: 'itemMany', op: 'duplicate', keys: select.keys })}
                onRemove={() => { dispatch({ type: 'itemMany', op: 'remove', keys: select.keys }); select.clear(); }}
                onClear={select.clear}
              />
            )} />
          </div>
        </div>
      </div>
      <aside className="char-tab__col char-tab__right">
        <ProgressPanel state={state} dispatch={dispatch} cat={cat} lang={lang} />
        <PointSourcesPanel state={state} dispatch={dispatch} cat={cat} lang={lang} />
      </aside>
      {drag.ghost}
      {menu && edit && (
        <ContextMenu x={menu.x} y={menu.y} label={t('inv.menu.label', lang)} items={menuItems(menu.key)} onClose={() => setMenu(null)} />
      )}
      {dialog?.kind === 'edit' && entry && cellEditable(entry) && (
        <ItemEditDialog
          open entry={entry} cat={cat} lang={lang}
          onEdit={(change) => dispatch({ type: 'itemEdit', key: dialog.key, ...change })}
          onAction={(a) => dispatch({ type: a === 'repair' ? 'itemRepair' : a === 'refill' ? 'itemRefill' : 'itemDuplicate', key: dialog.key })}
          onRemove={() => { dispatch({ type: 'itemRemove', key: dialog.key }); setDialog(null); }}
          onClose={() => setDialog(null)}
          equip={worn ? {
            canUnequip: accepts({ type: 'itemUnequip', key: dialog.key }),
            onUnequip: () => { dispatch({ type: 'itemUnequip', key: dialog.key }); setDialog(null); },
            onReplace: () => setDialog({ kind: 'replace', key: dialog.key }),
          } : undefined}
        />
      )}
      {(dialog?.kind === 'add' || dialog?.kind === 'replace') && (
        <ItemPickerDialog
          open cat={cat} lang={lang} allow={allow}
          title={pickSlot !== undefined ? t('equip.pick.title', lang, { slot: slotTitle(pickSlot, lang) }) : undefined}
          confirmLabel={pickSlot !== undefined ? t('equip.pick.equip', lang) : undefined}
          onConfirm={(itemId, count, rarity) => {
            dispatch(dialog.kind === 'replace'
              ? { type: 'itemReplace', key: dialog.key, itemId, rarity }
              : { type: 'itemAdd', key: dialog.key, itemId, count, rarity });
            setDialog(null);
          }}
          onConfirmSet={dialog.kind === 'add' && pickSlot === undefined ? (itemIds, rarity) => {
            // в инвентарь и рюкзак по порядку; быстрая панель и экипировка не трогаются
            const free = layoutOf(character, cat).bag.filter((k) => !entryAt(character, k)).length;
            dispatch({ type: 'itemAddMany', items: itemIds.map((itemId) => ({ itemId, rarity })) });
            setDialog(null);
            if (free < itemIds.length) {
              setSetNote({ added: free, total: itemIds.length, left: itemIds.slice(free).map((id) => itemName(cat, id, lang)) });
            }
          } : undefined}
          onClose={() => setDialog(null)}
        />
      )}
      {dialog?.kind === 'multi' && (() => {
        // места: свободные ячейки инвентаря и рюкзака + сама ячейка, если она в быстром доступе
        const bag = layoutOf(character, cat).bag;
        const limit = bag.filter((k) => !entryAt(character, k)).length + (bag.includes(dialog.key) ? 0 : 1);
        return (
          <ItemPickerDialog
            open cat={cat} lang={lang} onConfirm={() => {}} onClose={() => setDialog(null)}
            multi={{ limit, onConfirm: (items) => {
              dispatch({ type: 'itemAddMany', items, full: true, start: dialog.key });
              setDialog(null);
            } }}
          />
        );
      })()}
      <Modal open={!!setNote} onClose={() => setSetNote(null)} title={t('inv.setAdd.title', lang)} lang={lang}>
        {setNote && (
          <div className="item-pick__setnote">
            <p>{t('inv.setAdd.added', lang, { n: setNote.added, total: setNote.total })}</p>
            <p>{t('inv.setAdd.left', lang)}</p>
            <ul>{setNote.left.map((n, i) => <li key={i}>{n}</li>)}</ul>
            <div className="item-edit__actions"><Button variant="success" autoFocus onClick={() => setSetNote(null)}>{t('inv.edit.done', lang)}</Button></div>
          </div>
        )}
      </Modal>
    </div>
  );
}
