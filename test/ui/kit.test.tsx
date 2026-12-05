// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Button, ConfirmDialog, Modal, NumberField, Panel, Tabs, Toggle, Tooltip } from '../../src/ui/kit';

afterEach(cleanup);

const isDisabled = (el: HTMLElement) => (el as HTMLButtonElement).disabled;

describe('Button', () => {
  it('вызывает onClick', () => {
    const onClick = vi.fn();
    render(<Button onClick={onClick}>Ок</Button>);
    fireEvent.click(screen.getByRole('button', { name: 'Ок' }));
    expect(onClick).toHaveBeenCalledTimes(1);
  });
  it('disabled не вызывает onClick', () => {
    const onClick = vi.fn();
    render(<Button disabled onClick={onClick}>Ок</Button>);
    const b = screen.getByRole('button', { name: 'Ок' });
    expect(isDisabled(b)).toBe(true);
    fireEvent.click(b);
    expect(onClick).not.toHaveBeenCalled();
  });
});

describe('Toggle', () => {
  it('переключает и отражает состояние', () => {
    const onChange = vi.fn();
    render(<Toggle checked={false} onChange={onChange} label="Корень" />);
    const s = screen.getByRole('switch', { name: 'Корень' });
    expect(s.getAttribute('aria-checked')).toBe('false');
    fireEvent.click(s);
    expect(onChange).toHaveBeenCalledWith(true);
  });
  it('disabled не переключает', () => {
    const onChange = vi.fn();
    render(<Toggle checked disabled onChange={onChange} label="Корень" />);
    fireEvent.click(screen.getByRole('switch'));
    expect(onChange).not.toHaveBeenCalled();
  });
});

describe('NumberField', () => {
  it('ввод 999 и blur → onChange(50)', () => {
    const onChange = vi.fn();
    render(<NumberField value={9} min={1} max={50} onChange={onChange} label="Уровень" />);
    const input = screen.getByLabelText('Уровень') as HTMLInputElement;
    fireEvent.change(input, { target: { value: '999' } });
    fireEvent.blur(input);
    expect(onChange).toHaveBeenCalledWith(50);
    expect(input.value).toBe('50');
  });
  it('не число → прежнее значение', () => {
    const onChange = vi.fn();
    render(<NumberField value={9} min={1} max={50} onChange={onChange} label="Уровень" />);
    const input = screen.getByLabelText('Уровень') as HTMLInputElement;
    fireEvent.change(input, { target: { value: 'abc' } });
    fireEvent.blur(input);
    expect(onChange).not.toHaveBeenCalled(); // значение не изменилось
    expect(input.value).toBe('9'); // а показанный текст сброшен к прежнему
  });
  it('кнопки +/− двигают в пределах диапазона', () => {
    const onChange = vi.fn();
    render(<NumberField value={50} min={1} max={50} onChange={onChange} label="Уровень" />);
    fireEvent.click(screen.getByRole('button', { name: '+' }));
    expect(onChange).not.toHaveBeenCalled(); // уже максимум
    fireEvent.click(screen.getByRole('button', { name: '−' }));
    expect(onChange).toHaveBeenCalledWith(49);
  });
});

