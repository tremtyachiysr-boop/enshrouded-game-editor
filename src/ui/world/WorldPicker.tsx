// Выбор мира на вкладке «Сундуки» — как выбор сейва: кнопка с именем мира и окно со списком миров из папки
// сейва. Номер мира в игре не связан с номером персонажа (issue #3, 12.12), поэтому мир выбирает игрок.
import { useState } from 'react';
import type { Lang } from '../../i18n';
import { Marquee, Modal } from '../kit';
import type { SaveSlot } from '../../platform/types';
import { SlotBadge } from '../shell/SlotPicker';
import type { WorldApi } from './world-api';
import { worldText } from './world-text';

/** Имя из пути, пока имя мира не прочитано: world1.ksd → world1. */
const fileLabel = (path: string) => path.replace(/^.*[\\/]/, '').replace(/\.ksd$/i, '');

/** Откуда файл мира — по его папке (в списке бывают миры из папки Steam и из локальной); не узнали — как у сейва. */
export function worldSource(path: string, fallback: SaveSlot['source'] | undefined): SaveSlot['source'] | undefined {
  if (/[\\/]Saved Games[\\/]keen games[\\/]/i.test(path)) return 'local';
  if (/[\\/]userdata[\\/][^\\/]+[\\/]1203620[\\/]/i.test(path)) return 'steam';
  return fallback;
}

export function WorldPicker({ worlds, current, label, lang, disabled, api, onPick, source }: {
  /** Откуда сейв: метка-значок, как у выбора сейва (один стиль; решение пользователя 21.12). */
  source?: SaveSlot['source'];
  /** Файлы миров в папке сейва (по номеру). */
  worlds: string[];
  current: string | null;
  /** Имя открытого мира. */
  label: string;
  lang: Lang;
  disabled: boolean;
  api: WorldApi;
  onPick: (path: string) => void;
}) {
  const tx = worldText(lang);
  const [open, setOpen] = useState(false);
  const [info, setInfo] = useState<Record<string, { name: string | null }>>({});
  const show = () => {
    setOpen(true);
    // имена миров читаются при открытии списка; не прочитался — показываем имя файла
    for (const w of worlds) {
      if (info[w]) continue;
      api.chests(w).then((d) => setInfo((n) => ({ ...n, [w]: { name: d.name } })), () => {});
    }
  };
  const choose = (w: string) => { setOpen(false); if (w !== current) onPick(w); };
  return (
    <>
      <button type="button" className="slot-button world-picker" aria-label={`${tx.pick}: ${label}`} disabled={disabled} onClick={show}>
        {(() => { const s = current ? worldSource(current, source) : source; return s && <SlotBadge source={s} />; })()}
        <Marquee className="slot-button__label">{label}</Marquee>
        <span aria-hidden="true">▾</span>
      </button>
      <Modal open={open} onClose={() => setOpen(false)} title={tx.pickTitle} lang={lang}>
        <ul className="kit-list slot-list">
          {worlds.map((w) => (
            <li key={w}>
              <button type="button" className="kit-list-item" aria-current={w === current || undefined} onClick={() => choose(w)}>
                {(() => { const s = worldSource(w, source); return s && <SlotBadge source={s} />; })()}
                <Marquee className="slot-item__name">{info[w]?.name ?? fileLabel(w)}</Marquee>
              </button>
            </li>
          ))}
        </ul>
      </Modal>
    </>
  );
}
