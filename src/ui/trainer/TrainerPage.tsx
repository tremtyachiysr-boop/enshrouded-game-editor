import { decimalComma, localNum } from '../../i18n/langs';
// Режим «Трейнер»: разделы-блоки. Живые значения и запись:
// «Активировать» (бэкап сейвов перед первым включением, проверки защиты — в Rust), затем функции
// «держать значение» по одной. Неготовые функции — неактивны «в разработке». Чтение включается при
// открытии страницы и выключается при уходе (страница размонтируется) — вместе с записью.
import { useEffect, useState } from 'react';
import type { Catalog } from '../../core/data/catalog';
import { t, type Lang } from '../../i18n';
import type { LiveAttributes, LiveGame, Platform } from '../../platform/types';
import { Button, ConfirmDialog, Modal, Panel, Toggle } from '../kit';
import { liveStatusText } from '../map/live-text';
import { useLive } from '../map/use-live';
import { statLabel } from '../stats/StatsTab';
import { isReady, SECTIONS, type Control, type Label, type Num, type Row } from './sections';
import './trainer.css';

const DASH = '—';

function labelText(l: Label, cat: Catalog, lang: Lang): string {
  return 'stat' in l ? statLabel(cat, l.stat, lang) : t(l.key, lang);
}

/** Живой переключатель строки; нет — управление неактивно. `value` — число строки (показанные единицы). */
type Switch = {
  checked: boolean;
  disabled: boolean;
  onChange: (on: boolean) => void;
  value?: number;
  onValue?: (v: number) => void;
  /** Разовая запись (кнопка «Применить»). */
  onApply?: () => void;
  /** Разовая запись готового значения (кнопки выбора). */
  onPick?: (v: number) => void;
};

/** Показ числа по языку: RU — «×0,5», «50 %»; EN — «×0.5», «50%». */
export function numText(v: number, n: Num, lang: Lang = 'ru'): string {
  const dot = String(Math.round(v * 1000) / 1000);
  const s = localNum(dot, lang);
  return n.unit === 'x' ? `×${s}` : n.unit === '%' ? (decimalComma(lang) ? `${s} %` : `${s}%`) : s;
}

const clampNum = (v: number, n: Num) => Math.min(n.max, Math.max(n.min, Math.round(v * 1000) / 1000));

/** Ввод: «×1,5», «50 %», «1000» → число в пределах и с точностью ввода (`input`, иначе шаг); не число — прежнее. */
export function parseNum(text: string, prev: number, n: Num): number {
  const raw = text.replace(/[×x%\s]/gi, '').replace(',', '.');
  const v = raw === '' ? NaN : Number(raw);
  if (!Number.isFinite(v)) return prev;
  const q = n.input ?? n.step;
  return clampNum(Math.round(v / q) * q, n);
}

/** Кнопка +/−: к следующему делению шага (×1,5 + 1 → ×2, ×0,1 + 1 → ×1), в пределах. */
export function stepNum(value: number, d: 1 | -1, n: Num): number {
  const k = Math.round((value / n.step) * 1000) / 1000;
  const next = (d > 0 ? Math.floor(k) + 1 : Math.ceil(k) - 1) * n.step;
  return clampNum(next, n);
}

function NumberBox({ n, value, disabled, onChange, lang }: { n: Num; value: number; disabled: boolean; onChange: (v: number) => void; lang: Lang }) {
  const [text, setText] = useState<string | null>(null);
  const commit = () => {
    if (text === null) return;
    const v = parseNum(text, value, n);
    setText(null);
    if (v !== value) onChange(v);
  };
  const step = (d: 1 | -1) => onChange(stepNum(value, d, n));
  return (
    <div className="kit-number__row trainer-number">
      <button type="button" className="kit-number__step" title={t('kit.decrease', lang)} disabled={disabled || value <= n.min} onClick={() => step(-1)}>−</button>
      <input className="kit-number__input" type="text" value={text ?? numText(value, n, lang)} disabled={disabled}
        onChange={(e) => setText(e.target.value)} onBlur={commit} onKeyDown={(e) => { if (e.key === 'Enter') commit(); }} />
      <button type="button" className="kit-number__step" title={t('kit.increase', lang)} disabled={disabled || value >= n.max} onClick={() => step(1)}>+</button>
    </div>
  );
}

