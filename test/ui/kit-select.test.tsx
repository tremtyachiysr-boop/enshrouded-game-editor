// @vitest-environment jsdom
// Общий список набора (вместо системного <select>): Esc закрывает только список, недоступный пункт не выбирается,
// самоцвет из сейва, которого нет в каталоге, остаётся выбранным.
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import type { CharacterData } from '../../src/core/save/character-view';
import { entryAt } from '../../src/core/save/inventory-cells';
import { encodeGem } from '../../src/core/save/inventory-edit';
import { t } from '../../src/i18n';
import { Select } from '../../src/ui/kit';
import { ItemEditDialog } from '../../src/ui/item/ItemEditDialog';
import { openCharacter } from '../open-save';

afterEach(cleanup);
const cat = loadCatalog();
let ch: CharacterData;
beforeAll(async () => {
  ch = (await openCharacter(new Uint8Array(readFileSync(join(__dirname, '..', 'fixtures', 'preview-character.ksd'))), cat)).character;
});

describe('Select', () => {
  it('клик открывает список, выбор закрывает и отдаёт значение; недоступный пункт не выбирается', () => {
    const onChange = vi.fn();
    render(<Select<number> label="Вид" value={1} onChange={onChange} testId="s"
      options={[{ value: 1, label: 'Один' }, { value: 2, label: 'Два', disabled: true, note: 'нельзя' }, { value: 3, label: 'Три' }]} />);
    expect(screen.getByTestId('s').textContent).toContain('Один');
    expect(screen.queryByRole('listbox')).toBeNull();
    fireEvent.click(screen.getByLabelText('Вид'));
    const opts = within(screen.getByRole('listbox')).getAllByRole('option');
    expect(opts.map((o) => o.getAttribute('aria-selected'))).toEqual(['true', 'false', 'false']);
    expect(opts[1]!.getAttribute('aria-disabled')).toBe('true');
    fireEvent.click(opts[1]!);
    expect(onChange).not.toHaveBeenCalled();
    expect(screen.getByRole('listbox')).toBeTruthy();
    fireEvent.click(opts[2]!);
    expect(onChange).toHaveBeenCalledWith(3);
    expect(screen.queryByRole('listbox')).toBeNull();
  });

  it('щелчок мимо закрывает список без выбора', () => {
    const onChange = vi.fn();
    render(<div><span data-testid="out">мимо</span><Select<number> label="Вид" value={1} onChange={onChange} options={[{ value: 1, label: 'Один' }, { value: 2, label: 'Два' }]} /></div>);
    fireEvent.click(screen.getByLabelText('Вид'));
    fireEvent.pointerDown(screen.getByTestId('out'));
    expect(screen.queryByRole('listbox')).toBeNull();
    expect(onChange).not.toHaveBeenCalled();
  });

  it('в окне «Предмет»: Esc закрывает только список, окно остаётся', () => {
    const onClose = vi.fn();
    render(<ItemEditDialog open entry={entryAt(ch, 'main:16')!} cat={cat} lang="ru" onEdit={vi.fn()} onAction={vi.fn()} onRemove={vi.fn()} onClose={onClose} />);
    fireEvent.click(within(screen.getByRole('dialog')).getByLabelText(t('inv.edit.gem', 'ru')));
    expect(screen.getByRole('listbox')).toBeTruthy();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
    expect(screen.queryByRole('listbox')).toBeNull();
    expect(onClose).not.toHaveBeenCalled();
    expect(screen.getByRole('dialog')).toBeTruthy();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('самоцвет, которого нет в каталоге, остаётся выбранным пунктом', () => {
    const entry = entryAt(ch, 'main:16')!;
    const odd = { ...entry, gem: encodeGem(0xdeadbeef, 1) };
    render(<ItemEditDialog open entry={odd} cat={cat} lang="ru" onEdit={vi.fn()} onAction={vi.fn()} onRemove={vi.fn()} onClose={() => {}} />);
    fireEvent.click(within(screen.getByRole('dialog')).getByLabelText(t('inv.edit.gem', 'ru')));
    const sel = within(screen.getByRole('listbox')).getAllByRole('option').filter((o) => o.getAttribute('aria-selected') === 'true');
    expect(sel).toHaveLength(1);
    expect(sel[0]!.textContent).not.toBe(t('inv.edit.gemNone', 'ru'));
  });
});
