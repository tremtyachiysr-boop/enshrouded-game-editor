// Все тексты программы на русском или английском одним плоским словарём (ключи как в locales/*.json).
import { baseMessages } from '.';
import { errorBase } from './errors';
import { refusalBase } from './refusals';
import { flatten } from './locales';
import { loadoutBase } from '../ui/character/loadout-text';
import { worldBase } from '../ui/world/world-text';

export function baseTexts(lang: 'ru' | 'en'): Record<string, string> {
  const out: Record<string, string> = {};
  flatten(baseMessages[lang], 'm', out);
  flatten(errorBase[lang].e, 'e', out);
  flatten(errorBase[lang].ec, 'ec', out);
  flatten(errorBase[lang].ef, 'ef', out);
  flatten(refusalBase[lang], 'r', out);
  flatten(loadoutBase[lang], 'lo', out);
  flatten(worldBase[lang], 'w', out);
  return out;
}
