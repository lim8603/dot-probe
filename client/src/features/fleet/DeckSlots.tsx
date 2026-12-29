import { Box, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { fs } from '../../theme/tokens';
import { sensorApart, slotWords, type RobotDeck } from './payloadMemory';

/**
 * What each slot of a robot holds: a line for one that holds a payload or may, in the order of the
 * robot model's deck, and the empty ones on one line. What the slot's sensor reads is said only where
 * it is not what the fleet judges, which is where a person has to look.
 */
export default function DeckSlots({ deck }: { deck: RobotDeck }) {
  const { t } = useTranslation('fleet');
  const empty = deck.slots.filter((slot) => slot.carrying === 'absent');
  return (
    <Box sx={{ display: 'grid', gridTemplateColumns: 'fit-content(40%) auto minmax(0, 1fr)', columnGap: 1.25, rowGap: 0.375 }}>
      {deck.slots
        .filter((slot) => slot.carrying !== 'absent')
        .map((slot) => {
          const present = slot.carrying === 'present';
          const read = sensorApart(slot);
          const words = [
            slotWords(slot),
            read === null ? '' : t('payload.deck.sensorSays', { value: t(read ? 'payload.aboard' : 'payload.empty') }),
          ];
          return (
            <Box key={slot.slot} data-deck-slot={slot.slot} data-deck-carrying={slot.carrying} sx={{ display: 'contents' }}>
              <Typography noWrap title={slot.slot} sx={{ fontSize: fs.caption, fontWeight: 600 }}>
                {slot.slot}
              </Typography>
              <Typography sx={{ fontSize: fs.caption, fontWeight: present ? 600 : 400, color: present ? 'secondary.main' : 'text.secondary' }}>
                {t(present ? 'payload.aboard' : 'payload.deck.unknown')}
              </Typography>
              <Typography
                sx={{
                  fontSize: fs.caption,
                  textAlign: 'right',
                  overflowWrap: 'anywhere',
                  // A sensor that reads empty where the fleet judges a payload to be asks for a look.
                  color: present && read !== null ? 'probe.warningText' : undefined,
                }}
              >
                {words.filter(Boolean).join(' · ')}
              </Typography>
            </Box>
          );
        })}
      {empty.length > 0 && (
        <Typography data-deck-empty sx={{ gridColumn: '1 / -1', fontSize: fs.help, color: 'text.secondary', overflowWrap: 'anywhere' }}>
          {t('payload.deck.empty', { slots: empty.map((slot) => slot.slot).join(', ') })}
        </Typography>
      )}
      {deck.unplaced && (
        <Typography data-deck-unplaced sx={{ gridColumn: '1 / -1', fontSize: fs.help, fontWeight: 600, color: 'probe.warningText' }}>
          {t('payload.deck.unplaced')}
        </Typography>
      )}
    </Box>
  );
}
