import type { PickOption } from '../../components/master/PickField';
import { compareNames } from '../../lib/nameOrder';
import { standPlaces } from '../fleet/fleetPlaces';
import type { OverlayDocument, PortDirection } from '../layout/overlayTypes';
import type { PolicyValues } from './policyForm';

/** The ports of the layout a robot may stand at, by their ids: the fleet takes a put-away port at no other. */
function standable(doc: OverlayDocument): Set<string> {
  // A switch thrown on the running site is of the day; the policy is written for the layout as drawn.
  return new Set(standPlaces(doc, new Map()).map((place) => place.id));
}

/**
 * The ports to pick the put-away port from. Each says its equipment and which way payloads pass, so
 * one that only gives them out is told apart; whether its protocol takes a payload is the promotion
 * check's to judge. Ports of one name also say their ids.
 */
export function putAwayPorts(doc: OverlayDocument, wayWord: (way: PortDirection) => string): PickOption[] {
  const stands = standable(doc);
  const ports = doc.ports.filter((p) => stands.has(p.id));
  const named = new Map<string, number>();
  for (const p of ports) named.set(p.label || p.id, (named.get(p.label || p.id) ?? 0) + 1);
  return ports
    .map((p) => {
      const label = p.label || p.id;
      const equipment = doc.equipments.find((e) => e.id === p.equip_id)?.label;
      const id = (named.get(label) ?? 0) > 1 ? p.id : null;
      return { id: p.id, label, hint: [equipment, wayWord(p.direction ?? 'Both'), id].filter(Boolean).join(' · ') };
    })
    .sort((a, b) => compareNames(a.label, b.label) || compareNames(a.id, b.id));
}

/** Why a robot would keep a payload it is to put away, as a translation key under `detail.policies.port`. */
export type PutAwayPortProblem = 'unset' | 'absent' | 'noStand';

/**
 * What the layout says against the put-away port of `values`; null where nothing. None picked counts
 * only while the policy itself has payloads put away: a payload type may, and its card is not read here.
 */
export function putAwayPortProblem(doc: OverlayDocument, values: PolicyValues): PutAwayPortProblem | null {
  const port = values['payload_hold.put_away_at'];
  if (port === '') return values['payload_hold.on_mismatch'] === 'put_away' ? 'unset' : null;
  if (!doc.ports.some((p) => p.id === port)) return 'absent';
  return standable(doc).has(String(port)) ? null : 'noStand';
}
