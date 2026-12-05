import { describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { pickableItems } from '../../src/core/data/pickable';

const cat = loadCatalog();

describe('окно выбора: скрытые предметы', () => {
  it('жетона «Очко навыка» нет (у Пламени его не отдать, в игре бесполезен — решение пользователя 29.11)', () => {
    const list = pickableItems(cat, () => true);
    expect(list.some((p) => p.def.debugName === 'Token_SkillPoint')).toBe(false);
  });
});
