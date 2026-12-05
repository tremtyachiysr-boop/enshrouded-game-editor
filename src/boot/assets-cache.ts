// Сборка «ресурсы из игры» (выпуск «1.0»): замена src/ui/assets/bundled.ts (подменяет vite.config.ts).
// Картинки игры не вшиты — их при первом запуске рисует из игры Rust-часть в кэш, раскладка — в `assets.json`
// (его загружает src/boot/loader.ts вместе с данными). Значки и фон карты — тоже из кэша (map/).
import { GAMEDATA_BASE } from './protocol';

type AssetsIndex = {
  ui: Record<string, string>;
  skills: Record<string, { active: string; inactive: string }>;
  items: Record<string, string>;
};

const loaded = (globalThis.__ENS_DATA__?.['assets.json'] ?? null) as AssetsIndex | null;
if (!loaded) throw new Error('данные не загружены: assets.json');
const index: AssetsIndex = loaded;

const cacheUrl = (rel: string | undefined): string | undefined => (rel ? `${GAMEDATA_BASE}/cache/${rel}` : undefined);

/** Картинка интерфейса по имени из manifest.ui. */
export const uiImage = (name: string): string | undefined => cacheUrl(index.ui[name]);

/** Есть ли у предмета иконка (без построения URL: дёшево для больших списков). */
export const hasItemIcon = (itemId: number): boolean => String(itemId) in index.items;

/** Иконка предмета; null, если для id её нет (интерфейс рисует заглушку с первой буквой). */
export function itemIcon(itemId: number): string | null {
  const file = index.items[String(itemId)];
  return file ? `${GAMEDATA_BASE}/cache/items/${file}` : null;
}

/** Иконка навыка (узла дерева): активная или нет. */
export const skillIcon = (nodeId: number, active: boolean): string | undefined =>
  cacheUrl(index.skills[nodeId]?.[active ? 'active' : 'inactive']);

/** Значок карты по имени файла без расширения (кэш: значки, которые есть на карте, и «пройдено»). */
export const mapIcon = (name: string): string | undefined => (/^[\w-]+$/.test(name) ? cacheUrl(`map/icons/${name}.webp`) : undefined);
