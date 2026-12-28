import { useEffect, useMemo, useState } from 'react';
import { apiClient } from '../../api/client';
import type { components } from '../../api/generated';
import { alarmEntries, type AlarmEntry } from './alarmSettings';

export interface RobotAlarmCatalogRead {
  /** The alarms as a person picks from them; `null` until read. */
  entries: AlarmEntry[] | null;
  failed: string | null;
}

/** The alarms a robot may raise and what may be set of each, read once `wanted`. */
export function useRobotAlarmCatalog(wanted: boolean): RobotAlarmCatalogRead {
  const [read, setRead] = useState<{ alarms: components['schemas']['RobotAlarm'][] } | { failed: string } | null>(null);
  const missing = wanted && !(read && 'alarms' in read);
  useEffect(() => {
    if (!missing) return;
    const controller = new AbortController();
    apiClient
      .get<components['schemas']['RobotAlarmCatalog']>('/robot-alarm-catalog', { signal: controller.signal })
      .then(({ alarms }) => setRead({ alarms }))
      .catch((error: unknown) => {
        if (!controller.signal.aborted) setRead({ failed: error instanceof Error ? error.message : String(error) });
      });
    return () => controller.abort();
  }, [missing]);
  const alarms = read && 'alarms' in read ? read.alarms : null;
  const entries = useMemo(() => alarms && alarmEntries(alarms), [alarms]);
  return { entries, failed: read && 'failed' in read ? read.failed : null };
}
