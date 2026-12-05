// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { render } from '@testing-library/react';
import { GameText } from '../../src/ui/kit/GameText';

describe('GameText', () => {
  it('<b> делает жирным, теги не видны', () => {
    const { container } = render(<GameText text={'Сладости восстанавливают на <b>50%</b> больше выносливости.'} />);
    expect(container.textContent).toBe('Сладости восстанавливают на 50% больше выносливости.');
    expect(container.querySelector('strong')?.textContent).toBe('50%');
  });
  it('прочие теги убираются, текст внутри остаётся; переносы — <br>', () => {
    const { container } = render(<GameText text={'<npc>Alchemist</npc> Apprentice\nвторая строка'} />);
    expect(container.textContent).toBe('Alchemist Apprenticeвторая строка');
    expect(container.querySelectorAll('br').length).toBe(1);
    expect(container.innerHTML).not.toContain('&lt;');
  });
});
