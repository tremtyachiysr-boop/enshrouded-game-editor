// Шапка (статична во всех режимах): логотип и блоки-режимы в рамках — «Редактор сейвов», «Карта», «Трейнер» (текст по центру).
// Версия редактора — в строке состояния справа, рядом с версией игры.
// Выбранный блок подсвечен; ниже меняется контейнер режима. Справа — «Бэкапы» и «Сохранить» (только в редакторе).
import { t, type Lang, type MessageKey } from '../../i18n';
import { uiImage } from '../character/item-view';
import { Button } from '../kit';

/** home — стартовая страница «Что умеет» (ни один блок шапки не выбран). */
export type AppMode = 'home' | 'editor' | 'trainer' | 'map';

/** Режим недоступен: редактор — при запущенной игре, трейнер — при закрытой. */
export const modeLocked = (m: AppMode, gameRunning: boolean) => (m === 'editor' && gameRunning) || (m === 'trainer' && !gameRunning);

export function Header({ lang, mode, onMode, canSave, reason, busy, hasDoc, hasSlot, onSave, onBackups, editorLocked = false }: {
  lang: Lang; mode: AppMode; onMode: (m: AppMode) => void;
  canSave: boolean; reason?: MessageKey; busy: boolean; hasDoc: boolean; hasSlot: boolean;
  onSave: () => void; onBackups: () => void;
  /** Игра запущена: «Редактор сейвов» неактивен (сейвы правим только при закрытой игре);
   * игра не запущена: неактивен «Трейнер» (ему нечего менять). */
  editorLocked?: boolean;
}) {
  const logo = uiImage('mainmenu_logo');
  const locked = (m: AppMode) => modeLocked(m, editorLocked);
  const card = (m: AppMode, title: string, sub: string) => (
    <button type="button" className="mode-card" aria-pressed={mode === m} onClick={() => onMode(m)} data-testid={`mode-${m}`}
      disabled={locked(m)} title={m === 'editor' && locked(m) ? t('mode.editor.locked', lang) : m === 'trainer' && locked(m) ? t('mode.trainer.locked', lang) : undefined}>
      <span className="mode-card__title">{title}</span>
      <span className="mode-card__sub">{sub}</span>
    </button>
  );
  return (
    <header className="app-header">
      {logo && <img className="app-header__logo" src={logo} alt="Enshrouded" draggable={false} />}
      <nav className="app-header__modes" aria-label={t('mode.label', lang)}>
        {card('editor', t('app.title', lang), t('mode.editor.sub', lang))}
        {card('map', t('mode.map', lang), t('mode.map.sub', lang))}
        {card('trainer', t('mode.trainer', lang), t('mode.trainer.sub', lang))}
      </nav>
      <span className="app-header__spacer" />
      {/* кнопки есть всегда (вне редактора — невидимы и неактивны): шапка не меняет размер при смене режима */}
      {(
        <div className={`app-header__actions${mode === 'editor' ? '' : ' is-hidden'}`} aria-hidden={mode !== 'editor' || undefined}>
          {/* «Бэкапы» и «Сохранить» — в строку, причина («Нет изменений» и т. п.) — под «Сохранить» (решения пользователя 29.11) */}
          <Button size="small" disabled={mode !== 'editor' || !hasDoc || !hasSlot || busy} onClick={onBackups}>{t('header.backups', lang)}</Button>
          <Button size="small" variant="primary" disabled={mode !== 'editor' || !canSave || busy} onClick={onSave}>{t('header.save', lang)}</Button>
          <span className={`app-header__reason app-header__reason--${reason === 'save.reason.noChanges' || reason === 'save.reason.noDoc' ? 'dim' : 'warn'}`}>
            {reason && !canSave ? t(reason, lang) : ''}
          </span>
        </div>
      )}
    </header>
  );
}
