// Мир, выбранный игроком для персонажа (выбор на «Сундуках» или «Открыть файл» с файлом мира).
// Номер мира не связан с номером персонажа (issue #3): все места, которым нужен мир сейва, берут этот выбор,
// а не мир «по номеру».
import { pickWorld } from '../core/save/world';
import type { Platform } from '../platform/types';

const WORLD_CHOICE_KEY = 'ens.worldFor';

export const loadWorldChoice = (character: string): string | null => {
  try { return (JSON.parse(localStorage.getItem(WORLD_CHOICE_KEY) ?? '{}') as Record<string, string>)[character] ?? null; } catch { return null; }
};

export const saveWorldChoice = (character: string, world: string) => {
  try {
    const all = JSON.parse(localStorage.getItem(WORLD_CHOICE_KEY) ?? '{}') as Record<string, string>;
    localStorage.setItem(WORLD_CHOICE_KEY, JSON.stringify({ ...all, [character]: world }));
  } catch { /* не страшно */ }
};

/** Мир персонажа так же, как при открытии сейва (`pickWorld`: выбранный, с тем же номером, единственный); null — не выбран. */
export async function worldForCharacter(platform: Platform, characterPath: string): Promise<string | null> {
  const worlds = platform.listWorlds ? await platform.listWorlds(characterPath).catch(() => null) : null;
  return pickWorld(characterPath, worlds, loadWorldChoice(characterPath));
}

/** Почему у открытого сейва нет мира: в папке нет миров или мир не выбран. null — мир есть. */
export function worldMissing(hasWorld: boolean, worlds: string[]): 'none' | 'choose' | null {
  if (hasWorld) return null;
  return worlds.length ? 'choose' : 'none';
}
