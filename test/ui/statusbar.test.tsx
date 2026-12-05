// @vitest-environment jsdom
// Нижняя лента: сообщение не обрезается «…» — длинное едет бегущей строкой; крестик в той же строке, рядом с текстом.
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { StatusBar } from '../../src/ui/shell/StatusBar';

afterEach(cleanup);

describe('нижняя лента: сообщение', () => {
  it('текст целиком в бегущей строке, полный текст в подсказке, крестик убирает', () => {
    const text = 'Не получилось безопасно собрать новый сейв. Сейв не изменён.';
    const dismiss = vi.fn();
    render(<StatusBar lang="ru" onLang={() => {}} message={{ kind: 'error', text }} onDismiss={dismiss} />);
    const msg = screen.getByRole('alert');
    expect(msg.getAttribute('title')).toBe(text);
    expect(msg.querySelector('.kit-marquee.statusbar__text')!.textContent).toBe(text);
    const x = screen.getByRole('button', { name: /закрыть|убрать|скрыть/i });
    expect(x.parentElement).toBe(msg);
    fireEvent.click(x);
    expect(dismiss).toHaveBeenCalled();
  });
});
