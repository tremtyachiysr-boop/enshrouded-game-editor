// Окно отказа записи (решение пользователя 27.12.2026): краткое описание и две кнопки.
// «Скопировать» кладёт служебный текст (английский, с кодом и подробностями) в буфер и становится неактивной;
// «ОК» закрывает окно. Служебный текст на экран не выводится.
import { useEffect, useState } from 'react';
import { t, type Lang } from '../../i18n';
import { refusalLines } from '../../i18n/refusals';
import { Button, Modal } from '../kit';
import gameVersion from '../../data/game-version.json';
import { VERIFIED_BUILD, VERIFIED_STEAM_BUILD } from '../../../scripts/lib/verified-build';

/** Под какую сборку сделана программа — как в «О программе», для служебного текста. */
export function madeForText(): string {
  const steam = gameVersion.verifiedBuild === VERIFIED_BUILD ? VERIFIED_STEAM_BUILD : gameVersion.steamBuild;
  return `Steam ${steam}, game ${gameVersion.verifiedBuild}`;
}

/** Положить текст в буфер обмена; нет доступа к Clipboard API — запасной путь через выделение. */
export async function copyText(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard?.writeText) { await navigator.clipboard.writeText(text); return true; }
  } catch { /* ниже — запасной путь */ }
  try {
    const area = document.createElement('textarea');
    area.value = text;
    area.setAttribute('readonly', '');
    area.style.position = 'fixed';
    area.style.opacity = '0';
    document.body.appendChild(area);
    area.select();
    const ok = document.execCommand('copy');
    area.remove();
    return ok;
  } catch { return false; }
}

export function RefusalDialog({ error, report, lang, onClose }: {
  /** Ошибка записи (`код` или `код|подробности`); null — окно закрыто. */
  error: unknown;
  /** Служебный текст для буфера. */
  report: string;
  lang: Lang;
  onClose: () => void;
}) {
  const [copied, setCopied] = useState(false);
  useEffect(() => { setCopied(false); }, [error]);
  const open = error !== null && error !== undefined;
  return (
    <Modal open={open} onClose={onClose} title={t('save.notWritten', lang)} lang={lang}>
      {open && refusalLines(error, lang).map((line, i) => <p key={i} data-testid="refusal-text">{line}</p>)}
      <div className="kit-button-group kit-button-group--row slot-actions">
        <Button variant="secondary" disabled={copied}
          onClick={() => { void copyText(report).then((ok) => { if (ok) setCopied(true); }); }}>
          {t('refusal.copy', lang)}
        </Button>
        <Button variant="primary" autoFocus onClick={onClose}>{t('kit.ok', lang)}</Button>
      </div>
    </Modal>
  );
}
