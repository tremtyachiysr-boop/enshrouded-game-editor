// Схема страницы «Трейнер»: разделы-блоки и строки-функции.
// Строка: название · живое значение (если читается) · управление. Пока записи нет, всё управление
// неактивно и помечено «в разработке»; строки только с показом (`control: 'none'`) — готовы.
import type statsUi from '../../data/stats-ui.json';
import type { MessageKey } from '../../i18n';
import type { LiveAttributes } from '../../platform/types';

export type StatId = keyof typeof statsUi;
/** Название: из локализации игры (`stat`) или своё (`key` i18n). */
export type Label = { stat: StatId } | { key: MessageKey };
/** Число на странице: пределы и шаг — в показанных единицах (`scale` × единицы игры), `def` — по умолчанию. */
/** `step` — шаг кнопок +/−; `input` — точность ручного ввода (нет — как `step`). */
export type Num = { min: number; max: number; step: number; def: number; unit?: '%' | 'x'; scale?: number; input?: number };
/** Выбор из готовых значений: кнопка на каждое, нажатие — разовая запись числа `value` (единицы игры). */
export type Choice = { key: MessageKey; value: number };
/** toggle — Выкл/Вкл; number — «− число +» и Выкл/Вкл (держать введённое); action — число и «Применить»
 * (разовая запись); choice — ряд кнопок с готовыми значениями (разовая запись); none — только показ. */
export type Control = { kind: 'toggle' } | ({ kind: 'number' } & Num) | ({ kind: 'action' } & Num) | { kind: 'button' } | { kind: 'choice'; options: Choice[] } | { kind: 'none' };

export type Row = {
  id: string;
  label: Label;
  control: Control;
  /** Живое значение из события показателей; null — нечего показать. */
  value?: (a: LiveAttributes) => string | null;
  /** Функция «держать значение» уже есть в программе: id показателя (`trainer_hold`). */
  hold?: string;
  /** Строка во всю ширину раздела (много кнопок). */
  wide?: boolean;
};

export type Section = { id: string; title: Label; rows: Row[] };

const toggle: Control = { kind: 'toggle' };
const none: Control = { kind: 'none' };
/** Множитель «×k» (единицы игры = показанные). */
const times = (min: number, max: number, step: number, def: number, input?: number): Control =>
  ({ kind: 'number', min, max, step, def, unit: 'x', ...(input !== undefined && { input }) });
/** Множитель: кнопки +/− — целыми ×1, вручную — до десятых. */
const mult = (min: number, max: number, def: number): Control => times(min, max, 1, def, 0.1);

/** Поле `NetworkPlayerAttributes` (сервер, иначе клиент). */
function net(field: string, fmt: (n: number) => string = String) {
  return (a: LiveAttributes): string | null => {
    const v = a.networkServer?.[field] ?? a.networkClient?.[field];
    return v === undefined ? null : fmt(v);
  };
}


