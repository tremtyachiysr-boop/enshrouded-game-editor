// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest';
import { installAppLike, isBrowserKey } from '../../src/ui/shell/app-like';

const key = (key: string, code = '', mods: Partial<Record<'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey', boolean>> = {}) =>
  ({ key, code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods });

let off: (() => void) | null = null;
afterEach(() => { off?.(); off = null; document.body.innerHTML = ''; });

describe('окно как программа', () => {
  it('браузерные клавиши заглушены, клавиши программы — нет', () => {
    for (const k of [key('F5'), key('r', 'KeyR', { ctrlKey: true }), key('к', 'KeyR', { ctrlKey: true }), key('p', 'KeyP', { ctrlKey: true }),
      key('s', 'KeyS', { ctrlKey: true }), key('f', 'KeyF', { ctrlKey: true }), key('u', 'KeyU', { ctrlKey: true }),
      key('ArrowLeft', 'ArrowLeft', { altKey: true }), key('ArrowRight', 'ArrowRight', { altKey: true })]) {
      expect(isBrowserKey(k, true), JSON.stringify(k)).toBe(true);
    }
    for (const k of [key('z', 'KeyZ', { ctrlKey: true }), key('y', 'KeyY', { ctrlKey: true }), key('c', 'KeyC', { ctrlKey: true }),
      key('v', 'KeyV', { ctrlKey: true }), key('x', 'KeyX', { ctrlKey: true }), key('a', 'KeyA', { ctrlKey: true }), key('Escape'), key('Enter')]) {
      expect(isBrowserKey(k, false), JSON.stringify(k)).toBe(false);
    }
  });
  it('инструменты разработчика — только в отладке', () => {
    expect(isBrowserKey(key('F12'), true)).toBe(false);
    expect(isBrowserKey(key('F12'), false)).toBe(true);
    expect(isBrowserKey(key('I', 'KeyI', { ctrlKey: true, shiftKey: true }), true)).toBe(false);
    expect(isBrowserKey(key('I', 'KeyI', { ctrlKey: true, shiftKey: true }), false)).toBe(true);
  });
  it('правый клик: меню нет нигде, и в полях ввода тоже', () => {
    off = installAppLike(window, false);
    document.body.innerHTML = '<div id="d">текст</div><input id="i" type="text"><input id="b" type="checkbox">';
    const menu = (id: string) => {
      const ev = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
      document.getElementById(id)!.dispatchEvent(ev);
      return ev.defaultPrevented;
    };
    expect(menu('d')).toBe(true);
    expect(menu('i')).toBe(true);
    expect(menu('b')).toBe(true);
    const ev = new KeyboardEvent('keydown', { key: 'F5', cancelable: true, bubbles: true });
    document.body.dispatchEvent(ev);
    expect(ev.defaultPrevented).toBe(true);
  });
});
