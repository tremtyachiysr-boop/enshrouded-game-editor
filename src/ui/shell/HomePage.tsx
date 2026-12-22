// Стартовая страница «Что умеет» — приветствие: короткий обзор трёх режимов (переход в режим — блоками в шапке).
// Показывается при запуске, пока не отмечено «Больше не показывать»; после выбора режима в шапке не возвращается.
import { t, type Lang, type MessageKey } from '../../i18n';
import { Panel } from '../kit';
import type { AppMode } from './Header';

const AT_START_KEY = 'home.atStart';

/** Показывать ли приветствие при запуске: да, пока не отмечено «Больше не показывать» (решение пользователя 02.12). */
export function loadHomeAtStart(): boolean {
  try { return localStorage.getItem(AT_START_KEY) !== '0'; } catch { return true; }
}
export function saveHomeAtStart(on: boolean): void {
  try { localStorage.setItem(AT_START_KEY, on ? '1' : '0'); } catch { /* не страшно */ }
}

type Block = { mode: Exclude<AppMode, 'home'>; title: MessageKey; sub: MessageKey; items: MessageKey[]; note: MessageKey };
const BLOCKS: Block[] = [
  { mode: 'editor', title: 'app.title', sub: 'mode.editor.sub', items: ['home.editor.1', 'home.editor.2', 'home.editor.3', 'home.editor.4'], note: 'home.editor.note' },
  { mode: 'map', title: 'mode.map', sub: 'mode.map.sub', items: ['home.map.1', 'home.map.2', 'home.map.3'], note: 'home.map.note' },
  { mode: 'trainer', title: 'mode.trainer', sub: 'mode.trainer.sub', items: ['home.trainer.1', 'home.trainer.2', 'home.trainer.3'], note: 'home.trainer.note' },
];

export function HomePage({ lang, hide, onHide }: { lang: Lang; hide: boolean; onHide: (v: boolean) => void }) {
  return (
    <div className="home" data-testid="home-page">
      <div className="home__head">
        <h2 className="home__title">{t('home.title', lang)}</h2>
        <p className="home__lead">{t('home.lead', lang)}</p>
      </div>
      <div className="home__grid">
        {BLOCKS.map((b) => (
          <Panel key={b.mode} title={t(b.title, lang)}>
            <div className="home__block" data-testid={`home-${b.mode}`}>
              <p className="home__sub">{t(b.sub, lang)}</p>
              <ul className="home__list">
                {b.items.map((k) => <li key={k}>{t(k, lang)}</li>)}
              </ul>
              <p className="kit-note kit-sep home__note">{t(b.note, lang)}</p>
            </div>
          </Panel>
        ))}
      </div>
      <label className="home__hide">
        <input type="checkbox" checked={hide} onChange={(e) => onHide(e.target.checked)} />
        {t('home.hide', lang)}
      </label>
    </div>
  );
}
