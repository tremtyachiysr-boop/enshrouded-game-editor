// Предупреждение один раз при запуске: установленная игра другой версии, чем та, под которую сделана программа.
import { t, type Lang } from '../../i18n';
import { Button, Modal } from '../kit';

export function VersionWarning({ open, onClose, lang }: { open: boolean; onClose: () => void; lang: Lang }) {
  return (
    <Modal open={open} onClose={onClose} title={t('version.title', lang)} lang={lang}>
      <div className="version-warning" data-testid="version-warning">
        <p>{t(__GAME_DATA__ ? 'version.textUnverified' : 'version.text', lang)}</p>
        <div className="version-warning__actions">
          <Button variant="primary" autoFocus onClick={onClose}>{t('version.ok', lang)}</Button>
        </div>
      </div>
    </Modal>
  );
}
