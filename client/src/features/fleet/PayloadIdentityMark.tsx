import { Box, Stack } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { Check as CheckIcon, WarningAmber as WarningIcon } from '../../components/icons';
import { fontFamily, fs } from '../../theme/tokens';
import { identityState, type IdentityState, type PayloadIdentity } from './payloadIdentity';

/** How each state is drawn beside its word; colour never tells them apart alone. */
const LOOK: Record<IdentityState, { icon?: typeof CheckIcon; color: string }> = {
  match: { icon: CheckIcon, color: 'probe.successText' },
  person_confirmed: { icon: CheckIcon, color: 'text.primary' },
  mismatch: { icon: WarningIcon, color: 'probe.warningText' },
  unreadable: { icon: WarningIcon, color: 'probe.warningText' },
  not_scanned: { color: 'text.secondary' },
};

/**
 * Which payload it is: how what was read compares with what the order names, in words, then the
 * identifiers. Both are named where they differ.
 *
 * One that could not be read, or that a person has yet to read off its label (`awaited`), leaves the
 * order's identifier out: shown here it would be copied rather than read, and a wrong payload would
 * pass for the right one.
 */
export default function PayloadIdentityMark({ identity, awaited = false }: { identity: PayloadIdentity; awaited?: boolean }) {
  const { t } = useTranslation('fleet');
  const state = identityState(identity);
  const look = state && LOOK[state];
  const Icon = look?.icon;
  const { expected, scanned } = identity;
  const ids: Array<[string, string]> = [];
  if (!awaited && state !== 'unreadable') {
    if (expected && expected !== scanned) ids.push([t('payloadId.ordered'), expected]);
    if (scanned) ids.push([t('payloadId.aboard'), scanned]);
  }
  return (
    <Box
      data-payload-identity={state ?? 'none'}
      sx={{ display: 'flex', flexWrap: 'wrap', columnGap: 1, fontSize: fs.help, fontWeight: 600, minWidth: 0 }}
    >
      {state && (
        <Stack component="span" direction="row" spacing={0.4} alignItems="center" sx={{ color: look?.color, fontWeight: 700 }}>
          {Icon && <Icon sx={{ fontSize: 12 }} />}
          <span>{t(`payloadId.state.${state}`)}</span>
        </Stack>
      )}
      {ids.map(([label, id]) => (
        <Box key={label} sx={{ display: 'flex', gap: 0.75, minWidth: 0 }}>
          <Box component="span" sx={{ flex: 'none', color: 'text.secondary', fontWeight: 500 }}>
            {label}
          </Box>
          <Box component="span" sx={{ fontFamily: fontFamily.mono, overflowWrap: 'anywhere', minWidth: 0 }}>
            {id}
          </Box>
        </Box>
      ))}
    </Box>
  );
}
