// Блок «Сохранение»: выбор сейва (имя персонажа, источник Steam/Local/File). Уровень рядом не показываем (решение 29.11).
// Стоит самым верхним блоком режима редактора (над экипировкой), чтобы сейв можно было сменить в любой момент.
import { t, type Lang } from '../../i18n';
import type { Platform, SaveSlot } from '../../platform/types';
import { Panel } from '../kit';
import type { EditorState } from '../state/document-store';
import { SlotPicker } from './SlotPicker';

export function SaveBlock({ platform, state, lang, busy, noSaves, onPick }: {
  platform: Platform; state: EditorState; lang: Lang; busy: boolean;
  /** Сейвов нет: в поле пишем «Сейвы не найдены» вместо «Загрузка…» (решение 02.12). */
  noSaves?: boolean;
  onPick: (slot: SaveSlot) => void;
}) {
  const empty = state.gameRunning ? 'slot.gameRunning.short' : noSaves ? 'app.noSaves' : 'app.loading';
  return (
    <Panel>
      <div className="save-block" data-testid="save-block">
        <SlotPicker platform={platform} lang={lang} current={state.slot} label={state.doc ? state.doc.name : t(empty, lang)} disabled={busy} onPick={onPick} />
      </div>
    </Panel>
  );
}
