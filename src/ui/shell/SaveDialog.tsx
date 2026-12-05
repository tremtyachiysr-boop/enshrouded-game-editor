// Подтверждение записи: что изменится, достижения Steam, предупреждение про Корни и Колодцы.
import { useMemo } from 'react';
import type { Catalog } from '../../core/data/catalog';
import { t, type Lang } from '../../i18n';
import { ConfirmDialog } from '../kit';
import { snapshotOf, type EditorState } from '../state/document-store';
import { describeChanges } from './save-diff';

export function SaveDialog({ open, state, cat, lang, extra = [], onConfirm, onCancel }: {
  open: boolean; state: EditorState; cat: Catalog; lang: Lang;
  /** Дополнительные строки (правки сундуков и имени мира). */
  extra?: string[];
  onConfirm: () => void; onCancel: () => void;
}) {
  const diff = useMemo(() => {
    if (!open || !state.doc || !state.baseline) return null;
    return describeChanges(state.baseline, snapshotOf(state.doc), cat, lang, state.doc.world?.path);
  }, [open, state.doc, state.baseline, cat, lang]);
  if (!open || !diff) return null;
  return (
    <ConfirmDialog
      open
      title={t('save.dialog.title', lang)}
      items={[...diff.items, ...extra]}
      confirmLabel={t('save.dialog.confirm', lang)}
      cancelLabel={t('save.dialog.cancel', lang)}
      danger={diff.achievements > 0}
      lang={lang}
      onConfirm={onConfirm}
      onCancel={onCancel}
    />
  );
}
