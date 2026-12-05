// Бэкапы выбранного слота: персонаж и мир, свои бэкапы игры и бэкапы программы; «Восстановить» (с подтверждением, только при закрытой игре), «Открыть папку».
import { useEffect, useState } from 'react';
import { t, type Lang } from '../../i18n';
import { errorText } from '../../i18n/errors';
import { worldPathFor } from '../../core/save/world';
import type { BackupInfo, Platform, SaveSlot } from '../../platform/types';
import { Button, ConfirmDialog, Modal } from '../kit';

const folderOf = (path: string) => path.replace(/[\\/][^\\/]*$/, '') || path;

export function BackupsDialog({ open, platform, slot, lang, gameRunning, dirty, onClose, onRestored }: {
  open: boolean; platform: Platform; slot: SaveSlot; lang: Lang; gameRunning: boolean; dirty: boolean;
  onClose: () => void; onRestored: () => void;
}) {
  const [file, setFile] = useState<'character' | 'world'>('character');
  const worldPath = worldPathFor(slot.path);
  const target = file === 'world' && worldPath ? worldPath : slot.path;
  const [list, setList] = useState<BackupInfo[] | null>(null);
  const [pick, setPick] = useState<BackupInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) { setFile('character'); return; }
    let off = false;
    setList(null); setError(null);
    platform.listBackups(target).then((l) => { if (!off) setList([...l].sort((a, b) => b.created - a.created)); })
      .catch((e: unknown) => { if (!off) { setList([]); setError(errorText(e, lang, 'backups')); } });
    return () => { off = true; };
  }, [open, platform, target]);

  const restore = async () => {
    if (!pick) return;
    try {
      await platform.restoreBackup(pick.path, target);
      setPick(null);
      onRestored();
    } catch (e) { setPick(null); setError(errorText(e, lang, 'restore')); }
  };

  const items = [t('backups.restore.item', lang), ...(dirty ? [t('backups.restore.itemDirty', lang)] : [])];
  return (
    <>
      <Modal open={open && !pick} onClose={onClose} title={t('backups.title', lang)} lang={lang}>
        {worldPath && (
          <div className="kit-button-group kit-button-group--row backups-files" role="group">
            {(['character', 'world'] as const).map((f) => (
              <Button key={f} variant={file === f ? 'primary' : 'secondary'} onClick={() => setFile(f)}>{t(`backups.file.${f}`, lang)}</Button>
            ))}
          </div>
        )}
        {list && list.length === 0 && <p>{t('backups.empty', lang)}</p>}
        {error && <p role="alert" className="backups-error">{error}</p>}
        {gameRunning && <p className="backups-warn">{t('save.reason.gameRunning', lang)}</p>}
        <ul className="backups-list">
          {(list ?? []).map((b) => (
            <li key={b.path}>
              <span className="backups-list__what">
                <span>{new Date(b.created).toLocaleString(lang === 'ru' ? 'ru-RU' : 'en-GB')}</span>
                <span className="backups-list__hint">
                  {b.source === 'game' ? t('backups.src.game', lang, { n: b.slot ?? 0 }) : t('backups.src.editor', lang)}
                  {' — '}{t(`backups.src.hint.${b.source}`, lang)}
                </span>
              </span>
              <span className="backups-list__size">{t('backups.size', lang, { kb: Math.max(1, Math.round(b.size / 1024)) })}</span>
              <Button disabled={gameRunning} onClick={() => setPick(b)}>{t('backups.restore', lang)}</Button>
            </li>
          ))}
        </ul>
        <div className="kit-button-group kit-button-group--row slot-actions">
          <Button onClick={() => void platform.openFolder(folderOf(target)).catch((e: unknown) => setError(errorText(e, lang, 'folder')))}>{t('backups.openFolder', lang)}</Button>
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
    </>
  );
}
