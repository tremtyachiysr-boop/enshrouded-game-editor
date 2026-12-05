// Связь с игрой для «Онлайн» на карте и для трейнера. Служба чтения в программе одна: её держат все,
// кто подписан (счётчик), а останавливается она, только когда ушёл последний. Иначе выключение «Онлайн»
// на карте или уход со страницы трейнера обрывали бы связь другому — и снимали включённый трейнер.
import { useEffect, useRef, useState } from 'react';
import type { LiveAttributes, LivePlatform, LivePlayer, LiveStatus, TrainerState } from '../../platform/types';

export type LiveView = {
  status: LiveStatus | null;
  /** Позиция — только пока статус «на связи». */
  player: LivePlayer | null;
  /** Показатели игрока — только при attributes:true и пока статус «на связи». */
  attributes: LiveAttributes | null;
  /** Состояние записи трейнера (только при attributes:true). */
  trainer: TrainerState | null;
  /** Не удалось включить: текст ошибки. */
  failed: string | null;
};

/** Столько без новой позиции — метку убираем: старое место за настоящее не выдаём. */
const STALE_MS = 3000;

const OFF: LiveView = { status: null, player: null, attributes: null, trainer: null, failed: null };

// Команды запуска и остановки выполняются строго по очереди: быстрый щелчок «выкл-вкл» не должен
// поменять их местами.
const queues = new WeakMap<LivePlatform, Promise<unknown>>();
function inOrder(live: LivePlatform, job: () => Promise<unknown>): Promise<unknown> {
  const next = (queues.get(live) ?? Promise.resolve()).catch(() => {}).then(job);
  queues.set(live, next);
  return next;
}

/** Кто сейчас держит службу и в каком режиме она запущена. */
type Holders = { users: number; attrs: number; running: 'none' | 'plain' | 'attrs' };
const holders = new WeakMap<LivePlatform, Holders>();
const holdersOf = (live: LivePlatform): Holders => {
  let h = holders.get(live);
  if (!h) { h = { users: 0, attrs: 0, running: 'none' }; holders.set(live, h); }
  return h;
};

/** Привести службу к нужному режиму. Показатели нужны (трейнер) — запуск с ними; служба уже шла без
 *  показателей — перезапуск (трейнер в этот момент ещё не включён: он только подписывается). */
async function sync(live: LivePlatform): Promise<void> {
  const h = holdersOf(live);
  const want = h.users === 0 ? 'none' : h.attrs > 0 ? 'attrs' : 'plain';
  if (want === h.running || (want === 'plain' && h.running === 'attrs')) return;
  if (want === 'none' || h.running !== 'none') {
    h.running = 'none';
    await live.stop();
  }
  if (want === 'none') return;
  h.running = want;
  await (want === 'attrs' ? live.start({ attributes: true }) : live.start());
}

export function useLive(live: LivePlatform, on: boolean, opts?: { attributes?: boolean; onExit?: () => void }): LiveView {
  const withAttrs = !!opts?.attributes;
  // игра закрыта (процесса нет несколько проверок подряд) — вызывающий выключает свой переключатель
  const exitRef = useRef(opts?.onExit);
  exitRef.current = opts?.onExit;
  const [view, setView] = useState<LiveView>(OFF);
  useEffect(() => {
    if (!on) return;
    let closed = false;
    let unsubscribe: (() => void) | null = null;
    let stale: ReturnType<typeof setTimeout> | undefined;
    let staleAttrs: ReturnType<typeof setTimeout> | undefined;
    let held = false;
    inOrder(live, async () => {
      if (closed) return;
      const off = await live.subscribe({
        status: (status) => {
          if (!closed) setView((v) => ({ ...v, status, player: status.game === 'ready' ? v.player : null, attributes: status.game === 'ready' ? v.attributes : null, failed: null }));
        },
        player: (player) => {
          if (closed) return;
          clearTimeout(stale);
          stale = setTimeout(() => setView((v) => ({ ...v, player: null })), STALE_MS);
          setView((v) => (v.status?.game === 'ready' ? { ...v, player } : v));
        },
        attributes: (attributes) => {
          if (closed) return;
          clearTimeout(staleAttrs);
          staleAttrs = setTimeout(() => setView((v) => ({ ...v, attributes: null })), STALE_MS);
          setView((v) => (v.status?.game === 'ready' ? { ...v, attributes } : v));
        },
        exit: () => { if (!closed) exitRef.current?.(); },
        ...(withAttrs ? { trainer: (trainer: TrainerState) => { if (!closed) setView((v) => ({ ...v, trainer })); } } : {}),
      });
      if (closed) { off(); return; }
      unsubscribe = off;
      const h = holdersOf(live);
      h.users += 1;
      if (withAttrs) h.attrs += 1;
      held = true;
      await sync(live);
      // Состояние трейнера тоже шлётся только при смене: включённый раньше трейнер окно иначе не увидит.
      if (withAttrs) await live.trainer?.refresh?.().catch(() => {});
      // Служба шлёт статус только при смене: если её уже держал другой (трейнер), события не будет —
      // берём текущий сами. Пришедшее раньше событие новее ответа — его не перетираем.
      const now = await live.status();
      if (!closed) setView((v) => (v.status ? v : { ...v, status: now }));
    }).catch((e: unknown) => {
      if (!closed) setView({ ...OFF, failed: e instanceof Error ? e.message : String(e) });
    });
    return () => {
      closed = true;
      clearTimeout(stale);
      clearTimeout(staleAttrs);
      unsubscribe?.();
      unsubscribe = null;
      setView(OFF);
      void inOrder(live, async () => {
        if (!held) return;
        const h = holdersOf(live);
        h.users -= 1;
        if (withAttrs) h.attrs -= 1;
        await sync(live);
      }).catch(() => {});
    };
  }, [live, on, withAttrs]);
  return on ? view : OFF;
}
