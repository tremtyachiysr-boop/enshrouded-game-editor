// Порядок строк блока «Игрок» закреплён: две колонки, заполнение по строкам.
// Слева сверху вниз: здоровье, мана, выносливость, фокус; справа: время в Пелене, кислород, температура, комфорт.
// Тест не даёт порядку съехать при правках трейнера.
import { describe, expect, it } from 'vitest';
import { SECTIONS } from './sections';

describe('трейнер: порядок блока «Игрок»', () => {
  const ids = SECTIONS.find((s) => s.id === 'player')!.rows.map((r) => r.id);
  const left = ids.filter((_, i) => i % 2 === 0);
  const right = ids.filter((_, i) => i % 2 === 1);

  it('левая колонка: здоровье, мана, выносливость, фокус', () => {
    expect(left).toEqual(['health', 'mana', 'stamina', 'focus']);
  });

  it('правая колонка: Пелена, кислород, температура, комфорт', () => {
    expect(right).toEqual(['fogResistance', 'oxygen', 'bodyHeat', 'comfort']);
  });
});
