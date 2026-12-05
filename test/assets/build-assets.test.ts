import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { ASSETS as GAME_ASSETS } from '../../scripts/lib/paths';
import { loadCatalog } from '../../src/core/data/catalog';
import manifest from '../../src/assets/manifest.json';
import { UI_NAMES, pickByName, skillFileName } from '../../scripts/lib/asset-select';

const ASSETS = join(__dirname, '..', '..', 'src', 'assets');
const cat = loadCatalog();
const game = JSON.parse(readFileSync(join(GAME_ASSETS, 'manifest.json'), 'utf8')) as {
  textures: { guid: string; name: string }[];
};
const nameByGuid = new Map(game.textures.map((t) => [t.guid, t.name]));

function dirSize(dir: string): number {
  let sum = 0;
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    const p = join(dir, e.name);
    sum += e.isDirectory() ? dirSize(p) : statSync(p).size;
  }
  return sum;
}

describe('выбор текстур', () => {
  const t = (name: string, guid: string) => ({ name, guid, file: `ui/${name}.png` });
  it('одноимённые текстуры с разными GUID — ошибка', () => {
    expect(() => pickByName([t('a', 'g1'), t('a', 'g2')], 'a')).toThrow(/неоднозначно/);
  });
  it('нет текстуры — ошибка; один GUID дважды — ок', () => {
    expect(() => pickByName([t('a', 'g1')], 'b')).toThrow();
    expect(pickByName([t('a', 'g1'), t('a', 'g1')], 'a').guid).toBe('g1');
  });
  it('файлы навыков с одним именем и разными GUID не совпадают', () => {
    expect(skillFileName(t('x', 'aaaaaaaa-1'))).not.toBe(skillFileName(t('x', 'bbbbbbbb-1')));
  });
});

describe('assets', () => {
  it('все имена из набора ui есть и файлы существуют', () => {
    for (const n of UI_NAMES) {
      const rel = (manifest.ui as Record<string, string>)[n];
      expect(rel, n).toBeTruthy();
      expect(existsSync(join(ASSETS, rel!)), n).toBe(true);
    }
  });

  it('иконки навыков: у каждого узла с icon оба файла в manifest.skills', () => {
    const withIcon = [...cat.skillNodes.values()].filter((n) => n.icon);
    expect(withIcon.length).toBeGreaterThan(0);
    for (const n of withIcon) expect(['ActiveSkill', 'PassiveSkill'], String(n.id)).toContain(n.type);
    for (const n of withIcon) {
      const e = (manifest.skills as Record<string, { active: string; inactive: string }>)[String(n.id)];
      expect(e, String(n.id)).toBeTruthy();
      expect(existsSync(join(ASSETS, e!.active))).toBe(true);
      expect(existsSync(join(ASSETS, e!.inactive))).toBe(true);
    }
  });

  it('Телепортация 3243069428 -> blink_unlocked / blink_out_of_reach', () => {
    const n = cat.skillNodes.get(3243069428)!;
    expect(nameByGuid.get(n.icon!.active)).toBe('blink_unlocked');
    expect(nameByGuid.get(n.icon!.inactive)).toBe('blink_out_of_reach');
    const e = (manifest.skills as Record<string, { active: string; inactive: string }>)['3243069428']!;
    expect(e.active).toContain('blink_unlocked');
    expect(e.inactive).toContain('blink_out_of_reach');
  });

  it('шрифты: 4 Noto Serif и 2 Harmonique скопированы', () => {
    const fonts = manifest.fonts as Record<string, string>;
    const keys = ['NotoSerif-Regular', 'NotoSerif-Bold', 'NotoSerif-Italic', 'NotoSerif-BoldItalic',
      'Harmonique-Regular', 'Harmonique-Bold'];
    for (const k of keys) {
      expect(fonts[k], k).toBeTruthy();
      expect(existsSync(join(ASSETS, fonts[k]!)), k).toBe(true);
    }
  });

  // 29.11: +16 МБ плиток карты 2 м/1 м (план B, одобрено пользователем) и текстуры земли — порог поднят с 40 до 60 МБ
  it('общий размер src/assets < 60 МБ', () => {
    expect(dirSize(ASSETS)).toBeLessThan(60 * 1024 * 1024);
  });
});
