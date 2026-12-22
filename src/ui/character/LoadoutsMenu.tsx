// «Наборы навыков»: квадратная кнопка с треугольником в правом верхнем углу дерева и выпадающий список действий:
// сохранить дерево как набор, загрузить, переименовать / удалить, сохранить в файл, открыть из файла.
// Библиотека наборов общая на программу (платформа), поэтому набор переносится между персонажами сам.
// Загрузка — одно действие `loadoutApply` (один шаг отмены); нехватку очков не запрещаем: запись в игру закрыта проверкой дерева.
import { useCallback, useEffect, useRef, useState, type Dispatch } from 'react';
import { createPortal } from 'react-dom';
import type { Catalog } from '../../core/data/catalog';
import {
  MAX_LOADOUTS, MAX_LOADOUT_NAME, applyLoadout, checkLoadout, cleanLoadoutName, fromSkills, sameLoadoutName, loadoutPoints,
  type LoadoutNotes, type LoadoutSet,
} from '../../core/rules/skill-loadout';
import { errorText } from '../../i18n/errors';
import type { Lang } from '../../i18n';
import type { LoadoutsApi } from '../../platform/types';
import { Button, ConfirmDialog, ContextMenu, Marquee, Modal, type MenuItem } from '../kit';
import { budget, type Action, type EditorState } from '../state/document-store';
import { fill, loadoutText } from './loadout-text';
import './loadouts.css';

type ListMode = 'load' | 'manage' | 'file';
type View =
  | { kind: 'save' }
  | { kind: 'list'; mode: ListMode }
  | { kind: 'rename'; index: number }
  | { kind: 'load'; index: number }
  | { kind: 'delete'; index: number }
  /** Набор с таким названием уже есть: заменить? replace — индекс замещаемого, then — что положить. */
  | { kind: 'replace'; replace: number; set: LoadoutSet; from: 'save' | 'rename' | 'import'; renameIndex?: number }
  | { kind: 'notice'; lines: string[] }
  /** Из файла пришёл набор с уже занятым названием: заменить, переименовать или отмена. */
  | { kind: 'importDup'; replace: number; set: LoadoutSet; notes: string[] };

