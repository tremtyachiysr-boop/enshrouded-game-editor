import { describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { classRing } from '../../src/ui/tree/tree-ui';

const cat = loadCatalog();

describe('кольцо классов', () => {
  const { classes, groups } = classRing([...cat.skillNodes.values()]);
  const name = (k: number) => cat.text(k, 'ru');

  it('12 классов, ровно 3 дуги по 120°: Сила, Интеллект, Ловкость', () => {
    expect(classes).toHaveLength(12);
    expect(groups.map((g) => g.group).sort()).toEqual(['mage', 'ranger', 'warrior']);
    for (const g of groups) expect(g.to - g.from).toBeCloseTo(120);
  });

  it('классы по группам — по выравниванию узлов в секторе', () => {
    const of = (g: string) => classes.filter((c) => c.group === g).map((c) => name(c.labelKey)).sort();
    expect(of('warrior')).toEqual(['Варвар', 'Воитель', 'Костолом', 'Силач']);
    expect(of('mage')).toEqual(['Боевой маг', 'Волшебник', 'Пройдоха', 'Целитель']);
    expect(of('ranger')).toEqual(['Мастер выживания', 'Повелитель зверей', 'Следопыт', 'Убийца']);
  });
});
