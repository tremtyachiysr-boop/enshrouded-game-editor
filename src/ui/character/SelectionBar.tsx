// Строка действий над выделенными ячейками (инвентарь, сундук): «Выбрано: N · Макс. стак · Дублировать · Удалить»
// и справа «Снять выделение». Видна, пока выбрано больше одной ячейки. Удаление нескольких — только после «ОК».
import { useState } from 'react';
import { t, type Lang } from '../../i18n';
import { Button, ConfirmDialog } from '../kit';

export function SelectionBar({ count, lang, canMaxStack, room, onMaxStack, onDuplicate, onRemove, onClear }: {
  count: number;
  lang: Lang;
  /** Есть что довести до максимального стака. */
  canMaxStack: boolean;
  /** Для «Дублировать»: сколько копий нужно и сколько свободных ячеек. */
  room: { need: number; free: number };
  onMaxStack: () => void;
  onDuplicate: () => void;
  onRemove: () => void;
  onClear: () => void;
}) {
  const [ask, setAsk] = useState(false);
  if (count < 2) return null;
  const noRoom = room.need > room.free;
  return (
    <div className="inv__selbar" role="toolbar" aria-label={t('inv.sel.label', lang)} data-testid="selbar">
      <span className="kit-state">{t('inv.sel.count', lang, { n: count })}</span>
      <div className="kit-button-group kit-button-group--row">
        <Button size="small" disabled={!canMaxStack} onClick={onMaxStack}>{t('inv.sel.maxStack', lang)}</Button>
        <Button size="small" disabled={noRoom || room.need === 0} onClick={onDuplicate}>{t('inv.menu.duplicate', lang)}</Button>
        <Button size="small" variant="danger" onClick={() => setAsk(true)}>{t('inv.menu.remove', lang)}</Button>
      </div>
      <div className="kit-button-group kit-button-group--end">
        <Button size="small" onClick={onClear}>{t('inv.sel.clear', lang)}</Button>
      </div>
      {noRoom && <p className="kit-note kit-note--warn inv__selnote" role="status">{t('inv.sel.noRoom', lang, room)}</p>}
      <ConfirmDialog
        open={ask} danger lang={lang}
        title={t('inv.sel.removeTitle', lang)}
        items={[t('inv.sel.removeText', lang, { n: count }), t('inv.sel.removeUndo', lang)]}
        confirmLabel={t('kit.ok', lang)} cancelLabel={t('inv.sel.cancel', lang)}
        onConfirm={() => { setAsk(false); onRemove(); }}
        onCancel={() => setAsk(false)}
      />
    </div>
  );
}
