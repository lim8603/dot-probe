import type { components } from '../../api/generated';

type ScanRequest = components['schemas']['ScanRequest'];

/** Whether a scan also listens over mDNS; `server` leaves the choice to the server's setting. */
export type MdnsChoice = 'server' | 'on' | 'off';

/** What the scan fields hold, as typed. An empty field leaves that part to the server's setting. */
export interface ScanDraft {
  /** Addresses separated by commas, semicolons or spaces. */
  targets: string;
  port: string;
  windowSecs: string;
  mdns: MdnsChoice;
}

export const EMPTY_SCAN: ScanDraft = { targets: '', port: '', windowSecs: '', mdns: 'server' };

/** Bounds of the wait, in seconds, as the server keeps them: the request stays open for the whole wait. */
export const WINDOW_SECS = { min: 0.1, max: 30 } as const;

export interface ScanReading {
  /** `null` while a field holds a value that cannot be sent. */
  request: ScanRequest | null;
  /** First entry that is not an IPv4 address. */
  badTarget: string | null;
  badPort: boolean;
  badWindow: boolean;
  /** How many of the fields other than the addresses are set, so a fold over them can say so. */
  tuned: number;
}

/**
 * Accepts dotted IPv4 only: the server sends the question from an IPv4 socket, and it takes neither
 * a host name nor a subnet. A leading zero is refused as the server's parser does.
 */
function isIpv4(text: string): boolean {
  const parts = text.split('.');
  return parts.length === 4 && parts.every((p) => /^(0|[1-9]\d{0,2})$/.test(p) && Number(p) <= 255);
}

/** Reads the scan fields into the request. A field left empty is left out, not sent as a default. */
export function readScan(draft: ScanDraft): ScanReading {
  const targets = draft.targets.split(/[\s,;]+/).filter(Boolean);
  const badTarget = targets.find((entry) => !isIpv4(entry)) ?? null;

  const portText = draft.port.trim();
  const port = Number(portText);
  const badPort = portText !== '' && !(Number.isInteger(port) && port >= 1 && port <= 65535);

  const windowText = draft.windowSecs.trim();
  const secs = Number(windowText);
  const badWindow = windowText !== '' && !(secs >= WINDOW_SECS.min && secs <= WINDOW_SECS.max);

  const request: ScanRequest = {};
  if (targets.length > 0) request.targets = targets;
  if (portText !== '') request.port = port;
  if (windowText !== '') request.window_ms = Math.round(secs * 1000);
  if (draft.mdns !== 'server') request.mdns = draft.mdns === 'on';

  return {
    request: badTarget !== null || badPort || badWindow ? null : request,
    badTarget,
    badPort,
    badWindow,
    tuned: [portText !== '', windowText !== '', draft.mdns !== 'server'].filter(Boolean).length,
  };
}
