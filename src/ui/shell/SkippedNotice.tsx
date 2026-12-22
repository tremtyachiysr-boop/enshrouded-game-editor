// Части данных игры, которые при подготовке (первый запуск после установки или патча) не получились:
// программа работает без них. Окно говорит при запуске, чего нет и на что это влияет: один раз
// на список пропусков, снова — когда список изменился.
// Список берётся из манифеста кэша (`skipped`, см. game_data_use); в сборке на эталоне его нет.
import { useState } from 'react';
import { t, type Lang, type MessageKey } from '../../i18n';
import { Button, Modal } from '../kit';

/** Части, о которых знаем, что они значат для человека (порядок — как в окне). */
const PARTS: Record<string, MessageKey> = {
  map: 'skipped.map',
  'trainer-ground': 'skipped.trainerGround',
  'trainer-stacks': 'skipped.trainerStacks',
  ui: 'skipped.ui',
};

/** Пропущенные части из загрузчика (`globalThis.__ENS_SKIPPED__`), только знакомые, без повторов. */
export function skippedParts(list: readonly string[] | undefined = globalThis.__ENS_SKIPPED__): string[] {
  return Object.keys(PARTS).filter((p) => list?.includes(p));
}

const SEEN_KEY = 'ens.skippedSeen';

/** Список, о котором окно уже сказало (закрыто по «ОК»). */
const seenList = (): string | null => {
  try { return localStorage.getItem(SEEN_KEY); } catch { return null; }
};

/** Запомнить показанный список; пустой — забыть: новые пропуски покажутся снова. */
const rememberSeen = (list: string) => {
  try {
    if (list) localStorage.setItem(SEEN_KEY, list);
    else localStorage.removeItem(SEEN_KEY);
  } catch { /* не страшно: окно покажется ещё раз */ }
};

/** Окно показывается один раз на список пропусков: снова — когда список изменился. */
export function SkippedNotice({ lang, parts = skippedParts() }: { lang: Lang; parts?: string[] }) {
  const list = parts.join(',');
  const [open, setOpen] = useState(() => {
    if (!list) rememberSeen('');
    return list !== '' && seenList() !== list;
  });
  if (!parts.length) return null;
  const close = () => {
    rememberSeen(list);
    setOpen(false);
  };
  return (
    <Modal open={open} onClose={close} title={t('skipped.title', lang)} lang={lang}>
      <div className="skipped-notice" data-testid="skipped-notice">
        <p>{t('skipped.intro', lang)}</p>
        <ul className="kit-confirm__items">
          {parts.map((p) => <li key={p}>{t(PARTS[p]!, lang)}</li>)}
        </ul>
        <p className="kit-note">{t('skipped.saves', lang)}</p>
      </div>
      <div className="kit-button-group kit-button-group--row slot-actions">
        <Button variant="primary" autoFocus onClick={close}>{t('kit.ok', lang)}</Button>
      </div>
    </Modal>
  );
}