function ControlView({ c, sw, lang }: { c: Control; sw?: Switch; lang: Lang }) {
  // Управление — общими компонентами редактора (один дизайн); неготовое неактивно.
  if (c.kind === 'none') return null;
  const on = !!sw?.checked;
  const toggle = <Toggle checked={on} disabled={!sw || sw.disabled} onChange={(v) => sw?.onChange(v)} label={t(on ? 'trainer.ctl.on' : 'trainer.ctl.off', lang)} />;
  if (c.kind === 'toggle') return toggle;
  if (c.kind === 'button') {
    return <Button size="row" disabled={!sw || sw.disabled} onClick={() => sw?.onApply?.()}>{t('trainer.ctl.apply', lang)}</Button>;
  }
  if (c.kind === 'choice') {
    // Кнопки одной ширины (по самой широкой) — правило окна редактора.
    return (
      <span className="trainer-choice" style={{ gridTemplateColumns: `repeat(${c.options.length}, 1fr)` }}>
        {c.options.map((o) => (
          <Button key={o.key} size="small" disabled={!sw || sw.disabled} onClick={() => sw?.onPick?.(o.value)}>{t(o.key, lang)}</Button>
        ))}
      </span>
    );
  }
  const box = <NumberBox n={c} value={sw?.value ?? c.def} disabled={!sw?.onValue} onChange={(v) => sw?.onValue?.(v)} lang={lang} />;
  if (c.kind === 'number') return <span className="trainer-ctl-pair">{box}{toggle}</span>;
  return (
    <span className="trainer-ctl-pair">
      {box}
      <Button size="row" disabled={!sw || sw.disabled} onClick={() => sw?.onApply?.()}>{t('trainer.ctl.apply', lang)}</Button>
    </span>
  );
}

function RowView({ r, data, sw, off, cat, lang }: { r: Row; data: LiveAttributes | null; sw?: Switch; off?: boolean; cat: Catalog; lang: Lang }) {
  const ready = isReady(r);
  const value = r.value ? (data?.state === 'ok' ? r.value(data) : null) ?? DASH : null;
  return (
    <li className={`kit-box trainer-row${ready ? '' : ' trainer-row--dev'}${r.wide ? ' trainer-row--wide' : ''}`} data-testid={`trainer-row-${r.id}`}>
      <span className="trainer-row__name">
        {labelText(r.label, cat, lang)}
        {!ready && <span className="trainer-row__dev">{t('trainer.dev', lang)}</span>}
        {ready && off && <span className="trainer-row__dev" data-testid={`trainer-off-${r.id}`}>{t('trainer.adaptedOff', lang)}</span>}
      </span>
      <span className="trainer-row__value">
        {value}
      </span>
      <span className="trainer-row__ctl"><ControlView c={r.control} sw={sw} lang={lang} /></span>
    </li>
  );
}

/** Строка состояния игры: запущена / не запущена; нет доступа и ошибки — своим текстом.
 * Другая версия игры — «запущена»: о версии предупреждает окно при запуске программы. */
function gameLine(g: LiveGame): 'running' | 'absent' | 'problem' {
  if (g === 'off' || g === 'connecting' || g === 'absent') return 'absent';
  if (g === 'no-access' || g === 'error') return 'problem';
  return 'running';
}

/** Название функции «держать значение» по id показателя. */
function holdName(id: string, cat: Catalog, lang: Lang): string {
  const r = SECTIONS.flatMap((x) => x.rows).find((x) => x.hold === id);
  return r ? labelText(r.label, cat, lang) : id;
}

/** Автоотключение из Rust (технический текст) — простыми словами. Чужие изменения игры (при подключении
 * или свежей сверке перед записью) — свой текст: трейнер выключен, при новом включении спросим согласие. */
export function noticeText(notice: string, cat: Catalog, lang: Lang): string | null {
  if (notice.includes('чужие')) return t('trainer.alert.foreign', lang);
  if (notice.startsWith('игра не открылась')) return t('trainer.alert.noOpen', lang);
  const m = /^([A-Za-z]+): (функция не проверена|недоступно на этой версии игры|выключено|не применено|не возвращено)( — уже (у порога|полные))?/.exec(notice);
  if (!m) return t('trainer.alert.off', lang);
  const name = holdName(m[1], cat, lang);
  if (m[2] === 'недоступно на этой версии игры') return t('trainer.alert.unavailable', lang, { name });
  if (m[2] === 'не возвращено') return t('trainer.alert.notRestored', lang, { name });
  if (m[2] === 'не применено' && notice.includes('игра не приняла время')) return t('trainer.alert.timeNotTaken', lang, { name });
  if (m[2] === 'не применено' && notice.includes('у игры своя скорость')) return t('trainer.alert.gameOwnSpeed', lang, { name });
  if (m[2] === 'не применено') {
    const key = m[4] === 'полные' ? 'trainer.alert.stacksFull' : m[4] ? 'trainer.alert.onceAtCap' : 'trainer.alert.onceFailed';
    return t(key, lang, { name });
  }
  if (m[2] !== 'выключено') return t('trainer.alert.holdUnverified', lang, { name });
  // Причина из Rust: «id: выключено — <вид отказа>». Потерю персонажа (загрузка, смерть) значит только
  // смена атрибута (RootChanged); остальное — свои тексты, иначе пользователь видит неправду.
  const why = notice.slice(m[0].length);
  if (/NoComponent/.test(why)) return t('trainer.alert.offNoValue', lang, { name });
  if (/BadRange/.test(why)) return t('trainer.alert.offRange', lang, { name });
  if (/RootChanged/.test(why)) return t('trainer.alert.holdOff', lang, { name });
  if (typeof console !== 'undefined') console.warn('trainer auto-off:', notice);
  return t('trainer.alert.offGame', lang, { name });
}