describe('NumberField повторный commit', () => {
  it('Enter, затем blur вызывают onChange один раз', () => {
    const onChange = vi.fn();
    function Host() {
      const [v, setV] = useState(9);
      return <NumberField value={v} min={1} max={50} label="Уровень" onChange={(n) => { onChange(n); setV(n); }} />;
    }
    render(<Host />);
    const input = screen.getByLabelText('Уровень') as HTMLInputElement;
    fireEvent.change(input, { target: { value: '20' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    fireEvent.blur(input);
    expect(onChange).toHaveBeenCalledTimes(1);
    expect(onChange).toHaveBeenCalledWith(20);
  });
});

describe('Tabs', () => {
  const tabs = [
    { id: 'char', label: 'Персонаж' },
    { id: 'recipes', label: 'Рецепты', disabled: true },
    { id: 'off', label: 'Выкл', disabled: true },
    { id: 'x', label: 'Другая' },
  ];
  it('активная вкладка отмечена', () => {
    render(<Tabs tabs={tabs} active="char" onChange={() => {}} />);
    expect(screen.getByRole('tab', { name: 'Персонаж' }).getAttribute('aria-selected')).toBe('true');
  });
  it('вкладка disabled неактивна и не переключается', () => {
    const onChange = vi.fn();
    render(<Tabs tabs={tabs} active="char" onChange={onChange} />);
    const off = screen.getByRole('tab', { name: 'Рецепты' });
    expect(isDisabled(off)).toBe(true);
    fireEvent.click(off);
    fireEvent.click(screen.getByRole('tab', { name: 'Выкл' }));
    expect(onChange).not.toHaveBeenCalled();
  });
  it('клик по доступной вкладке', () => {
    const onChange = vi.fn();
    render(<Tabs tabs={tabs} active="char" onChange={onChange} />);
    fireEvent.click(screen.getByRole('tab', { name: 'Другая' }));
    expect(onChange).toHaveBeenCalledWith('x');
  });
});

describe('Modal', () => {
  it('закрыт — ничего не рисует; открыт — заголовок, Esc закрывает', () => {
    const onClose = vi.fn();
    const { rerender } = render(<Modal open={false} onClose={onClose} title="Заголовок">тело</Modal>);
    expect(screen.queryByRole('dialog')).toBeNull();
    rerender(<Modal open onClose={onClose} title="Заголовок">тело</Modal>);
    expect(screen.getByRole('dialog', { name: 'Заголовок' })).toBeTruthy();
    expect(screen.getByText('тело')).toBeTruthy();
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(onClose).toHaveBeenCalled();
  });
});

describe('Modal: фокус', () => {
  function Host() {
    const [open, setOpen] = useState(false);
    return (
      <>
        <button onClick={() => setOpen(true)}>открыть</button>
        <Modal open={open} onClose={() => setOpen(false)} title="Окно">
          <button>первая</button>
          <button>последняя</button>
        </Modal>
      </>
    );
  }
  it('фокус уходит в окно, Tab зациклен, при закрытии фокус возвращается', () => {
    render(<Host />);
    const opener = screen.getByText('открыть');
    opener.focus();
    fireEvent.click(opener);
    const dlg = screen.getByRole('dialog');
    expect(document.activeElement).toBe(dlg);
    const last = screen.getByText('последняя');
    const first = screen.getByRole('button', { name: 'Закрыть' }); // × в шапке идёт первым
    last.focus();
    fireEvent.keyDown(document, { key: 'Tab' });
    expect(document.activeElement).toBe(first);
    fireEvent.keyDown(document, { key: 'Tab', shiftKey: true });
    expect(document.activeElement).toBe(last);
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(opener);
  });
});

describe('ConfirmDialog', () => {
  it('показывает все пункты и вызывает onConfirm / onCancel', () => {
    const onConfirm = vi.fn();
    const onCancel = vi.fn();
    const items = ['Рецепт А', 'Рецепт Б', 'Рецепт В'];
    render(
      <ConfirmDialog open title="Удалить?" items={items} confirmLabel="Удалить 3" cancelLabel="Отмена"
        danger onConfirm={onConfirm} onCancel={onCancel} />,
    );
    for (const i of items) expect(screen.getByText(i)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Удалить 3' }));
    expect(onConfirm).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole('button', { name: 'Отмена' }));
    expect(onCancel).toHaveBeenCalledTimes(1);
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(onCancel).toHaveBeenCalledTimes(2);
  });
});

describe('Tooltip', () => {
  it('open управляет видимостью', () => {
    const { rerender } = render(<Tooltip text="Подсказка" open={false}><span>цель</span></Tooltip>);
    expect(screen.queryByRole('tooltip')).toBeNull();
    rerender(<Tooltip text="Подсказка" open><span>цель</span></Tooltip>);
    expect(screen.getByRole('tooltip').textContent).toBe('Подсказка');
  });
  it('без open показывается при наведении', () => {
    render(<Tooltip text="Подсказка"><span>цель</span></Tooltip>);
    expect(screen.queryByRole('tooltip')).toBeNull();
    fireEvent.mouseEnter(screen.getByText('цель'));
    expect(screen.getByRole('tooltip')).toBeTruthy();
  });
});

describe('Panel', () => {
  it('рисует заголовок и содержимое', () => {
    render(<Panel title="Прогресс" variant="simple">внутри</Panel>);
    expect(screen.getByText('Прогресс')).toBeTruthy();
    expect(screen.getByText('внутри')).toBeTruthy();
  });
});
