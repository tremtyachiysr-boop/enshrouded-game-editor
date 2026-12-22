// Выбор сейва: кнопка с меткой источника и окно со списком слотов (Steam / Local), «Открыть файл».
import { useState } from 'react';
import { t, type Lang } from '../../i18n';
import type { Platform, SaveSlot } from '../../platform/types';
import { Button, Marquee, Modal } from '../kit';

export const SOURCE_LABEL: Record<SaveSlot['source'], string> = { steam: 'Steam', local: 'Local', manual: 'File' };

// Значки источника: Steam (поршень-логотип), ПК (монитор), файл (лист). Рисуются currentColor.
const SOURCE_ICON: Record<SaveSlot['source'], JSX.Element> = {
  steam: (
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <circle cx="12" cy="12" r="10.5" fill="none" stroke="currentColor" strokeWidth="1.6" />
      <circle cx="15.6" cy="8.9" r="3.2" fill="none" stroke="currentColor" strokeWidth="1.6" />
      <circle cx="15.6" cy="8.9" r="1.3" fill="currentColor" />
      <path d="M3 13.6l5.3 2.2" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
      <circle cx="9.3" cy="16.3" r="2.3" fill="currentColor" />
      <path d="M10.6 14.6l3.2-3.4" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
    </svg>
  ),
  local: (
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <rect x="2.5" y="4" width="19" height="12.5" rx="1.8" fill="none" stroke="currentColor" strokeWidth="1.6" />
      <path d="M9 20h6M12 16.5V20" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
      <path d="M5.5 7.5h13v6h-13z" fill="currentColor" opacity=".25" />
    </svg>
  ),
  manual: (
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path d="M6 2.8h8l4.5 4.5v13.9H6z" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinejoin="round" />
      <path d="M14 2.8v4.5h4.5M9 12h6.5M9 15.5h6.5" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
    </svg>
  ),
};

/** Метка источника сейва: только значок и цвет (решение пользователя 21.12); название — в подсказке и для экранного диктора. */
export function SlotBadge({ source }: { source: SaveSlot['source']; lang?: Lang }) {
  return (
    <span className={`slot-badge slot-badge--${source}`} role="img" aria-label={SOURCE_LABEL[source]} title={SOURCE_LABEL[source]}>
      <span className="slot-badge__icon">{SOURCE_ICON[source]}</span>
    </span>
  );
}

export function SlotPicker({ platform, lang, current, label, disabled, onPick }: {
  platform: Platform; lang: Lang; current: SaveSlot | null; label: string; disabled?: boolean; onPick: (slot: SaveSlot) => void;
}) {
  const [open, setOpen] = useState(false);
  const [slots, setSlots] = useState<SaveSlot[] | null>(null);
  const [running, setRunning] = useState(false);

  const show = async () => {
    setOpen(true);
    setRunning(false);
    // в списке — только сейвы, прошедшие проверку (открываются ядром); нечитаемые не показываем вовсе
    let ok: SaveSlot[] = [];
    try { ok = (await platform.listSaves()).filter((s) => !s.problem); } catch { /* пусто */ }
    // пока игра запущена, сейвы не открываются — это не «не найдены»
    if (ok.length === 0) setRunning(await platform.gameRunning().catch(() => false));
    setSlots(ok);
  };
  const choose = (s: SaveSlot) => { setOpen(false); onPick(s); };
  const openFile = async () => {
    const path = await platform.pickFile();
    if (!path) return;
    setOpen(false);
    onPick({ path, source: 'manual', slot: 0, name: '', level: 0, modified: 0 });
  };
  // порядок: Steam, Local, файл; значок источника — в каждой строке слева от имени (как в блоке выбора)
  const order = { steam: 0, local: 1, manual: 2 } as const;
  const list = [...(slots ?? [])].sort((a, b) => order[a.source] - order[b.source] || a.slot - b.slot);

  return (
    <>
      <button type="button" className="slot-button" aria-label={`${t('slot.change', lang)}: ${label}`} disabled={disabled} onClick={() => void show()}>
        {current && <SlotBadge source={current.source} lang={lang} />}
        <Marquee className="slot-button__label">{label}</Marquee>
        <span aria-hidden="true">▾</span>
      </button>
      <Modal open={open} onClose={() => setOpen(false)} title={t('slot.picker.title', lang)} lang={lang}>
        {slots && list.length === 0 && <p>{t(running ? 'slot.gameRunning' : 'slot.none', lang)}</p>}
        {list.length > 0 && (
          <ul className="kit-list slot-list">
            {list.map((s) => (
              <li key={s.path}>
                <button type="button" className="kit-list-item" aria-current={current?.path === s.path || undefined} onClick={() => choose(s)}>
                  <SlotBadge source={s.source} lang={lang} />
                  <Marquee className="slot-item__name">{s.name}</Marquee>
                  <span className="slot-item__level">{s.unread ? t('slot.unread', lang) : t('app.level', lang, { n: s.level })}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
        <div className="kit-button-group kit-button-group--row slot-actions"><Button onClick={() => void openFile()}>{t('slot.openFile', lang)}</Button></div>
      </Modal>
    </>
  );
}
