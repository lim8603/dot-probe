/**
 * A fresh request id (UUID version 4) for a write the server applies once per id, however often it
 * is retried.
 *
 * Built from `crypto.getRandomValues`, not `crypto.randomUUID`: the console is also served over plain
 * HTTP on a site network, where `randomUUID` does not exist (it is limited to secure contexts) and
 * `getRandomValues` does.
 */
export function newRequestId(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  bytes[6] = (bytes[6] & 0x0f) | 0x40;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const hex = Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}
