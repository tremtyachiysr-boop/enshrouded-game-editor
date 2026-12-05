import { describe, expect, it } from 'vitest';
import { readLenString } from '../../src/core/save/names';

const mk = (name: string, tail = 'XYZ') => {
  const s = new TextEncoder().encode(name);
  const out = new Uint8Array(5 + 4 + s.length + tail.length);
  out.set(new TextEncoder().encode('hdr12'), 0);
  new DataView(out.buffer).setUint32(5, s.length, true);
  out.set(s, 9);
  out.set(new TextEncoder().encode(tail), 9 + s.length);
  return out;
};

describe('names: строка u32 + UTF-8', () => {
  it('readLenString', () => {
    expect(readLenString(mk('Игрок'), 5)).toEqual({ value: 'Игрок', end: 5 + 4 + 10 });
  });
  it('странная длина и выход за границы', () => {
    const bad = mk('a'); bad.set([0xff, 0xff, 0, 0], 5);
    expect(() => readLenString(bad, 5)).toThrow();
    expect(() => readLenString(new Uint8Array(6), 5)).toThrow();
  });
});
