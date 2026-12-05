// Группы (кнопки) окна выбора предмета в порядке показа. «Сеты» — служебная группа (не категория игры), её семейств нет.
// Группа предмета берётся из его семейства (src/data/item-families.json, правила — scripts/lib/item-groups.ts).

/** Служебное имя группы «Сеты» в ряду кнопок. */
export const SETS_GROUP = 'Sets';
/** Группа «Разное»: запасная для предметов без семейства (после пересборки данных таких нет). */
export const MISC_GROUP = 'Misc';

/** Порядок кнопок после «Все»: оружие, снаряжение, сеты, снаряды, припасы, инструмент, материалы, строительство, мебель и декор, ферма, коллекции, разное. */
export const GROUP_ORDER: string[] = [
  'Weapons', 'Equipment', SETS_GROUP, 'Ammunition', 'Supplies', 'Tools', 'Materials', 'Building', 'Furnishing', 'Farm', 'Collections', MISC_GROUP,
];
