import { useState, type FormEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { apiClient } from '../../api/client';
import { ApiError, type components } from '../../api/types';
import type { EveryField } from '../../api/everyField';
import { useAppDispatch } from '../../app/hooks';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { notificationEnqueued } from '../ui/uiSlice';
import { OrganizationSelect } from './OrganizationField';
import RoleSelect from './RoleSelect';
import type { ServerRole } from './serverRoles';
import type { Organization } from './useOrganizations';

type User = components['schemas']['User'];
type Activate = components['schemas']['Activate'];

interface ActivateUserDialogProps {
  /** The account that waits; the dialog mounts with it, so each opens on the defaults. */
  user: User;
  organizations: Organization[];
  withinReach: (role: string) => boolean;
  selfRoleLabel: string;
  onClose: () => void;
  /**
   * The account waits no more: it was activated here, or someone else activated it or turned it
   * down first. The list is to be read again.
   */
  onSettled: () => void;
}

/**
 * Activates an account that was asked for: the role and the organization it is given, after which it
 * can sign in. It opens on the lowest role; the organization is chosen, as in the add dialog.
 */
export default function ActivateUserDialog({
  user,
  organizations,
  withinReach,
  selfRoleLabel,
  onClose,
  onSettled,
}: ActivateUserDialogProps) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const [role, setRole] = useState<ServerRole>('Operator');
  const [organizationId, setOrganizationId] = useState<string | null>(null);
  const [tried, setTried] = useState(false);
  const [busy, setBusy] = useState(false);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    setTried(true);
    if (!organizationId) return;
    setBusy(true);
    try {
      const body: EveryField<Activate> = { role, organization_id: organizationId };
      await apiClient.put(`/users/${user.id}/activation`, body);
      dispatch(notificationEnqueued(t('users.activation.done', { name: user.username }), 'success'));
      onSettled();
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      setBusy(false);
      if (error instanceof ApiError && (error.status === 404 || error.status === 409)) onSettled();
    }
  };

  return (
    <FormDialogFrame
      open
      narrow
      title={t('users.activation.title')}
      subtitle={user.username}
      onSubmit={(event) => void submit(event)}
      onClose={onClose}
      busy={busy}
      submitLabel={t('users.actions.activate')}
    >
      <RoleSelect value={role} onChange={setRole} withinReach={withinReach} selfRoleLabel={selfRoleLabel} />
      <OrganizationSelect
        organizations={organizations}
        value={organizationId}
        onChange={setOrganizationId}
        required
        error={tried && !organizationId}
        helperText={tried && !organizationId ? t('users.validation.organizationRequired') : undefined}
      />
    </FormDialogFrame>
  );
}
