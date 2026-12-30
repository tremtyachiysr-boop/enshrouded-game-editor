import { useCallback, useEffect, useMemo, useReducer, useRef, useState, type Dispatch } from 'react';
import { loadCatalog, type Catalog } from '../core/data/catalog';
import { characterDocument, CHARACTER_PAYLOADS, saveCharacter, type CharacterDocument } from '../core/save/document';
import { isWorldPath, saveWorld, worldDocument, worldPathFor, WORLD_PAYLOADS, type WorldDocument } from '../core/save/world';
import { loadLang, saveLang, t, type Lang } from '../i18n';
import { errorCode, errorText, rawOf } from '../i18n/errors';
import { refusalReport, type RefusalWrite } from '../i18n/refusals';
import { version } from '../../package.json';
import type { Platform, SaveSlot } from '../platform/types';
import { initialState, reducer, canSave, snapshotOf, type Action, type EditorState } from './state/document-store';
import { CharacterTab } from './character/CharacterTab';
import { StatsTab, statLabel } from './stats/StatsTab';
import { RecipesTab } from './recipes/RecipesTab';
import { WorldTab, chestSaveLines, type ChestReport } from './world/WorldTab';
import { tauriWorldApi } from './world/world-api';
import { worldText } from './world/world-text';
import { worldDirty, worldFlameDirty, worldKnowledgeDirty } from './shell/save-diff';
import { Button, ConfirmDialog, ErrorBoundary, Modal, Tabs } from './kit';
import { AboutDialog } from './shell/AboutDialog';
import { BackupsDialog } from './shell/BackupsDialog';
import { closeWindowNow, installCloseGuard } from './shell/close-guard';
import { GameGate } from './shell/GameGate';
import { Header, type AppMode } from './shell/Header';
import { HomePage, loadHomeAtStart, saveHomeAtStart } from './shell/HomePage';
import { SaveBlock } from './shell/SaveBlock';
import { TrainerPage } from './trainer/TrainerPage';
import { MapPage } from './map/MapPage';
import { saveWorldChoice, worldForCharacter } from './world-choice';
import { SaveDialog } from './shell/SaveDialog';
import { SkippedNotice } from './shell/SkippedNotice';
import { PairRestoreDialog } from './shell/PairRestoreDialog';
import { RefusalDialog, madeForText } from './shell/RefusalDialog';
import { StatusBar, type StatusMessage, type TrainerState } from './shell/StatusBar';
import './fonts.css';
import './theme.css';
import './shell/shell.css';
import './shell/home.css';

const msgOf = (e: unknown) => (e instanceof Error ? e.message : String(e));
/** Мир персонажа (`pickWorld`: выбранный игроком, с тем же номером или единственный в папке): нет файла
 * или не читается — null (рецепты пишутся только в персонажа). */
async function readWorld(platform: Platform, characterPath: string): Promise<WorldDocument | null> {
  if (!worldPathFor(characterPath)) return null;
  const path = await worldForCharacter(platform, characterPath);
  if (!path) return null;
  return readWorldAt(platform, path);
}

async function readWorldAt(platform: Platform, path: string): Promise<WorldDocument | null> {
  try {
    return worldDocument(path, await platform.openSave(path, { payloads: WORLD_PAYLOADS }));
  } catch {
    return null;
  }
}

const isTextTarget = (el: EventTarget | null) => {
  const n = el as HTMLElement | null;
  return !!n && (n.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(n.tagName));
};

/** Сейв, открытый в прошлый раз (путь файла персонажа). */
const LAST_SAVE_KEY = 'ens.lastSave';
const loadLastSave = (): string | null => { try { return localStorage.getItem(LAST_SAVE_KEY); } catch { return null; } };
const saveLastSave = (path: string) => { try { localStorage.setItem(LAST_SAVE_KEY, path); } catch { /* не страшно */ } };

