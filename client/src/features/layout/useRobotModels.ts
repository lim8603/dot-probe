/**
 * Robot models from the master data: names for the wait-model chips of node and zone cards
 * (ADR-104), kinds for the fleet map's robot marks.
 *
 * Fetched once per session. On failure the list stays empty and the cards show the stored ids as
 * they are; the next mount retries. Stored ids are never dropped for missing from the list.
 */
import { useEffect, useState } from 'react';

import { fetchAllPages } from '../../api/pages';
import { type components } from '../../api/types';

type RobotModel = components['schemas']['RobotModel'];

export interface RobotModelName {
  id: string;
  name: string;
  /** The model's `robot_kind`. */
  kind: string;
}

let modelsPromise: Promise<RobotModelName[]> | null = null;
function fetchModels(): Promise<RobotModelName[]> {
  modelsPromise ??= fetchAllPages<RobotModel>('/robot-models')
    .then((rows) => rows.map(({ id, name, robot_kind }) => ({ id, name, kind: robot_kind })))
    .catch(() => {
      modelsPromise = null; // Failures are not cached; the next mount retries.
      return [];
    });
  return modelsPromise;
}

export function useRobotModels(): RobotModelName[] {
  const [models, setModels] = useState<RobotModelName[]>([]);
  useEffect(() => {
    let alive = true;
    void fetchModels().then((result) => {
      if (alive) setModels(result);
    });
    return () => {
      alive = false;
    };
  }, []);
  return models;
}
