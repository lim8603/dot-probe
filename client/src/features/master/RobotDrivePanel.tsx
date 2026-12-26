import { useMemo, useState } from 'react';
import { Box, Button, Dialog, DialogActions, DialogContent, DialogTitle, Stack, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import RowIconButton from '../../components/CrudTable/RowIconButton';
import { DeleteOutline, Edit as EditIcon } from '../../components/icons';
import HintLabel from '../../components/master/HintLabel';
import { withUnit } from '../../components/master/withUnit';
import PickField from '../../components/master/PickField';
import type { components } from '../../api/types';
import { fs } from '../../theme/tokens';
import { AddBandButton, AxisValuesField, BandsField, DriveCell, DriveLimitsTable, DriveSection } from './DriveLimitsParts';
import {
  BODY_FIELDS,
  type BodyKey,
  DEFAULT_STABILITY_MARGIN,
  DRIVE_AXES,
  type Declared,
  type DeclaredDraft,
  type DraftErrors,
  EMPTY_DECLARED,
  type RobotDriveDraft,
  type RobotDriveErrors,
  axesFromDraft,
  axesOf,
  computeDriveLimits,
  declaredFromDraft,
  declaredOf,
  draftOf,
  isDeclaredEmpty,
  loadInputOf,
  robotDriveBody,
  robotInputOf,
} from './driveLimits';

type RobotModel = components['schemas']['RobotModel'];
type Payload = components['schemas']['Payload'];
type PayloadTag = components['schemas']['PayloadTag'];
type PayloadLimits = components['schemas']['PayloadLimits'];

/** The axes an override sets, as one line of axis names. */
function axesSummary(t: ReturnType<typeof useTranslation<'solution'>>['t'], declared: Declared): string {
  const said = DRIVE_AXES.filter(({ key }) => declared.limits[key] != null).map(({ key }) => t(`driveLimits.axis.${key}`));
  return said.length > 0 ? said.join(' · ') : t('driveLimits.none');
}

/** What a refused body field is told, by its rule. */
const BODY_RULE: Record<BodyKey, 'nonNegative' | 'positive' | 'share'> = {
  body_mass_kg: 'nonNegative',
  support_width_mm: 'positive',
  deck_height_mm: 'positive',
  body_cog_height_mm: 'positive',
  stability_margin: 'share',
};

/**
 * A driving robot model's drive tab: the site's tuning of its empty profile, the body facts tipping
 * is worked out from, its overrides by payload, and what it drives by carrying a payload. Read with
 * `draft` absent; with it, every part edits, and overrides are staged in the draft until the card
 * saves. See ADR-099.
 */
export default function RobotDrivePanel({
  model,
  pairs,
  payloads,
  tags,
  draft,
  errors,
  onDraftChange,
  previewPayloadId,
  onPreviewPayload,
}: {
  model: RobotModel;
  pairs: readonly PayloadLimits[];
  payloads: readonly Payload[];
  tags: readonly PayloadTag[];
  draft?: RobotDriveDraft;
  errors?: RobotDriveErrors;
  onDraftChange?: (draft: RobotDriveDraft) => void;
  /** The payload previewed; kept by the caller so reading and editing preview the same one. */
  previewPayloadId: string | null;
  onPreviewPayload: (payloadId: string) => void;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const staged = useMemo(
    () => draft?.pairs ?? Object.fromEntries(pairs.map((pair) => [pair.payload_id, declaredOf(pair.drive_limits)])),
    [draft, pairs],
  );
  const payloadName = (id: string) => payloads.find((p) => p.id === id)?.name ?? id;
  const [dialog, setDialog] = useState<{ payloadId: string; declared: DeclaredDraft; errors: DraftErrors | null } | null>(null);
  const previewPayload = payloads.find((p) => p.id === previewPayloadId) ?? payloads[0] ?? null;

  // The preview works on the draft while editing; values the server would refuse are left out.
  const outcome = useMemo(() => {
    if (!previewPayload) return null;
    let shown = model;
    if (draft) {
      const result = robotDriveBody(draft);
      shown = 'body' in result ? { ...model, ...result.body } : { ...model, drive_profile: axesFromDraft(draft.profile).values as unknown as RobotModel['drive_profile'] };
    }
    return computeDriveLimits(robotInputOf(shown), loadInputOf(previewPayload, tags, staged[previewPayload.id] ?? EMPTY_DECLARED));
  }, [model, draft, previewPayload, tags, staged]);

  const unpaired = payloads.filter((p) => !(p.id in staged));
  const openAdd = () => setDialog({ payloadId: unpaired[0]?.id ?? '', declared: draftOf(EMPTY_DECLARED), errors: null });
  const confirmDialog = () => {
    if (!dialog || !draft || !dialog.payloadId) return;
    const { declared, errors: dialogErrors } = declaredFromDraft(dialog.declared);
    if (dialogErrors) {
      setDialog({ ...dialog, errors: dialogErrors });
      return;
    }
    onDraftChange?.({ ...draft, pairs: { ...draft.pairs, [dialog.payloadId]: declared } });
    setDialog(null);
  };
  // Adding offers only payloads without an override, so a picked payload already in it is an edit.
  const isNew = !!dialog && !(dialog.payloadId in staged);

  return (
    <Box data-testid="robot-drive-tab">
      <DriveSection title={t('driveLimits.robot.profile')}>
        <AxisValuesField
          testId="robot-profile"
          values={axesOf(model.drive_profile)}
          draft={draft?.profile}
          errors={errors?.profile}
          onChange={(key, value) => draft && onDraftChange?.({ ...draft, profile: { ...draft.profile, [key]: value } })}
        />
      </DriveSection>
      <DriveSection title={t('driveLimits.robot.body')}>
        <Box sx={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(170px, 1fr))', gap: '12px 16px' }}>
          {BODY_FIELDS.map(({ key, label, unit }) =>
            draft ? (
              <TextField
                key={key}
                {...(key === 'stability_margin'
                  ? {
                      label: <HintLabel label={t(`driveLimits.robot.${label}`)} hint={t('driveLimits.robot.stabilityMarginHint', { value: DEFAULT_STABILITY_MARGIN })} />,
                      placeholder: t('driveLimits.robot.byDefault', { value: DEFAULT_STABILITY_MARGIN }),
                      slotProps: { htmlInput: { inputMode: 'decimal' as const }, inputLabel: { shrink: true } },
                    }
                  : withUnit(t(`driveLimits.robot.${label}`), { htmlInput: { inputMode: 'decimal' } }))}
                value={draft.body[key]}
                error={!!errors?.body[key]}
                helperText={errors?.body[key] ? t(`robots.validation.${BODY_RULE[key]}`) : undefined}
                onChange={(e) => onDraftChange?.({ ...draft, body: { ...draft.body, [key]: e.target.value } })}
              />
            ) : (
              <DriveCell key={key} label={t(`driveLimits.robot.${label}`).replace(/\s*\([^()]+\)$/, '')}>
                <Typography sx={{ fontSize: fs.bodyStrong, fontWeight: 500 }}>
                  {model[key] != null
                    ? `${model[key]} ${unit}`
                    : key === 'stability_margin'
                      ? t('driveLimits.robot.byDefault', { value: DEFAULT_STABILITY_MARGIN })
                      : '—'}
                </Typography>
              </DriveCell>
            ),
          )}
        </Box>
      </DriveSection>
      <DriveSection
        title={t('driveLimits.robot.overrides')}
        action={
          draft ? (
            <Button
              size="small"
              variant="outlined"
              color="inherit"
              onClick={openAdd}
              disabled={unpaired.length === 0}
              title={unpaired.length === 0 ? t('driveLimits.robot.overrideNoPayload') : undefined}
              data-testid="robot-override-add"
            >
              {t('driveLimits.robot.overrideAdd')}
            </Button>
          ) : undefined
        }
      >
        {Object.keys(staged).length === 0 ? (
          <Typography sx={{ fontSize: fs.body, color: 'probe.textFaint' }}>{t('driveLimits.none')}</Typography>
        ) : (
          <Box sx={{ border: 1, borderColor: 'divider', borderRadius: 1 }} data-testid="robot-overrides">
            {Object.entries(staged).map(([payloadId, declared], i) => (
              <Stack
                key={payloadId}
                direction="row"
                alignItems="center"
                spacing={1.5}
                sx={{ px: 1.5, py: 0.75, borderTop: i === 0 ? 0 : 1, borderColor: 'divider' }}
              >
                <Typography sx={{ fontSize: fs.body, fontWeight: 600, width: 160, flex: 'none' }} noWrap>
                  {payloadName(payloadId)}
                </Typography>
                <Typography sx={{ fontSize: fs.body, color: 'text.secondary', flex: 1, minWidth: 0 }} noWrap>
                  {axesSummary(t, declared)}
                </Typography>
                <Typography sx={{ fontSize: fs.caption, color: 'text.secondary', flex: 'none' }}>
                  {t('driveLimits.robot.overrideBands')} {declared.bands.length}
                </Typography>
                {draft && (
                  <Stack direction="row" spacing={0.5} sx={{ flex: 'none' }}>
                    <RowIconButton
                      title={t('driveLimits.robot.overrideEdit')}
                      onClick={() => setDialog({ payloadId, declared: draftOf(declared), errors: null })}
                    >
                      <EditIcon />
                    </RowIconButton>
                    <RowIconButton
                      title={t('driveLimits.robot.overrideRemove')}
                      color="error"
                      onClick={() => {
                        const rest = { ...draft.pairs };
                        delete rest[payloadId];
                        onDraftChange?.({ ...draft, pairs: rest });
                      }}
                    >
                      <DeleteOutline />
                    </RowIconButton>
                  </Stack>
                )}
              </Stack>
            ))}
          </Box>
        )}
      </DriveSection>
      <DriveLimitsTable
        pickLabel={t('driveLimits.table.pickPayload')}
        pickValue={previewPayload?.id ?? ''}
        options={payloads.map((p) => ({ value: p.id, label: p.name }))}
        onPick={onPreviewPayload}
        outcome={outcome}
      />

      <Dialog open={!!dialog} onClose={() => setDialog(null)} maxWidth="md" fullWidth>
        <DialogTitle>{t(isNew ? 'driveLimits.robot.overrideDialogAdd' : 'driveLimits.robot.overrideDialogEdit')}</DialogTitle>
        {dialog && (
          <DialogContent>
            <Stack spacing={2} sx={{ pt: 1 }}>
              <PickField
                value={dialog.payloadId}
                onChange={(payloadId) => setDialog({ ...dialog, payloadId })}
                options={(isNew ? unpaired : payloads.filter((p) => p.id === dialog.payloadId)).map((p) => ({
                  id: p.id,
                  label: p.name,
                }))}
                name={t('driveLimits.robot.overridePayload')}
                label={t('driveLimits.robot.overridePayload')}
                disabled={!isNew}
                testId="robot-override-payload"
                sx={{ maxWidth: 320 }}
              />
              <AxisValuesField
                testId="robot-override-axes"
                values={{}}
                draft={dialog.declared.limits}
                errors={dialog.errors?.limits}
                onChange={(key, value) =>
                  setDialog({ ...dialog, declared: { ...dialog.declared, limits: { ...dialog.declared.limits, [key]: value } } })
                }
              />
              <Stack direction="row" alignItems="center" justifyContent="space-between">
                <Typography sx={{ fontSize: fs.label, fontWeight: 700 }}>{t('driveLimits.bands.title')}</Typography>
                <AddBandButton
                  onClick={() =>
                    setDialog({ ...dialog, declared: { ...dialog.declared, bands: [...dialog.declared.bands, { low: '', high: '', accel: '' }] } })
                  }
                />
              </Stack>
              <BandsField
                bands={[]}
                draft={dialog.declared.bands}
                errors={dialog.errors?.bands}
                onChange={(bands) => setDialog({ ...dialog, declared: { ...dialog.declared, bands } })}
              />
            </Stack>
          </DialogContent>
        )}
        <DialogActions>
          <Button variant="outlined" color="inherit" onClick={() => setDialog(null)}>
            {tc('action.cancel')}
          </Button>
          {/* An override that sets nothing is no override; the button waits for a number or a band. */}
          <Button
            variant="contained"
            onClick={confirmDialog}
            disabled={!dialog?.payloadId || isDeclaredEmpty(declaredFromDraft(dialog.declared).declared)}
            data-testid="robot-override-ok"
          >
            {tc(isNew ? 'action.add' : 'action.save')}
          </Button>
        </DialogActions>
      </Dialog>
    </Box>
  );
}
