// Понятные тексты ошибок (ru/en). Ядро и команды Tauri отдают не фразы, а стабильные коды вида
// `код` или `код|подробности`; здесь код переводится на язык интерфейса. Подробности и неизвестные
// ошибки в интерфейс не попадают — только в консоль для отладки.
import type { Lang } from './langs';
import { extraText } from './locales';

/** Где случилась ошибка: от этого зависит общий текст для неизвестной ошибки. */
export type ErrorContext = 'open' | 'save' | 'world' | 'worldSave' | 'backups' | 'restore' | 'map' | 'folder' | 'loadout';

const RU: Record<string, string> = {
  'game-running': 'Игра запущена. Закройте Enshrouded и повторите.',
  changed: 'Файл сейва изменился после открытия: игра успела его сохранить. Откройте слот заново. Ничего не записано.',
  'not-ksd': 'Это не файл сейва игры.',
  'not-world': 'Это не файл мира.',
  'same-file': 'Файлы персонажа и мира совпали. Сейв не изменён.',
  unreadable: 'Не удалось прочитать сейв. Возможно, он от другой версии игры.',
  'no-character': 'В этом файле нет персонажа.',
  'build-failed': 'Не получилось безопасно собрать новый сейв. Сейв не изменён.',
  'verify-failed': 'Проверка перед записью не прошла. Сейв не изменён.',
  'fog-failed': 'Не удалось открыть карту в этом сейве. Сейв не изменён.',
  'pair-mark-bad': 'Бэкап той записи не найден или изменился. Файлы не изменены.',
  'pair-mark-foreign': 'Бэкап той записи не найден или изменился. Файлы не изменены.',
  'write-failed': 'Не удалось записать файл. Сейв не изменён.',
  'backup-failed': 'Не удалось сделать бэкап, поэтому ничего не записано. Сейв не изменён. Проверьте, что папка «Документы» доступна и на диске есть место.',
  'backup-no-access': 'Нет доступа к папке бэкапов, поэтому ничего не записано. Сейв не изменён. Проверьте, не закрывает ли защита Windows или антивирус папку «Документы» для этой программы.',
  'disk-full': 'Не хватает места на диске. Сейв не изменён.',
  'no-access': 'Нет доступа к файлу. Сейв не изменён.',
  'file-busy': 'Файл занят другой программой. Закройте её и повторите. Сейв не изменён.',
  'read-failed': 'Не удалось прочитать файл сейва.',
  'no-documents': 'Не найдена папка для бэкапов. Сейв не изменён.',
  'bad-path': 'Неверный путь к сейву.',
  'pair-undone': 'Мир записать не удалось, персонаж возвращён как был. Ничего не изменилось.',
  'pair-broken': 'Мир записать не удалось, и персонаж не вернулся к прежнему. Восстановите его из бэкапа («Бэкапы»).',
  'restore-no-target': 'Нет файла сейва, на место которого можно восстановить бэкап.',
  'restore-foreign': 'Этот бэкап не подходит к этому сейву.',
  'backup-corrupt': 'Бэкап повреждён. Сейв не изменён.',
  'folder-not-allowed': 'Открыть можно только папки сейвов и бэкапов.',
  'open-failed': 'Не удалось открыть папку.',
  'name-too-long': 'Слишком длинное название мира: допустимо около 30 латинских или 15 русских букв.',
  'name-invalid': 'Название мира не подходит: оно пустое, начинается или кончается пробелом либо содержит недопустимые знаки.',
  'chest-missing': 'Сундук не найден: мир изменился. Откройте мир заново. Мир не изменён.',
  'chest-changed': 'Сундук в мире изменился. Откройте мир заново. Мир не изменён.',
  'chest-readonly': 'Этот сундук программа не меняет, чтобы не повредить мир.',
  'edit-invalid': 'Это значение нельзя записать. Мир не изменён.',
  'world-unreadable': 'Сундуки мира не прочитаны. Возможно, мир от другой версии игры.',
  'doc-read-only': 'Сейв открыт только для чтения: программа не меняет его, чтобы ничего не повредить.',
  'level-range': 'Уровень вне допустимых пределов. Сейв не изменён.',
  'skill-tree-invalid': 'Дерево навыков не сходится: сначала исправьте очки навыков. Сейв не изменён.',
  'items-locked': 'Предметы, которых программа не знает, менять нельзя. Сейв не изменён.',
  'bad-paint': 'Такой краски нет среди красок игры, поэтому ничего не записано.',
  'read-only': 'Файл сейва отмечен «только для чтения». Снимите эту отметку в свойствах файла и повторите. Сейв не изменён.',
  'game-check-failed': 'Не удалось проверить, запущена ли игра, поэтому ничего не записано. Повторите.',
  'equipment-locked': 'Экипировку этого сейва менять нельзя. Сейв не изменён.',
  'loadout-corrupt': 'Файл повреждён, открыть не получилось.',
  'loadout-no-fit': 'Набор не подходит к дереву этого персонажа.',
  'loadout-bad': 'Файл повреждён, открыть не получилось.',
  'loadout-not-set': 'Это не файл набора навыков.',
  'loadout-newer': 'Этот файл сделан в более новой версии программы. Обновите программу.',
  'loadout-too-large': 'Файл слишком большой для набора навыков.',
  'loadout-empty': 'Ни одного навыка из этого файла нет в вашей версии игры.',
  'loadout-write-failed': 'Не удалось сохранить файл. Выберите другую папку.',
  'loadout-save-folder': 'Сюда сохранять нельзя: это папка с сохранениями игры.',
  'loadouts-save-failed': 'Не удалось сохранить список наборов. Попробуйте ещё раз.',
};

