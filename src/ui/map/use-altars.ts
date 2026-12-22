// Свои алтари Пламени на карте — всегда (решение 03.12), не только в «Онлайн».
// Мир — тот, что выбран для открытого сейва (как на «Сундуках»), а не мир с тем же номером: номер мира
// не связан с номером персонажа (issue #3). Мир не выбран — алтарей нет.
// Без «Онлайн»: мир читается один раз (при открытии слота или смене мира). В «Онлайн»: раз в 10 с
// перечитываем (только чтение блоков баз; можно и при запущенной игре) — новый алтарь появится после того,
// как игра сохранит мир. В «Онлайн» без открытого сейва берём мир последнего сохранённого слота — тем же выбором.
// null — мир ещё не прочитан (или читать нечего).
import { useEffect, useState } from 'react';
import { altarsOf, BASE_BLOCKS, type Altar } from '../../core/save/bases';
import type { Platform } from '../../platform/types';
import { worldForCharacter } from '../world-choice';

const POLL_MS = 10_000;

/** Мир последнего сохранённого слота (для «Онлайн» без открытого сейва). */
export async function latestWorld(platform: Platform): Promise<string | null> {
  const slots = await platform.listSaves();
  const last = [...slots].filter((s) => !s.problem).sort((a, b) => b.modified - a.modified)[0];
  return last ? worldForCharacter(platform, last.path) : null;
}

/** `slotPath` — открытый сейв; `worldPath` — мир, выбранный для него (null — не выбран). */
export function useAltars(platform: Platform, slotPath: string | null, worldPath: string | null, on: boolean): Altar[] | null {
  const [altars, setAltars] = useState<Altar[] | null>(null);
  useEffect(() => {
    if (!slotPath && !on) return;
    if (slotPath && !worldPath) return;
    let closed = false, busy = false;
    const read = async () => {
      if (busy) return;
      busy = true;
      try {
        const world = slotPath ? worldPath : await latestWorld(platform);
        if (!world) return;
        const found = altarsOf(await platform.openSave(world, { payloads: BASE_BLOCKS, model: false }));
        if (!closed) setAltars(found);
      } catch { /* мира нет или игра его пишет — остаётся прежнее */ } finally { busy = false; }
    };
    void read();
    const id = on ? setInterval(() => void read(), POLL_MS) : null;
    return () => { closed = true; if (id) clearInterval(id); setAltars(null); };
  }, [platform, slotPath, worldPath, on]);
  return altars;
}
