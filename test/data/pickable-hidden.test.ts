import { describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { pickableItems } from '../../src/core/data/pickable';
import { itemIcon, shownItem } from '../../src/ui/character/item-view';

const cat = loadCatalog();

describe('окно выбора: скрытые предметы', () => {
  it('жетона «Очко навыка» нет (у Пламени его не отдать, в игре бесполезен — решение пользователя 29.11)', () => {
    const list = pickableItems(cat, () => true);
    expect(list.some((p) => p.def.debugName === 'Token_SkillPoint')).toBe(false);
  });

  it('улучшенных строительных инструментов нет (рецепта в игре нет — решение пользователя 27.12.2026)', () => {
    const list = pickableItems(cat, () => true).map((p) => p.def.debugName);
    for (const n of ['Tool_Quickbuilder_Hammer_Improved', 'Tool_Building_Overgrowth_Improved', 'Tool_Building_Decay_Improved']) {
      expect(list, n).not.toContain(n);
      // уже лежащий в сейве показывается как раньше: предмет в каталоге (имя), ячейка показывает его самого, значок есть
      const def = [...cat.items.values()].find((d) => d.debugName === n);
      expect(def?.nameKey, n).toBeTruthy();
      expect(shownItem(cat, def!.id).id, n).toBe(def!.id);
      expect(itemIcon(def!.id), n).not.toBeNull();
    }
    expect(list).toContain('Tool_Quickbuilder_Hammer');
  });
});
