"""Writes a fleet bench scene: a seed's route network and robots with a run's last frame.

The fleet's tick ceiling tests (`servers/fleet/src/fleet_core/wait_bench.rs`) read
one such file. It keeps only what they read: the seed's nodes, links, zones and
charger places, each robot's model, pose and serial, and of the frame each robot's
id, serial, pose, battery and route, and how many missions were under way.

  python deploy/drills/fleet_bench_scene.py <seed dir> <redis dump> <out.json> [note]

`<seed dir>` holds `overlay.json` and `bundle.json` as the seed tool writes them;
`<redis dump>` is a run's rewind stream as `redis-cli XRANGE` text, read with
`fleet_frames_from_redis.entries`. `note` says which run the dump is of; it is
written into the file with the seed's name and this command.
"""

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from fleet_frames_from_redis import entries  # noqa: E402


def last_frame(dump: str) -> dict:
    last = None
    with open(dump, 'rb') as src:
        for _, fields in entries(src):
            if fields.get(b'kind') == b'Frame' and b'payload' in fields:
                last = fields[b'payload']
    if last is None:
        sys.exit(f'{dump}: no frame')
    return json.loads(last)


def main() -> int:
    if len(sys.argv) not in (4, 5):
        print(__doc__)
        return 2
    seed_dir, dump, out = sys.argv[1:4]
    note = sys.argv[4] if len(sys.argv) == 5 else ''
    with open(os.path.join(seed_dir, 'overlay.json'), encoding='utf-8') as f:
        overlay = json.load(f)
    with open(os.path.join(seed_dir, 'bundle.json'), encoding='utf-8') as f:
        bundle = json.load(f)
    frame = last_frame(dump)

    chargers = [e for e in bundle['equipment'] if 'charger' in (e.get('equipment_type') or '')]
    placements = {e['placement'] for e in chargers}
    scene = {
        'source': {
            'seed': os.path.basename(os.path.normpath(seed_dir)),
            'frame': f'last frame of {os.path.basename(dump)}' + (f' ({note})' if note else ''),
            'made_by': 'python deploy/drills/fleet_bench_scene.py <seed dir> <redis dump> <out.json> [note]',
        },
        'overlay': {
            'nodes': overlay['nodes'],
            'links': overlay['links'],
            'zones': [{k: z[k] for k in ('id', 'polygon', 'taxonomy') if k in z} for z in overlay['zones']],
            'equipments': [{'id': e['id'], 'pose': e['pose']} for e in overlay['equipments'] if e['id'] in placements],
        },
        'bundle': {
            'equipment': [{'equipment_type': e['equipment_type'], 'placement': e['placement']} for e in chargers],
            'robot_models': [{'name': m['name'], 'stand_in': m['stand_in'], 'body': m['body']} for m in bundle['robot_models']],
            'robots': [{'model': r['model'], 'pose': r['pose'], 'serial': r['serial']} for r in bundle['robots']],
        },
        'frame': {
            'sim_time_ms': frame.get('sim_time_ms'),
            'missions_under_way': sum(1 for m in frame.get('missions', []) if m.get('state') == 'Running'),
            'robots': [
                {k: r.get(k) for k in ('robot_id', 'serial_number', 'x', 'y', 'theta', 'battery', 'route')}
                for r in frame['robots']
            ],
        },
    }
    with open(out, 'w', encoding='utf-8', newline='\n') as f:
        json.dump(scene, f, separators=(',', ':'))
        f.write('\n')
    routed = sum(1 for r in frame['robots'] if r.get('route'))
    print(f"{len(overlay['nodes'])} nodes, {len(overlay['links'])} links, {len(chargers)} chargers, "
          f"{len(frame['robots'])} robots ({routed} on a route) -> {out} ({os.path.getsize(out)} bytes)")
    return 0


if __name__ == '__main__':
    sys.exit(main())
