import { version } from '../../../package.json';

/** Название выпуска для текстов программы (решение пользователя 05.12: полная «1.0», без пометки выпуска).
 *  Номер в файлах — 1.0.0; в текстах — без нулевого третьего числа и с пометкой выпуска. */
export const RELEASE_TAG: string = '';

export function displayVersion(v: string = version): string {
  const short = v.replace(/^(\d+\.\d+)\.0$/, '$1');
  return RELEASE_TAG ? `${short} ${RELEASE_TAG}` : short;
}
