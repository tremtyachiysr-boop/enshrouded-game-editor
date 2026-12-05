// FNV-1a 32 по 16 байтам GUID в порядке bytes_le (первые три группы переворачиваются).
export function guidTextKey(guid: string): number {
  const h = guid.replace(/-/g, '');
  if (h.length !== 32) throw new Error(`Неверный GUID: ${guid}`);
  const b: number[] = [];
  for (let i = 0; i < 16; i++) b.push(parseInt(h.slice(i * 2, i * 2 + 2), 16));
  const order = [3, 2, 1, 0, 5, 4, 7, 6, 8, 9, 10, 11, 12, 13, 14, 15];
  let hash = 0x811c9dc5;
  for (const i of order) {
    hash ^= b[i]!;
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  return hash >>> 0;
}
