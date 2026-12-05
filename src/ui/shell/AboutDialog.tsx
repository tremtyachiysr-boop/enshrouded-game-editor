// Окно «О программе»: автор, версия, версия игры (данные / проверено / установлена), лицензия, благодарности, ссылка на донаты (открывается в браузере).
import { useEffect, useState } from 'react';
import { displayVersion } from './app-version';
import { t, type Lang } from '../../i18n';
import type { Platform, SupportStatus } from '../../platform/types';
import { Button, Marquee, Modal } from '../kit';
import { GameBuildInfo } from './game-build';

const THANKS = ['about.thanks.community', 'about.thanks.noto', 'about.thanks.keen'] as const;

/** `2026-12-05` → `05.12.2026` (по-русски), иначе как есть. */
const showDate = (iso: string | null, lang: Lang): string => {
  if (!iso) return '';
  const [y, m, d] = iso.split('-');
  return lang === 'ru' && y && m && d ? `${d}.${m}.${y}` : iso;
};

/** Поддержка установленной версии игры: строка состояния, сообщение файла поддержки, кнопка «Добавить». */
function SupportInfo({ sup, lang, note }: { sup: SupportStatus; lang: Lang; note: string | null }) {
  const message = lang === 'ru' ? sup.messageRu : sup.messageEn;
  return (
    <div className="about__support" data-testid="about-support">
      <p>{t(`about.support.${sup.level}`, lang, { date: showDate(sup.issued, lang) })}</p>
      {message && <p className="about__note" data-testid="about-support-message">{message}</p>}
      {sup.off.length > 0 && <p className="about__note">{t('about.support.off', lang, { n: sup.off.length })}</p>}
      {sup.rejected.length > 0 && <p className="about__note">{t('about.support.rejected', lang, { n: sup.rejected.length })}</p>}
      {note && <p className="about__note" role="status">{note}</p>}
    </div>
  );
}

export function AboutDialog({ open, onClose, platform, lang, installedBuild = null }: {
  open: boolean; onClose: () => void; platform: Platform; lang: Lang; installedBuild?: number | null;
}) {
  const [sup, setSup] = useState<SupportStatus | null>(null);
  const [note, setNote] = useState<string | null>(null);
  useEffect(() => {
    if (!open || !platform.support) return;
    let alive = true;
    setNote(null);
    platform.support.status().then((s) => alive && setSup(s), () => alive && setSup(null));
    return () => { alive = false; };
  }, [open, platform]);
  const add = async () => {
    try {
      const s = await platform.support?.add();
      if (!s) return;
      setSup(s);
      setNote(t('about.support.added', lang));
    } catch {
      setNote(t('about.support.bad', lang));
    }
  };
  return (
    <Modal open={open} onClose={onClose} title={t('about.title', lang)} lang={lang}>
      <div className="about" data-testid="about-dialog">
        <p className="about__name">{t('about.name', lang)}</p>
        <p className="about__meta">{t('about.version', lang, { v: displayVersion() })} · {t('about.author', lang)}</p>
        <p>{t('about.what', lang)}</p>
        <GameBuildInfo lang={lang} installedBuild={installedBuild} />
        {sup && <SupportInfo sup={sup} lang={lang} note={note} />}
        {/* Все кнопки окна — одной колонкой одинаковой ширины (.about__buttons): в ряд они плыли и обрезали текст (05.12). */}
        {platform.support && (
          <div className="kit-button-group about__buttons">
            <Button variant="info" onClick={() => void add()}><Marquee>{t('about.support.add', lang)}</Marquee></Button>
          </div>
        )}
        <p className="about__note">{t('about.unofficial', lang)}</p>
        <p className="about__note">{t('about.license', lang)}</p>
        <h3 className="about__head">{t('about.thanks', lang)}</h3>
        <ul className="about__thanks">
          {THANKS.map((k) => <li key={k}>{t(k, lang)}</li>)}
        </ul>
        <div className="kit-button-group about__buttons about__actions">
          <Button variant="success" onClick={() => void platform.openDonate().catch(() => {})}><Marquee>{t('about.donate', lang)}</Marquee></Button>
          <Button variant="danger" onClick={onClose}><Marquee>{t('about.close', lang)}</Marquee></Button>
        </div>
        <p className="about__note about__donate-hint">{t('about.donate.hint', lang)}</p>
      </div>
    </Modal>
  );
}