const EN: Record<string, string> = {
  'game-running': 'The game is running. Close Enshrouded and try again.',
  changed: 'The save file changed after it was opened: the game saved it. Open the slot again. Nothing was written.',
  'not-ksd': 'This is not a game save file.',
  'not-world': 'This is not a world file.',
  'same-file': 'The character and world files are the same. The save was not changed.',
  unreadable: 'Could not read the save. It may be from another version of the game.',
  'no-character': 'There is no character in this file.',
  'build-failed': 'Could not safely build the new save. The save was not changed.',
  'verify-failed': 'The check before writing did not pass. The save was not changed.',
  'fog-failed': 'Could not reveal the map in this save. The save was not changed.',
  'pair-mark-bad': 'The backup from that save was not found or has changed. The files were not changed.',
  'pair-mark-foreign': 'The backup from that save was not found or has changed. The files were not changed.',
  'write-failed': 'Could not write the file. The save was not changed.',
  'backup-failed': 'Could not make a backup, so nothing was written. The save was not changed. Check that your Documents folder is available and the disk has free space.',
  'backup-no-access': 'No access to the backup folder, so nothing was written. The save was not changed. Check that Windows security or your antivirus lets this program use the Documents folder.',
  'disk-full': 'Not enough disk space. The save was not changed.',
  'no-access': 'No access to the file. The save was not changed.',
  'file-busy': 'The file is in use by another program. Close it and try again. The save was not changed.',
  'read-failed': 'Could not read the save file.',
  'no-documents': 'No folder for backups was found. The save was not changed.',
  'bad-path': 'The path to the save is not valid.',
  'pair-undone': 'Could not write the world; the character was put back as it was. Nothing changed.',
  'pair-broken': 'Could not write the world, and the character was not put back. Restore it from a backup (“Backups”).',
  'restore-no-target': 'There is no save file to restore the backup onto.',
  'restore-foreign': 'This backup does not belong to this save.',
  'backup-corrupt': 'The backup is damaged. The save was not changed.',
  'folder-not-allowed': 'Only save and backup folders can be opened.',
  'open-failed': 'Could not open the folder.',
  'name-too-long': 'The world name is too long: about 30 Latin or 15 Russian letters at most.',
  'name-invalid': 'The world name is not valid: it is empty, starts or ends with a space, or has invalid characters.',
  'chest-missing': 'The chest was not found: the world has changed. Open the world again. The world was not changed.',
  'chest-changed': 'The chest in the world has changed. Open the world again. The world was not changed.',
  'chest-readonly': 'The program does not change this chest, so the world stays safe.',
  'edit-invalid': 'This value cannot be written. The world was not changed.',
  'world-unreadable': 'The world chests could not be read. The world may be from another version of the game.',
  'doc-read-only': 'The save is open read-only: the program does not change it, so nothing gets damaged.',
  'level-range': 'The level is out of range. The save was not changed.',
  'skill-tree-invalid': 'The skill tree does not add up: fix the skill points first. The save was not changed.',
  'items-locked': 'Items the program does not know cannot be changed. The save was not changed.',
  'bad-paint': 'There is no such dye among the game’s dyes, so nothing was written.',
  'read-only': 'The save file is marked read-only. Clear this mark in the file properties and try again. The save was not changed.',
  'game-check-failed': 'Could not check whether the game is running, so nothing was written. Try again.',
  'equipment-locked': 'The equipment of this save cannot be changed. The save was not changed.',
  'loadout-corrupt': 'The file is damaged and could not be opened.',
  'loadout-no-fit': 'This set does not fit this character’s skill tree.',
  'loadout-bad': 'The file is damaged and could not be opened.',
  'loadout-not-set': 'This is not a skill set file.',
  'loadout-newer': 'This file was made in a newer version of the program. Please update.',
  'loadout-too-large': 'The file is too large to be a skill set.',
  'loadout-empty': 'None of the skills in this file exist in your game version.',
  'loadout-write-failed': 'Could not save the file. Choose another folder.',
  'loadout-save-folder': 'You cannot save here: this is the game\'s save folder.',
  'loadouts-save-failed': 'Could not save the list of sets. Please try again.',
};

