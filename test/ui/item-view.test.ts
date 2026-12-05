import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { HAMMER_ID, WORN_SLOTS, buildBlueprint, isVanitySlot, itemIcon, rarityColor, shownItem } from '../../src/ui/character/item-view';

const cat = loadCatalog();
const ROOT = join(__dirname, '..', '..');
const GAME = join(ROOT, '..', 'данные-игры', 'ассеты');

describe('item-view', () => {
  it('itemIcon: известный предмет — путь, неизвестный id — null', () => {
    expect(itemIcon(491393994)).toMatch(/491393994.*\.webp$/);
    expect(itemIcon(1)).toBeNull();
  });

  it('buildBlueprint: чертёж блока → его id, молот и прочие инструменты/предметы → undefined', () => {
    expect(buildBlueprint(cat, 1337014067)).toBe(1337014067); // Blueprint_Voxel_Block_Column_4m
    expect(buildBlueprint(cat, HAMMER_ID)).toBeUndefined(); // сам молот (тоже категория Blueprints)
    expect(buildBlueprint(cat, 3196782416)).toBeUndefined(); // Tool_Building_Overgrowth
    expect(buildBlueprint(cat, 2671192505)).toBeUndefined(); // кирка
    expect(buildBlueprint(cat, 1)).toBeUndefined();
    expect(cat.items.get(HAMMER_ID)?.debugName).toBe('Tool_Quickbuilder_Hammer');
  });

  it('rarityColor: пять редкостей — разные токены темы, неизвестная — обычная', () => {
    const all = ['Common', 'Uncommon', 'Rare', 'Epic', 'Legendary'].map(rarityColor);
    expect(new Set(all).size).toBe(5);
    all.forEach((c) => expect(c).toMatch(/^var\(--rarity-/));
    expect(rarityColor('???')).toBe(rarityColor('Common'));
  });

  it('слоты: 0–4 — внешний вид, 5–15 — надетое (по одному описанию на слот)', () => {
    expect([0, 4].map(isVanitySlot)).toEqual([true, true]);
    expect([5, 15].map(isVanitySlot)).toEqual([false, false]);
    expect(WORN_SLOTS.map((s) => s.slot)).toEqual([5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]);
  });

  it('иконки: каждому предмету с _icon в выгрузке есть файл, всего < 40 МБ', () => {
    const game = JSON.parse(readFileSync(join(GAME, 'manifest.json'), 'utf8')) as { textures: { name: string }[] };
    const have = new Set(game.textures.map((t) => t.name));
    const index = JSON.parse(readFileSync(join(ROOT, 'src', 'assets', 'items', 'index.json'), 'utf8')) as Record<string, string>;
    let withIcon = 0;
    for (const it of cat.items.values()) {
      if (!have.has(`${it.debugName}_icon`)) continue;
      withIcon++;
      const f = index[String(it.id)];
      expect(f, `иконка ${it.debugName}`).toBeTruthy();
      expect(existsSync(join(ROOT, 'src', 'assets', 'items', f!))).toBe(true);
    }
    expect(withIcon).toBeGreaterThan(1000);
    const dir = join(ROOT, 'src', 'assets', 'items');
    const total = readdirSync(dir).reduce((s, f) => s + statSync(join(dir, f)).size, 0);
    expect(total).toBeLessThan(40 * 1024 * 1024);
  });
});

describe('инструменты «Заросли» и «Ветхость»: размер показывается как инструмент', () => {
  const byName = (n: string) => [...cat.items.values()].find((d) => d.debugName === n)!;
  it('Building_*_Shape_* → инструмент с выбранным размером', () => {
    for (const [shape, tool] of [
      ['Building_Overgrowth_Shape_Small', 'Tool_Building_Overgrowth'],
      ['Building_Overgrowth_Shape_Big', 'Tool_Building_Overgrowth'],
      ['Building_Decay_Shape_Medium', 'Tool_Building_Decay'],
    ]) {
      const s = byName(shape);
      expect(shownItem(cat, s.id)).toEqual({ id: byName(tool).id, held: { kind: 'shape', id: s.id } });
    }
    // сам инструмент — как есть
    const t = byName('Tool_Building_Decay');
    expect(shownItem(cat, t.id)).toEqual({ id: t.id });
  });
});
