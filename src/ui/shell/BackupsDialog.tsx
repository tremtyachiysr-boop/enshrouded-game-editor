import { langInfo } from '../../i18n/langs';
// Бэкапы выбранного слота: персонаж и мир, свои бэкапы игры и бэкапы программы; «Восстановить» (с подтверждением, только при закрытой игре), «Открыть папку».
import { useEffect, useState } from 'react';
import { t, type Lang } from '../../i18n';
import { errorText } from '../../i18n/errors';
import { worldMissing } from '../world-choice';
import type { BackupInfo, Platform, SaveSlot } from '../../platform/types';
import { Button, ConfirmDialog, Modal, PairSwitch } from '../kit';

const folderOf = (path: string) => path.replace(/[\\/][^\\/]*$/, '') || path;

export function BackupsDialog({ open, platform, slot, lang, gameRunning, dirty, onClose, onRestored, worldPath = null, worlds = [] }: {
  open: boolean; platform: Platform; slot: SaveSlot; lang: Lang; gameRunning: boolean; dirty: boolean;
  onClose: () => void; onRestored: () => void;
  /** Мир, выбранный для сейва (как на «Сундуках»); null — не выбран. Не мир с тем же номером: номера не связаны (issue #3). */
  worldPath?: string | null;
  /** Миры в папке сейва: чтобы сказать, почему мира нет (нет миров или не выбран). */
  worlds?: string[];
}) {
  const [file, setFile] = useState<'character' | 'world'>('character');
  const noWorld = file === 'world' ? worldMissing(!!worldPath, worlds) : null;
  const target = file === 'world' ? worldPath : slot.path;
  const [list, setList] = useState<BackupInfo[] | null>(null);
  const [pick, setPick] = useState<BackupInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  // что восстановлено: показываем сообщением, пока пользователь не нажмёт «ОК»
  const [done, setDone] = useState<{ file: 'character' | 'world'; backup: BackupInfo } | null>(null);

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
      setDone({ file, backup: pick });
      setPick(null);
    } catch (e) { setPick(null); setError(errorText(e, lang, 'restore')); }
  };

  const dateOf = (b: BackupInfo) => new Date(b.created).toLocaleString(langInfo(lang).locale);
  const sourceOf = (b: BackupInfo) => (b.source === 'game' ? t('backups.src.game', lang, { n: b.slot ?? 0 }) : t('backups.src.editor', lang));
  const finish = () => { setDone(null); onRestored(); };
  const items = [t('backups.restore.item', lang), ...(dirty ? [t('backups.restore.itemDirty', lang)] : [])];
  return (
    <>
      <Modal open={open && !pick && !done} onClose={onClose} title={t('backups.title', lang)} lang={lang}>
        <div className="backups-files">
          <PairSwitch value={file} onChange={setFile} label={t('backups.title', lang)}
            left={{ value: 'character', label: t('backups.file.character', lang) }}
            right={{ value: 'world', label: t('backups.file.world', lang) }} />
        </div>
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