/** Окно при ошибке: ошибка включения/записи, автоотключение (в том числе из-за чужих изменений игры).
 * Остальное (бэкап, причины паузы, пометки) пользователь решил не показывать. */
function AlertDialog({ items, onClose, lang }: { items: string[]; onClose: () => void; lang: Lang }) {
  return (
    <Modal open={items.length > 0} onClose={onClose} title={t('trainer.alert.title', lang)} danger lang={lang}>
      <ul className="kit-confirm__items" data-testid="trainer-alert">
        {items.map((it, i) => <li key={i}>{it}</li>)}
      </ul>
      <div className="kit-confirm__actions">
        <Button variant="primary" autoFocus onClick={onClose}>{t('trainer.alert.ok', lang)}</Button>
      </div>
    </Modal>
  );
}

export function TrainerPage({ platform, cat, lang, onState }: {
  platform: Platform; cat: Catalog; lang: Lang;
  /** Состояние для строки состояния окна: запись включена, сколько функций держится. */
  onState?: (s: { armed: boolean; holds: number }) => void;
}) {
  const game = useLive(platform.live, true, { attributes: true });
  const ready = game.status?.game === 'ready';
  const data = ready ? game.attributes : null;
  const control = platform.live.trainer;
  const st = game.trainer;
  const armedNow = !!st?.armed && game.status?.game !== 'off';
  const holdsNow = armedNow ? st?.holds.length ?? 0 : 0;
  useEffect(() => { onState?.({ armed: armedNow, holds: holdsNow }); }, [onState, armedNow, holdsNow]);
  const [busy, setBusy] = useState(false);
  // Числа строк (показанные единицы): до первого изменения — по умолчанию строки.
  const [nums, setNums] = useState<Record<string, number>>({});
  const [error, setError] = useState<string | null>(null);
  // Просмотренное: окно — только на новое автоотключение.
  const [seenNotice, setSeenNotice] = useState<string | null>(null);
  // Игру уже изменил чужой мод или программа: включение — только с согласием «на свой риск»
  // (решение 07.12). Согласие помнит Rust до перезапуска игры (`risk` в состоянии трейнера).
  const foreign = !!game.status?.foreignPatches;
  const [askRisk, setAskRisk] = useState(false);
  const notice = st?.notice && st.notice !== seenNotice ? noticeText(st.notice, cat, lang) : null;
  const alerts = [
    ...(error ? [error] : []),
    ...(notice ? [notice] : []),
  ];
  const closeAlerts = () => {
    setError(null);
    setSeenNotice(st?.notice ?? null);
  };
  const run = (job: () => Promise<unknown>, key: 'trainer.alert.armFailed' | 'trainer.alert.holdFailed') => {
    setBusy(true);
    setError(null);
    job()
      .catch((e: unknown) => {
        const why = e instanceof Error ? e.message : String(e);
        setError(why === 'game-not-running' ? t('trainer.alert.noGame', lang) : t(key, lang, { why }));
      })
      .finally(() => setBusy(false));
  };
  // Запись включается, только когда игра на связи и свой игрок читается.
  const canArm = !!control && ready && data?.state === 'ok' && !busy;
  const writeSwitch: Switch | undefined = control && {
    checked: !!st?.armed,
    disabled: !st?.armed && !canArm,
    onChange: (on) => {
      if (on && foreign && !st?.risk) setAskRisk(true);
      else run(() => control.arm(on), 'trainer.alert.armFailed');
    },
  };
  const acceptRisk = () => {
    setAskRisk(false);
    if (control) run(() => control.arm(true, true), 'trainer.alert.armFailed');
  };
  // Новая версия игры: часть функций недоступна (без живой самопроверки).
  // Недоступно на этой версии: подстроенный профиль или выключено файлом поддержки (список считает Rust).
  const unavailable = (id: string) => !!st?.unavailable?.includes(id);
  // Разовые действия — только пока игрок в мире и запись идёт: в меню и загрузке их не принимаем
  // (иначе сработают пачкой при входе).
  const inWorld = ready && data?.state === 'ok' && !st?.reasons?.length;
  const holdSwitch = (r: Row): Switch | undefined => {
    if (!r.hold || !control) return undefined;
    const id = r.hold;
    const on = !!st?.holds.includes(id);
    const c = r.control;
    if (c.kind === 'button') {
      return { checked: false, disabled: !st?.armed || !inWorld || unavailable(id), onChange: () => {}, onApply: () => run(() => control.once(id, 0), 'trainer.alert.holdFailed') };
    }
    if (c.kind === 'choice') {
      return { checked: false, disabled: !st?.armed || !inWorld || unavailable(id), onChange: () => {}, onPick: (v) => run(() => control.once(id, v), 'trainer.alert.holdFailed') };
    }
    if (c.kind === 'number' || c.kind === 'action') {
      const scale = c.scale ?? 1;
      const value = nums[id] ?? c.def;
      const game = (v: number) => v / scale; // в единицы игры (доля, множитель, очки)
      const off = !st?.armed || unavailable(id);
      if (c.kind === 'action') {
        return {
          checked: false, disabled: off || !inWorld, value, onValue: (v) => setNums((m) => ({ ...m, [id]: v })),
          onChange: () => {}, onApply: () => run(() => control.once(id, game(value)), 'trainer.alert.holdFailed'),
        };
      }
      return {
        checked: on, disabled: !on && off, value,
        onValue: (v) => {
          setNums((m) => ({ ...m, [id]: v }));
          if (on) run(() => control.hold(id, true, game(v)), 'trainer.alert.holdFailed');
        },
        onChange: (v) => run(() => control.hold(id, v, game(value)), 'trainer.alert.holdFailed'),
      };
    }
    return { checked: on, disabled: !on && (!st?.armed || unavailable(id)), onChange: (v) => run(() => control.hold(id, v), 'trainer.alert.holdFailed') };
  };
  return (
    <div className="trainer-page" data-testid="trainer-page">
      <AlertDialog items={alerts} onClose={closeAlerts} lang={lang} />
      <ConfirmDialog open={askRisk} danger lang={lang} title={t('trainer.risk.title', lang)}
        items={[t('trainer.risk.changed', lang), t('trainer.risk.own', lang), t('trainer.risk.backup', lang), t('trainer.risk.until', lang)]}
        confirmLabel={t('trainer.risk.confirm', lang)} cancelLabel={t('trainer.risk.cancel', lang)}
        confirmVariant="success" cancelVariant="danger"
        onConfirm={acceptRisk} onCancel={() => setAskRisk(false)} />
      <Panel title={t('trainer.sec.link', lang)}>
        <div className="trainer-body">
          {game.failed ? (
            <p className="kit-status kit-status--bad" role="status" data-testid="trainer-live-status">{t('map.live.failed', lang, { msg: game.failed })}</p>
          ) : (
            game.status && (
              <p className={`kit-status kit-status--${{ running: 'ok', absent: 'wait', problem: 'bad' }[gameLine(game.status.game)]}`}
                role="status" data-testid="trainer-live-status">
                {{
                  running: t('trainer.game.running', lang),
                  absent: t('trainer.game.absent', lang),
                  problem: liveStatusText(game.status, lang),
                }[gameLine(game.status.game)]}
              </p>
            )
          )}
          <ul className="trainer-rows">
            <RowView r={{ id: 'write', label: { key: 'trainer.fn.write' }, control: { kind: 'toggle' }, hold: control ? 'write' : undefined }} data={null} sw={writeSwitch} cat={cat} lang={lang} />
          </ul>
        </div>
      </Panel>
      {SECTIONS.map((s) => (
        <Panel key={s.id} title={labelText(s.title, cat, lang)}>
          <ul className="trainer-rows" data-testid={`trainer-sec-${s.id}`}>
            {s.rows.map((r) => <RowView key={r.id} r={r} data={data} sw={holdSwitch(r)} off={!!r.hold && unavailable(r.hold)} cat={cat} lang={lang} />)}
          </ul>
        </Panel>
      ))}
    </div>
  );
}
