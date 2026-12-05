import { existsSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { SANDBOX_CHARACTER, EXPORT_DIR } from './paths';

describe('каркас', () => {
  it('сейв песочницы существует', () => {
    expect(existsSync(SANDBOX_CHARACTER)).toBe(true);
  });
  it('выгрузка игры существует', () => {
    expect(existsSync(EXPORT_DIR)).toBe(true);
  });
});
