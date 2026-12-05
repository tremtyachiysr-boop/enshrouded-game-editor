// Строка состояния — одна на всё окно, во всех режимах (решения пользователя 02.12): слева язык
// и результат последней записи, по центру состояние трейнера, справа «О программе» с версией
// (одна плашка). Версия игры — в окне «О программе» и в описании мода.
import { displayVersion } from './app-version';
import { Marquee } from '../kit/Marquee';
import { t, type Lang } from '../../i18n';
import './statusbar.css';

export type StatusMessage = { kind: 'ok' | 'error'; text: string };
/** Состояние трейнера для строки состояния: запись включена и сколько функций держится. */
export type TrainerState = { armed: boolean; holds: number };

function TrainerStatus({ lang, trainer }: { lang: Lang; trainer: TrainerState | null }) {
  const on = !!trainer?.armed;
  return (
    <div className="statusbar__center">
      <span className="statusbar__flourish" aria-hidden="true" />
      <span className={`statusbar__trainer statusbar__trainer--${on ? 'on' : 'off'}`} role="status" data-testid="trainer-status">
        <span className="statusbar__trainer-mark" aria-hidden="true" />
        {!on ? t('status.trainer.off', lang) : trainer!.holds > 0 ? t('status.trainer.onHolds', lang, { n: trainer!.holds }) : t('status.trainer.on', lang)}
      </span>
      <span className="statusbar__flourish statusbar__flourish--right" aria-hidden="true" />
    </div>
  );
}

export function StatusBar({ lang, onLang, message, onDismiss, onAbout, trainer = null }: {
  lang: Lang; onLang: (l: Lang) => void; message: StatusMessage | null; onDismiss?: () => void;
  onAbout?: () => void; trainer?: TrainerState | null;
}) {
  return (
    <footer className="statusbar">
      <div className="statusbar__left">
        <span role="group" aria-label={t('app.language', lang)} className="statusbar__lang">
          {(['ru', 'en'] as const).map((l) => (
            <button key={l} type="button" aria-pressed={lang === l} onClick={() => onLang(l)}>{l.toUpperCase()}</button>
          ))}
        </span>
        {message && (
          <span className={`statusbar__msg statusbar__msg--${message.kind}`} role={message.kind === 'error' ? 'alert' : 'status'} title={message.text}>
            <Marquee className="statusbar__text">{message.text}</Marquee>
            {message.kind === 'error' && onDismiss && (
              <button type="button" className="kit-close statusbar__dismiss" aria-label={t('status.dismiss', lang)} onClick={onDismiss}><svg viewBox="0 0 10 10" width="10" height="10" aria-hidden="true"><path d="M0 0l10 10M10 0L0 10" /></svg></button>
            )}
          </span>
        )}
      </div>
      <TrainerStatus lang={lang} trainer={trainer} />
      <div className="statusbar__right">
        {/* «О программе» и версия — одна кнопка-плашка */}
        {onAbout ? (
          <button type="button" className="statusbar__about" data-testid="editor-version" onClick={onAbout}>
            {t('about.open', lang)}<i aria-hidden="true" />{t('status.version', lang, { v: displayVersion() })}
          </button>
        ) : (
          <span className="statusbar__about" data-testid="editor-version">{t('status.version', lang, { v: displayVersion() })}</span>
        )}
      </div>
    </footer>
  );
}
