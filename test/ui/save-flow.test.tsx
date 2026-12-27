// @vitest-environment jsdom
import { readFileSync } from 'node:fs';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../../src/ui/App';
import { loadCatalog } from '../../src/core/data/catalog';
import { buildBytes } from '../../src/core/save/core';
import { bodyOf } from '../../src/core/save/model-access';
import { previewPlatform } from '../../src/platform/preview';
import type { Platform } from '../../src/platform/types';
import { initialState, reducer, type Action, type EditorState } from '../../src/ui/state/document-store';
import { nodeVisual } from '../../src/ui/tree/node-state';
import { openCharacter } from '../open-save';

// Принудительный readOnly для проверки Review Focus 1 (настоящую «несобираемую» фикстуру взять негде)
const forced = vi.hoisted(() => ({ readOnly: null as string | null }));
vi.mock('../../src/core/save/document', async (orig) => {
  const m = await orig<typeof import('../../src/core/save/document')>();
  return {
    ...m,
    characterDocument: (...a: Parameters<typeof m.characterDocument>) => {
      const d = m.characterDocument(...a);
      return forced.readOnly ? { ...d, readOnly: forced.readOnly } : d;
    },
  };
});

const store = new Map<string, string>();
beforeEach(() => {
  store.clear();
  store.set('lang', 'ru'); // тесты на русских текстах; по умолчанию программа на английском
  forced.readOnly = null;
  vi.stubGlobal('localStorage', {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => { store.set(k, v); },
  });
});
afterEach(cleanup);

const cat = loadCatalog();
const bytes = new Uint8Array(readFileSync('test/fixtures/preview-character.ksd'));
let expectedSkills: string;
let nodeId: number;

beforeAll(async () => {
  const doc = await openCharacter(bytes, cat);
  const slot = { path: 'x', source: 'local' as const, slot: 0, name: '', level: 0, modified: 0 };
  let s: EditorState = reducer(initialState, { type: 'loaded', doc, slot }, cat);
  s = reducer(s, { type: 'level', level: 50 }, cat);
  nodeId = [...cat.skillNodes.values()].find((n) => nodeVisual(n.id, s, cat) === 'inreach')!.id;
  s = reducer(s, { type: 'skill+', nodeId } as Action, cat);
  expectedSkills = JSON.stringify(s.doc!.character.skills);
});

function makePlatform(extra?: Partial<Platform>) {
  const base = previewPlatform({ fixture: bytes, name: 'Тест', level: 9 });
  const writeSave = vi.fn(base.writeSave);
  return { platform: { ...base, writeSave, ...extra } as Platform, writeSave };
}

const saveBtn = () => screen.getByRole('button', { name: 'Сохранить' }) as HTMLButtonElement;

async function loadApp(platform: Platform) {
  const view = render(<App platform={platform} />);
  await waitFor(() => expect(screen.getByRole('button', { name: 'Сохранить' })).toBeTruthy());
  await waitFor(() => expect(view.container.querySelector(`[data-node-id="${nodeId}"]`)).toBeTruthy());
  return view;
}

async function makeChange(container: HTMLElement) {
  const input = screen.getByLabelText('Уровень') as HTMLInputElement;
  fireEvent.change(input, { target: { value: '50' } });
  fireEvent.blur(input);
  fireEvent.click(container.querySelector(`[data-node-id="${nodeId}"]`)!);
  await waitFor(() => expect(saveBtn().disabled).toBe(false));
}

