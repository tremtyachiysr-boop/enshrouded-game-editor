// @vitest-environment jsdom
// Языки программы (решения пользователя 21.12): все 15 языков игры, порядок списка, язык по умолчанию,
// полнота переводов и выпадающий список.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { LANGS, loadLang, t, type Lang } from '../../src/i18n';
import { baseTexts } from '../../src/i18n/base';
import { EXTRA } from '../../src/i18n/locales';
import { locaText, pairText } from '../../src/core/data/game-text';
import { loadoutText } from '../../src/ui/character/loadout-text';
import { worldText } from '../../src/ui/world/world-text';
import { errorText } from '../../src/i18n/errors';
import { LangSelect } from '../../src/ui/kit';
import locaEn from '../../src/data/loca.en.json';

afterEach(cleanup);

const vars = (s: string) => (s.match(/\{\w+\}/g) ?? []).sort().join(' ');

describe('языки программы', () => {
  it('15 языков игры: английский первый, дальше латиница по алфавиту, потом другие письменности', () => {
    expect(LANGS.map((l) => l.name)).toEqual([
      'English', 'Deutsch', 'Español', 'Français', 'Italiano', 'Polski', 'Português (Brasil)', 'Türkçe',
      'Русский', 'Українська', 'ไทย', '日本語', '简体中文', '繁體中文', '한국어',
    ]);
    expect(LANGS.map((l) => l.game).sort()).toEqual(
      ['De_De', 'En_Us', 'Es_Es', 'Fr_Fr', 'It_It', 'Ja_Jp', 'Ko_Kr', 'Pl_Pl', 'Pt_Br', 'Ru_Ru', 'Th_Th', 'Tr_Tr', 'Uk_Ua', 'Zh_Cn', 'Zh_Tw'],
    );
    const latin = LANGS.slice(1).filter((l) => /^[A-Za-z]/.test(l.name)).map((l) => l.name);
    expect(latin).toEqual([...latin].sort((a, b) => a.localeCompare(b, 'en')));
    expect(new Set(LANGS.map((l) => l.short)).size).toBe(15);
  });

  it('по умолчанию английский; неизвестное сохранённое значение — тоже английский', () => {
    const store = new Map<string, string>();
    vi.stubGlobal('localStorage', { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, v); } });
    expect(loadLang()).toBe('en');
    store.set('lang', 'xx');
    expect(loadLang()).toBe('en');
    store.set('lang', 'zh-tw');
    expect(loadLang()).toBe('zh-tw');
    vi.unstubAllGlobals();
  });

  it('русский и английский: одинаковые ключи и подстановки', () => {
    const en = baseTexts('en'), ru = baseTexts('ru');
    expect(Object.keys(ru).sort()).toEqual(Object.keys(en).sort());
    for (const k of Object.keys(en)) expect(`${k} ${vars(ru[k]!)}`).toBe(`${k} ${vars(en[k]!)}`);
  });

  it('у каждого из 13 остальных языков переведены все строки, подстановки {…} те же', () => {
    const en = baseTexts('en');
    const keys = Object.keys(en).sort();
    for (const l of LANGS) {
      if (l.code === 'en' || l.code === 'ru') continue;
      const d = EXTRA[l.code]!;
      expect(Object.keys(d).sort(), l.code).toEqual(keys);
      for (const k of keys) {
        expect(d[k]!.trim().length, `${l.code} ${k}`).toBeGreaterThan(0);
        expect(`${l.code} ${k} ${vars(d[k]!)}`).toBe(`${l.code} ${k} ${vars(en[k]!)}`);
      }
    }
  });

  it('тексты программы берутся на выбранном языке', () => {
    expect(t('tab.character', 'de')).toBe(EXTRA.de!['m:tab.character']);
    expect(t('tab.character', 'de')).not.toBe(t('tab.character', 'en'));
    expect(worldText('ja').tab).toBe(EXTRA.ja!['w:tab']);
    expect(loadoutText('ko').title).toBe(EXTRA.ko!['lo:title']);
    expect(errorText(new Error('неизвестно'), 'fr', 'open')).toBe(EXTRA.fr!['ef:open']);
    expect(t('app.points', 'th', { n: 7 })).toContain('7');
  });

  it('названия из игры — на выбранном языке; нет строки — английская', () => {
    const key = Object.keys(locaEn).find((k) => !k.startsWith('en:') && locaText(k, 'de') && locaText(k, 'de') !== locaText(k, 'en'))!;
    expect(key).toBeTruthy();
    for (const l of LANGS) expect(locaText(key, l.code as Lang), l.code).toBeTruthy();
    expect(pairText({ ru: 'Нет такого', en: 'No such name 123' }, 'de')).toBe('No such name 123');
    expect(pairText({ ru: 'Нет такого', en: 'No such name 123' }, 'ru')).toBe('Нет такого');
  });
});

describe('выпадающий список языка', () => {
  it('на кнопке код языка; список открывается по нажатию и показывает 15 языков по порядку', () => {
    render(<LangSelect lang="en" onLang={() => {}} label="Language" />);
    expect(screen.getByTestId('lang-button').textContent).toBe('EN');
    expect(screen.queryByTestId('lang-list')).toBeNull();
    fireEvent.click(screen.getByTestId('lang-button'));
    const names = screen.getAllByRole('option').map((o) => o.textContent);
    expect(names).toEqual(LANGS.map((l) => `${l.short}${l.name}`));
    expect(screen.getByRole('option', { selected: true }).textContent).toContain('English');
  });

  it('выбор языка закрывает список и сообщает язык', () => {
    const onLang = vi.fn();
    render(<LangSelect lang="en" onLang={onLang} label="Language" />);
    fireEvent.click(screen.getByTestId('lang-button'));
    fireEvent.click(screen.getByRole('option', { name: /日本語/ }));
    expect(onLang).toHaveBeenCalledWith('ja');
    expect(screen.queryByTestId('lang-list')).toBeNull();
  });

  it('закрывается щелчком мимо и клавишей Esc', () => {
    render(<div><LangSelect lang="ru" onLang={() => {}} label="Язык" /><p data-testid="out">мимо</p></div>);
    fireEvent.click(screen.getByTestId('lang-button'));
    fireEvent.pointerDown(screen.getByTestId('out'));
    expect(screen.queryByTestId('lang-list')).toBeNull();
    fireEvent.click(screen.getByTestId('lang-button'));
    expect(screen.getByTestId('lang-list')).toBeTruthy();
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(screen.queryByTestId('lang-list')).toBeNull();
  });
});
