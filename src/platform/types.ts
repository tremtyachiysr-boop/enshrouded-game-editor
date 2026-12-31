// Контракт платформы: в приложении его реализует Tauri, в браузере — предпросмотр.
import type { SaveModel } from '../core/save/model.gen';
import type { LoadoutSet } from '../core/rules/skill-loadout';
import type { WorldApi } from '../ui/world/world-api';

export type SaveSlot = {
  path: string;
  source: 'steam' | 'local' | 'manual';
  slot: number;
  name: string;
  level: number;
  modified: number;
  /** Проверка при чтении списка: сейв не открылся (битый, не сейв Enshrouded, пишется игрой) — причина; иначе нет поля. */
  problem?: string;
  /** Сейв открывается, но персонаж прочитан не полностью: в списке слот показывается с пометкой. */
  unread?: boolean;
};

/** Бэкап файла сейва: `editor` — программы, `game` — собственный бэкап игры (`<файл>.backup-N`, `slot` = N). */
export type BackupInfo = { path: string; created: number; size: number; source: 'editor' | 'game'; slot?: number | null };

/** «Онлайн» на карте: состояние чтения запущенной игры (только чтение). Названия — как в Rust (`live/service.rs`). */
export type LiveGame =
  | 'off' | 'connecting' | 'absent' | 'unknown-build' | 'no-access' | 'searching' | 'in-menu' | 'ready' | 'no-position' | 'error';
export type LiveProblem =
  | 'several-processes' | 'check-failed' | 'not-verified' | 'scan-too-large' | 'scan-failed' | 'several-worlds' | 'internal';
export type LiveStatus = {
  game: LiveGame;
  build: number | null;
  /** Код игры в памяти отличается от файла — только предупреждение. */
  foreignPatches: boolean | null;
  problem: LiveProblem | null;
  /** Новая версия игры: программа подстроилась сама. */
  adapted?: boolean;
};
/** Позиция игрока: метры мира (+x — восток, +z — север); yaw — радианы, 0 — север, по часовой. */
export type LivePlayer = { x: number; y: number; z: number; yaw: number; t: number };
export type LiveAttrId = 'health' | 'mana' | 'stamina' | 'oxygen' | 'fogResistance' | 'bodyHeat';
/** Чтение одного показателя в одном мире (только чтение, сырые int32). */
export type LiveAttrRead =
  | { state: 'absent' }
  | { state: 'bad' }
  | { state: 'ok'; rootId: number; storageOffset: number; flags: number; storageCount: number; active: boolean; slots: number[] };
export type LiveAttr = {
  id: LiveAttrId;
  /** Подписи слотов, напр. Health, Health_Min, ..., Health_Max. */
  slots: string[];
  /** Индекс слота «текущее» (гипотеза). */
  current: number;
  /** Индекс слота «максимум» (гипотеза). */
  max: number;
  server: LiveAttrRead;
  /** То же в клиентском мире; null — не прочиталось. */
  client: LiveAttrRead | null;
};
/** Живые показатели своего игрока. no-server: чужая игра, своей серверной копии нет; unreadable: игрок не найден или не сходится. */
export type LiveAttributes = {
  state: 'ok' | 'no-server' | 'unreadable';
  /** Чтение проверено в игре; false — показывать «не сверено с игрой». */
  verified: boolean;
  attrs: LiveAttr[];
  /** Поля NetworkPlayerAttributes (u16) серверного мира. */
  networkServer: Record<string, number> | null;
  networkClient: Record<string, number> | null;
  t: number;
};
/** Состояние записи трейнера (`trainer://state`, Rust `trainer/control.rs`). */
export type TrainerState = {
  /** Пользователь включил запись. */
  armed: boolean;
  /** Игра открыта на запись, функции работают. */
  writing: boolean;
  /** Папка бэкапа сейвов этого сеанса. */
  backup: string | null;
  /** Включённые функции «держать значение» (id показателей). */
  holds: string[];
  /** Почему запись сейчас не идёт. */
  reasons: string[];
  /** Включённые, но ещё не проверенные в игре функции (только сборка разработчика). */
  unverified: string[];
  /** Новая версия игры: функции, которые на ней недоступны. */
  unavailable?: string[];
  /** Последнее автоотключение и причина. */
  notice: string | null;
  /** Принятый ввод функций с числом (в единицах игры: доля, множитель, очки). */
  values?: Record<string, number>;
  /** Сколько запросов телепорта обработано (растёт на каждом). */
  tpSeq?: number;
  /** Итог последнего телепорта: null — перенесли, текст — почему нет. */
  tpError?: string | null;
  /** Пользователь согласился работать при чужих изменениях игры (до перезапуска игры). */
  risk?: boolean;
  /** Телепорт с «Карты» разрешён без трейнера (первый телепорт сделал копию сейвов). */
  teleportArmed?: boolean;
};
export type LiveHandlers = {
  status: (s: LiveStatus) => void;
  player: (p: LivePlayer) => void;
  attributes?: (a: LiveAttributes) => void;
  trainer?: (s: TrainerState) => void;
  /** Игра закрыта (процесса нет ≈3 с подряд): запись трейнера уже выключена службой; «Онлайн» выключает интерфейс. */
  exit?: (e: GameExit) => void;
};
/** Событие `live://game-exit`. */
export type GameExit = {
  /** Запись трейнера была включена — теперь выключена. */
  trainer: boolean;
  /** Чтение игры было включено (служба продолжает ждать игру). */
  online: boolean;
};
/** Команды записи трейнера. Нет — запись в эту сборку не встроена. */
export interface TrainerControl {
  /** Прислать текущее состояние заново (окно подписалось позже, трейнер уже включён). */
  refresh?(): Promise<void>;
  /** Включить/выключить запись; перед первым включением — бэкап сейвов.
   * `risk` — согласие включить при чужих изменениях игры (до перезапуска игры). */
  arm(on: boolean, risk?: boolean): Promise<{ backup: string | null }>;
  /** Включить/выключить «держать значение» для показателя. */
  hold(id: string, on: boolean, value?: number): Promise<void>;
  /** Разовая запись («Добавить опыт») с числом. */
  once(id: string, value: number): Promise<void>;
  /** Можно ли телепортироваться в точку карты (x, z — метры): на суше ли она. Нет — телепорта в сборке нет.
   * `y` — точная высота точки приземления (не ниже земли по карте больше чем на 5 м, не выше больше чем на 300 м). */
  canTeleport?(x: number, z: number, y?: number): Promise<boolean>;
  /** Телепорт своего персонажа в точку карты (x, z — метры), без трейнера: первый за сеанс делает копию сейвов.
   * Итог — в состоянии трейнера (`tpSeq`, `tpError`). `risk` — игра изменена модом, телепорт на свой риск.
   * `y` — точная высота точки приземления (быстрое перемещение); без неё — земля по карте + 1,5 м. */
  teleport?(x: number, z: number, y?: number, risk?: boolean): Promise<void>;
}

