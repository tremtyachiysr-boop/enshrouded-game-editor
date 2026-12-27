// Отказ записи сейва — окном (решение пользователя 27.12.2026). На экране — понятная фраза по коду отказа:
// причина и что сделать, если игрок может убрать её сам; иначе — общая фраза и подсказка «Скопировать».
// Технический текст (код, подробности после `|`, версии) на экран не идёт — только в буфер, на английском.
// Эталон перевода — английский; список фраз для утверждения — `разработка/v1.5.5/тексты-отказов.md`.
import type { Lang } from './langs';
import { extraText } from './locales';
import { errorCode, rawOf } from './errors';

type Phrases = Record<string, string>;

const RU: Phrases = {
  general: 'Программа остановила запись.',
  unchanged: 'Сейв не изменён.',
  report: 'Чтобы сообщить об этом, нажмите «Скопировать» и вставьте скопированный текст в своё сообщение.',
  'game-running': 'Игра запущена. Закройте Enshrouded и сохраните ещё раз.',
  'server-running': 'Запущен выделенный сервер Enshrouded. Закройте сервер и сохраните ещё раз.',
  'game-check-failed': 'Программа не смогла проверить, запущена ли игра. Сохраните ещё раз.',
  changed: 'Игра сохранила этот файл после того, как программа его открыла. Откройте сейв заново и повторите изменения.',
  'read-only': 'Файл сейва отмечен «только для чтения». Снимите эту отметку в свойствах файла и сохраните ещё раз.',
  'file-busy': 'Файл сейва занят другой программой. Закройте её и сохраните ещё раз.',
  'disk-full': 'На диске не хватает места. Освободите место и сохраните ещё раз.',
  'no-access': 'У программы нет доступа к файлу сейва. Проверьте, не закрывает ли защита Windows или антивирус папку сейвов для этой программы.',
  'backup-failed': 'Программа не смогла сделать бэкап, поэтому ничего не записала. Проверьте, что папка «Документы» доступна и на диске есть место.',
  'backup-no-access': 'У программы нет доступа к папке бэкапов, поэтому она ничего не записала. Проверьте, не закрывает ли защита Windows или антивирус папку «Документы» для этой программы.',
  'no-documents': 'Не найдена папка «Документы» для бэкапов, поэтому программа ничего не записала.',
  'pair-undone': 'Мир записать не удалось, поэтому персонаж возвращён как был.',
  'pair-broken': 'Мир записать не удалось, и персонажа не удалось вернуть к прежнему. Восстановите персонажа из бэкапа в окне «Бэкапы».',
  'chest-missing': 'Сундук не найден: мир изменился после открытия. Откройте мир заново.',
  'chest-changed': 'Сундук в мире изменился после открытия. Откройте мир заново.',
  'name-too-long': 'Слишком длинное название мира: допустимо около 30 латинских или 15 русских букв. Сократите название и сохраните ещё раз.',
  'name-invalid': 'Название мира не подходит: оно пустое, начинается или кончается пробелом либо содержит недопустимые знаки. Измените название и сохраните ещё раз.',
  'level-range': 'Уровень персонажа вне пределов, которые допускает игра. Измените уровень и сохраните ещё раз.',
  'skill-tree-invalid': 'Дерево навыков не сходится. Исправьте очки навыков и сохраните ещё раз.',
  'items-locked': 'В сейве есть предметы, которых программа не знает, поэтому предметы она не меняет.',
  'equipment-locked': 'Экипировку этого сейва программа не меняет.',
  'doc-read-only': 'Сейв открыт только для чтения: программа не меняет его, чтобы ничего не повредить.',
  'bad-paint': 'Такой краски нет среди красок игры, поэтому ничего не записано.',
  'no-catalog': 'Данные предметов игры ещё не загружены до конца. Дождитесь конца загрузки и сохраните ещё раз.',
};

