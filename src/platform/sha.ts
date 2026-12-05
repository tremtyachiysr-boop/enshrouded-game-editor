/** SHA-256 в hex: отпечаток файла сейва при открытии — запись сверяет, что файл с тех пор не менялся. */
export async function sha256Hex(b: Uint8Array): Promise<string> {
  const d = await crypto.subtle.digest('SHA-256', b as Uint8Array<ArrayBuffer>);
  return Array.from(new Uint8Array(d), (x) => x.toString(16).padStart(2, '0')).join('');
}