// Функции-переключатели («бесконечно», вкл/выкл) — только название и переключатель, без чисел
// (решение пользователя 29.11); живые числа — в «Сверке с игрой».
export const SECTIONS: Section[] = [
  {
    id: 'player', title: { key: 'trainer.sec.player' }, rows: [
      // Две колонки, заполнение по строкам. Левая сверху вниз: здоровье, мана, выносливость, фокус; правая: время
      // в Пелене, кислород, температура, комфорт. Комфорт — уровень 0…255 (как в игре).
      { id: 'health', label: { stat: 'health' }, control: toggle, hold: 'health' },
      { id: 'fogResistance', label: { stat: 'fogResistanceDuration' }, control: toggle, hold: 'fogResistance' },
      { id: 'mana', label: { stat: 'mana' }, control: toggle, hold: 'mana' },
      { id: 'oxygen', label: { stat: 'oxygen' }, control: toggle, hold: 'oxygen' },
      { id: 'stamina', label: { stat: 'stamina' }, control: toggle, hold: 'stamina' },
      { id: 'bodyHeat', label: { stat: 'bodyHeat' }, control: toggle, hold: 'bodyHeat' },
      { id: 'focus', label: { key: 'trainer.fn.focus' }, control: toggle, hold: 'focus' },
      { id: 'comfort', label: { key: 'trainer.fn.comfort' }, control: { kind: 'number', min: 0, max: 255, step: 1, def: 30 }, hold: 'comfort' },
    ],
  },
  {
    // Сразу под блоком со здоровьем. Пока включено — работающие станции и растущие
    // растения мира сразу доходят до готового (instant.rs); часы игры и настройки мира не меняются.
    id: 'base', title: { key: 'trainer.sec.base' }, rows: [
      { id: 'instantProduction', label: { key: 'trainer.fn.instantProduction' }, control: toggle, hold: 'instantProduction' },
      { id: 'instantGrowth', label: { key: 'trainer.fn.instantGrowth' }, control: toggle, hold: 'instantGrowth' },
      // Третьей, сразу после двух «моментальных», их порядок не менять (пользователь 23.12). В борьбе с рыбой
      // один раз на рыбу: раунды — на последний, выносливость рыбы — 0,5; последний шаг делает игра (fish.rs).
      { id: 'instantCatch', label: { key: 'trainer.fn.instantCatch' }, control: toggle, hold: 'instantCatch' },
    ],
  },
  {
    id: 'combat', title: { stat: 'groupCombat' }, rows: [
      // Общий шанс крита (корень CritChance), не выше предела игры (CritChance_Max, обычно 75 %).
      // По типам оружия игра держит только добавки (Adder) — их не пишем.
      { id: 'critChance', label: { stat: 'offenseCritChance' }, control: { kind: 'number', min: 0, max: 75, step: 1, def: 50, unit: '%', scale: 100 }, hold: 'critChance' },
      { id: 'critDamage', label: { stat: 'offenseCritical' }, control: mult(1, 50, 2), hold: 'critDamage' },
      { id: 'damageMelee', label: { stat: 'damageMelee' }, control: mult(0.1, 50, 2), hold: 'damageMelee' },
      { id: 'damageRanged', label: { stat: 'damageRanged' }, control: mult(0.1, 50, 2), hold: 'damageRanged' },
      { id: 'damageSpell', label: { stat: 'damageSpell' }, control: mult(0.1, 50, 2), hold: 'damageSpell' },
      // Натяжение лука — множитель времени (решение пользователя 29.11): ×0,5 — вдвое быстрее, для любого лука.
      // Скорость атаки ближнего боя убрана (пользователь 29.11).
      { id: 'bowDraw', label: { key: 'trainer.fn.bowDrawTime' }, control: times(0.1, 1, 0.1, 0.5), hold: 'bowDraw' },
    ],
  },
  {
    id: 'inventory', title: { key: 'trainer.sec.inventory' }, rows: [
      // Текущая прочность = максимум у предметов своих инвентарей (экипировка и сумка); сломанные не чиним.
      { id: 'durability', label: { key: 'trainer.fn.durability' }, control: toggle, hold: 'durability' },
      // Клик по предмету — событие интерфейса игры, его не поймать: кнопка (пользователь 29.11) — разово
      // все неполные стопки сумки до максимума предмета.
      { id: 'maxStack', label: { key: 'trainer.fn.maxStack' }, control: { kind: 'button' }, hold: 'stacks' },
    ],
  },
  {
    id: 'progress', title: { key: 'trainer.sec.progress' }, rows: [
      { id: 'level', label: { key: 'trainer.fn.level' }, control: none, value: net('level') },
      {
        id: 'experience', label: { key: 'trainer.fn.experience' }, control: none,
        value: (a) => { const x = net('experience')(a); const r = net('experienceRequired')(a); return x === null ? null : r === null ? x : `${x} / ${r}`; },
      },
      // Разово, не выше «порог − 1»: уровень записью не меняем, он придёт от следующего опыта в игре.
      { id: 'addXp', label: { key: 'trainer.fn.addXp' }, control: { kind: 'action', min: 1, max: 1000000, step: 100, def: 1000 }, hold: 'addXp' },
      { id: 'xpMultiplier', label: { key: 'trainer.fn.xpMultiplier' }, control: mult(1, 10, 2), hold: 'xpMultiplier' },
    ],
  },
  {
    id: 'movement', title: { stat: 'groupMovement' }, rows: [
      { id: 'noFallDamage', label: { key: 'trainer.fn.noFallDamage' }, control: toggle, hold: 'fall' },
      { id: 'glide', label: { key: 'trainer.fn.glide' }, control: toggle, hold: 'glide' },
      // Бег и спринт = значение игры × k.
      { id: 'runSpeed', label: { stat: 'baseMovementSpeed' }, control: mult(1, 3, 1.5), hold: 'runSpeed' },
    ],
  },
  {
    // Внизу страницы (пользователь 05.12). Только одиночная игра и своя кооп-игра (часы — у хозяина).
    id: 'world', title: { key: 'trainer.sec.world' }, rows: [
      // Часы переводятся только вперёд — как будто время прошло; час — по времени игры (день 06–22).
      {
        id: 'timeOfDay', label: { key: 'trainer.fn.timeOfDay' }, hold: 'timeOfDay', wide: true,
        control: {
          kind: 'choice', options: [
            { key: 'trainer.tod.dawn', value: 6 }, { key: 'trainer.tod.morning', value: 9 }, { key: 'trainer.tod.noon', value: 12 },
            { key: 'trainer.tod.evening', value: 20 }, { key: 'trainer.tod.night', value: 0 },
          ],
        },
      },
      // Ход часов игры × k (сон в кровати игра ускоряет сама — тогда не мешаем). Выключили — обычная скорость.
    ],
  },
];

/** Готовы строки с одним показом и функции, которые уже умеют писать в игру. */
export const isReady = (r: Row): boolean => r.control.kind === 'none' || !!r.hold;

