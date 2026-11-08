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
    # Values arrive as `kind`, <kind>, `payload`, <payload>, ...; the field name says what follows.
    field = None
    kind = None
    with open(args.dump, 'rb') as src, open(args.out, 'wb') as dst:
        for line in src:
            m = ITEM.match(line)
            if not m:
                continue
            value = m.group(1)
            if field is None:
                field = value
                continue
            name, field = field, None
            if name == b'kind':
                kind = value
            elif name == b'payload' and kind == b'Frame':
                frame = json.loads(unquote(value))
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
