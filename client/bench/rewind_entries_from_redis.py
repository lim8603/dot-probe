"""Extracts a stretch of the fleet's rewind stream from a redis-cli dump, every entry as recorded.

`rewind-decode.bench.ts` cuts windows from it as the fleet does. Unlike
`deploy/drills/fleet_frames_from_redis.py`, which keeps the frames alone and rewrites their JSON,
this keeps the domain events and each payload byte for byte: they count in a window's size.

  python client/bench/rewind_entries_from_redis.py redis-300c.txt.gz entries.jsonl [--seconds 110]

Writes one `{"sim_time_ms", "kind", "payload"}` a line, in stream order, from the dump's start.
"""

import argparse
import gzip
import json
import re
import sys

ENTRY = re.compile(rb'^\s*\d+\)\s+1\)\s+"(\d+)-\d+"\s*$')
ITEM = re.compile(rb'^\s*(?:\d+\)\s+)+"(.*)"\s*$', re.S)
ESCAPE = re.compile(rb'\\(x[0-9a-fA-F]{2}|.)', re.S)
NAMED = {b'n': b'\n', b'r': b'\r', b't': b'\t', b'a': b'\a', b'b': b'\b'}


def unquote(body: bytes) -> bytes:
    """Undoes redis-cli's quoting: backslash escapes and `\\xHH` bytes."""

    def one(m: re.Match[bytes]) -> bytes:
        esc = m.group(1)
        return bytes([int(esc[1:], 16)]) if len(esc) == 3 else NAMED.get(esc, esc)

    return ESCAPE.sub(one, body)


def entries(lines):
    """Yields `(recorded_ms, {field: value})` for each XRANGE entry, in stream order."""
    at, fields, name = None, {}, None
    for line in lines:
        head = ENTRY.match(line)
        if head:
            if at is not None:
                yield at, fields
            at, fields, name = int(head.group(1)), {}, None
            continue
        m = ITEM.match(line)
        if not m or at is None:
            continue
        value = unquote(m.group(1))
        if name is None:
            name = value
        else:
            fields[name], name = value, None
    if at is not None:
        yield at, fields


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument('dump')
    ap.add_argument('out')
    ap.add_argument('--seconds', type=float, default=110)
    args = ap.parse_args()

    first = None
    count = frames = size = 0
    opener = gzip.open if args.dump.endswith('.gz') else open
    with opener(args.dump, 'rb') as src, open(args.out, 'wb') as dst:
        for at, fields in entries(src):
            first = at if first is None else first
            if at - first > args.seconds * 1000:
                break
            # Ledger copies carry a sequence number; the fleet leaves them out of a window.
            if b'payload' not in fields or b'seq' in fields:
                continue
            payload = fields[b'payload'].decode()
            row = {'sim_time_ms': int(fields[b'sim']), 'kind': fields[b'kind'].decode(), 'payload': payload}
            dst.write(json.dumps(row, ensure_ascii=False, separators=(',', ':')).encode() + b'\n')
            count += 1
            frames += row['kind'] == 'Frame'
            size += len(fields[b'payload'])
    print(f'{count} entries, {frames} frames, {size / 1e6:.0f} MB of payload -> {args.out}')
    return 0 if frames else 1


if __name__ == '__main__':
    sys.exit(main())
