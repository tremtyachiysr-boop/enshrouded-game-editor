// Тексты окна «Наборы навыков» (ru/en). Свой словарь рядом с окном; тексты ошибок — в src/i18n/errors.ts.
import type { Lang } from '../../i18n';
import { overlay } from '../../i18n/locales';

const RU = {
  title: 'Наборы навыков',
  button: 'Наборы навыков',
  save: 'Сохранить дерево как набор',
  load: 'Загрузить набор',
  manage: 'Переименовать или удалить',
  toFile: 'Сохранить в файл',
  fromFile: 'Открыть из файла',
  nameLabel: 'Название набора',
  saveConfirm: 'Сохранить',
  loadRow: 'Загрузить',
  rename: 'Переименовать',
  remove: 'Удалить',
  cancel: 'Отмена',
  close: 'Закрыть',
  ok: 'ОК',
  empty: 'Наборов пока нет. Соберите дерево и сохраните его как набор.',
  pick: 'Выберите набор.',
  pickFile: 'Выберите набор, который нужно сохранить в файл.',
  points: 'Очков: {n}',
  noSkills: 'В дереве нет купленных навыков: сохранять нечего.',
  loadTitle: 'Загрузить набор «{name}»?',
  loadInfo: 'Дерево персонажа будет заменено. Вернуть можно кнопкой «Отмена действия».',
  need: 'Нужно очков: {need} · Есть: {have}',
  groups: 'Сила {a} · Интеллект {b} · Ловкость {c} · Общие {d}',
  short: 'Не хватает очков: {n}. Сохранить в игру получится, когда добавите очки или снимете лишние навыки.',
  skipped: 'Пропущено навыков: {n} — их нет в этой версии игры.',
  lowered: 'У {n} навыков уровень снижен до наибольшего возможного.',
  detached: 'Навыков снято из-за обрыва связи с началом дерева: {n}.',
  deleteTitle: 'Удалить набор «{name}»?',
  deleteInfo: 'Удалить набор «{name}»? Вернуть его будет нельзя.',
  delete: 'Удалить',
  renameTitle: 'Переименовать набор «{name}»',
  exists: 'Набор с таким названием уже есть. Заменить?',
  existsImport: 'Набор с таким названием уже есть. Заменить его или сохранить новый под другим названием?',
  newName: 'Новое название',
  nameTaken: 'Такое название уже есть.',
  replace: 'Заменить',
  added: 'Набор «{name}» добавлен.',
  savedSet: 'Набор «{name}» сохранён.',
  fileSaved: 'Набор «{name}» сохранён в файл.',
  repaired: 'Список наборов не открылся. Старый файл сохранён отдельно, список начат заново.',
  tooMany: 'Наборов уже слишком много. Удалите ненужные.',
  fallbackName: 'Набор из файла',
};

type Dict = { [K in keyof typeof RU]: string };

const EN: Dict = {
  title: 'Skill sets',
  button: 'Skill sets',
  save: 'Save tree as a set',
  load: 'Load a set',
  manage: 'Rename or delete',
  toFile: 'Save to file',
  fromFile: 'Open from file',
  nameLabel: 'Set name',
  saveConfirm: 'Save',
  loadRow: 'Load',
  rename: 'Rename',
  remove: 'Delete',
  cancel: 'Cancel',
  close: 'Close',
  ok: 'OK',
  empty: 'No sets yet. Build a tree and save it as a set.',
  pick: 'Choose a set.',
  pickFile: 'Choose the set to save to a file.',
  points: 'Points: {n}',
  noSkills: 'The tree has no purchased skills: there is nothing to save.',
  loadTitle: 'Load the set “{name}”?',
  loadInfo: "The character's tree will be replaced. You can bring it back with Undo.",
  need: 'Points needed: {need} · Available: {have}',
  groups: 'Strength {a} · Intelligence {b} · Dexterity {c} · General {d}',
  short: '{n} points short. You can save to the game after you add points or remove some skills.',
  skipped: 'Skills skipped: {n} — they are not in this game version.',
  lowered: '{n} skills were lowered to the highest possible level.',
  detached: 'Skills removed because they lost their link to the start of the tree: {n}.',
  deleteTitle: 'Delete the set “{name}”?',
  deleteInfo: 'Delete the set “{name}”? This cannot be undone.',
  delete: 'Delete',
  renameTitle: 'Rename the set “{name}”',
  exists: 'A set with this name already exists. Replace it?',
  existsImport: 'A set with this name already exists. Replace it, or keep the new one under another name?',
  newName: 'New name',
  nameTaken: 'This name is already taken.',
  replace: 'Replace',
  added: 'The set “{name}” was added.',
  savedSet: 'The set “{name}” was saved.',
  fileSaved: 'The set “{name}” was saved to a file.',
  repaired: 'The list of sets could not be opened. The old file was kept aside and a new list was started.',
  tooMany: 'There are too many sets. Delete the ones you do not need.',
  fallbackName: 'Set from a file',
};

export type LoadoutText = Dict;
const made = new Map<Lang, LoadoutText>();
export function loadoutText(lang: Lang): LoadoutText {
  if (lang === 'ru') return RU;
  if (lang === 'en') return EN;
  let d = made.get(lang);
  if (!d) made.set(lang, (d = overlay(EN, lang, 'lo')));
  return d;
}
export const loadoutBase = { ru: RU, en: EN };
export const fill = (s: string, vars: Record<string, string | number>) => s.replace(/\{(\w+)\}/g, (m, k: string) => (k in vars ? String(vars[k]) : m));
