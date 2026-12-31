// Шестерёнка в правом нижнем углу карты и панель настроек миникарты (решение пользователя 31.12):
// сочетание, масштаб, размер, прозрачность, место. Север всегда сверху, мышь сквозь миникарту (решения 31.12).
import { useEffect, useState } from 'react';
import { t, type Lang, type MessageKey } from '../../i18n';
import { NumberField, Panel, SectionTitle } from '../kit';
import { METERS_STEP, metersRange, scaleFromMeters, viewMeters } from './geometry';
import { CORNERS, OFFSET_MAX, SIZE_MAX, SIZE_MIN, TRANSPARENCY_MAX, shortcutFromKey, shortcutLabel, type Corner } from './settings';
import type { MinimapControl } from './use-minimap';
import './minimap-panel.css';

export function MinimapGear({ ctl, lang, online }: { ctl: MinimapControl; lang: Lang; online: boolean }) {
  const [open, setOpen] = useState(false);
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape' && !document.querySelector('.mm-key.is-rec')) setOpen(false); };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open]);
  if (!ctl.available) return null;
  return (
    <>
      {open && <MinimapPanel ctl={ctl} lang={lang} online={online} />}
      <div className="mm-gear" {...keepToSelf}>
      <button type="button" className={`kit-icon-button${open ? ' is-on' : ''}`} aria-pressed={open} onClick={() => setOpen((v) => !v)}
        title={t('map.minimap.open', lang)} aria-label={t('map.minimap.open', lang)} data-testid="minimap-gear">
        <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
          <path d="M6.9 1.5h2.2l.4 1.8 1.2.6 1.6-1 1.5 1.5-1 1.6.6 1.2 1.8.4v2.2l-1.8.4-.6 1.2 1 1.6-1.5 1.5-1.6-1-1.2.6-.4 1.8H6.9l-.4-1.8-1.2-.6-1.6 1-1.5-1.5 1-1.6-.6-1.2-1.8-.4V6.9l1.8-.4.6-1.2-1-1.6 1.5-1.5 1.6 1 1.2-.6z" />
          <circle cx="8" cy="8" r="2.2" />
        </svg>
      </button>
      </div>
    </>
  );
}

/** Щелчки и колесо в панели не двигают и не масштабируют карту под ней. */
const keepToSelf = {
  onPointerDown: (e: React.SyntheticEvent) => e.stopPropagation(),
  onDoubleClick: (e: React.SyntheticEvent) => e.stopPropagation(),
  onContextMenu: (e: React.SyntheticEvent) => e.stopPropagation(),
};

function MinimapPanel({ ctl, lang, online }: { ctl: MinimapControl; lang: Lang; online: boolean }) {
  const s = ctl.settings;
  return (
    <div className="mm-panel" role="dialog" data-own-wheel {...keepToSelf} aria-label={t('map.minimap', lang)} data-testid="minimap-panel">
      <Panel>
        <SectionTitle>{t('map.minimap', lang)}</SectionTitle>
        <p className="kit-note">{t('map.minimap.desc', lang)}</p>
        {!online && <p className="kit-note kit-note--warn" role="status" data-testid="minimap-offline">{t('map.minimap.offline', lang)}</p>}

        <div className="mm-panel__keys kit-sep">
          <KeyRow label={t('map.minimap.toggle', lang)} value={s.toggle} err={ctl.keys?.toggle ?? null} lang={lang}
            onChange={(toggle) => ctl.update(() => ({ toggle }))} testid="minimap-key-toggle" />
          <p className="kit-note">{t('map.minimap.key.hint', lang)}</p>
        </div>

        <div className="mm-panel__view kit-sep">
          {/* Масштаб — сколько метров видно поперёк круга, в том же поле, что размер и прозрачность (решение 31.12). */}
          <NumberField label={t('map.minimap.scale', lang)} value={viewMeters(s.size, s.scale)} {...metersRange(s.size)} step={METERS_STEP} lang={lang}
            onChange={(m) => ctl.update((p) => ({ scale: scaleFromMeters(p.size, m) }))} />
          <NumberField label={t('map.minimap.size', lang)} value={s.size} min={SIZE_MIN} max={SIZE_MAX} lang={lang} onChange={(size) => ctl.update(() => ({ size }))} />
          <NumberField label={t('map.minimap.transparency', lang)} value={s.transparency} min={0} max={TRANSPARENCY_MAX} lang={lang}
            onChange={(transparency) => ctl.update(() => ({ transparency }))} />
        </div>

        <div className="mm-panel__place kit-sep">
          <span className="kit-number__label">{t('map.minimap.place', lang)}</span>
          <div className="mm-corners" role="radiogroup" aria-label={t('map.minimap.place', lang)}>
            {CORNERS.map((c) => (
              <button key={c} type="button" role="radio" aria-checked={s.corner === c} className={`mm-corner mm-corner--${c}${s.corner === c ? ' is-on' : ''}`}
                title={t(`map.minimap.corner.${c}` as MessageKey, lang)} aria-label={t(`map.minimap.corner.${c}` as MessageKey, lang)}
                onClick={() => ctl.update(() => ({ corner: c as Corner }))} data-testid={`minimap-corner-${c}`} />
            ))}
          </div>
          <p className="kit-note">{t('map.minimap.place.desc', lang)}</p>
          <NumberField label={t('map.minimap.dx', lang)} value={s.dx} min={0} max={OFFSET_MAX} lang={lang} onChange={(dx) => ctl.update(() => ({ dx }))} />
          <NumberField label={t('map.minimap.dy', lang)} value={s.dy} min={0} max={OFFSET_MAX} lang={lang} onChange={(dy) => ctl.update(() => ({ dy }))} />
        </div>
      </Panel>
    </div>
  );
}

/** Сочетание: щелчок — ждём новое нажатие; Esc — отмена. */
function KeyRow({ label, value, err, lang, onChange, testid }: {
  label: string; value: string; err: 'bad' | 'busy' | null; lang: Lang; onChange: (v: string) => void; testid: string;
}) {
  const [rec, setRec] = useState(false);
  const [bad, setBad] = useState(false);
  useEffect(() => {
    if (!rec) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.code === 'Escape' && !e.ctrlKey && !e.altKey && !e.shiftKey) { setRec(false); return; }
      const sc = shortcutFromKey(e);
      if (sc === null) return;
      if (sc === 'bad') { setBad(true); return; }
      setBad(false);
      setRec(false);
      onChange(sc);
    };
    const stop = () => setRec(false);
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('blur', stop);
    return () => { window.removeEventListener('keydown', onKey, true); window.removeEventListener('blur', stop); };
  }, [rec, onChange]);
  const shown = bad ? 'bad' : err;
  return (
    <div className="mm-keyrow">
      <span className="mm-keyrow__label">{label}</span>
      <button type="button" className={`mm-key${rec ? ' is-rec' : ''}${shown ? ' is-bad' : ''}`} onClick={() => { setBad(false); setRec((v) => !v); }}
        onBlur={() => setRec(false)} data-testid={testid}>
        {rec ? t('map.minimap.key.press', lang) : shortcutLabel(value)}
      </button>
      {shown && <p className="kit-status kit-status--bad mm-keyrow__err" role="status">{t(`map.minimap.key.${shown}` as MessageKey, lang)}</p>}
    </div>
  );
}
