"""Writes the site a fleet bench drives on: a seed cut down to what the bench reads.

The fleet's random drives (`servers/fleet/src/fleet_core/traffic_bench/seed.rs`) read
a seed directory when they run for long, and one such file in the usual tests. It
keeps the seed's nodes, links, zones, ports, chargers' places, payloads, robot models,
robots, policy and flows of orders.

  python deploy/drills/fleet_drive_site.py <seed dir> <out.json>

`<seed dir>` holds `overlay.json`, `bundle.json` and `orders-transfer.json` as
`solution-seed` writes them. The same seed writes the same bytes.
"""

import json
import os
import sys


def kept(items: list, *keys: str) -> list:
    return [{key: item[key] for key in keys if key in item} for item in items]


def site_of(name: str, overlay: dict, bundle: dict, orders: dict) -> dict:
    chargers = [e for e in bundle['equipment'] if 'charger' in (e.get('equipment_type') or '')]
    places = {e['placement'] for e in chargers}
    body = ('depth_mm', 'width_mm', 'field_side_margin_mm', 'field_front_margin_mm', 'max_payload_kg')
    return {
        'source': {
            'seed': name,
            'made_by': 'python deploy/drills/fleet_drive_site.py <seed dir> <out.json>',
        },
        'overlay': {
            'nodes': overlay['nodes'],
            'links': overlay['links'],
            'zones': kept(overlay['zones'], 'id', 'polygon', 'taxonomy'),
            'ports': kept(overlay['ports'], 'id', 'node_id', 'equip_id', 'equipment_port_id'),
            'equipments': kept([e for e in overlay['equipments'] if e['id'] in places], 'id', 'pose'),
        },
        'bundle': {
            'policy': bundle['policy'],
            'equipment': kept(chargers, 'equipment_type', 'placement'),
            'payloads': [
                {'name': p['name'], 'body': {'weight_kg': p['body'].get('weight_kg')}} for p in bundle['payloads']
            ],
            'robot_models': [
                {**kept([m], 'name', 'stand_in', 'payloads')[0], 'body': kept([m['body']], *body)[0]}
                for m in bundle['robot_models']
            ],
            'robots': kept(bundle['robots'], 'serial', 'model', 'pose'),
        },
        'orders': {'orders': kept(orders['orders'], 'origin', 'destination', 'payload_type', 'period_secs')},
    }


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    seed_dir, out = sys.argv[1:]

    def read(name: str) -> dict:
        with open(os.path.join(seed_dir, name), encoding='utf-8') as f:
            return json.load(f)

    name = os.path.basename(os.path.normpath(seed_dir))
    site = site_of(name, read('overlay.json'), read('bundle.json'), read('orders-transfer.json'))
    with open(out, 'w', encoding='utf-8', newline='\n') as f:
        json.dump(site, f, ensure_ascii=False, separators=(',', ':'))
        f.write('\n')
    return 0


if __name__ == '__main__':
    sys.exit(main())
