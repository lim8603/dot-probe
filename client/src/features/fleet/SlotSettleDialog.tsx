import { useState } from 'react';
import { Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { fs } from '../../theme/tokens';
import ChoiceCards from './ChoiceCards';
import type { HeldMission } from './heldApi';
import { heldOver } from './heldText';
import PayloadSettleFrame, { LineUnder, SensorLine, SettleEffect, type PayloadSettleActs } from './PayloadSettleFrame';
import { carriesAfter, sensorApart, slotWords, type PayloadWord, type RobotDeck, type RobotPayload } from './payloadMemory';

/** The choice of the whole robot; a slot's is prefixed, so that no name of one is taken for it. */
const WHOLE = 'whole';
const choiceOf = (slot: string) => `slot:${slot}`;

/**
 * A person says what is in one slot of a robot that works by slots, or in the whole robot.
 *
 * Which of them they looked at is asked first and never chosen for them: "none" of the whole robot
 * empties every slot, the ones nobody looked at included. For the same reason an answer does not carry
 * over to another choice.
 */
export default function SlotSettleDialog({
  payload,
  deck,
  held,
  ...acts
}: PayloadSettleActs & {
  payload: RobotPayload;
  deck: RobotDeck;
  /** The robot's held missions. */
  held: readonly HeldMission[];
}) {
  const { t } = useTranslation('fleet');
  const [choice, setChoice] = useState<string | null>(null);
  const [answer, setAnswer] = useState<'aboard' | 'empty' | null>(null);
  const word = (v: boolean) => t(v ? 'payload.aboard' : 'payload.empty');

  // A slot the robot has no more is no choice any more.
  const slot = deck.slots.find((one) => choiceOf(one.slot) === choice) ?? null;
  const chosen = slot !== null || choice === WHOLE;
  const aboard = answer === 'aboard';
  const said: PayloadWord | null = chosen && answer !== null ? { aboard, ...(slot && { slot: slot.slot }) } : null;

  return (
    <PayloadSettleFrame
      {...acts}
      title={t('payload.deck.confirm')}
      word={said}
      why={said ? undefined : t(chosen ? 'payload.deck.pickAboard' : 'payload.deck.pickSlot')}
      held={heldOver(held, slot?.slot).length > 0}
    >
      <ChoiceCards
        question={t('payload.deck.which')}
        mark="data-payload-of"
        value={chosen ? choice : null}
        onChange={(value) => {
          setChoice(value);
          setAnswer(null);
        }}
        options={[
          ...deck.slots.map((one) => {
            const read = sensorApart(one);
            return {
              value: choiceOf(one.slot),
              label: one.slot,
              note: [
                one.carrying === 'unknown' ? t('payload.deck.unknown') : word(one.carrying === 'present'),
                slotWords(one),
                read === null ? '' : t('payload.deck.sensorSays', { value: word(read) }),
                ...held.filter((row) => row.slot === one.slot).map((row) => `${t('held.stat')} ${row.external_id}`),
              ]
                .filter(Boolean)
                .join(' · '),
            };
          }),
          { value: WHOLE, label: t('payload.deck.whole'), note: t('payload.deck.slots', { n: deck.slots.length }) },
        ]}
      />
      {chosen && (
        <ChoiceCards
          question={slot ? t('payload.deck.inSlot', { slot: slot.slot }) : t('payload.deck.inWhole')}
          mark="data-payload-answer"
          value={answer}
          onChange={setAnswer}
          options={[
            { value: 'aboard', label: word(true), note: slot ? '' : t('payload.deck.wholeAboard') },
            { value: 'empty', label: word(false), note: slot ? '' : t('payload.deck.wholeEmpty') },
          ]}
        />
      )}
      {said && (
        <>
          <SettleEffect
            remembered={slot ? slot.payload_aboard : payload.aboard}
            aboard={aboard}
            carries={carriesAfter(payload, said)}
          />
          {!slot && (!aboard || !payload.aboard) && (
            <Typography data-payload-deck-line sx={{ fontSize: fs.caption, fontWeight: 600, color: 'warning.dark' }}>
              {t(aboard ? 'payload.deck.aboardNowhere' : 'payload.deck.emptiesAll', { n: deck.slots.length })}
            </Typography>
          )}
          {!slot && <SensorLine payload={payload} aboard={aboard} />}
          {slot && typeof slot.load === 'boolean' && slot.load !== aboard && (
            <LineUnder warns text={t('payload.deck.sensorDiffers', { sensor: word(slot.load) })} />
          )}
        </>
      )}
    </PayloadSettleFrame>
  );
}
