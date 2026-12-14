// Данные режима «Карта» (src/data/map.json, строит scripts/build-map.ts).
// Координаты — метры мира: x вправо (восток) 0..size, z вверх (север) 0..size.

/** Подпись: строка игры (ru/en) или своя (ключ i18n), если в игре такой нет. */
export type MapText = { ru: string; en: string };

/** «Пройдено» = флаг знаний ≠ 0: в знаниях игрока (player) или мира. */
export type MapQuery = { id: number; player: boolean };

export type MapGroup = {
  id: string;
  /** Иконка маркера (файл src/assets/map/icons/<icon>.webp); нет — текстовая подпись. */
  icon?: string;
  /** Серая иконка игры для неоткрытых мест. */
  muted?: string;
  name?: MapText;
  i18n?: string;
  /** Показывать по умолчанию. */
  on: boolean;
  /** Значок рисуется одним цветом (редкость предмета, босс) — цвет из theme.css. */
  tint?: 'legendary' | 'epic' | 'boss';
  /** У точек нет состояния в сейве (предмет взят, босс убит — не знаем): ни «найдено», ни «пройдено». */
  stateless?: boolean;
};

export type MapPoint = {
  g: string;
  x: number;
  z: number;
  ru?: string;
  en?: string;
  done?: MapQuery;
  /** «Открыто игроком»: флаг видимости метки (visibleStateQuery) ≠ 0. Нет — открытость по туману войны. */
  vis?: MapQuery;
  /** Очки навыка (Корни/Колодцы). */
  sp?: number;
};

export type MapRegion = MapText & { id: number; at: { x: number; z: number }[] };

export type MapData = { size: number; groups: MapGroup[]; points: MapPoint[]; regions: MapRegion[] };
