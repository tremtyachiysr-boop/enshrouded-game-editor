import { pairText } from '../../core/data/game-text';
// Подписи карты: строки игры (ru/en из данных) или свои (ключ i18n), если в игре такой нет.
import type { MapGroup, MapPoint } from '../../core/data/map-types';
import { t, type Lang, type MessageKey } from '../../i18n';

export const groupName = (g: MapGroup, lang: Lang) => (g.name && (g.name.ru || g.name.en) ? pairText(g.name, lang) : t(g.i18n as MessageKey, lang));
export const pointName = (p: MapPoint, lang: Lang) => pairText(p, lang);
