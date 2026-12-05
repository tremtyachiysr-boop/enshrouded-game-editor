// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import type { CharacterData } from '../../src/core/save/character-view';
import { EquipmentColumn } from '../../src/ui/character/EquipmentColumn';
import { ItemHover, ItemTooltip } from '../../src/ui/item/ItemTooltip';
import { openCharacter } from '../open-save';

afterEach(cleanup);
const cat = loadCatalog();
let ch: CharacterData;

beforeAll(async () => {
  // слот «Тест»: экипировка T7 Воин ур. 50 (улучшения 5/5)
  const doc = await openCharacter(new Uint8Array(readFileSync(join(__dirname, '..', 'fixtures', 'stats-test-slot.ksd'))), cat);
  ch = doc.character;
});

describe('подсказка предмета', () => {
  it('наведение на шлем в экипировке показывает имя, броню и описание', () => {
    const { container } = render(<EquipmentColumn character={ch} cat={cat} lang="ru" />);
    const cell = container.querySelector('[data-worn="5"] [data-cell]') ?? container.querySelector('[data-worn="5"] .item-slot')!;
    fireEvent.mouseEnter(cell.closest('.kit-tooltip')!);
    const tip = screen.getByRole('tooltip');
    expect(within(tip).getByText('Шлем стражи огня')).toBeTruthy();
    expect(within(tip).getByText('Физическая броня').nextElementSibling!.textContent).toBe('124');
    expect(within(tip).getByText('Магическая броня').nextElementSibling!.textContent).toBe('62');
    expect(tip.textContent).toContain('Гребень на этом шлеме');
    // редкость, тип и уровень в шапке; перки по улучшениям
    expect(tip.textContent).toContain('Шлем');
    expect(tip.textContent).toContain('Уровень: 50');
    expect(tip.querySelectorAll('.itip__perk')).toHaveLength(5);
    expect(tip.querySelectorAll('.itip__perk[data-active="true"]')).toHaveLength(5);
    expect(tip.textContent).toContain('Улучшения: 5 / 5');
  });

  it('щит: блок и прочность; перк навыка', () => {
    const { container } = render(<EquipmentColumn character={ch} cat={cat} lang="ru" />);
    fireEvent.mouseEnter(container.querySelector('[data-worn="12"] .kit-tooltip')!);
    const tip = screen.getByRole('tooltip');
    expect(within(tip).getByText('Блок').nextElementSibling!.textContent).toBe('50');
    expect(within(tip).getByText('Прочность').nextElementSibling!.textContent).toBe('144 / 144');
    expect(tip.textContent).toContain('+1 к навыку «Мощное парирование»');
  });

  it('«голый» предмет каталога: неоткрытые перки с подписью «откроется на улучшении N»; английский язык', () => {
    const helm = ch.equipment.find((e) => e.slot === 5)!;
    const { container } = render(<ItemTooltip entry={{ itemId: helm.itemId }} cat={cat} lang="en" />);
    expect(container.querySelectorAll('.itip__perk[data-active="false"]')).toHaveLength(5);
    expect(container.textContent).toContain('unlocks at upgrade 1');
    expect(container.textContent).toContain('Physical Armor');
  });

  it('ItemHover: подсказка появляется при наведении на любой элемент', () => {
    render(<ItemHover entry={{ itemId: ch.equipment.find((e) => e.slot === 12)!.itemId, level: 50 }} cat={cat} lang="ru"><button>x</button></ItemHover>);
    expect(screen.queryByRole('tooltip')).toBeNull();
    fireEvent.mouseEnter(screen.getByText('x').parentElement!);
    expect(within(screen.getByRole('tooltip')).getByText('Блок').nextElementSibling!.textContent).toBe('50');
  });
});

describe('ItemTooltip: тип пищи', () => {
  afterEach(cleanup);
  it('у еды строка «Тип — Мясо» (Говяжье рагу), у зелья её нет', () => {
    const { container } = render(<ItemTooltip entry={{ itemId: 2634459448 }} cat={cat} lang="ru" />);
    const rows = [...container.querySelectorAll('.itip__row')].map((r) => r.textContent);
    expect(rows[0]).toBe('ТипМясо');
    cleanup();
    const potion = render(<ItemTooltip entry={{ itemId: 2949322768 }} cat={cat} lang="ru" />);
    expect([...potion.container.querySelectorAll('.itip__row')].some((r) => r.textContent?.startsWith('Тип'))).toBe(false);
  });
  it('по-английски — «Type: Meat»', () => {
    const { container } = render(<ItemTooltip entry={{ itemId: 2634459448 }} cat={cat} lang="en" />);
    expect(container.querySelector('.itip__row')?.textContent).toBe('TypeMeat');
  });
});
