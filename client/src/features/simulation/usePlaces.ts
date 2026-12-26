import { useMemo } from 'react';
import { useOverlayDocument } from '../layout/useOverlayDocument';

/** The places a transport order names on a solution's map: its zones, then its equipment. Nothing is read without a solution. */
export function usePlaces(solutionId: string | undefined): string[] {
  const { doc } = useOverlayDocument(solutionId);
  return useMemo(() => [...doc.zones.map((z) => z.id), ...doc.equipments.map((e) => e.id)], [doc]);
}
