// Режим «Карта»: карта мира со всеми объектами, фильтры слева, прогресс из сейва (только чтение).
// «Живая»: пока режим открыт, раз в несколько секунд проверяем дату сейва; игра пересохранилась —
// перечитываем знания и туман войны, новые открытия на миг подсвечиваются.
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { isStateless, mapData, mapStates, fogShare, type MapSave, type PointState } from '../../core/rules/map';
import { characterProgress, fogAllOpen, openFog, PROGRESS_PAYLOADS, worldProgress, WORLD_KNOWLEDGE_PAYLOADS } from '../../core/save/map-save';
import { t, type Lang, type MessageKey } from '../../i18n';
import type { Platform } from '../../platform/types';
import { liveStatusText } from './live-text';
import { useAltars } from './use-altars';
import { worldMissing } from '../world-choice';
import { landingNear, type Landing } from './fast-travel';
import { useLive } from './use-live';
import type { EditorState } from '../state/document-store';
import { Button, ConfirmDialog, ContextMenu, Panel, SectionTitle, Toggle } from '../kit';
import { AltarIcon, MapCanvas, MarkIcon } from './MapCanvas';
import { pointVisible } from './map-layer';
import { MinimapGear } from '../minimap/MinimapPanel';
import { useMinimap } from '../minimap/use-minimap';
import { groupName } from './map-names';
import { useTreeFullEsc } from '../character/TreeFullButton';
import './map.css';

const POLL_MS = 4000;
/** Своя группа фильтра для своих алтарей Пламени (их нет в данных карты: они из сейва мира). */
const ALTARS_GROUP = 'own-altars';
const FRESH_MS = 9000;
const STORE_KEY = 'map.view';
/** Группы со значком: на миникарте только они (подписи мест без значка там не нужны). */
const ICON_GROUPS = new Set(mapData.groups.filter((g) => g.icon).map((g) => g.id));

type Prefs = { off: string[]; regions: boolean; borders: boolean; hideDone: boolean; onlyFound: boolean; onlyMissing: boolean; fog: boolean };
const DEFAULT_PREFS: Prefs = {
  off: mapData.groups.filter((g) => !g.on).map((g) => g.id),
  // туман войны по умолчанию включён; выбор пользователя запоминается (решение 03.12)
  regions: true, borders: true, hideDone: false, onlyFound: false, onlyMissing: false, fog: true,
};
export function loadPrefs(): Prefs {
  try {
    const v = JSON.parse(localStorage.getItem(STORE_KEY) ?? 'null');
    if (v && Array.isArray(v.off)) return { ...DEFAULT_PREFS, ...v };
  } catch { /* нет хранилища — настройки по умолчанию */ }
  return DEFAULT_PREFS;
}


type Live = { save: MapSave; modified: number | null; at: number };

/** Причина отказа телепорта (код от трейнера) — простыми словами; неизвестная — общий текст. */
export function tpText(code: string | null, lang: Lang): string | null {
  if (!code) return null;
  if (code === 'game-not-running') code = 'tp-unavailable';
  const key = `map.tp.${code}` as MessageKey;
  if (/^tp-[a-z-]+$/.test(code) && key in TP_KEYS) return t(key, lang);
  if (typeof console !== 'undefined') console.warn('teleport:', code);
  return t('map.teleport.failed', lang);
}
const TP_KEYS = { 'map.tp.tp-version': 1, 'map.tp.tp-off-map': 1, 'map.tp.tp-dead': 1, 'map.tp.tp-retry': 1, 'map.tp.tp-unavailable': 1, 'map.tp.tp-backup': 1 };

