import {
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Stack,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';
import { WarningAmber } from '../../components/icons';
import {
  ORGANIZATION_ENTITIES,
  type OrganizationReferences,
} from './useOrganizationReferences';

interface Props {
  /** Organization whose deletion was refused; `null` closes the dialog. */
  organization: { id: string; name: string; code?: string | null } | null;
  references: OrganizationReferences | null;
  onClose: () => void;
  /** Alternative path: deactivate instead. Omitted without permission. */
  onDeactivate?: () => void;
  deactivating?: boolean;
}

/**
 * Screen shown when an organization cannot be deleted (ADR-030).
 *
 * A bare "cannot delete" would send operators hunting through every master data screen. The server
 * counts what references the organization and how many, so the dialog lists exactly that and offers
 * the alternative (deactivation) in the same place.
 */
export default function OrganizationDeleteBlockedDialog({
  organization,
  references,
  onClose,
  onDeactivate,
  deactivating,
}: Props) {
  const { t } = useTranslation('solution');
  if (!organization) return null;

  const counts = new Map((references?.counts ?? []).map((c) => [c.entity, c.count]));
  const referencing = ORGANIZATION_ENTITIES.filter((entity) => (counts.get(entity) ?? 0) > 0);

  return (
    <Dialog open onClose={onClose} maxWidth="xs" fullWidth>
      {/* Header: warning triangle (`alert-triangle` in icon-map), title, and the organization on one line. */}
      <DialogTitle sx={{ pb: 1, display: 'flex', alignItems: 'flex-start', gap: 1.25 }}>
        <WarningAmber color="error" sx={{ fontSize: 20, mt: 0.25, flex: 'none' }} />
        <span>
          <Typography variant="subtitle1" component="span" fontWeight={700} lineHeight={1.45} display="block">
            {t('organizations.delete.blockedTitle')}
          </Typography>
          <Typography variant="caption" component="span" color="text.secondary" display="block">
            {organization.name}
            {organization.code ? ` · ${organization.code}` : ''}
          </Typography>
        </span>
      </DialogTitle>
      <DialogContent>
        <Stack spacing={1.5}>
          <Stack spacing={0.5}>
            <Typography variant="overline" color="probe.textFaint">
              {t('organizations.delete.blockedRefsLabel')}
            </Typography>
            <Stack
              divider={<div />}
              sx={{ border: 1, borderColor: 'divider', borderRadius: 1, overflow: 'hidden' }}
            >
              {referencing.map((entity) => (
                <Stack
                  key={entity}
                  data-org-ref={entity}
                  direction="row"
                  justifyContent="space-between"
                  alignItems="center"
                  sx={{ px: 1.5, py: 1, borderBottom: 1, borderColor: 'divider' }}
                >
                  <Typography variant="body2">
                    {t(`organizations.entities.${entity}`)}
                  </Typography>
                  <Typography variant="body2" fontWeight={700}>
                    {t('organizations.delete.blockedCount', { count: counts.get(entity) ?? 0 })}
                  </Typography>
                </Stack>
              ))}
            </Stack>
          </Stack>
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose} variant="outlined" color="inherit">
          {t('organizations.delete.close')}
        </Button>
        {onDeactivate && (
          <Button onClick={onDeactivate} variant="contained" disabled={deactivating}>
            {t('organizations.delete.deactivate')}
          </Button>
        )}
      </DialogActions>
    </Dialog>
  );
}