describe('окно редактора: сохранение', () => {
  it('шапка: метка источника, имя, уровень; вкладки «Персонаж» и «Характеристики»; «Сохранить» без правок неактивна', async () => {
    await loadApp(makePlatform().platform);
    expect(screen.getAllByRole('img', { name: 'Local' })[0]).toBeTruthy();
    expect(screen.getAllByRole('tab')).toHaveLength(4); // Персонаж, Характеристики, Рецепты, Мир
    expect(screen.getByRole('tab', { name: 'Персонаж' })).toBeTruthy();
    expect(saveBtn().disabled).toBe(true);
    expect(screen.getByText('Нет изменений')).toBeTruthy();
    // «Бэкап перед каждым сохранением» — теперь в «Что умеет», строка состояния без него (02.12)
    expect(screen.queryByText('Бэкап перед каждым сохранением')).toBeNull();
    expect(screen.queryByText('Неофициальный редактор')).toBeNull();
  });

  it('правка → «Сохранить» активна → диалог перечисляет изменение → writeSave получает валидный сейв', async () => {
    const { platform, writeSave } = makePlatform();
    const { container } = await loadApp(platform);
    await makeChange(container);
    fireEvent.click(saveBtn());
    const dlg = await screen.findByRole('dialog');
    expect(within(dlg).getByText(/Уровень: \d+ → 50/)).toBeTruthy();
    expect(within(dlg).getByText(/Узлы навыков: \+1 \/ −0/)).toBeTruthy();
    // безопасный фокус: «Отмена»
    expect(document.activeElement?.textContent).toContain('Отмена');
    fireEvent.click(within(dlg).getByRole('button', { name: 'Сохранить' }));
    await waitFor(() => expect(writeSave).toHaveBeenCalledTimes(1));
    const [path, , written] = writeSave.mock.calls[0];
    expect(path).toBe('preview/character0.ksd');
    const reopened = await openCharacter(buildBytes(bytes, written), cat);
    expect(reopened.readOnly).toBeNull();
    expect(JSON.stringify(reopened.character.skills)).toBe(expectedSkills);
    expect(reopened.character.level).toBe(50);
    // после записи: путь бэкапа в строке состояния, состояние чистое
    await waitFor(() => expect(screen.getByText(/Бэкап: preview\/character0\.ksd\.backup-1/)).toBeTruthy());
    await waitFor(() => expect(saveBtn().disabled).toBe(true));
  });

  it('две записи подряд без переоткрытия: вторая, с новой правкой, тоже проходит', async () => {
    const { platform, writeSave } = makePlatform();
    const { container } = await loadApp(platform);
    await makeChange(container);
    const confirm = async () => {
      fireEvent.click(saveBtn());
      fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: 'Сохранить' }));
    };
    await confirm();
    await waitFor(() => expect(writeSave).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(saveBtn().disabled).toBe(true));
    const input = screen.getByLabelText('Уровень') as HTMLInputElement;
    fireEvent.change(input, { target: { value: '49' } });
    fireEvent.blur(input);
    await waitFor(() => expect(saveBtn().disabled).toBe(false));
    await confirm();
    await waitFor(() => expect(writeSave).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(saveBtn().disabled).toBe(true));
    expect(screen.queryByText(/Не хватает места/)).toBeNull();
    expect((await platform.openSave('preview/character0.ksd')).sha256).toBe((await writeSave.mock.results[1].value).sha256);
  });

  it('ошибка записи: окно с понятной причиной, строки внизу нет; «Скопировать» — служебный текст, кнопка гаснет', async () => {
    const copied: string[] = [];
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async (s: string) => { copied.push(s); } } });
    const { platform } = makePlatform({ writeSave: async () => { throw new Error('disk-full|Нет места на диске (os error 112)'); } });
    const { container } = await loadApp(platform);
    await makeChange(container);
    fireEvent.click(saveBtn());
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: 'Сохранить' }));
    const lines = await screen.findAllByTestId('refusal-text');
    expect(lines.map((l) => l.textContent)).toEqual(['На диске не хватает места. Освободите место и сохраните ещё раз. Сейв не изменён.']);
    expect(screen.getByText('Сейв не записан')).toBeTruthy();
    // технический текст на экран не попадает, строки об ошибке внизу нет
    expect(document.body.textContent).not.toContain('os error');
    expect(screen.queryByRole('alert')).toBeNull();
    const copy = screen.getByRole('button', { name: 'Скопировать' }) as HTMLButtonElement;
    fireEvent.click(copy);
    await waitFor(() => expect(copy.disabled).toBe(true));
    expect(copied).toHaveLength(1);
    expect(copied[0]).toContain('Code: disk-full');
    expect(copied[0]).toContain('Details: Нет места на диске (os error 112)');
    expect(copied[0]).toContain('Write: character');
    fireEvent.click(screen.getByRole('button', { name: 'ОК' }));
    await waitFor(() => expect(screen.queryByTestId('refusal-text')).toBeNull());
    expect(saveBtn().disabled).toBe(false);
  });

  it('отказ без понятной причины: общая фраза и подсказка «Скопировать»', async () => {
    const { platform } = makePlatform({ writeSave: async () => { throw new Error('build-failed|player_character: skill 0x12 repeated'); } });
    const { container } = await loadApp(platform);
    await makeChange(container);
    fireEvent.click(saveBtn());
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: 'Сохранить' }));
    const lines = await screen.findAllByTestId('refusal-text');
    expect(lines.map((l) => l.textContent)).toEqual([
      'Программа остановила запись. Сейв не изменён.',
      'Чтобы сообщить об этом, нажмите «Скопировать» и вставьте скопированный текст в своё сообщение.',
    ]);
    expect(document.body.textContent).not.toContain('build-failed');
  });

  it('во время записи смена слота и бэкапы недоступны', async () => {
    let finish!: () => void;
    const { platform } = makePlatform();
    const real = platform.writeSave;
    platform.writeSave = (p, b, sha) => new Promise((res) => { finish = () => void real(p, b, sha).then(res); });
    const { container } = await loadApp(platform);
    await makeChange(container);
    fireEvent.click(saveBtn());
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: 'Сохранить' }));
    const slotBtn = screen.getByRole('button', { name: /Сменить сейв/ }) as HTMLButtonElement;
    await waitFor(() => expect(slotBtn.disabled).toBe(true));
    expect((screen.getByRole('button', { name: 'Бэкапы' }) as HTMLButtonElement).disabled).toBe(true);
    await act(async () => { finish(); });
    await waitFor(() => expect(slotBtn.disabled).toBe(false));
    await waitFor(() => expect(saveBtn().disabled).toBe(true));
  });

  it('игру запустили при открытом окне «Сохранить»: запись не вызывается', async () => {
    const st = { running: false };
    const { platform, writeSave } = makePlatform({ gameRunning: async () => st.running });
    const { container } = await loadApp(platform);
    await makeChange(container);
    fireEvent.click(saveBtn());
    const dlg = await screen.findByRole('dialog');
    st.running = true;
    await waitFor(() => expect(screen.getAllByText('Закройте Enshrouded, чтобы сохранить').length).toBeGreaterThan(0), { timeout: 5000 });
    // кнопка в уже открытом окне подтверждения нажимается — запись всё равно не идёт
    fireEvent.click(within(dlg).getByRole('button', { name: 'Сохранить' }));
    await act(async () => {});
    expect(writeSave).not.toHaveBeenCalled();
    expect(screen.getByRole('alert').textContent).toContain('Закройте Enshrouded');
  }, 10000);

  it('Ctrl+Z / Ctrl+Y откатывают и возвращают правки', async () => {
    const { container } = await loadApp(makePlatform().platform);
    await makeChange(container);
    fireEvent.keyDown(document, { key: 'z', code: 'KeyZ', ctrlKey: true });
    fireEvent.keyDown(document, { key: 'z', code: 'KeyZ', ctrlKey: true });
    await waitFor(() => expect(saveBtn().disabled).toBe(true));
    fireEvent.keyDown(document, { key: 'y', code: 'KeyY', ctrlKey: true });
    await waitFor(() => expect(saveBtn().disabled).toBe(false)); // вернулась первая правка (уровень)
  });

  it('«Сохранить» смотрит ту же проверку, что запись (save_check): запущенная игра или сервер закрывают кнопку', async () => {
    let refuse: string | null = 'game-running|enshrouded_server.exe';
    const saveCheck = vi.fn(async () => { if (refuse) throw new Error(refuse); });
    const { container } = await loadApp(makePlatform({ saveCheck }).platform);
    expect(saveCheck).not.toHaveBeenCalled(); // без правок проверять нечего
    const input = screen.getByLabelText('Уровень') as HTMLInputElement;
    fireEvent.change(input, { target: { value: '50' } });
    fireEvent.blur(input);
    fireEvent.click(container.querySelector(`[data-node-id="${nodeId}"]`)!);
    await waitFor(() => expect(screen.getAllByText('Закройте выделенный сервер Enshrouded, чтобы сохранить мир').length).toBeGreaterThan(0));
    expect(saveBtn().disabled).toBe(true);
    expect(saveCheck).toHaveBeenCalledWith(false); // правка только персонажа — мир не пишется
    refuse = 'game-check-failed|enshrouded.exe: access denied'; // не удалось проверить — кнопку не закрываем, проверит запись
    await waitFor(() => expect(saveBtn().disabled).toBe(false), { timeout: 5000 });
    refuse = 'game-running|enshrouded.exe';
    await waitFor(() => expect(saveBtn().disabled).toBe(true), { timeout: 5000 });
    expect(screen.getAllByText('Закройте Enshrouded, чтобы сохранить').length).toBeGreaterThan(0);
  }, 20000);

  it('doc.readOnly: «Сохранить» неактивна, причина видна (Review Focus 1)', async () => {
    forced.readOnly = 'пересборка не совпала';
    const { container } = await loadApp(makePlatform().platform);
    expect(saveBtn().disabled).toBe(true);
    expect(screen.getAllByText(/Сейв открыт только для чтения/).length).toBeGreaterThan(0);
    // правки в режиме чтения тоже не проходят
    fireEvent.click(container.querySelector(`[data-node-id="${nodeId}"]`)!);
    expect(saveBtn().disabled).toBe(true);
  });

  it('выход с несохранёнными правками спрашивает подтверждение (beforeunload)', async () => {
    const { container } = await loadApp(makePlatform().platform);
    const clean = new Event('beforeunload', { cancelable: true });
    window.dispatchEvent(clean);
    expect(clean.defaultPrevented).toBe(false);
    await makeChange(container);
    const dirty = new Event('beforeunload', { cancelable: true });
    window.dispatchEvent(dirty);
    expect(dirty.defaultPrevented).toBe(true);
  });

  it('смена слота с несохранёнными правками спрашивает подтверждение', async () => {
    const { container } = await loadApp(makePlatform().platform);
    await makeChange(container);
    fireEvent.click(screen.getByRole('button', { name: /Сменить сейв/ }));
    const picker = await screen.findByRole('dialog');
    expect(within(picker).getAllByRole('img', { name: 'Local' })[0]).toBeTruthy();
    fireEvent.click(await within(picker).findByRole('button', { name: /Тест/ }));
    const ask = await screen.findByRole('dialog');
    expect(within(ask).getByText('Несохранённые изменения')).toBeTruthy();
    fireEvent.click(within(ask).getByRole('button', { name: 'Отмена' }));
    expect(saveBtn().disabled).toBe(false); // правки на месте
    fireEvent.click(screen.getByRole('button', { name: /Сменить сейв/ }));
    fireEvent.click(await within(await screen.findByRole('dialog')).findByRole('button', { name: /Тест/ }));
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: 'Продолжить без сохранения' }));
    await waitFor(() => expect(saveBtn().disabled).toBe(true)); // открыт заново, правок нет
  });

  it('игру запустили при открытом сейве: сразу «Трейнер», «Сохранить» заблокирована; игру закрыли — правки целы', async () => {
    const st = { running: false };
    const { platform } = makePlatform({ gameRunning: async () => st.running });
    const { container } = await loadApp(platform);
    await makeChange(container);
    expect(saveBtn().disabled).toBe(false);
    st.running = true;
    // Окно уходит на «Трейнер», редактор неактивен (35d823e); кнопки редактора скрыты, но заблокированы с причиной.
    await waitFor(() => expect(screen.getByTestId('mode-trainer').getAttribute('aria-pressed')).toBe('true'), { timeout: 5000 });
    expect((screen.getByTestId('mode-editor') as HTMLButtonElement).disabled).toBe(true);
    const hiddenSave = screen.getByRole('button', { name: 'Сохранить', hidden: true }) as HTMLButtonElement;
    expect(hiddenSave.disabled).toBe(true);
    expect(screen.getByText('Закройте Enshrouded, чтобы сохранить')).toBeTruthy();
    // Игру закрыли — снова редактор, несохранённые правки на месте, «Сохранить» доступна.
    st.running = false;
    await waitFor(() => expect(screen.getByTestId('mode-editor').getAttribute('aria-pressed')).toBe('true'), { timeout: 5000 });
    expect(saveBtn().disabled).toBe(false);
  }, 15000);

  it('игра сохранила слот, пока была запущена: правки не затирают свежий сейв', async () => {
    const st = { running: false };
    const { platform, writeSave } = makePlatform({ gameRunning: async () => st.running });
    const { container } = await loadApp(platform);
    await makeChange(container);
    st.running = true;
    await waitFor(() => expect(screen.getByTestId('mode-trainer').getAttribute('aria-pressed')).toBe('true'), { timeout: 5000 });
    // «игра сохранила»: файл на диске уже другой
    const path = 'preview/character0.ksd';
    const cur = await platform.openSave(path);
    const ch = bodyOf(cur.model!, 'player_character', 'character')!;
    const gameModel = { ...cur.model!, blocks: cur.model!.blocks.map((b) => (b.name === 'player_character' ? { ...b, body: { ...ch, xp: ch.xp + 1 } } : b)) };
    await writeSave.getMockImplementation()!(path, cur.sha256, gameModel);
    const gameSha = (await platform.openSave(path)).sha256;
    writeSave.mockClear();
    st.running = false;
    await waitFor(() => expect(screen.getByTestId('mode-editor').getAttribute('aria-pressed')).toBe('true'), { timeout: 5000 });
    expect(screen.getByRole('alert').textContent).toContain('Игра могла сохранить этот слот');
    fireEvent.click(saveBtn());
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: 'Сохранить' }));
    await waitFor(() => expect(screen.getAllByTestId('refusal-text')[0]!.textContent).toContain('Игра сохранила этот файл'));
    expect((await platform.openSave(path)).sha256).toBe(gameSha);
    expect(writeSave).toHaveBeenCalledTimes(1);
  }, 15000);

  it('игру закрыли без правок в редакторе: слот перечитывается сам', async () => {
    const st = { running: false };
    const { platform } = makePlatform({ gameRunning: async () => st.running });
    await loadApp(platform);
    const read = vi.spyOn(platform, 'openSave');
    st.running = true;
    await waitFor(() => expect(screen.getByTestId('mode-trainer').getAttribute('aria-pressed')).toBe('true'), { timeout: 5000 });
    read.mockClear();
    st.running = false;
    await waitFor(() => expect(read.mock.calls.some((c) => c[0] === 'preview/character0.ksd')).toBe(true), { timeout: 5000 });
  }, 15000);

  it('бэкапы: список, восстановление через подтверждение', async () => {
    const { platform } = makePlatform();
    const { container } = await loadApp(platform);
    await makeChange(container);
    fireEvent.click(saveBtn());
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: 'Сохранить' }));
    await waitFor(() => expect(saveBtn().disabled).toBe(true));
    const restore = vi.spyOn(platform, 'restoreBackup');
    // «Сохранить» неактивна и во время записи: ждём конца записи — «Бэкапы» снова активна (иначе клик теряется)
    await waitFor(() => expect((screen.getByRole('button', { name: 'Бэкапы' }) as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(screen.getByRole('button', { name: 'Бэкапы' }));
    const dlg = await screen.findByRole('dialog');
    fireEvent.click(await within(dlg).findByRole('button', { name: 'Восстановить' }));
    fireEvent.click(within(await screen.findAllByRole('dialog').then((l) => l[l.length - 1])).getByRole('button', { name: 'Восстановить' }));
    await waitFor(() => expect(restore).toHaveBeenCalledTimes(1));
    expect(restore.mock.calls[0][1]).toBe('preview/character0.ksd');
    await act(async () => {});
  });
});

describe('список изменений в диалоге сохранения', () => {
  it('флаги Корней и Колодцев: предупреждение и достижения Steam', async () => {
    const { describeChanges } = await import('../../src/ui/shell/save-diff');
    const { setPointSource } = await import('../../src/core/rules/skill-points');
    const doc = await openCharacter(bytes, cat);
    const base = { skills: doc.character.skills, knowledge: doc.knowledge, level: doc.character.level, xp: doc.character.xp, main: doc.character.main, extra: doc.character.extra, equipment: doc.character.equipment, worldKnowledge: null, worldFlame: null, fogOpen: false };
    let k = doc.knowledge;
    for (const f of cat.knowledge.skillPointFlags) k = setPointSource(k, f.id, true, cat);
    const d = describeChanges(base, { ...base, knowledge: k }, cat, 'ru');
    expect(d.hasFlagChanges).toBe(true);
    expect(d.achievements).toBeGreaterThan(0);
    expect(d.items.some((s) => s.includes('считаться пройденными'))).toBe(true);
    const none = describeChanges(base, base, cat, 'ru');
    expect(none.hasFlagChanges).toBe(false);
    expect(none.items.some((s) => s.includes('считаться пройденными'))).toBe(false);
  });
});
