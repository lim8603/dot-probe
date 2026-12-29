import { useEffect, useMemo, useState } from 'react';

import { fetchAllPages } from '../../api/pages';
import type { components } from '../../api/types';
import type { PickOption } from '../../components/master/PickField';

type RobotInstance = components['schemas']['RobotInstance'];
type Solution = components['schemas']['Solution'];

/** The robots and solutions a payload unit's place refers to, by name. */
export interface PlaceNames {
  robots: PickOption[];
  solutions: PickOption[];
  robotName: (id: string) => string | null;
  solutionName: (id: string) => string | null;
}

/**
 * Reads the names once `needed`. A list that cannot be read leaves its names out, and a place then
 * shows by its id: where a unit is matters more than what it is called.
 */
export function usePlaceNames(needed: boolean): PlaceNames {
  const [robots, setRobots] = useState<PickOption[]>([]);
  const [solutions, setSolutions] = useState<PickOption[]>([]);
  useEffect(() => {
    if (!needed) return undefined;
    const left = new AbortController();
    fetchAllPages<RobotInstance>('/robot-instances', { sort: 'serial_number:asc' }, left.signal)
      .then((rows) => setRobots(rows.map((r) => ({ id: r.id, label: r.serial_number }))))
      .catch(() => undefined);
    fetchAllPages<Solution>('/solutions', { sort: 'name:asc' }, left.signal)
      .then((rows) => setSolutions(rows.map((s) => ({ id: s.id, label: s.name }))))
      .catch(() => undefined);
    return () => left.abort();
  }, [needed]);
  return useMemo(() => {
    const names = (options: PickOption[]) => {
      const byId = new Map(options.map((o) => [o.id, o.label]));
      return (id: string) => byId.get(id) ?? null;
    };
    return { robots, solutions, robotName: names(robots), solutionName: names(solutions) };
  }, [robots, solutions]);
}