export interface LivePlatform {
  /** Игры нет, позиция выдуманная (предпросмотр в браузере). */
  simulated?: boolean;
  status(): Promise<LiveStatus>;
  /** attributes: true — ещё и показатели игрока (для «Трейнера»); без него — только позиция. */
  start(opts?: { attributes?: boolean }): Promise<void>;
  stop(): Promise<void>;
  /** Подписаться на события; возвращает отписку. */
  subscribe(handlers: LiveHandlers): Promise<() => void>;
  /** Запись в игру (трейнер). */
  trainer?: TrainerControl;
}

/** Результат открытия файла сейва: отпечаток, модель и запрошенные тела блоков. */
export type OpenedSave = {
  /** SHA-256 файла на момент открытия: запись сверяет, что файл с тех пор не менялся. */
  sha256: string;
  /** Модель файла; null — если её не просили (`model: false`). */
  model: SaveModel | null;
  /** Распакованные тела запрошенных блоков (блока нет — нет ключа). */
  payloads: Record<string, Uint8Array>;
  /** Блоки, которые не разобраны, и причина: пары [имя блока, причина]. */
  problems: [string, string][];
};

/** Что записать в файл: путь, отпечаток при открытии и новая модель. */
/** Прерванная парная запись (метка осталась): файлы и бэкапы перед той записью. changedAfter — файлы потом ещё менялись. */
export type PendingPair = { marker: string; files: { path: string; backup: string }[]; changedAfter: boolean };
export interface PairsApi {
  pending(): Promise<PendingPair[]>;
  /** Вернуть оба файла из бэкапов той записи (игра должна быть закрыта). */
  restore(marker: string): Promise<void>;
  /** Не возвращать: убрать метку, файлы не трогаются. */
  dismiss(marker: string): Promise<void>;
}

/** revealFog — открыть туман войны персонажа целиком («Открыть всю карту»), только у файла персонажа. */
export type SaveWrite = { path: string; expectSha: string; model: SaveModel; revealFog?: boolean };

/** Наборы навыков: общая библиотека программы и файл обмена. Окна выбора файла открывает приложение. */
export interface LoadoutsApi {
  /** Библиотека; repaired — прежний файл не открылся, его отложили и список начат заново. */
  load(): Promise<{ sets: LoadoutSet[]; repaired: boolean }>;
  save(sets: LoadoutSet[]): Promise<void>;
  /** «Открыть из файла»: null — окно закрыли без выбора. Ошибки — кодами `loadout-*`. */
  importFile(): Promise<LoadoutSet | null>;
  /** «Сохранить в файл»: false — окно закрыли без выбора. */
  exportFile(set: LoadoutSet): Promise<boolean>;
}

