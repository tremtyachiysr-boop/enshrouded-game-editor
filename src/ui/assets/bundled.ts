// Картинки игры из эталона src/assets — только для разработки и тестов; в сборке exe этот модуль подменяется
// на src/boot/assets-cache.ts (картинки из кэша первого запуска).
import index from '../../assets/items/index.json';
import manifest from '../../assets/manifest.json';

// Все webp приложения как URL: ключ — путь относительно src/assets.
const urls = import.meta.glob('../../assets/**/*.webp', { eager: true, query: '?url', import: 'default' }) as Record<string, string>;
const asset = (path: string | undefined): string | undefined => (path ? urls[`../../assets/${path}`] : undefined);
const itemIndex = index as Record<string, string>;
const skills = manifest.skills as Record<string, { active: string; inactive: string }>;

/** Картинка интерфейса по имени из manifest.ui. */
export const uiImage = (name: string): string | undefined => asset((manifest.ui as Record<string, string>)[name]);

/** Есть ли у предмета иконка (без построения URL: дёшево для больших списков). */
export const hasItemIcon = (itemId: number): boolean => String(itemId) in itemIndex;

/** Иконка предмета; null, если для id её нет (интерфейс рисует заглушку с первой буквой).
 *  URL строится через new URL(..., import.meta.url): в dev это обычная строка (без 4300 модулей),
 *  в сборке Vite кладёт файлы в dist/assets как есть (см. assetsInlineLimit в vite.config.ts). */
export function itemIcon(itemId: number): string | null {
  const file = itemIndex[String(itemId)];
  return file ? new URL(`../../assets/items/${file}`, import.meta.url).href : null;
}

/** Иконка навыка (узла дерева): активная или нет. */
export const skillIcon = (nodeId: number, active: boolean): string | undefined =>
  asset(skills[nodeId]?.[active ? 'active' : 'inactive']);

/** Значок карты по имени файла без расширения. */
export const mapIcon = (name: string): string | undefined => urls[`../../assets/map/icons/${name}.webp`];
