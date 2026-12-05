import { describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { nodeDescription } from '../../src/core/rules/skill-desc';

const cat = loadCatalog();
const KEY = '[кнопка]';
const node = (name: string, lang: 'ru' | 'en' = 'ru') => {
  const n = [...cat.skillNodes.values()].find((x) => cat.text(x.nameKey, lang) === name);
  if (!n) throw new Error(`нет узла ${name}`);
  return n;
};
const plain = (s: string) => s.replace(/<\/?[bi]>/g, '');
const desc = (name: string, rank: number, lang: 'ru' | 'en' = 'ru') => plain(nodeDescription(node(name, lang), rank, cat, lang, KEY));

describe('числа в описании узла вместо %k', () => {
  it('Контратака: шанс и урон растут с рангом, строка «за уровень» — прирост', () => {
    const r1 = desc('Контратака', 1);
    expect(r1).toContain('с вероятностью 8% 20% полученного урона отражается'); // как в игре (29.11)
    expect(desc('Контратака', 3)).toContain('с вероятностью 24% 60% полученного урона отражается');
    expect(r1).toContain('8% вероятности и 20% ед. отражаемого урона за уровень');
    expect(desc('Контратака', 0)).toBe(r1); // ранг 0 — показываем первый ранг
  });

  it('сверено с подсказками игры (29.11): Бегун, Единство, Тихий шаг', () => {
    expect(desc('Бегун', 0)).toBe('Скорость спринта увеличивается на 5%, а затраты выносливости на это действие уменьшаются на 5%.\n\n5% скорости и 5% уменьшения затрат за уровень');
    expect(desc('Единство', 0)).toBe('При нанесении урона с помощью жезлов с вероятностью 10% восстанавливается 2% от максимального запаса маны.\n\n10% вероятности и 2% от максимального запаса маны за уровень');
    expect(desc('Отмщение', 0)).toContain('на 10% больше вражеского внимания');
    expect(desc('Смертоносная точность', 0)).toContain('увеличивается на 1%.\nУрон от критического удара увеличивается на 5%');
    expect(desc('Атака в прыжке', 0)).toContain('Затраты: 35–60');
    expect(desc('Тихий шаг', 0)).toBe('Скорость скрытного перемещения увеличивается на 20%.\n\n20% скорости перемещения за уровень');
  });

  it('текст не содержит «%k» ни у одного узла дерева, кроме неподставляемых', () => {
    for (const n of cat.skillNodes.values()) {
      for (const lang of ['ru', 'en'] as const) {
        expect(nodeDescription(n, 0, cat, lang, KEY), `${n.id} ${lang}`).not.toContain('%k');
      }
    }
  });

  it('атрибуты: прибавка за очко берётся из BalancingTable', () => {
    const spirit = [...cat.skillNodes.values()].find((n) => n.type === 'Attribute' && (cat.text(n.descKey, 'ru') ?? '').includes('Запас маны'))!;
    expect(plain(nodeDescription(spirit, 0, cat, 'ru', KEY))).toContain('Запас маны увеличивается на 20 за каждое очко');
    const stam = [...cat.skillNodes.values()].find((n) => n.type === 'Attribute' && (cat.text(n.descKey, 'ru') ?? '').includes('Выносливость увеличивается'))!;
    expect(plain(nodeDescription(stam, 0, cat, 'ru', KEY))).toContain('Выносливость увеличивается на 10 за каждое');
  });

  it('пассивные с процентами и множителями', () => {
    expect(desc('Путь воина', 2)).toContain('увеличивается на 10%');
    expect(desc('Силач', 2)).toContain('6-кратный показатель силы');
    expect(desc('Мороз', 2)).toContain('замедлится на 6 с');
  });

  it('метры и секунды определяются по тексту, а не по порядку значений', () => {
    const k = desc('Кража духа', 2);
    expect(k).toContain('в радиусе 10 м. от цели восстанавливается 30 ед. маны');
    expect(desc('Выявление слабостей', 0)).toContain('на 5 сек.');
    expect(desc('Режь и руби', 0)).toContain('увеличивается на 50%. Эффект действует 10 сек.');
    expect(desc('Поглощение Пелены', 1)).toContain('с вероятностью 10%');
    expect(desc('Поглощение Пелены', 1)).toContain('в радиусе 20 м.');
  });

  it('активные навыки: кнопка — заглушка, число — из конфига', () => {
    expect(desc('Двойной прыжок', 0)).toContain('Затраты: 10 ед. выносливости');
    expect(desc('Жестокая атака', 0)).toContain('С помощью [кнопка] можно провести жестокую атаку');
    expect(desc('Жестокая атака', 0)).toContain('500%');
    expect(desc('Аура света', 3)).toContain('в радиусе 6 м. получают 3 ед. урона');
  });

  it('английский текст и «%%»', () => {
    expect(desc('Counterstrike', 2, 'en')).toContain('16% chance to reflect 40% of the damage'); // порядок чисел один для всех языков (как игра)
    expect(desc('Sneak Attack', 0, 'en')).toContain('deals +900% increased damage');
  });
});