/** Поддержка установленной версии игры (файлы поддержки, src-tauri/src/support.rs). */
export type SupportStatus = {
  /** full — трейнер проверен; file — проверен файлом поддержки; partial — часть функций выключена; none — трейнер не работает; no-game — игра не найдена. */
  level: 'full' | 'file' | 'partial' | 'none' | 'no-game';
  serial: number | null;
  issued: string | null;
  saveVerified: boolean;
  off: string[];
  messageRu: string | null;
  messageEn: string | null;
  rejected: [string, string][];
};

export interface SupportApi {
  status(): Promise<SupportStatus>;
  /** Выбрать файл и добавить; null — выбор отменён. Не подошёл — ошибка. */
  add(): Promise<SupportStatus | null>;
}

/** Миникарта поверх окон (окно и сочетания — в Rust). */
export type MinimapKeysCheck = { toggle: 'bad' | 'busy' | null };
export type MinimapWindowState = { shown: boolean };
/** Что окно программы шлёт окну миникарты: вид и метки (номер точки карты и её состояние). */
export type MinimapFeed = {
  view: { transparency: number; scale: number; size: number; borders: boolean };
  /** Видимые на большой карте метки со значком: номера точек `mapData.points`. */
  points: number[];
  /** Состояния тех же точек одной строкой: d — пройдено, f — найдено, h — не найдено. */
  states: string;
  /** Свои алтари Пламени; null — не показываем. */
  altars: { x: number; z: number }[] | null;
};
export interface MinimapApi {
  /** Сочетание, размер и место окна. */
  config(cfg: { toggle: string; size: number; corner: string; dx: number; dy: number }): Promise<MinimapKeysCheck>;
  /** «Онлайн» на карте включён / выключен. */
  online(on: boolean): Promise<MinimapKeysCheck>;
  /** Отправить окну миникарты вид и метки. */
  send(feed: MinimapFeed): Promise<void>;
  /** Окно миникарты загрузилось (ждёт вид и метки); показали / спрятали. */
  subscribe(h: { ready(): void; state(st: MinimapWindowState): void }): Promise<() => void>;
}

export interface Platform {
  live: LivePlatform;
  /** Миникарта; нет поля — в этой сборке её нет (предпросмотр). */
  minimap?: MinimapApi;
  listSaves(): Promise<SaveSlot[]>;
  /** Открыть файл сейва. Байты файла в интерфейс не попадают (в приложении файл читает Rust). */
  openSave(path: string, opts?: { payloads?: string[]; model?: boolean }): Promise<OpenedSave>;
  /** Имя персонажа и его уровень — без полного разбора для интерфейса. */
  saveSummary(path: string): Promise<{ name: string; level: number; unread?: boolean }>;
  gameRunning(): Promise<boolean>;
  /**
   * Та же проверка, что делает запись перед записью: игра закрыта, а если пишется мир — и выделенный сервер.
   * Отказ — ошибка `game-running|<процесс>` или `game-check-failed|…`. Нет у платформы — проверки нет (тесты).
   */
  saveCheck?(world: boolean): Promise<void>;
  /** Сборка установленной игры (buildid из манифеста Steam); null — не найдена или недоступно (предпросмотр). */
  gameBuild(): Promise<number | null>;
  /**
   * Записать модель в файл. Сверку с диском и сборку делает платформа; backup — путь резервной копии,
   * пустая строка — файл не изменился (правок не было), запись не делалась. sha256 — отпечаток файла после записи, model — разбор записанного файла (исходная модель для следующей записи).
   */
  writeSave(path: string, expectSha: string, model: SaveModel, opts?: { revealFog?: boolean }): Promise<{ backup: string; sha256: string; model: SaveModel }>;
  /** Персонаж и мир слота одной записью: оба отпечатка сверяются до записи; не вышло — ни один файл не меняется. */
  writeSavePair(character: SaveWrite, world: SaveWrite): Promise<{ backup: string; worldBackup: string; sha256: string; worldSha256: string; model: SaveModel; worldModel: SaveModel }>;
  /** Н4: прерванные парные записи «персонаж + мир»; нет поля — в этой сборке их нет (предпросмотр). */
  pairs?: PairsApi;
  /** Сундуки и имя мира (вкладка «Мир»); нет поля — команды приложения (world_chests / world_write). */
  world?: WorldApi;
  /** Файлы поддержки версии игры; нет поля — в этой сборке их нет (предпросмотр). */
  support?: SupportApi;
  /** Наборы навыков; нет поля — в этой сборке их нет. */
  loadouts?: LoadoutsApi;
  listBackups(path: string): Promise<BackupInfo[]>;
  restoreBackup(backup: string, target: string): Promise<void>;
  openFolder(path: string): Promise<void>;
  /** Открыть страницу донатов (Ko-fi) в браузере. */
  openDonate(): Promise<void>;
  pickFile(): Promise<string | null>;
  /** Файлы миров (worldN.ksd) в папке сейва персонажа, по номеру; нет поля — только мир с тем же номером. */
  listWorlds?(characterPath: string): Promise<string[]>;
}
