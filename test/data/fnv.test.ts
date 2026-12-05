import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { LOCA_DIR } from '../paths';
import { guidTextKey } from '../../scripts/lib/fnv';

const read = (f: string): Record<string, string> => JSON.parse(readFileSync(join(LOCA_DIR, f), 'utf8'));

describe('guidTextKey', () => {
  it('даёт ключ локализации для Стапелии звёздной (RU и EN)', () => {
    const key = guidTextKey('8a62f99b-3246-4b21-a720-739a7a984f54');
    expect(read('Ru_Ru.json')[String(key)]).toBe('Стапелия звездная');
    expect(read('En_Us.json')[String(key)]).toBe('Stapelia Starflower');
  });
});