/** Общий текст для ошибки без известного кода. */
const FALLBACK: Record<'ru' | 'en', Record<ErrorContext, string>> = {
  ru: {
    open: 'Не удалось прочитать сейв. Возможно, он от другой версии игры.',
    save: 'Не получилось. Сейв не изменён.',
    world: 'Не удалось прочитать мир.',
    worldSave: 'Не получилось. Мир не изменён.',
    backups: 'Не удалось прочитать бэкапы.',
    restore: 'Не получилось восстановить. Сейв не изменён.',
    map: 'Не получилось. Попробуйте ещё раз.',
    folder: 'Не удалось открыть папку.',
    loadout: 'Не получилось. Попробуйте ещё раз.',
  },
  en: {
    open: 'Could not read the save. It may be from another version of the game.',
    save: 'Something went wrong. The save was not changed.',
    world: 'Could not read the world.',
    worldSave: 'Something went wrong. The world was not changed.',
    backups: 'Could not read the backups.',
    restore: 'Could not restore. The save was not changed.',
    map: 'Something went wrong. Please try again.',
    folder: 'Could not open the folder.',
    loadout: 'Something went wrong. Please try again.',
  },
};

/** Причина «только чтение» у сундука — простыми словами (код приходит из ядра). */
const CHEST_RU: Record<string, string> = {
  'chest-overlap': 'Программа не уверена, как устроен этот сундук, поэтому не меняет его, чтобы не повредить мир.',
  'chest-odd': 'Этот сундук устроен необычно, поэтому программа не меняет его, чтобы не повредить мир.',
  'chest-big-stack': 'В сундуке стопка больше обычной, поэтому программа не меняет его, чтобы не повредить мир.',
};
const CHEST_EN: Record<string, string> = {
  'chest-overlap': 'The program is not sure how this chest is laid out, so it does not change it, to keep the world safe.',
  'chest-odd': 'This chest is unusual, so the program does not change it, to keep the world safe.',
  'chest-big-stack': 'This chest holds a larger stack than usual, so the program does not change it, to keep the world safe.',
};

/** Сырые тексты, уже выведенные в консоль: при перерисовке не повторяем. */
const warned = new Set<string>();

const CODE = /^([a-z][a-z-]*)(?:\||$)/;

/** Текст известного кода на языке интерфейса; нет перевода — английский. */
const known1 = (code: string, lang: Lang): string | undefined =>
  (lang === 'ru' ? RU[code] : EN[code] && (extraText(lang, `e:${code}`) ?? EN[code]));

/** Исходный текст ошибки (для консоли). */
export const rawOf = (e: unknown): string => (e instanceof Error ? e.message : String(e));

/** Код ошибки (`код` или `код|подробности`); если текст не в таком виде — null. */
export function errorCode(e: unknown): string | null {
  const m = CODE.exec(rawOf(e));
  return m ? m[1] : null;
}

/** Понятный текст ошибки на языке интерфейса; неизвестная ошибка — общий текст места, исходный — в консоль. */
export function errorText(e: unknown, lang: Lang, ctx: ErrorContext): string {
  const code = errorCode(e);
  const known = code ? known1(code, lang) : undefined;
  if (known) return known;
  const raw = rawOf(e);
  if (!warned.has(raw)) { warned.add(raw); console.warn('[ошибка]', raw); }
  return lang === 'ru' ? FALLBACK.ru[ctx] : extraText(lang, `ef:${ctx}`) ?? FALLBACK.en[ctx];
}

/** Причина «только чтение» у сундука (код из ядра); неизвестный код — общее пояснение. */
export function chestReadOnlyText(reason: string, lang: Lang): string {
  const code = CODE.exec(reason)?.[1] ?? '';
  const own = lang === 'ru' ? CHEST_RU[code] : CHEST_EN[code] && (extraText(lang, `ec:${code}`) ?? CHEST_EN[code]);
  return own ?? known1('chest-readonly', lang)!;
}

/** Для проверок: все известные коды. */
export const ERROR_CODES = Object.keys(RU);
export const errorTexts = (lang: Lang): Record<string, string> =>
  (lang === 'ru' ? RU : Object.fromEntries(Object.keys(EN).map((c) => [c, known1(c, lang)!])));
/** Пары ru/en всех текстов ошибок — для проверок и выгрузки на перевод. */
export const errorBase = { ru: { e: RU, ec: CHEST_RU, ef: FALLBACK.ru }, en: { e: EN, ec: CHEST_EN, ef: FALLBACK.en } };