export function LoadoutsMenu({ state, dispatch, cat, lang, api }: {
  state: EditorState; dispatch: Dispatch<Action>; cat: Catalog; lang: Lang; api: LoadoutsApi;
}) {
  const x = loadoutText(lang);
  const [sets, setSets] = useState<LoadoutSet[]>([]);
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const [view, setView] = useState<View | null>(null);
  const [name, setName] = useState('');
  const btn = useRef<HTMLButtonElement>(null);
  const doc = state.doc;

  const notice = useCallback((...lines: string[]) => setView({ kind: 'notice', lines }), []);
  const fail = useCallback((e: unknown) => notice(errorText(e, lang, 'loadout')), [lang, notice]);

  useEffect(() => {
    let off = false;
    api.load().then((r) => {
      if (off) return;
      setSets(r.sets);
      if (r.repaired) notice(loadoutText(lang).repaired);
    }, () => {});
    return () => { off = true; };
  }, [api]); // eslint-disable-line react-hooks/exhaustive-deps

  if (!doc) return null;

  /** Положить список в библиотеку: сначала запись, потом показ. */
  const persist = async (next: LoadoutSet[]): Promise<boolean> => {
    try { await api.save(next); setSets(next); return true; } catch (e) { fail(e); return false; }
  };
  const indexOfName = (n: string, except = -1) => sets.findIndex((s, i) => i !== except && sameLoadoutName(s.name, n));

  const open = () => {
    const r = btn.current?.getBoundingClientRect();
    setMenu(r ? { x: r.left, y: r.bottom + 4 } : { x: 0, y: 0 });
  };
  const items: MenuItem[] = [
    { label: x.save, onSelect: () => { setName(''); setView({ kind: 'save' }); } },
    { label: x.load, onSelect: () => setView({ kind: 'list', mode: 'load' }), disabled: !!doc.readOnly },
    { label: x.manage, onSelect: () => setView({ kind: 'list', mode: 'manage' }) },
    { label: x.toFile, onSelect: () => setView({ kind: 'list', mode: 'file' }) },
    { label: x.fromFile, onSelect: () => { void importFile(); } },
  ];

  const saveTree = async (finalName: string, replace = -1) => {
    const nodes = fromSkills(doc.character.skills, cat);
    if (!nodes.length) return notice(x.noSkills);
    const set: LoadoutSet = { name: finalName, game: 0, nodes };
    const dup = replace >= 0 ? replace : indexOfName(finalName);
    if (replace < 0 && dup >= 0) return setView({ kind: 'replace', replace: dup, set, from: 'save' });
    if (dup < 0 && sets.length >= MAX_LOADOUTS) return notice(x.tooMany);
    const next = dup >= 0 ? sets.map((s, i) => (i === dup ? set : s)) : [...sets, set];
    if (await persist(next)) notice(fill(x.savedSet, { name: finalName }));
  };

  const importFile = async () => {
    let got: LoadoutSet | null;
    try { got = await api.importFile(); } catch (e) { return fail(e); }
    if (!got) return;
    const checked = checkLoadout(got.nodes, cat);
    if (!checked.ok) return fail(checked.reason === 'empty' ? 'loadout-empty' : 'loadout-corrupt');
    const set: LoadoutSet = { name: cleanLoadoutName(got.name, x.fallbackName), game: got.game, nodes: checked.nodes };
    const dup = indexOfName(set.name);
    if (dup >= 0) { setName(set.name); return setView({ kind: 'importDup', replace: dup, set, notes: notesLines(checked, x) }); }
    if (sets.length >= MAX_LOADOUTS) return notice(x.tooMany);
    if (await persist([...sets, set])) notice(fill(x.added, { name: set.name }), ...notesLines(checked, x));
  };

  const doReplace = async (v: Extract<View, { kind: 'replace' }>) => {
    let next: LoadoutSet[];
    if (v.from === 'rename') {
      next = sets.filter((_, i) => i !== v.replace).map((s) => (s === sets[v.renameIndex!] ? v.set : s));
    } else {
      next = sets.map((s, i) => (i === v.replace ? v.set : s));
    }
    if (await persist(next)) notice(fill(v.from === 'import' ? x.added : x.savedSet, { name: v.set.name }));
  };

  const exportSet = async (set: LoadoutSet) => {
    try { if (await api.exportFile(set)) notice(fill(x.fileSaved, { name: set.name })); else setView(null); } catch (e) { fail(e); }
  };

  const cur = (v: { index: number }) => sets[v.index];
  const lv = view?.kind === 'load' ? view : null;
  const loadSet = lv ? cur(lv) : undefined;
  const loadChecked = loadSet ? checkLoadout(loadSet.nodes, cat) : null;
  const dv = view?.kind === 'delete' ? view : null;
  const rv = view?.kind === 'rename' ? view : null;

  return (
    <>
      <button ref={btn} type="button" className="kit-icon-button loadouts-btn" aria-label={x.button} title={x.button} aria-haspopup="menu" onClick={open}
        onMouseDown={(e) => e.stopPropagation()}>
        <svg viewBox="0 0 12 8" width="12" height="8" aria-hidden="true"><path d="M1 1l5 6 5-6z" /></svg>
      </button>
      {menu && <ContextMenu x={menu.x} y={menu.y} label={x.title} items={items} onClose={() => setMenu(null)} />}

      {/* окна — поверх всей программы, а не внутри рамки дерева (иначе их высота ограничена деревом) */}
      {createPortal(<>
      <Modal open={view?.kind === 'save'} onClose={() => setView(null)} title={x.save} lang={lang}>
        <form className="loadouts-form" onSubmit={(e) => { e.preventDefault(); const n = cleanLoadoutName(name, ''); if (n) void saveTree(n); }}>
          <label className="loadouts-form__label">
            {x.nameLabel}
            <input className="kit-input" data-autofocus value={name} maxLength={MAX_LOADOUT_NAME} onChange={(e) => setName(e.target.value)} />
          </label>
          <div className="kit-button-group kit-button-group--row loadouts-actions">
            <Button variant="secondary" onClick={() => setView(null)}>{x.cancel}</Button>
            <Button variant="primary" disabled={!cleanLoadoutName(name, '')} onClick={() => { const n = cleanLoadoutName(name, ''); if (n) void saveTree(n); }}>{x.saveConfirm}</Button>
          </div>
        </form>
      </Modal>

      <Modal open={view?.kind === 'list'} onClose={() => setView(null)} title={view?.kind === 'list' ? ({ load: x.load, manage: x.manage, file: x.toFile })[view.mode] : x.title} lang={lang} wide>
        {view?.kind === 'list' && (
          sets.length === 0 ? <p className="loadouts-empty">{x.empty}</p> : (
            <ul className="loadouts-list">
              {sets.map((s, i) => (
                <li key={`${i}:${s.name}`} className="loadouts-row">
                  <Marquee className="loadouts-row__name">{s.name}</Marquee>
                  <span className="loadouts-row__pts">{fill(x.points, { n: loadoutPoints(s.nodes, cat).total })}</span>
                  <span className="kit-button-group kit-button-group--row loadouts-row__btns">
                    {view.mode === 'load' && <Button size="small" variant="primary" onClick={() => setView({ kind: 'load', index: i })}>{x.loadRow}</Button>}
                    {view.mode === 'manage' && <>
                      <Button size="small" onClick={() => { setName(s.name); setView({ kind: 'rename', index: i }); }}>{x.rename}</Button>
                      <Button size="small" variant="danger" onClick={() => setView({ kind: 'delete', index: i })}>{x.remove}</Button>
                    </>}
                    {view.mode === 'file' && <Button size="small" onClick={() => { void exportSet(s); }}>{x.toFile}</Button>}
                  </span>
                </li>
              ))}
            </ul>
          )
        )}
      </Modal>

      <Modal open={!!lv && !!loadSet && !!loadChecked} onClose={() => setView({ kind: 'list', mode: 'load' })} title={loadSet ? fill(x.loadTitle, { name: loadSet.name }) : ''} lang={lang}>
        {loadSet && loadChecked && (loadChecked.ok ? (() => {
          const p = loadoutPoints(loadChecked.nodes, cat);
          const have = budget(state, cat).earned;
          const short = Math.max(0, p.total - have);
          return (
            <div className="loadouts-info">
              <p>{x.loadInfo}</p>
              <p>{fill(x.need, { need: p.total, have })}</p>
              <p className="loadouts-info__dim">{fill(x.groups, { a: p.warrior, b: p.mage, c: p.ranger, d: p.general })}</p>
              {short > 0 && <p className="loadouts-info__warn" role="alert">{fill(x.short, { n: short })}</p>}
              {notesLines(loadChecked, x).map((l) => <p key={l} className="loadouts-info__dim">{l}</p>)}
              <div className="kit-button-group kit-button-group--row loadouts-actions">
                <Button variant="secondary" onClick={() => setView({ kind: 'list', mode: 'load' })}>{x.cancel}</Button>
                <Button variant="primary" autoFocus onClick={() => {
                  const r = applyLoadout(doc.character.skills, loadSet.nodes, cat);
                  if (!r.ok) return fail(r.reason === 'empty' ? 'loadout-empty' : 'loadout-no-fit');
                  dispatch({ type: 'loadoutApply', skills: r.skills });
                  setView(null);
                }}>{x.loadRow}</Button>
              </div>
            </div>
          );
        })() : (
          <div className="loadouts-info">
            <p role="alert">{errorText(loadChecked.reason === 'empty' ? 'loadout-empty' : 'loadout-no-fit', lang, 'loadout')}</p>
            <div className="kit-button-group kit-button-group--row loadouts-actions"><Button onClick={() => setView({ kind: 'list', mode: 'load' })}>{x.close}</Button></div>
          </div>
        ))}
      </Modal>

      <Modal open={!!rv} onClose={() => setView({ kind: 'list', mode: 'manage' })} title={rv && cur(rv) ? fill(x.renameTitle, { name: cur(rv).name }) : ''} lang={lang}>
        {rv && cur(rv) && (() => {
          const go = () => {
            const n = cleanLoadoutName(name, '');
            if (!n) return;
            const cursor = cur(rv)!;
            if (n === cursor.name) return setView({ kind: 'list', mode: 'manage' });
            const dup = indexOfName(n, rv.index);
            if (dup >= 0) return setView({ kind: 'replace', replace: dup, set: { ...cursor, name: n }, from: 'rename', renameIndex: rv.index });
            void persist(sets.map((s, i) => (i === rv.index ? { ...s, name: n } : s))).then((ok) => { if (ok) setView({ kind: 'list', mode: 'manage' }); });
          };
          return (
            <form className="loadouts-form" onSubmit={(e) => { e.preventDefault(); go(); }}>
              <label className="loadouts-form__label">
                {x.nameLabel}
                <input className="kit-input" data-autofocus value={name} maxLength={MAX_LOADOUT_NAME} onChange={(e) => setName(e.target.value)} />
              </label>
              <div className="kit-button-group kit-button-group--row loadouts-actions">
                <Button variant="secondary" onClick={() => setView({ kind: 'list', mode: 'manage' })}>{x.cancel}</Button>
                <Button variant="primary" disabled={!cleanLoadoutName(name, '')} onClick={go}>{x.saveConfirm}</Button>
              </div>
            </form>
          );
        })()}
      </Modal>

      <ConfirmDialog
        open={!!dv && !!cur(dv)} danger lang={lang}
        title={dv && cur(dv) ? fill(x.deleteTitle, { name: cur(dv).name }) : ''}
        items={[dv && cur(dv) ? fill(x.deleteInfo, { name: cur(dv).name }) : '']}
        confirmLabel={x.delete} cancelLabel={x.cancel}
        onCancel={() => setView({ kind: 'list', mode: 'manage' })}
        onConfirm={() => { if (dv) void persist(sets.filter((_, i) => i !== dv.index)).then((ok) => { if (ok) setView({ kind: 'list', mode: 'manage' }); }); }}
      />

      <ConfirmDialog
        open={view?.kind === 'replace'} lang={lang}
        title={view?.kind === 'replace' ? view.set.name : ''}
        items={[x.exists]} confirmLabel={x.replace} cancelLabel={x.cancel}
        onCancel={() => setView(null)}
        onConfirm={() => { if (view?.kind === 'replace') void doReplace(view); }}
      />

      <Modal open={view?.kind === 'importDup'} onClose={() => setView(null)} title={view?.kind === 'importDup' ? view.set.name : ''} lang={lang}>
        {view?.kind === 'importDup' && (() => {
          const v = view;
          const n = cleanLoadoutName(name, '');
          const taken = !!n && indexOfName(n) >= 0;
          const renameTo = async () => {
            if (!n || taken) return;
            if (sets.length >= MAX_LOADOUTS) return notice(x.tooMany);
            const set = { ...v.set, name: n };
            if (await persist([...sets, set])) notice(fill(x.added, { name: n }), ...v.notes);
          };
          const replace = async () => {
            if (await persist(sets.map((s, i) => (i === v.replace ? v.set : s)))) notice(fill(x.added, { name: v.set.name }), ...v.notes);
          };
          return (
            <form className="loadouts-form" onSubmit={(e) => { e.preventDefault(); void renameTo(); }}>
              <p>{x.existsImport}</p>
              <label className="loadouts-form__label">
                {x.newName}
                <input className="kit-input" data-autofocus value={name} maxLength={MAX_LOADOUT_NAME} onChange={(e) => setName(e.target.value)} />
              </label>
              {taken && <p className="loadouts-warn" role="status">{x.nameTaken}</p>}
              <div className="kit-button-group kit-button-group--row loadouts-actions">
                <Button variant="secondary" onClick={() => setView(null)}>{x.cancel}</Button>
                <Button variant="danger" onClick={() => void replace()}>{x.replace}</Button>
                <Button variant="primary" disabled={!n || taken} onClick={() => void renameTo()}>{x.rename}</Button>
              </div>
            </form>
          );
        })()}
      </Modal>

      <Modal open={view?.kind === 'notice'} onClose={() => setView(null)} title={x.title} lang={lang}>
        {view?.kind === 'notice' && (
          <div className="loadouts-info">
            {view.lines.map((l, i) => <p key={i}>{l}</p>)}
            <div className="kit-button-group kit-button-group--row loadouts-actions"><Button variant="primary" autoFocus onClick={() => setView(null)}>{x.ok}</Button></div>
          </div>
        )}
      </Modal>
      </>, document.body)}
    </>
  );
}

/** Замечания о пропущенном, сниженном и оторванном (только ненулевые). */
function notesLines(n: LoadoutNotes, x: ReturnType<typeof loadoutText>): string[] {
  return [
    n.skipped ? fill(x.skipped, { n: n.skipped }) : '',
    n.lowered ? fill(x.lowered, { n: n.lowered }) : '',
    n.detached ? fill(x.detached, { n: n.detached }) : '',
  ].filter(Boolean);
}
