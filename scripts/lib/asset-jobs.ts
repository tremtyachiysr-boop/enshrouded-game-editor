// Какие картинки игры нужны программе и куда их класть (без побочных эффектов, без node:*):
// общий список для `ens patch` (scripts/build-assets.ts, build-item-icons.ts) и для первого запуска программы
// (src/boot/data-worker.ts → Rust рисует их прямо из игры). Пути `out` — относительно src/assets (или кэша).
import type { ItemDef, SkillNodeDef } from '../../src/core/data/types';
import { FONTS, UI_NAMES, pickByName, skillFileName, type Texture } from './asset-select';

export type TexJob = {
  /** Файл текстуры в манифесте `ens assets ui` (`ui/<имя>.png`). */
  src: string;
  out: string;
  contain?: number;
  quality: number;
  alphaQuality: number;
};

/** Текстуры интерфейса и иконки навыков: задания + `manifest.json` (ui, skills). */
export function uiSkillJobs(textures: Texture[], nodes: SkillNodeDef[]): {
  jobs: TexJob[];
  ui: Record<string, string>;
  skills: Record<number, { active: string; inactive: string }>;
} {
  const byGuid = new Map(textures.map((t) => [t.guid, t]));
  const jobs: TexJob[] = [];
  const add = (t: Texture, out: string) => {
    // Текстура без файла — игра поменяла устройство: это «версия не поддерживается», а не пропуск.
    if (!t.file) throw new Error(`Текстура ${t.name} не читается`);
    jobs.push({ src: t.file, out, quality: 90, alphaQuality: 100 });
  };
  const ui: Record<string, string> = {};
  for (const name of UI_NAMES) {
    const t = pickByName(textures, name);
    ui[name] = `ui/${name}.webp`;
    add(t, ui[name]);
  }
  const skills: Record<number, { active: string; inactive: string }> = {};
  const done = new Set<string>(); // текстура может повторяться у нескольких узлов
  const skillFile = (guid: string): string => {
    const t = byGuid.get(guid);
    if (!t) throw new Error(`Нет текстуры с GUID ${guid}`);
    const rel = skillFileName(t);
    if (!done.has(rel)) {
      done.add(rel);
      add(t, rel);
    }
    return rel;
  };
  for (const n of nodes) {
    if (!n.icon) continue;
    skills[n.id] = { active: skillFile(n.icon.active), inactive: skillFile(n.icon.inactive) };
  }
  return { jobs, ui, skills };
}

/** Иконки предметов: `<debugName>_icon` → `items/<id>.webp` (вписать в 128×128) + `items/index.json`. */
export function itemIconJobs(textures: Texture[], items: ItemDef[]): { jobs: TexJob[]; index: Record<string, string> } {
  const byName = new Map<string, Texture>();
  // Только читаемые текстуры (с файлом): иначе предмет просто останется без иконки.
  for (const t of textures) if (t.file && t.name.endsWith('_icon') && !byName.has(t.name)) byName.set(t.name, t);
  const jobs: TexJob[] = [];
  const index: Record<string, string> = {};
  for (const it of items) {
    const tex = byName.get(`${it.debugName}_icon`);
    if (!tex) continue;
    jobs.push({ src: tex.file, out: `items/${it.id}.webp`, contain: 128, quality: 80, alphaQuality: 90 });
    index[String(it.id)] = `${it.id}.webp`;
  }
  const sorted = Object.fromEntries(Object.entries(index).sort(([a], [b]) => Number(a) - Number(b)));
  return { jobs, index: sorted };
}

/** Шрифт игры для кэша: номер в таблице шрифтов игры → `fonts/<имя>`. */
export type FontJob = { index: number; out: string };

/** Шрифты игры, которые программа берёт из игры (Harmonique; Noto Serif вшит в программу). */
export function gameFontJobs(): FontJob[] {
  return Object.entries(FONTS)
    .filter(([key]) => key.startsWith('Harmonique'))
    .map(([key, file]) => ({ index: Number(file.slice(0, file.indexOf('.'))), out: `fonts/${key}${file.slice(file.indexOf('.'))}` }));
}
