// Окно программы и миникарта: настройки (запоминаются здесь), «Онлайн» и сочетания — Rust, вид и метки — окну миникарты.
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { MinimapFeed, MinimapKeysCheck, MinimapWindowState, Platform } from '../../platform/types';
import { loadSettings, sanitize, saveSettings, type MinimapSettings } from './settings';

export type MinimapMarks = Pick<MinimapFeed, 'points' | 'states' | 'altars'> & { borders: boolean };

export type MinimapControl = {
  /** Нет в этой сборке (предпросмотр) — шестерёнки нет. */
  available: boolean;
  settings: MinimapSettings;
  update(fn: (s: MinimapSettings) => Partial<MinimapSettings>): void;
  /** Годится ли сочетание (ответ системы). */
  keys: MinimapKeysCheck | null;
  window: MinimapWindowState;
};

export function useMinimap(platform: Platform, online: boolean, marks: MinimapMarks): MinimapControl {
  const api = platform.minimap;
  const [settings, setSettings] = useState<MinimapSettings>(loadSettings);
  const [keys, setKeys] = useState<MinimapKeysCheck | null>(null);
  const [win, setWin] = useState<MinimapWindowState>({ shown: false });
  const update = useCallback((fn: (s: MinimapSettings) => Partial<MinimapSettings>) => setSettings((s) => sanitize({ ...s, ...fn(s) })), []);
  useEffect(() => saveSettings(settings), [settings]);

  // Окно и сочетания — Rust. Порядок ответов не важен: Rust регистрирует сочетания, когда есть и то и другое.
  const { toggle, size, corner, dx, dy } = settings;
  useEffect(() => {
    if (!api) return;
    void api.config({ toggle, size, corner, dx, dy }).then(setKeys).catch(() => {});
  }, [api, toggle, size, corner, dx, dy]);
  useEffect(() => {
    if (!api) return;
    void api.online(online).then(setKeys).catch(() => {});
  }, [api, online]);

  const feed = useMemo<MinimapFeed>(() => ({
    view: { transparency: settings.transparency, scale: settings.scale, size: settings.size, borders: marks.borders },
    points: marks.points, states: marks.states, altars: marks.altars,
  }), [settings.transparency, settings.scale, settings.size, marks]);
  const feedRef = useRef(feed);
  feedRef.current = feed;
  useEffect(() => {
    if (api && online) void api.send(feed).catch(() => {});
  }, [api, online, feed]);

  useEffect(() => {
    if (!api) return;
    let closed = false;
    let off: (() => void) | null = null;
    void api.subscribe({
      ready: () => void api.send(feedRef.current).catch(() => {}),
      state: setWin,
    }).then((o) => { if (closed) o(); else off = o; }).catch(() => {});
    return () => { closed = true; off?.(); };
  }, [api]);

  return { available: !!api, settings, update, keys, window: win };
}
