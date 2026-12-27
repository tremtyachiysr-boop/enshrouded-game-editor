import { langInfo } from '../../i18n/langs';
// Бэкапы выбранного слота: персонаж и мир, свои бэкапы игры и бэкапы программы; «Восстановить» (с подтверждением, только при закрытой игре), «Открыть папку».
// Вверху окна — чей персонаж и какой мир показаны; их можно выбрать прямо здесь. Этот выбор живёт только в окне
// и не меняет сейв и мир, выбранные в программе (решение пользователя 23.12.2026).
import { useEffect, useState } from 'react';
import { t, type Lang } from '../../i18n';
import { errorText } from '../../i18n/errors';
import { worldForCharacter, worldMissing } from '../world-choice';
import type { BackupInfo, Platform, SaveSlot } from '../../platform/types';
import { Button, ConfirmDialog, Marquee, Modal, PairSwitch } from '../kit';
import { SlotBadge } from './SlotPicker';
import { tauriWorldApi } from '../world/world-api';
import { worldSource } from '../world/WorldPicker';

const folderOf = (path: string) => path.replace(/[\\/][^\\/]*$/, '') || path;
/** Имя из пути, пока имя мира не прочитано: world1.ksd → world1. */
const fileLabel = (path: string) => path.replace(/^.*[\\/]/, '').replace(/\.ksd$/i, '');
const ORDER = { steam: 0, local: 1, manual: 2 } as const;