const EN: Phrases = {
  general: 'The program stopped the write.',
  unchanged: 'The save was not changed.',
  report: 'To report this, press “Copy” and paste the copied text into your message.',
  'game-running': 'The game is running. Close Enshrouded and save again.',
  'server-running': 'The Enshrouded dedicated server is running. Close the server and save again.',
  'game-check-failed': 'The program could not check whether the game is running. Save again.',
  changed: 'The game saved this file after the program opened it. Open the save again and repeat your changes.',
  'read-only': 'The save file is marked read-only. Clear this mark in the file properties and save again.',
  'file-busy': 'The save file is in use by another program. Close that program and save again.',
  'disk-full': 'There is not enough free space on the disk. Free up some space and save again.',
  'no-access': 'The program has no access to the save file. Check that Windows security or your antivirus lets this program change files in the save folder.',
  'backup-failed': 'The program could not make a backup, so it wrote nothing. Check that your Documents folder is available and the disk has free space.',
  'backup-no-access': 'The program has no access to the backup folder, so it wrote nothing. Check that Windows security or your antivirus lets this program use the Documents folder.',
  'no-documents': 'The Documents folder for backups was not found, so the program wrote nothing.',
  'pair-undone': 'The world could not be written, so the character was put back as it was.',
  'pair-broken': 'The world could not be written, and the character could not be put back. Restore the character from a backup in “Backups”.',
  'chest-missing': 'A chest was not found: the world has changed since it was opened. Open the world again.',
  'chest-changed': 'A chest in the world has changed since it was opened. Open the world again.',
  'name-too-long': 'The world name is too long: about 30 Latin or 15 Russian letters at most. Shorten the name and save again.',
  'name-invalid': 'The world name is not valid: it is empty, starts or ends with a space, or has invalid characters. Change the name and save again.',
  'level-range': 'The character level is outside the range the game allows. Change the level and save again.',
  'skill-tree-invalid': 'The skill tree does not add up. Fix the skill points and save again.',
  'items-locked': 'The save has items the program does not know, so the program does not change items.',
  'equipment-locked': 'The program does not change the equipment of this save.',
  'doc-read-only': 'The save is open read-only: the program does not change it, so nothing gets damaged.',
  'bad-paint': 'There is no such dye among the game’s dyes, so nothing was written.',
  'no-catalog': 'The game’s item data has not finished loading. Wait until loading is finished and save again.',
};

/** Служебные ключи словаря — не коды отказа. */
const SERVICE = new Set(['general', 'unchanged', 'report']);
/** После фразы — «Сейв не изменён.» (у кодов, где запись не меняла файлы и фраза этого не говорит сама). */
const UNCHANGED = new Set([
  'game-running', 'server-running', 'game-check-failed', 'no-catalog', 'changed', 'read-only', 'file-busy', 'disk-full', 'no-access',
  'backup-failed', 'backup-no-access', 'no-documents', 'pair-undone', 'chest-missing', 'chest-changed',
  'name-too-long', 'name-invalid', 'level-range', 'skill-tree-invalid', 'items-locked', 'equipment-locked',
]);
/** Причину игрок сам не уберёт — подсказка «Скопировать» и прислать текст. */
const REPORT = new Set(['no-documents', 'pair-undone', 'pair-broken', 'bad-paint']);

/** Коды отказа со своей фразой (остальные — общая фраза). */
export const REFUSAL_CODES = Object.keys(EN).filter((k) => !SERVICE.has(k));

const phrase = (key: string, lang: Lang): string =>
  (lang === 'ru' ? RU[key]! : extraText(lang, `r:${key}`) ?? EN[key]!);

/** Абзацы окна отказа на языке интерфейса: причина, «Сейв не изменён.», подсказка «Скопировать». */
export function refusalLines(e: unknown, lang: Lang): string[] {
  const found = errorCode(e);
  // Тот же код `game-running`, но запущен выделенный сервер (имя процесса — в подробностях): своя фраза.
  const code = found === 'game-running' && /enshrouded_server/i.test(rawOf(e)) ? 'server-running' : found;
  const own = code !== null && code in EN && !SERVICE.has(code);
  if (!own) {
    const raw = rawOf(e);
    console.warn('[отказ записи]', raw);
    return [`${phrase('general', lang)} ${phrase('unchanged', lang)}`, phrase('report', lang)];
  }
  const first = UNCHANGED.has(code) ? `${phrase(code, lang)} ${phrase('unchanged', lang)}` : phrase(code, lang);
  return REPORT.has(code) ? [first, phrase('report', lang)] : [first];
}

/** Что сохранялось: от этого зависит, какой файл мог отказать. */
export type RefusalWrite = 'character' | 'character+world';

/** Служебный текст для буфера: английский, не переводится. */
export function refusalReport(e: unknown, info: { app: string; gameBuild: number | null; madeFor: string; write: RefusalWrite; at?: Date }): string {
  const raw = rawOf(e);
  const bar = raw.indexOf('|');
  const code = errorCode(e);
  const lines = [
    `Enshrouded Game Editor ${info.app}`,
    `Game build (Steam): ${info.gameBuild ?? 'unknown'}`,
    `Made for: ${info.madeFor}`,
    `Write: ${info.write === 'character' ? 'character' : 'character + world'}`,
    `Code: ${code ?? 'none'}`,
    `Details: ${code === null ? raw : bar >= 0 ? raw.slice(bar + 1) : '-'}`,
    `Time: ${(info.at ?? new Date()).toISOString()}`,
  ];
  return lines.join('\n');
}

/** Пары ru/en фраз отказа — для проверок и выгрузки на перевод (ключи `r:`). */
export const refusalBase = { ru: RU, en: EN };