export function App({ platform }: { platform: Platform }) {
  const [lang, setLang] = useState<Lang>(loadLang);
  const cat = useMemo(() => loadCatalog(), []);
  const [state, dispatch] = useReducer((s: EditorState, a: Action) => reducer(s, a, cat), initialState);
  const switchLang = (l: Lang) => { setLang(l); saveLang(l); };
  // язык документа — тот же, что у интерфейса (экранный диктор читает правильным голосом)
  useEffect(() => { document.documentElement.lang = lang; }, [lang]);

  // Игра запущена и сейв не открыт — экран «Закройте Enshrouded»; сейв открыт — только блокируем «Сохранить»
  return (
    // Программа открывается и при запущенной игре (трейнер и «Онлайн» для этого и нужны): сейв только
    // читается, а «Сохранить» заблокировано, пока игра запущена (onRunning → gameRunning в хранилище).
    <>
    <GameGate platform={platform} lang={lang} docOpen onRunning={(value) => dispatch({ type: 'gameRunning', value })}>
      <Shell platform={platform} cat={cat} lang={lang} onLang={switchLang} state={state} dispatch={dispatch} />
    </GameGate>
    </>
  );
}

function Shell({ platform, cat, lang, onLang, state, dispatch }: {
  platform: Platform; cat: Catalog; lang: Lang; onLang: (l: Lang) => void; state: EditorState; dispatch: Dispatch<Action>;
}) {
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<StatusMessage | null>(null);
  // Отказ записи, который строкой в статусе не заметить (файл «только для чтения»): окно с кнопкой «ОК».
  const [refusal, setRefusal] = useState<{ error: unknown; report: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [saveOpen, setSaveOpen] = useState(false);
  const [backupsOpen, setBackupsOpen] = useState(false);
  const [aboutOpen, setAboutOpen] = useState(false);
  const [pendingSlot, setPendingSlot] = useState<SaveSlot | null>(null);
  const [closeAsk, setCloseAsk] = useState(false);
  // Активная вкладка живёт здесь, чтобы переключение не сбрасывало состояние
  const [tab, setTab] = useState<'character' | 'stats' | 'recipes' | 'world'>('character');
  const tabRef = useRef(tab);
  tabRef.current = tab;
  /** Отмена и возврат правок сундуков (вкладка «Сундуки» ставит сюда свою функцию). */
  const worldUndo = useRef<((redo: boolean) => void) | null>(null);
  // Режим под шапкой: редактор сейва или трейнер (шапка с переключателем статична)
  // Игра запущена — сразу «Трейнер», редактор сейвов неактивен; не запущена — наоборот (решения пользователя 29.11).
  // При запуске — приветствие «Что умеет» (пока не отмечено «Больше не показывать»); режим выбирается в шапке.
  const [homeHide, setHomeHide] = useState(() => !loadHomeAtStart());
  const [mode, setMode] = useState<AppMode>(() => loadHomeAtStart() ? 'home' : state.gameRunning ? 'trainer' : 'editor');
  const modeRef = useRef(mode);
  modeRef.current = mode;
  const [trainerState, setTrainerState] = useState<TrainerState | null>(null);
  useEffect(() => {
    setMode((m) => (state.gameRunning ? (m === 'editor' ? 'trainer' : m) : (m === 'trainer' ? 'editor' : m)));
  }, [state.gameRunning]);
  // карта монтируется при первом заходе и дальше не размонтируется (масштаб и сдвиг сохраняются)
  const [mapSeen, setMapSeen] = useState(false);
  const [trainerSeen, setTrainerSeen] = useState(false);
  useEffect(() => { if (mode === 'trainer') setTrainerSeen(true); }, [mode]);
  useEffect(() => { if (mode === 'map') setMapSeen(true); }, [mode]);
  const stateRef = useRef(state);
  stateRef.current = state;
  // Несохранённые правки вкладки «Сундуки»: пишет общая «Сохранить» вместе с персонажем
  const [chestEdits, setChestEdits] = useState<ChestReport | null>(null);
  const chestRef = useRef(chestEdits);
  chestRef.current = chestEdits;
  const [worldSeen, setWorldSeen] = useState(false);
  useEffect(() => { if (tab === 'world') setWorldSeen(true); }, [tab]);
  // Меняется при открытии слота и после записи: вкладка «Сундуки» перечитывает мир и сбрасывает правки
  const [worldEpoch, setWorldEpoch] = useState(0);
  const chestDirty = (r: ChestReport | null) => !!r && r.edits.length > 0;
  const anyDirty = state.dirty || chestDirty(chestEdits);
  // Будет ли записан мир: от этого зависит проверка «Сохранить» (мир не пишем и при запущенном выделенном сервере)
  const worldPending = !!state.doc?.world && (chestDirty(chestEdits) || (!!state.baseline
    && (worldKnowledgeDirty(state.baseline, snapshotOf(state.doc)) || (state.doc.world.flame !== null && worldFlameDirty(state.baseline, snapshotOf(state.doc))))));
  // «Сохранить» смотрит ту же проверку, что и сама запись (команда save_check), раз в 2 с, пока есть что записать.
  // game-check-failed кнопку не закрывает: запись проверит ещё раз и покажет окно отказа.
  const [writeBlock, setWriteBlock] = useState<'save.reason.gameRunning' | 'save.reason.serverRunning' | null>(null);
  useEffect(() => {
    const check = platform.saveCheck;
    if (!check || !anyDirty) { setWriteBlock(null); return; }
    let stop = false;
    const run = () => check(worldPending).then(
      () => { if (!stop) setWriteBlock(null); },
      (e: unknown) => {
        if (stop) return;
        setWriteBlock(errorCode(e) !== 'game-running' ? null
          : /enshrouded_server/i.test(rawOf(e)) ? 'save.reason.serverRunning' : 'save.reason.gameRunning');
      });
    void run();
    const id = setInterval(() => void run(), 2000);
    return () => { stop = true; clearInterval(id); };
  }, [platform, anyDirty, worldPending]);

  // Отпечаток файла (SHA-256 при открытии) хранится в самом документе: запись отказывает, если игра успела сохранить слот.
  const readSlot = useCallback(async (slot: SaveSlot) => {
    const doc: CharacterDocument = characterDocument(slot.path, await platform.openSave(slot.path, { payloads: CHARACTER_PAYLOADS }), cat);
    doc.world = await readWorld(platform, slot.path);
    return { doc, slot: { ...slot, name: doc.name, level: doc.character.level } };
  }, [platform, cat]);

  // Мир для открытого персонажа (выбор мира на «Сундуках» или «Открыть файл» с файлом мира). Выбор запоминается.
  // discard — игрок согласился потерять правки («Продолжить без сохранения»): персонаж перечитывается с диска.
  // Без него правки персонажа, история отмены и «изменено» остаются (действие worldAttached).
  const attachWorld = useCallback(async (path: string, discard = false) => {
    const cur = stateRef.current;
    if (!cur.doc || !cur.slot) return;
    let world: WorldDocument;
    let fresh: Awaited<ReturnType<typeof readSlot>> | null = null;
    try {
      world = worldDocument(path, await platform.openSave(path, { payloads: WORLD_PAYLOADS }));
      if (discard) fresh = await readSlot(cur.slot);
    } catch (e) {
      setStatus({ kind: 'error', text: errorText(e, lang, 'open') });
      return;
    }
    saveWorldChoice(cur.slot.path, path);
    if (fresh) dispatch({ type: 'loaded', doc: { ...fresh.doc, world }, slot: fresh.slot });
    else dispatch({ type: 'worldAttached', world });
    setWorldEpoch((n) => n + 1);
    setStatus(null);
  }, [platform, dispatch, lang, readSlot]);

  // Выбор мира на «Сундуках»: правки прежнего мира (рецепты, Пламя) в новый мир не переносятся — сначала спросить
  const [pendingWorld, setPendingWorld] = useState<string | null>(null);
  const pickWorld = (path: string) => {
    if (busyRef.current) return;
    const s = stateRef.current;
    if (s.doc && s.baseline && worldDirty(s.baseline, snapshotOf(s.doc))) setPendingWorld(path);
    else void attachWorld(path);
  };

  // Миры в папке сейва персонажа — для выбора мира на «Сундуках»
  const [worlds, setWorlds] = useState<string[]>([]);
  useEffect(() => {
    const p = state.slot?.path;
    let off = false;
    setWorlds([]);
    if (p && platform.listWorlds) platform.listWorlds(p).then((w) => { if (!off) setWorlds(w); }, () => {});
    return () => { off = true; };
  }, [platform, state.slot?.path, worldEpoch]);

  const openSlot = useCallback(async (slot: SaveSlot, discard = false) => {
    // «Открыть файл» с файлом мира при открытом персонаже: это мир для персонажа (сундуки, рецепты),
    // а не новый персонаж (issue #3, 12.12). Выбор запоминается для этого персонажа.
    if (isWorldPath(slot.path) && stateRef.current.doc) { await attachWorld(slot.path, discard); return; }
    try {
      dispatch({ type: 'loaded', ...(await readSlot(slot)) });
      setWorldEpoch((n) => n + 1);
      setError(null);
      setStatus(null);
    } catch (e) {
      if (stateRef.current.doc) setStatus({ kind: 'error', text: errorText(e, lang, 'open') });
      else setError(msgOf(e));
    }
  }, [readSlot, dispatch, lang, attachWorld]);

  // Открытый сейв запоминается: при следующем запуске откроется он
  useEffect(() => { if (state.slot?.path) saveLastSave(state.slot.path); }, [state.slot?.path]);

  // Первый сейв открывается сам (и снова — после «Закройте Enshrouded», если сейв не был открыт)
  useEffect(() => {
    if (state.doc) return;
    let off = false;
    (async () => {
      try {
        // открываем сейв прошлого запуска, если он есть и читается, иначе — первый, который прошёл проверку;
        // нечитаемые не выдаём за персонажа
        const slots = (await platform.listSaves()).filter((s) => !s.problem);
        const last = loadLastSave();
        // прочитанный не полностью берём, только если других нет: тогда человек видит пояснение, а не «сейвов нет»
        const slot = slots.find((s) => s.path === last) ?? slots.find((s) => !s.unread) ?? slots[0];
        if (!slot) {
          const running = await platform.gameRunning().catch(() => false);
          if (!off) setError(running ? 'game-running' : 'no-saves');
          return;
        }
        const r = await readSlot(slot);
        if (!off) { dispatch({ type: 'loaded', ...r }); setError(null); }
      } catch (e) {
        if (!off) setError(msgOf(e));
      }
    })();
    return () => { off = true; };
  // state.gameRunning: программа открыта при запущенной игре — после её закрытия пробуем снова (Shell не перемонтируется)
  }, [platform, readSlot, dispatch, state.gameRunning]); // eslint-disable-line react-hooks/exhaustive-deps

  // Игру закрыли при открытом сейве: игра могла его сохранить. Без правок — перечитываем слот,
  // с правками — предупреждаем (запись всё равно откажет: отпечаток файла не совпадёт).
  const prevRunning = useRef(state.gameRunning);
  useEffect(() => {
    const was = prevRunning.current;
    prevRunning.current = state.gameRunning;
    if (!was || state.gameRunning) return;
    const s = stateRef.current;
    if (!s.doc || !s.slot || busyRef.current) return;
    if (!s.dirty && !chestDirty(chestRef.current)) void openSlot(s.slot);
    else setStatus({ kind: 'error', text: t('save.staleAfterGame', lang) });
  }, [state.gameRunning]); // eslint-disable-line react-hooks/exhaustive-deps

  // Выход с несохранёнными правками
  useEffect(() => installCloseGuard(() => stateRef.current.dirty || chestDirty(chestRef.current), () => setCloseAsk(true)), []);

  // Ctrl+Z / Ctrl+Y (Ctrl+Shift+Z), кроме текстовых полей и открытых окон
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey || isTextTarget(e.target) || document.querySelector('[role="dialog"]')) return;
      const k = e.code === 'KeyZ' || e.key.toLowerCase() === 'z' ? 'z' : e.code === 'KeyY' || e.key.toLowerCase() === 'y' ? 'y' : null;
      if (!k) return;
      e.preventDefault();
      // на «Сундуках» отменяются правки сундуков (у них своя история), правки персонажа там не видны;
      // на карте — правки персонажа («Открыть всю карту»), даже если в редакторе открыты «Сундуки»
      if (modeRef.current === 'editor' && tabRef.current === 'world') { worldUndo.current?.(k === 'y' || e.shiftKey); return; }
      dispatch({ type: k === 'y' || e.shiftKey ? 'redo' : 'undo' });
    };
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  }, [dispatch]);

  // Подтверждение записи висит недолго
  useEffect(() => {
    if (status?.kind !== 'ok') return;
    const id = setTimeout(() => setStatus(null), 10000);
    return () => clearTimeout(id);
  }, [status]);

  const busyRef = useRef(false);
  busyRef.current = busy;

  const requestOpen = (slot: SaveSlot) => {
    if (busyRef.current) return; // во время записи слот не меняем
    if (anyDirty) setPendingSlot(slot);
    else void openSlot(slot);
  };

  const doSave = async () => {
    setSaveOpen(false);
    if (busyRef.current) return;
    // Пока было открыто окно подтверждения, могла запуститься игра или измениться правка — проверяем заново
    const now = stateRef.current;
    const chests = chestDirty(chestRef.current) ? chestRef.current : null;
    // проверка — по всем правкам вкладки (и недопустимому имени без других правок)
    const check = saveCheck(now, chestRef.current);
    if (!check.ok) {
      if (check.reason) setStatus({ kind: 'error', text: t('status.saveError', lang, { msg: t(check.reason, lang) }) });
      return;
    }
    const { doc, slot } = now;
    if (!doc || !slot) return;
    busyRef.current = true;
    setBusy(true);
    let write: RefusalWrite = 'character';
    try {
      // обе модели собираем до записи: если мир не собирается, не пишем ни один файл
      const knowledge = doc.world && now.baseline && worldKnowledgeDirty(now.baseline, snapshotOf(doc)) ? doc.world : null;
      const flameEdit = doc.world && now.baseline && doc.world.flame !== null && worldFlameDirty(now.baseline, snapshotOf(doc))
        ? [{ kind: 'flameLevel' as const, level: doc.world.flame }] : [];
      const worldModel = knowledge ? saveWorld(knowledge) : null;
      const model = saveCharacter(doc, cat);
      // отпечатки и сверку с диском делает платформа; мир меняли (рецепты мира, сундуки, имя) — персонаж и мир одной записью
      // «Открыть всю карту»: туман персонажа открывает ядро при записи (после бэкапа, как остальные правки)
      const revealFog = !!doc.fogOpen;
      const charWrite = { path: doc.path, expectSha: doc.sha256, model, revealFog };
      const world = (knowledge || chests || flameEdit.length) ? doc.world : null;
      if (world) write = 'character+world';
      // сундуки считаны с другого файла мира, чем документ, — запись откажет сама (отпечаток), но лучше сразу
      if (world && chests && (chests.path !== world.path || chests.sha !== world.sha256)) throw new Error('changed');
      const pair = world
        ? await (platform.world ?? tauriWorldApi).writeSlot(charWrite, { path: world.path, expectSha: world.sha256, model: worldModel, edits: [...(chests?.edits ?? []), ...flameEdit] })
        : null;
      const single = pair ? null : await platform.writeSave(doc.path, doc.sha256, model, { revealFog });
      const backup = pair ? pair.backup : single!.backup;
      const worldBackup = pair && pair.worldBackup ? pair.worldBackup : null;
      // записанные модели и отпечатки становятся исходными для следующей записи
      dispatch({
        type: 'saved', from: doc,
        result: {
          model: pair ? pair.model : single!.model, sha256: pair ? pair.sha256 : single!.sha256,
          world: world && pair ? { model: pair.worldModel, sha256: pair.worldSha256 } : undefined,
        },
      });
      if (chests) setWorldEpoch((n) => n + 1);
      setStatus({ kind: 'ok', text: !backup && worldBackup === null ? t('status.savedNoChange', lang)
        : !backup && worldBackup !== null ? t('status.savedWorldOnly', lang, { world: worldBackup })
        : worldBackup !== null
          ? t('status.savedWorld', lang, { path: backup, world: worldBackup })
          : t('status.saved', lang, { path: backup }) });
    } catch (e) {
      // отказ записи — окном (решение 27.12): строка внизу не показывается, подробности — по «Скопировать»
      const gameBuild = await platform.gameBuild().catch(() => null);
      setRefusal({ error: e, report: refusalReport(e, { app: version, gameBuild, madeFor: madeForText(), write }) });
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  };

  // Общая проверка «Сохранить»: правки сундуков тоже считаются правками; недопустимое имя мира — запись закрыта
  function saveCheck(st: EditorState, chests: ChestReport | null) {
    if (chests?.badName) return { ok: false, reason: 'save.reason.worldName' as const };
    const base = canSave({ ...st, dirty: st.dirty || chestDirty(chests) }, cat);
    return base.ok && writeBlock ? { ok: false, reason: writeBlock } : base;
  }
  const cs = saveCheck(state, chestEdits);
  const doc = state.doc;
  // Вкладка упала при отрисовке (например, после патча в данных игры нет нужного числа): сообщение вместо белого окна
  const tabFailed = <p className="app-banner" role="alert" data-testid="tab-failed">{t('app.tabFailed', lang)}</p>;
  return (
    <div className="app">
      <Header
        lang={lang} mode={mode} onMode={setMode} canSave={cs.ok} reason={cs.reason} busy={busy}
        hasDoc={!!doc} hasSlot={!!state.slot} onSave={() => setSaveOpen(true)} onBackups={() => setBackupsOpen(true)}
        editorLocked={state.gameRunning}
      />
      {mode === 'editor' && (
        <div className="app-tabs">
          <Tabs
            tabs={[
              { id: 'character', label: t('tab.character', lang) },
              { id: 'stats', label: statLabel(cat, 'attributeMenuHeader', lang) },
              { id: 'recipes', label: t('tab.recipes', lang) },
              { id: 'world', label: worldText(lang).tab },
            ]}
            active={tab} onChange={(id) => setTab(id as 'character' | 'stats' | 'recipes' | 'world')}
          />
        </div>
      )}
      <main className="app-main">
        {mode === 'home' && (
          <HomePage lang={lang} hide={homeHide} onHide={(v) => { setHomeHide(v); saveHomeAtStart(!v); }} />
        )}
        {/* трейнер не размонтируется при смене режима: иначе связь с игрой рвётся и включённое снимается */}
        {trainerSeen && (
          <div className="app-mode-page" hidden={mode !== 'trainer'}>
            <ErrorBoundary fallback={tabFailed}><TrainerPage platform={platform} cat={cat} lang={lang} onState={setTrainerState} /></ErrorBoundary>
          </div>
        )}
        {mapSeen && (
          <div className="app-mode-page" hidden={mode !== 'map'}>
            <ErrorBoundary fallback={tabFailed}>
              <MapPage platform={platform} state={state} lang={lang} active={mode === 'map'} worlds={worlds}
                onOpenFog={() => dispatch({ type: 'fogOpenAll' })}
                top={<SaveBlock platform={platform} state={state} lang={lang} busy={busy} noSaves={error === 'no-saves'} onPick={requestOpen} />} />
            </ErrorBoundary>
          </div>
        )}
        {/* редактор не размонтируется при переключении режима: дерево сохраняет масштаб и сдвиг */}
        <div className="app-mode-page" hidden={mode !== 'editor'}>
          {!doc && <div className="app-save-only"><SaveBlock platform={platform} state={state} lang={lang} busy={busy} noSaves={error === 'no-saves'} onPick={requestOpen} /></div>}
          {!doc && error && error !== 'no-saves' && (
            <p className="app-banner" role="alert">
              {error === 'game-running' ? t('slot.gameRunning', lang) : errorText(error, lang, 'open')}
            </p>
          )}
          {!doc && !error && <p>{t('app.loading', lang)}</p>}
          {doc?.readOnly && !doc.unreadCharacter && <p className="app-banner" role="alert">{t('app.readOnly', lang, { msg: doc.readOnly })}</p>}
          {doc && !doc.readOnly && doc.character._itemsLocked && (
            <p className="app-banner" role="alert">{t(doc.character._itemsUnread ? 'app.itemsUnread' : 'app.itemsLocked', lang, { file: doc.path })}</p>
          )}
          {doc?.unreadCharacter && tab !== 'character' && <p className="app-banner" role="alert">{t('app.unreadCharacter', lang, { file: doc.path })}</p>}
          {/* «Персонаж» не размонтируется при переключении: дерево сохраняет масштаб и сдвиг */}
          {doc?.unreadCharacter && tab === 'character' && (
            <div className="app-tab-page">
              <SaveBlock platform={platform} state={state} lang={lang} busy={busy} noSaves={error === 'no-saves'} onPick={requestOpen} />
              <p className="app-banner app-banner--unread" role="alert">{t('app.unreadCharacter', lang, { file: doc.path })}</p>
            </div>
          )}
          {doc && !doc.unreadCharacter && (
            <div className="app-tab-page" hidden={tab !== 'character'}>
              <ErrorBoundary key={doc.path} fallback={tabFailed}>
                <CharacterTab state={state} dispatch={dispatch} cat={cat} lang={lang} loadouts={platform.loadouts}
                  top={<SaveBlock platform={platform} state={state} lang={lang} busy={busy} noSaves={error === 'no-saves'} onPick={requestOpen} />} />
              </ErrorBoundary>
            </div>
          )}
          {doc && tab === 'stats' && <ErrorBoundary key={doc.path} fallback={tabFailed}><StatsTab state={state} cat={cat} lang={lang} /></ErrorBoundary>}
          {doc && tab === 'recipes' && <ErrorBoundary key={doc.path} fallback={tabFailed}><RecipesTab state={state} dispatch={dispatch} cat={cat} lang={lang} worldPath={doc.world?.path ?? (state.slot ? worldPathFor(state.slot.path) : null)} /></ErrorBoundary>}
          {doc && worldSeen && (
            <div className="app-tab-page" hidden={tab !== 'world'}>
              <ErrorBoundary key={doc.path} fallback={tabFailed}>
              <WorldTab worldPath={doc.world?.path ?? null} worlds={worlds} onPickWorld={pickWorld} cat={cat} lang={lang} busy={busy}
                reloadKey={`${worldEpoch}:${doc.world?.path ?? ''}:${doc.world?.sha256 ?? ''}`} onEdits={setChestEdits}
                blocked={!cs.ok && cs.reason && cs.reason !== 'save.reason.noChanges' ? t(cs.reason, lang) : null}
                level={doc.character.level} api={platform.world} source={state.slot?.source} undoRef={worldUndo} />
              </ErrorBoundary>
            </div>
          )}
        </div>
      </main>
      <StatusBar lang={lang} onLang={onLang} message={status} onDismiss={() => setStatus(null)}
        onAbout={() => setAboutOpen(true)} trainer={trainerState} />
      <AboutDialog open={aboutOpen} onClose={() => setAboutOpen(false)} platform={platform} lang={lang} />
      <SkippedNotice lang={lang} />
      <PairRestoreDialog platform={platform} lang={lang} onDone={(r) => {
        setStatus({ kind: r.ok ? 'ok' : 'error', text: r.text });
        // возвращённые файлы могли быть открыты — перечитываем слот (правок в нём при запуске ещё нет)
        const s = stateRef.current;
        if (r.ok && s.slot && !s.dirty && !chestDirty(chestRef.current)) void openSlot(s.slot);
      }} />
      <RefusalDialog error={refusal?.error ?? null} report={refusal?.report ?? ''} lang={lang} onClose={() => setRefusal(null)} />

      <SaveDialog open={saveOpen} state={state} cat={cat} lang={lang} extra={chestDirty(chestEdits) ? chestSaveLines(chestEdits!, lang) : []} onConfirm={() => void doSave()} onCancel={() => setSaveOpen(false)} />
      {state.slot && (
        <BackupsDialog
          open={backupsOpen} platform={platform} slot={state.slot} lang={lang} gameRunning={state.gameRunning} dirty={anyDirty}
          worldPath={doc?.world?.path ?? null} worlds={worlds}
          onClose={() => setBackupsOpen(false)}
          onRestored={(path) => {
            setBackupsOpen(false);
            // восстановлен открытый в программе файл — перечитываем; другой персонаж или мир (выбор в окне) — не трогаем
            if (state.slot && (path === state.slot.path || path === doc?.world?.path)) void openSlot(state.slot);
          }}
        />
      )}
      <ConfirmDialog
        open={!!pendingSlot || !!pendingWorld}
        title={t('unsaved.title', lang)}
        items={[t('unsaved.item', lang)]}
        confirmLabel={t('unsaved.discard', lang)}
        cancelLabel={t('unsaved.cancel', lang)}
        danger
        lang={lang}
        onCancel={() => { setPendingSlot(null); setPendingWorld(null); }}
        onConfirm={() => {
          const s = pendingSlot, w = pendingWorld;
          setPendingSlot(null);
          setPendingWorld(null);
          // правки отбрасываются: персонаж (и мир) перечитываются с диска
          if (s) void openSlot(s, true);
          else if (w) void attachWorld(w, true);
        }}
      />
      <ConfirmDialog
        open={closeAsk}
        title={t('unsaved.close.title', lang)}
        items={[t('unsaved.close.item', lang, { name: state.doc?.name ?? '' })]}
        confirmLabel={t('unsaved.close.confirm', lang)}
        cancelLabel={t('unsaved.cancel', lang)}
        danger
        lang={lang}
        onCancel={() => setCloseAsk(false)}
        onConfirm={() => { setCloseAsk(false); void closeWindowNow(); }}
      />
    </div>
  );
}
