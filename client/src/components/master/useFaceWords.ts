import { useCallback } from 'react';
import { useTranslation } from 'react-i18next';
import { facesTyped, sideAt } from './robotFaces';

/** Puts faces typed as degrees in words: a side by its name, any other angle by how far it is turned. */
export function useFaceWords() {
  const { t } = useTranslation('solution');
  return useCallback(
    (text: string): string =>
      facesTyped(text)
        .map((deg) => {
          const side = sideAt(deg);
          if (side) return t(`robotSettings.face.${side}`);
          return t(deg > 0 ? 'robotSettings.face.leftBy' : 'robotSettings.face.rightBy', { deg: Math.abs(deg) });
        })
        .join(' · '),
    [t],
  );
}