export function BackupsDialog({ open, platform, slot, lang, gameRunning, dirty, onClose, onRestored, worldPath = null, worlds = [] }: {
  open: boolean; platform: Platform; slot: SaveSlot; lang: Lang; gameRunning: boolean; dirty: boolean;
  onClose: () => void;
  /** Восстановлен файл `path` (персонаж или мир, выбранные в окне). */
  onRestored: (path: string) => void;
  /** Мир, выбранный для сейва (как на «Сундуках»); null — не выбран. Не мир с тем же номером: номера не связаны (issue #3). */
  worldPath?: string | null;
  /** Миры в папке сейва: чтобы сказать, почему мира нет (нет миров или не выбран). */
  worlds?: string[];
}) {
  const [file, setFile] = useState<'character' | 'world'>('character');
  // Чей персонаж и какой мир показаны: при открытии — выбранные в программе; выбор в окне их не меняет.
  const [who, setWho] = useState<SaveSlot>(slot);
  const [whoWorld, setWhoWorld] = useState<string | null>(worldPath);
  const [whoWorlds, setWhoWorlds] = useState<string[]>(worlds);
  const [picking, setPicking] = useState<'character' | 'world' | null>(null);
  const [slots, setSlots] = useState<SaveSlot[] | null>(null);
  const [names, setNames] = useState<Record<string, string | null>>({});
  const worldApi = platform.world ?? tauriWorldApi;
  const noWorld = file === 'world' ? worldMissing(!!whoWorld, whoWorlds) : null;
  const target = file === 'world' ? whoWorld : who.path;
  // правки редактора теряются, только если восстанавливается открытый в программе файл
  const touchesOpen = target !== null && (target === slot.path || target === worldPath);
  const nameOf = (w: string) => names[w] ?? fileLabel(w);
  const readNames = (list: string[]) => {
    for (const w of list) {
      if (w in names) continue;
      worldApi.chests(w).then((d) => setNames((n) => ({ ...n, [w]: d.name })), () => setNames((n) => ({ ...n, [w]: null })));
    }
  };

  useEffect(() => {
    if (!open) return;
    setWho(slot); setWhoWorld(worldPath); setWhoWorlds(worlds); setPicking(null); setSlots(null);
    if (worldPath) readNames([worldPath]);
  }, [open]); // eslint-disable-line react-hooks/exhaustive-deps -- при каждом открытии — выбранное в программе

  const showCharacters = () => {
    setPicking('character');
    platform.listSaves().then((l) => setSlots(l.filter((s) => !s.problem).sort((a, b) => ORDER[a.source] - ORDER[b.source] || a.slot - b.slot)), () => setSlots([]));
  };
  const showWorlds = () => { setPicking('world'); readNames(whoWorlds); };
  const chooseCharacter = async (c: SaveSlot) => {
    setPicking(null);
    if (c.path === who.path) return;
    setWho(c);
    const own = c.path === slot.path;
    const list = own ? worlds : (platform.listWorlds ? await platform.listWorlds(c.path).catch(() => []) : []);
    const w = own ? worldPath : await worldForCharacter(platform, c.path);
    setWhoWorlds(list); setWhoWorld(w);
    if (w) readNames([w]);
  };
  const [list, setList] = useState<BackupInfo[] | null>(null);
  const [pick, setPick] = useState<BackupInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  // что восстановлено: показываем сообщением, пока пользователь не нажмёт «ОК»
  const [done, setDone] = useState<{ file: 'character' | 'world'; backup: BackupInfo; path: string } | null>(null);

  useEffect(() => {
    if (!open) { setFile('character'); return; }
    let off = false;
    setList(null); setError(null);
    if (!target) return;
    platform.listBackups(target).then((l) => { if (!off) setList([...l].sort((a, b) => b.created - a.created)); })
      .catch((e: unknown) => { if (!off) { setList([]); setError(errorText(e, lang, 'backups')); } });
    return () => { off = true; };
  }, [open, platform, target]);

  const restore = async () => {
    if (!pick || !target) return;
    try {
      await platform.restoreBackup(pick.path, target);
      setDone({ file, backup: pick, path: target });
      setPick(null);
    } catch (e) { setPick(null); setError(errorText(e, lang, 'restore')); }
  };

  const dateOf = (b: BackupInfo) => new Date(b.created).toLocaleString(langInfo(lang).locale);
  const sourceOf = (b: BackupInfo) => (b.source === 'game' ? t('backups.src.game', lang, { n: b.slot ?? 0 }) : t('backups.src.editor', lang));
  const finish = () => { const path = done?.path ?? ''; setDone(null); onRestored(path); };
  const items = [t('backups.restore.item', lang), ...(dirty && touchesOpen ? [t('backups.restore.itemDirty', lang)] : [])];
  const pickList = picking === 'character' ? (
    <ul className="kit-list slot-list" data-testid="backups-pick-character">
      {(slots ?? []).map((s) => (
        <li key={s.path}>
          <button type="button" className="kit-list-item" aria-current={s.path === who.path || undefined} onClick={() => void chooseCharacter(s)}>
            <SlotBadge source={s.source} lang={lang} />
            <Marquee className="slot-item__name">{s.name}</Marquee>
            <span className="slot-item__level">{s.unread ? t('slot.unread', lang) : t('app.level', lang, { n: s.level })}</span>
          </button>
        </li>
      ))}
    </ul>
  ) : picking === 'world' ? (
    <ul className="kit-list slot-list" data-testid="backups-pick-world">
      {whoWorlds.map((w) => (
        <li key={w}>
          <button type="button" className="kit-list-item" aria-current={w === whoWorld || undefined} onClick={() => { setPicking(null); setWhoWorld(w); }}>
            {(() => { const src = worldSource(w, who.source); return src && <SlotBadge source={src} />; })()}
            <Marquee className="slot-item__name">{nameOf(w)}</Marquee>
          </button>
        </li>
      ))}
    </ul>
  ) : null;
  return (
    <>
      <Modal open={open && !pick && !done} onClose={picking ? () => setPicking(null) : onClose} title={t('backups.title', lang)} lang={lang}>
        {/* Сначала — чьи бэкапы (персонаж или мир), под ним — выбор только этого файла (замечание пользователя 27.12.2026). */}
        {!picking && (
          <div className="backups-files">
            <PairSwitch value={file} onChange={setFile} label={t('backups.title', lang)}
              left={{ value: 'character', label: t('backups.file.character', lang) }}
              right={{ value: 'world', label: t('backups.file.world', lang) }} />
          </div>
        )}
        <div className="backups-who" data-testid="backups-who">
          {file === 'character' ? (
            <button type="button" className="slot-button" aria-expanded={picking === 'character'} data-testid="backups-who-character"
              aria-label={t('backups.file.character', lang)}
              onClick={() => (picking === 'character' ? setPicking(null) : showCharacters())}>
              <SlotBadge source={who.source} lang={lang} />
              <Marquee className="slot-button__label">{who.name || fileLabel(who.path)}</Marquee>
              <span aria-hidden="true">▾</span>
            </button>
          ) : (
            <button type="button" className="slot-button" aria-expanded={picking === 'world'} data-testid="backups-who-world" disabled={whoWorlds.length === 0}
              aria-label={t('backups.file.world', lang)}
              onClick={() => (picking === 'world' ? setPicking(null) : showWorlds())}>
              {whoWorld && (() => { const src = worldSource(whoWorld, who.source); return src && <SlotBadge source={src} />; })()}
              <Marquee className="slot-button__label">{whoWorld ? nameOf(whoWorld) : '—'}</Marquee>
              <span aria-hidden="true">▾</span>
            </button>
          )}
        </div>
        <p className="kit-note backups-who__note">{t('backups.pick.note', lang)}</p>
        {pickList}
        {!picking && <>
        {noWorld && <p className="backups-warn" data-testid="backups-no-world">{t(noWorld === 'none' ? 'backups.world.none' : 'backups.world.choose', lang)}</p>}
        {list && list.length === 0 && <p>{t('backups.empty', lang)}</p>}
        {error && <p role="alert" className="backups-error">{error}</p>}
        {gameRunning && <p className="backups-warn">{t('save.reason.gameRunning', lang)}</p>}
        <ul className="backups-list">
          {(list ?? []).map((b) => (
            <li key={b.path}>
              <span className="backups-list__what">
                <span>{dateOf(b)}</span>
                <span className="kit-note">
                  {sourceOf(b)}
                  {' — '}{t(`backups.src.hint.${b.source}`, lang)}
                </span>
              </span>
              <span className="backups-list__size">{t('backups.size', lang, { kb: Math.max(1, Math.round(b.size / 1024)) })}</span>
              <Button disabled={gameRunning} onClick={() => setPick(b)}>{t('backups.restore', lang)}</Button>
            </li>
          ))}
        </ul>
        <div className="kit-button-group kit-button-group--row slot-actions">
          <Button onClick={() => void platform.openFolder(folderOf(target ?? slot.path)).catch((e: unknown) => setError(errorText(e, lang, 'folder')))}>{t('backups.openFolder', lang)}</Button>
          <Button variant="danger" onClick={onClose}>{t('backups.close', lang)}</Button>
        </div>
        </>}
      </Modal>
      <ConfirmDialog
        open={open && !!pick}
        title={t('backups.restore.title', lang)}
        items={items}
        confirmLabel={t('backups.restore', lang)}
        cancelLabel={t('backups.restore.cancel', lang)}
        danger
        lang={lang}
        onCancel={() => setPick(null)}
        onConfirm={() => void restore()}
      />
      <Modal open={open && !!done} onClose={finish} title={t('backups.done.title', lang)} lang={lang}>
        {done && (
          <div className="backups-done" role="status">
            <p>{t(`backups.done.${done.file}`, lang, { date: dateOf(done.backup) })}</p>
            <p className="kit-note">{sourceOf(done.backup)}</p>
          </div>
        )}
        <div className="kit-button-group kit-button-group--row slot-actions">
          <Button variant="primary" autoFocus onClick={finish}>{t('kit.ok', lang)}</Button>
        </div>
      </Modal>
    </>
  );
}
