// Тексты вкладки «Сундуки» (ru/en). Свой словарь: общие файлы i18n правят параллельные сессии.
import type { Lang } from '../../i18n';
import { overlay } from '../../i18n/locales';

const RU = {
  tab: 'Сундуки',
  title: 'Сундуки',
  name: 'Имя мира',
  rename: 'Новое имя мира',
  search: 'Найти предмет',
  found: 'Найдено в сундуках: {c}, всего {t} шт.',
  nothing: 'В сундуках мира такого нет',
  chest: 'Сундук {n}',
  slots: '{n}/{cap}',
  empty: 'Сундук пуст',
  noChests: 'В сейве мира сундуки не найдены',
  readOnlyChest: 'Только просмотр',
  upgrade: 'Улучшить сундук',
  upgradeHint: 'Улучшить сундук: станет {cap} ячеек',
  enchant: 'Зачаровать',
  enchantHint: 'Зачаровать сундук: станет магическим, предметы останутся',
  maxStack: 'Максимальный стак',
  maxStackHint: 'Все предметы сундука, что складываются, — до максимального стака',
  slot: 'Ячейка',
  item: 'Предмет',
  count: 'Количество',
  level: 'Уровень',
  cell: 'ячейка {n}',
  pending: 'Изменений: {n}',
  blocked: 'Сохранить сейчас нельзя: {why}',
  reset: 'Отменить изменения',
  noWorld: 'В папке сейва нет миров: {path}',
  pick: 'Мир',
  pickTitle: 'Выбор мира',
  chooseWorld: 'Выберите мир: в папке сейва несколько миров.',
  unread: 'Часть сундуков не прочитана: {n}. Программа их не показывает и не меняет.',
  loading: 'Чтение мира…',
  name_: {
    empty: 'Имя пустое',
    spaces: 'Без пробелов по краям',
    long: 'Имя слишком длинное: не больше 30 латинских или 15 русских букв',
    control: 'Недопустимые знаки',
  },
  confirm: {
    rename: 'Имя мира: «{a}» → «{b}»',
    chests: 'Сундуков изменено: {n}',
    upgraded: 'Сундуков улучшено: {n}',
  },
  setLeft: 'Не поместилось в сундук: {n}',
} as const;

type Dict = typeof RU;
type Widen<T> = { [K in keyof T]: T[K] extends string ? string : Widen<T[K]> };

const EN: Widen<Dict> = {
  tab: 'Chests',
  title: 'Chests',
  name: 'World name',
  rename: 'New world name',
  search: 'Find item',
  found: 'Found in chests: {c}, {t} in total',
  nothing: 'No such item in the world chests',
  chest: 'Chest {n}',
  slots: '{n}/{cap}',
  empty: 'The chest is empty',
  noChests: 'No chests found in the world save',
  readOnlyChest: 'View only',
  upgrade: 'Upgrade the chest',
  upgradeHint: 'Upgrade the chest: it will have {cap} slots',
  enchant: 'Enchant',
  enchantHint: 'Enchant chest: it becomes magical, items stay',
  maxStack: 'Max stack',
  maxStackHint: 'All stackable items in the chest go to their max stack',
  slot: 'Slot',
  item: 'Item',
  count: 'Amount',
  level: 'Level',
  cell: 'slot {n}',
  pending: 'Changes: {n}',
  blocked: 'Cannot save right now: {why}',
  reset: 'Discard changes',
  noWorld: 'No worlds in the save folder: {path}',
  pick: 'World',
  pickTitle: 'Choose a world',
  chooseWorld: 'Choose a world: there are several worlds in the save folder.',
  unread: 'Some chests could not be read: {n}. The program does not show or change them.',
  loading: 'Reading the world…',
  name_: {
    empty: 'The name is empty',
    spaces: 'No leading or trailing spaces',
    long: 'The name is too long: 30 Latin or 15 Russian letters at most',
    control: 'Invalid characters',
  },
  confirm: {
    rename: 'World name: “{a}” → “{b}”',
    chests: 'Chests changed: {n}',
    upgraded: 'Chests upgraded: {n}',
  },
  setLeft: 'Did not fit into the chest: {n}',
};

export type WorldText = Widen<Dict>;
const made = new Map<Lang, WorldText>();
export function worldText(lang: Lang): WorldText {
  if (lang === 'ru') return RU;
  if (lang === 'en') return EN;
  let d = made.get(lang);
  if (!d) made.set(lang, (d = overlay(EN, lang, 'w')));
  return d;
}
export const worldBase = { ru: RU, en: EN };

/** Подстановка {ключ} в строку. */
export const fill = (s: string, vars: Record<string, string | number>) => s.replace(/\{(\w+)\}/g, (m, k: string) => (k in vars ? String(vars[k]) : m));
