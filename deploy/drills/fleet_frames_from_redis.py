"""Extracts the fleet's console frames from a redis-cli dump of the rewind stream.

A drill ends with the fleet's Redis stream written out as `redis-cli XRANGE` text
(one field per line, strings quoted and escaped). The `Frame` entries carry the
same `FleetUpdate` JSON the console receives over `/ws`, so this turns a drill
into a replayable recording for the console bench (client/bench).

  python deploy/drills/fleet_frames_from_redis.py redis-run60.txt frames.jsonl \\
      [--from-sim-ms 60000] [--seconds 600]

Writes one frame per line, in stream order. `--from-sim-ms` skips frames before
that sim time; `--seconds` stops after that much sim time.
"""

import argparse
import json
import re
import sys

ESCAPES = {
    ord('"'): b'"',
    ord('\\'): b'\\',
    ord('n'): b'\n',
    ord('r'): b'\r',
    ord('t'): b'\t',
    ord('a'): b'\a',
    ord('b'): b'\b',
}

# `     4) "..."`: the item number, then a quoted value.
ITEM = re.compile(rb'^\s*(?:\d+\)\s+)+"(.*)"\s*$')
# ` 12) 1) "1794233345388-0"`: an entry's first line, its stream id.
ENTRY = re.compile(rb'^\s*\d+\)\s+1\)\s+"(\d+-\d+)"\s*$')


def unquote(body: bytes) -> bytes:
    """Undoes redis-cli's quoting: backslash escapes and `\\xHH` bytes."""
    out = bytearray()
    i = 0
    n = len(body)
    while i < n:
        c = body[i]
        if c != 0x5C or i + 1 >= n:
            out.append(c)
            i += 1
            continue
        nxt = body[i + 1]
        if nxt == ord('x') and i + 3 < n:
            out.append(int(body[i + 2:i + 4], 16))
            i += 4
        else:
            out += ESCAPES.get(nxt, bytes([nxt]))
            i += 2
    return bytes(out)


def entries(lines):
    """Yields `(stream_id, {field: value})` for each XRANGE entry, in stream order.

    Field names and values are unquoted bytes. Pairing starts afresh at every stream id:
    an entry prints one id and then its pairs, so values paired across entries would
    drift by one and lose every other entry.
    """
    stream_id = None
    fields = {}
    name = None
    for line in lines:
        head = ENTRY.match(line)
        if head:
            if stream_id is not None:
                yield stream_id, fields
            stream_id, fields, name = head.group(1), {}, None
            continue
        m = ITEM.match(line)
        if not m or stream_id is None:
            continue
        value = unquote(m.group(1))
        if name is None:
            name = value
        else:
            fields[name], name = value, None
    if stream_id is not None:
        yield stream_id, fields


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument('dump')
    ap.add_argument('out')
    ap.add_argument('--from-sim-ms', type=int, default=0)
    ap.add_argument('--seconds', type=float, default=None)
    args = ap.parse_args()

    until = None if args.seconds is None else args.from_sim_ms + int(args.seconds * 1000)
    written = 0
    robots_max = 0
    with open(args.dump, 'rb') as src, open(args.out, 'wb') as dst:
        for _, fields in entries(src):
            if fields.get(b'kind') != b'Frame' or b'payload' not in fields:
                continue
            frame = json.loads(fields[b'payload'])
            sim = frame.get('sim_time_ms', 0)
            if sim < args.from_sim_ms:
                continue
            if until is not None and sim > until:
                break
            robots_max = max(robots_max, len(frame.get('robots') or []))
            dst.write(json.dumps(frame, ensure_ascii=False, separators=(',', ':')).encode())
            dst.write(b'\n')
            written += 1
    print(f'{written} frames, up to {robots_max} robots -> {args.out}')
    return 0 if written > 0 else 1


if __name__ == '__main__':
    sys.exit(main())