export function MapPage({ platform, state, lang, active, top, worlds = [], onOpenFog }: {
  platform: Platform; state: EditorState; lang: Lang; active: boolean; top: ReactNode;
  /** «Открыть всю карту»: правка документа (туман откроется при записи); нет — кнопки нет. */
  onOpenFog?: () => void;
  /** Миры в папке открытого сейва: чтобы сказать, почему мир не показан (нет миров или не выбран). */
  worlds?: string[];
}) {
  const doc = state.doc;
  const slotPath = state.slot?.path ?? null;
  // Мир — выбранный для сейва (как на «Сундуках»), не мир с тем же номером (issue #3)
  const worldPath = doc?.world?.path ?? null;
  const noWorld = doc ? worldMissing(!!doc.world, worlds) : null;
  const [live, setLive] = useState<Live | null>(null);
  const [prefs, setPrefs] = useState<Prefs>(loadPrefs);
  const [focusGroup, setFocusGroup] = useState<string | null>(null);
  const [fresh, setFresh] = useState<Set<number>>(new Set());
  // «Онлайн» не запоминается: игру начинаем читать только по щелчку в этом запуске программы
  const [online, setOnline] = useState(false);
  // «Онлайн» — только при запущенной игре, как «Трейнер» (решение 31.12.2026: «Карта» и «Трейнер» независимы,
  // общее у них — проверка игры). Игры нет — переключатель недоступен; игру закрыли — выключает событие службы
  // (несколько проверок подряд, решение 03.12), а не одна неудачная проверка опроса.
  const running = state.gameRunning;
  const [noGame, setNoGame] = useState(false);
  const switchOnline = (v: boolean) => {
    setNoGame(false);
    if (!v) { setOnline(false); return; }
    setOnline(true);
    void Promise.resolve().then(() => platform.gameRunning()).catch(() => true).then((up) => { if (!up) { setOnline(false); setNoGame(true); } });
  };
  // Телепорт по карте — без трейнера (решение 31.12.2026): первый телепорт сам разрешает запись телепорта
  // с теми же защитами (копия сейвов, проверки игры). Чтение — в том же режиме, что у «Трейнера»: служба
  // одна и не перезапускается, когда открывают или закрывают «Трейнер».
  const tp = platform.live.trainer?.teleport && platform.live.trainer.canTeleport ? platform.live.trainer : null;
  const game = useLive(platform.live, online, { attributes: !!tp, onExit: () => { setOnline(false); setNoGame(true); } });
  // Игру изменил чужой мод или программа: надпись, как у «Трейнера»; телепорт — на свой риск.
  const modified = !!game.status?.foreignPatches;
  // Телепорт доступен: «Онлайн» на связи, игрок виден, функция есть в этой версии игры. Трейнер не нужен.
  const canTp = !!tp && game.status?.game === 'ready' && !!game.player
    && !(game.trainer?.unavailable ?? []).includes('teleport');
  const [tpMenu, setTpMenu] = useState<{ x: number; y: number; to: Landing; ok: boolean } | null>(null);
  const [tpError, setTpError] = useState<string | null>(null);
  // Итог телепорта — в состоянии трейнера (счётчик растёт на каждом запросе): показываем неудачу,
  // но не старую — только новый итог после открытия карты.
  const tpSeen = useRef<number | null>(null);
  const tpSeq = game.trainer?.tpSeq;
  useEffect(() => {
    if (tpSeq === undefined) return;
    if (tpSeen.current !== null && tpSeq !== tpSeen.current) setTpError(tpText(game.trainer?.tpError ?? null, lang));
    tpSeen.current = tpSeq;
  }, [tpSeq]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { if (!canTp) setTpMenu(null); }, [canTp]);
  const altars = useAltars(platform, slotPath, worldPath, online);
  // щелчок рядом со шпилем или своим алтарём — точка приземления, как при быстром перемещении в игре
  const openTpMenu = (wx: number, wz: number, x: number, y: number) => {
    if (!tp?.canTeleport) return;
    const to: Landing = landingNear(wx, wz, altars) ?? { x: wx, y: null, z: wz, kind: 'point' };
    void tp.canTeleport(to.x, to.z, to.y ?? undefined).catch(() => false).then((ok) => setTpMenu({ x, y, to, ok }));
  };
  // Первый телепорт за сеанс делает копию сейвов (несколько секунд): пока запрос идёт, второй не отправляем.
  const [tpBusy, setTpBusy] = useState(false);
  const teleport = (to: Landing) => {
    if (tpBusy) return;
    setTpError(null);
    setTpBusy(true);
    void Promise.resolve(tp?.teleport?.(to.x, to.z, to.y ?? undefined, modified && !game.trainer?.risk))
      .catch((e: unknown) => setTpError(tpText(e instanceof Error ? e.message : String(e), lang)))
      .finally(() => setTpBusy(false));
  };

  useEffect(() => {
    try { localStorage.setItem(STORE_KEY, JSON.stringify(prefs)); } catch { /* не страшно */ }
  }, [prefs]);

  // Карта на всё окно программы, как дерево навыков (решение пользователя 21.12): выход — та же кнопка или Esc.
  // Панель фильтра в этом режиме скрыта и выезжает слева по кнопке.
  const [full, setFull] = useState(false);
  const [sideOpen, setSideOpen] = useState(false);
  const closeFull = useCallback(() => { setFull(false); setSideOpen(false); }, []);
  useTreeFullEsc(full, closeFull);

  // открытый в редакторе сейв — исходное состояние карты
  useEffect(() => {
    if (!doc) { setLive(null); return; }
    // «Открыть всю карту» до записи: карта показывает туман открытым
    setLive({ save: { player: doc.knowledge, world: doc.world?.knowledge ?? null, fog: doc.fogOpen && doc.fog ? openFog() : doc.fog }, modified: state.slot?.modified ?? null, at: Date.now() });
  }, [doc, state.slot?.modified]); // eslint-disable-line react-hooks/exhaustive-deps

  // слежение за файлом сейва, пока режим открыт
  const liveRef = useRef(live);
  liveRef.current = live;
  useEffect(() => {
    if (!active || !slotPath) return; // прогресс и туман из сейва обновляются всегда
    let off = false, busy = false;
    const tick = async () => {
      if (busy) return;
      busy = true;
      try {
        const slot = (await platform.listSaves()).find((s) => s.path === slotPath);
        const prev = liveRef.current;
        if (!slot || off || !prev || prev.modified === null || slot.modified <= prev.modified) return;
        const ch = characterProgress(await platform.openSave(slotPath, { payloads: PROGRESS_PAYLOADS }));
        const wp = worldPath;
        let world: MapSave['world'] = prev.save.world;
        if (wp) { try { world = worldProgress(await platform.openSave(wp, { payloads: WORLD_KNOWLEDGE_PAYLOADS })); } catch { /* мир не прочитан — прежний */ } }
        if (!off) setLive({ save: { player: ch.knowledge, world, fog: ch.fog }, modified: slot.modified, at: Date.now() });
      } catch { /* игра пишет файл — попробуем в следующий раз */ } finally { busy = false; }
    };
    const id = setInterval(() => void tick(), POLL_MS);
    return () => { off = true; clearInterval(id); };
  }, [active, slotPath, worldPath, platform]);

  const { states, stats } = useMemo(() => mapStates(live?.save ?? null), [live]);

  // новые открытия с прошлого чтения — подсветка
  const prevStates = useRef<PointState[] | null>(null);
  const prevSlot = useRef<string | null>(null);
  useEffect(() => {
    const prev = prevStates.current;
    const sameSlot = prevSlot.current === slotPath;
    prevStates.current = states;
    prevSlot.current = slotPath;
    if (!prev || !sameSlot || !live) return;
    const rank = { hidden: 0, found: 1, done: 2 } as const;
    const n = new Set<number>();
    states.forEach((s, i) => { if (rank[s] > rank[prev[i]!]) n.add(i); });
    if (!n.size) return;
    setFresh(n);
    const id = setTimeout(() => setFresh(new Set()), FRESH_MS);
    return () => clearTimeout(id);
  }, [states]); // eslint-disable-line react-hooks/exhaustive-deps

  const offSet = useMemo(() => new Set(prefs.off), [prefs.off]);
  // Миникарта поверх окон: те же метки, что видны здесь (со значком), и свои алтари.
  const shownAltars = offSet.has(ALTARS_GROUP) ? null : altars;
  const minimapMarks = useMemo(() => {
    const points: number[] = [];
    let st = '';
    mapData.points.forEach((p, i) => {
      if (!ICON_GROUPS.has(p.g) || !pointVisible(p, states[i], offSet, prefs)) return;
      points.push(i);
      st += states[i] === 'done' ? 'd' : states[i] === 'found' ? 'f' : 'h';
    });
    return { points, states: st, altars: shownAltars?.map((a) => ({ x: a.x, z: a.z })) ?? null, borders: prefs.borders };
  }, [states, offSet, prefs, shownAltars]);
  const minimap = useMinimap(platform, online, minimapMarks);
  const toggleGroup = (id: string) => setPrefs((p) => ({ ...p, off: offSet.has(id) ? p.off.filter((x) => x !== id) : [...p.off, id] }));
  const setAll = (on: boolean) => setPrefs((p) => ({ ...p, off: on ? [] : [ALTARS_GROUP, ...mapData.groups.map((g) => g.id)] }));

  const totals = useMemo(() => {
    let done = 0, completable = 0, found = 0;
    let all = 0;
    mapData.points.forEach((p, i) => {
      if (isStateless(p)) return; // места предметов и боссов в «Найдено» не входят: их состояния программа не знает
      all++;
      if (states[i] !== 'hidden') found++;
      if (p.done) { completable++; if (states[i] === 'done') done++; }
    });
    return { done, completable, found, all };
  }, [states]);
  // «Открыто карты» скрыто по просьбе пользователя 14.12 (пока); число оставлено, чтобы вернуть одной строкой.
  const fogPct = live?.save.fog ? Math.round(fogShare(live.save.fog) * 1000) / 10 : null;
  // «Открыть всю карту»: есть туман в открытом сейве и его можно править
  const [fogAsk, setFogAsk] = useState(false);
  const canOpenFog = !!onOpenFog && !!doc?.fog && !doc.readOnly;
  const fogDone = !!doc?.fogOpen || (!!doc?.fog && fogAllOpen(doc.fog));

  return (
    <div className={`map-page${full ? ` map-page--full${sideOpen ? ' map-page--side' : ''}` : ''}`} data-testid="map-page">
      <div className="map-side">
        {top}
        <Panel>
          <div className="map-online">
            <Toggle checked={online} onChange={switchOnline} label={t('map.online', lang)} disabled={!running && !online} />
          </div>
          <p className="kit-note map-online__desc">{t('map.online.desc', lang)}</p>
          {(noGame || !running) && !online && <p className="kit-note kit-note--warn" role="status" data-testid="map-no-game">{t('map.live.noGame', lang)}</p>}
          {game.failed !== null && (
            <p className="kit-status kit-status--bad" role="status" data-testid="map-live-status">{t('map.live.failed', lang)}</p>
          )}
          {game.status && game.status.game !== 'off' && (
            <p className={`kit-status kit-status--${game.status.game === 'ready' ? 'ok' : game.status.game === 'error' ? 'bad' : 'wait'}`}
              role="status" data-testid="map-live-status">{liveStatusText(game.status, lang)}</p>
          )}
          {online && platform.live.simulated && <p className="kit-note kit-note--warn">{t('map.live.simulated', lang)}</p>}
          {altars && (
            <p className="kit-note">{altars.length ? t('map.altars.count', lang, { n: altars.length }) : t('map.altars.none', lang)}</p>
          )}
          {!altars && online && !slotPath && <p className="kit-note">{t('map.altars.openSave', lang)}</p>}
          {noWorld && <p className="kit-note kit-note--warn" role="status" data-testid="map-no-world">{t(noWorld === 'none' ? 'map.world.none' : 'map.world.choose', lang)}</p>}
          {modified && <p className="kit-status kit-status--bad" data-testid="map-modified">{t('trainer.modified', lang)}</p>}
          {canTp && <p className="kit-note" data-testid="map-teleport-hint">{t('map.teleport.hint', lang)}</p>}
          {canTp && tpError && <p className="kit-status kit-status--bad" role="status" data-testid="map-teleport-error">{tpError}</p>}
        </Panel>
        {/* Отдельный блок под «Онлайн», кнопка по середине (пользователь 23.12) */}
        {live && canOpenFog && (
          <Panel>
            <div className="map-fog-open">
              <Button variant="primary" disabled={fogDone} onClick={() => setFogAsk(true)} data-testid="map-fog-open">{t('map.fogOpen', lang)}</Button>
              {doc?.fogOpen && <p className="kit-note" role="status">{t('map.fogOpen.pending', lang)}</p>}
            </div>
          </Panel>
        )}
        <Panel title={t('map.filters', lang)}>
          {!live && <p className="kit-note kit-note--warn">{t('map.noSave', lang)}</p>}
          {!live && running && <p className="kit-note" data-testid="map-nosave-hint">{t('map.noSave.hint', lang)}</p>}
          {live && (
            <>
              {!live.save.fog && <p className="kit-note">{t('map.noFog', lang)}</p>}
              <dl className="kit-stats map-summary">
                <div className="kit-stat"><dt className="kit-stat__label">{t('map.foundTotal', lang)}</dt><dd className="kit-stat__value">{totals.found}<small>/{totals.all}</small></dd></div>
                <div className="kit-stat"><dt className="kit-stat__label">{t('map.doneTotal', lang)}</dt><dd className="kit-stat__value">{totals.done}<small>/{totals.completable}</small></dd></div>
              </dl>
            </>
          )}
          <div className="map-allnone">
            <Button variant="success" onClick={() => setAll(true)}>{t('map.all', lang)}</Button>
            <Button variant="danger" onClick={() => setAll(false)}>{t('map.none', lang)}</Button>
          </div>
          <ul className="kit-list kit-sep" onMouseLeave={() => setFocusGroup(null)}>
            <li>
              <button type="button" role="checkbox" className={`kit-list-item map-group${offSet.has(ALTARS_GROUP) ? '' : ' is-on'}`}
                aria-checked={!offSet.has(ALTARS_GROUP)} onClick={() => toggleGroup(ALTARS_GROUP)} data-testid="map-group-altars">
                <span className="kit-check" aria-hidden="true" />
                <span className="kit-list-item__icon map-group__icon map-group__icon--altar"><AltarIcon /></span>
                <span className="kit-list-item__name map-group__name">{t('map.altars.group', lang)}</span>
                <span className="kit-list-item__count">{altars ? altars.length : '—'}</span>
              </button>
            </li>
            {mapData.groups.map((g) => {
              const s = stats.get(g.id)!;
              const on = !offSet.has(g.id);
              // у мест предметов и боссов — только число мест
              const count = !live || g.stateless ? `${s.total}` : `${s.found}/${s.total}`;
              const full = live && !g.stateless && s.found === s.total;
              return (
                <li key={g.id}>
                  <button
                    type="button" role="checkbox" className={`kit-list-item map-group${on ? ' is-on' : ''}`} aria-checked={on}
                    onClick={() => toggleGroup(g.id)} onMouseEnter={() => setFocusGroup(on ? g.id : null)}
                    title={live && !g.stateless ? t('map.count.found', lang) : undefined}
                  >
                    <span className="kit-check" aria-hidden="true" />
                    <span className="kit-list-item__icon map-group__icon">
                      {g.icon ? <MarkIcon g={g} /> : <span className="map-group__text">Aa</span>}
                    </span>
                    <span className="kit-list-item__name map-group__name">{groupName(g, lang)}</span>
                    <span className={`kit-list-item__count${full ? ' is-full' : ''}`}>{count}</span>
                  </button>
                </li>
              );
            })}
          </ul>
          <div className="map-display kit-sep">
            <SectionTitle>{t('map.display', lang)}</SectionTitle>
            <Toggle checked={prefs.regions} onChange={(v) => setPrefs((p) => ({ ...p, regions: v }))} label={t('map.regions', lang)} />
            <Toggle checked={prefs.borders} onChange={(v) => setPrefs((p) => ({ ...p, borders: v }))} label={t('map.borders', lang)} />
            <Toggle checked={prefs.hideDone} disabled={!live} onChange={(v) => setPrefs((p) => ({ ...p, hideDone: v }))} label={t('map.hideDone', lang)} />
            <Toggle checked={prefs.onlyFound && !prefs.onlyMissing} disabled={!live?.save.fog || prefs.onlyMissing} onChange={(v) => setPrefs((p) => ({ ...p, onlyFound: v }))} label={t('map.onlyFound', lang)} />
            <Toggle checked={prefs.onlyMissing} disabled={!live} onChange={(v) => setPrefs((p) => ({ ...p, onlyMissing: v }))} label={t('map.onlyMissing', lang)} />
          </div>
        </Panel>
      </div>
      <Panel>
        <MapCanvas
          lang={lang} states={states} off={offSet} prefs={prefs} focusGroup={focusGroup} fresh={fresh}
          fog={live?.save.fog ?? null} hasSave={!!live} player={game.player} altars={shownAltars}
          onFog={(v) => setPrefs((p) => ({ ...p, fog: v }))}
          full={full} onFull={() => { setFull((v) => !v); setSideOpen(false); }} sideOpen={sideOpen} onSide={() => setSideOpen((v) => !v)}
          onPointMenu={canTp ? openTpMenu : undefined}
          corner={<MinimapGear ctl={minimap} lang={lang} online={online} />}
        />
        <ConfirmDialog
          open={fogAsk}
          title={t('map.fogOpen.title', lang)}
          items={[t('map.fogOpen.item1', lang), t('map.fogOpen.item2', lang, { save: t('header.save', lang) }), t('map.fogOpen.item3', lang)]}
          confirmLabel={t('map.fogOpen.confirm', lang)}
          cancelLabel={t('unsaved.cancel', lang)}
          confirmVariant="success"
          cancelVariant="danger"
          lang={lang}
          onCancel={() => setFogAsk(false)}
          onConfirm={() => { setFogAsk(false); onOpenFog?.(); }}
        />
        {tpMenu && canTp && (
          <ContextMenu x={tpMenu.x} y={tpMenu.y} label={t('map.teleport', lang)} onClose={() => setTpMenu(null)}
            items={[{ label: t('map.teleport', lang), disabled: !tpMenu.ok || tpBusy, onSelect: () => teleport(tpMenu.to) }]} />
        )}
      </Panel>
    </div>
  );
}
