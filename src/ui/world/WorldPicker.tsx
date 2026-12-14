// Выбор мира на вкладке «Сундуки» — как выбор сейва: кнопка с именем мира и окно со списком миров из папки
// сейва. Номер мира в игре не связан с номером персонажа (issue #3, 12.12), поэтому мир выбирает игрок.
import { useState } from 'react';
import type { Lang } from '../../i18n';
import { Marquee, Modal } from '../kit';
import type { WorldApi } from './world-api';
import { worldText } from './world-text';

/** Имя из пути, пока имя мира не прочитано: world1.ksd → world1. */
const fileLabel = (path: string) => path.replace(/^.*[\\/]/, '').replace(/\.ksd$/i, '');

export function WorldPicker({ worlds, current, label, lang, disabled, api, onPick }: {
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
        <Marquee className="slot-button__label">{label}</Marquee>
        <span aria-hidden="true">▾</span>
      </button>
      <Modal open={open} onClose={() => setOpen(false)} title={tx.pickTitle} lang={lang}>
        <ul className="slot-list">
          {worlds.map((w) => (
            <li key={w}>
              <button type="button" className="slot-item" aria-current={w === current || undefined} onClick={() => choose(w)}>
                <Marquee className="slot-item__name">{info[w]?.name ?? fileLabel(w)}</Marquee>
              </button>
            </li>
          ))}
        </ul>
      </Modal>
    </>
  );
}
