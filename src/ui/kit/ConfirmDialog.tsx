import type { Lang } from '../../i18n';
import { Button } from './Button';
import { Modal } from './Modal';

/** Подтверждение с перечнем последствий. */
export function ConfirmDialog({ open, title, items, confirmLabel, cancelLabel, danger = false, onConfirm, onCancel, lang }: {
  open: boolean;
  title: string;
  items: string[];
  confirmLabel: string;
  cancelLabel: string;
  danger?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
  lang?: Lang;
}) {
  return (
    <Modal open={open} onClose={onCancel} title={title} danger={danger} lang={lang}>
      <ul className="kit-confirm__items">
        {items.map((it, i) => <li key={i}>{it}</li>)}
      </ul>
      <div className="kit-button-group kit-button-group--row kit-confirm__actions">
        <Button variant="secondary" autoFocus onClick={onCancel}>{cancelLabel}</Button>
        <Button variant={danger ? 'danger' : 'primary'} onClick={onConfirm}>{confirmLabel}</Button>
      </div>
    </Modal>
  );
}
