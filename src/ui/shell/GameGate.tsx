import { useEffect, useRef, useState, type ReactNode } from 'react';
import { t, type Lang } from '../../i18n';
import type { Platform } from '../../platform/types';
import { Panel } from '../kit';

const POLL_MS = 2000;

/**
 * Проверяет раз в 2 с, запущена ли игра. Пока она запущена и сейв не открыт (docOpen=false) —
 * экран «Закройте Enshrouded», сейв откроется сам. Если сейв открыт, он остаётся на экране,
 * а о смене состояния игры сообщает onRunning (хранилище блокирует «Сохранить»); только при изменении.
 */
export function GameGate({ platform, lang, docOpen = false, onRunning, children }: {
  platform: Platform; lang: Lang; docOpen?: boolean; onRunning?: (running: boolean) => void; children: ReactNode;
}) {
  const [running, setRunning] = useState<boolean | null>(null);
  const cb = useRef(onRunning);
  cb.current = onRunning;
  const last = useRef<boolean | null>(null);

  useEffect(() => {
    let stop = false;
    const check = async () => {
      let r = false;
      try { r = await platform.gameRunning(); } catch { /* не удалось проверить — считаем, что игра не запущена */ }
      if (stop) return;
      setRunning(r);
      if (last.current !== r) { last.current = r; cb.current?.(r); }
    };
    void check();
    const id = setInterval(() => void check(), POLL_MS);
    return () => { stop = true; clearInterval(id); };
  }, [platform]);

  if (running === null) return null;
  if (running && !docOpen) {
    return (
      <Panel title={t('gate.title', lang)}>
        <p role="alert">{t('gate.hint', lang)}</p>
      </Panel>
    );
  }
  return <>{children}</>;
}
