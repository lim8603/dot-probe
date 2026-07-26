import {
  Alert,
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Stack,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';
import {
  ORGANIZATION_ENTITIES,
  type OrganizationReferences,
} from './useOrganizationReferences';

interface Props {
  /** 삭제가 거부된 조직 (없으면 닫힘). */
  organization: { id: string; name: string; code?: string | null } | null;
  references: OrganizationReferences | null;
  onClose: () => void;
  /** 대안 경로 — 비활성 전환. 권한이 없으면 생략된다. */
  onDeactivate?: () => void;
  deactivating?: boolean;
}

/**
 * 삭제 거부 화면 (ADR-030).
 *
 * "삭제할 수 없습니다"만 띄우면 운영자는 아홉 화면을 뒤지게 된다. 서버가 무엇이
 * 몇 건 참조 중인지 세어 주므로 **그 목록을 그대로 보여주고**, 지우는 대신 택할
 * 수 있는 길(비활성 전환)을 같은 자리에 둔다.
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
      <DialogTitle sx={{ pb: 1 }}>
        <Typography variant="subtitle1" fontWeight={700} lineHeight={1.45}>
          {t('organizations.delete.blockedTitle')}
        </Typography>
        <Typography variant="caption" color="text.secondary">
          {organization.name}
          {organization.code ? ` · ${organization.code}` : ''}
        </Typography>
      </DialogTitle>
      <DialogContent>
        <Stack spacing={1.5}>
          <Stack spacing={0.5}>
            <Typography variant="overline" color="text.disabled">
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
          <Alert severity="info" variant="outlined">
            {t('organizations.delete.blockedNote')}
          </Alert>
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose} color="inherit">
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
