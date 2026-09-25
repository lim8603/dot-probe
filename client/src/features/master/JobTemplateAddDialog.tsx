import { useState } from 'react';
import { Chip, TextField } from '@mui/material';
import { useTranslation } from 'react-i18next';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import FilePickField from '../../components/master/FilePickField';
import SourceChoice from '../../components/master/SourceChoice';
import { apiClient } from '../../api/client';
import { type components } from '../../api/types';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { OrganizationSelect } from './OrganizationField';
import { useOrganizations } from './useOrganizations';
import { TemplateFileError, parseTemplateFile, type ParsedTemplateFile } from './jobTemplateMeta';

type JobTemplate = components['schemas']['JobTemplate'];
type UpsertJobTemplate = components['schemas']['UpsertJobTemplate'];

/**
 * "+ Add" dialog for job templates.
 *
 * The first row picks the source: start blank or import a file. A file may hold a `JobTemplate` as
 * the server returns it or a bare skeleton array; its `mission_skeleton` is used, and empty name
 * and description fields take the file's values. A blank source creates a template with no steps.
 * Steps are edited later through the card's "Edit" (`MissionSkeletonEditor`). The organization field
 * is not in the mockup, but the edit form and filters already handle organizations, so creation
 * takes it too.
 */
export default function JobTemplateAddDialog({
  open,
  onClose,
  onCreated,
}: {
  open: boolean;
  onClose: () => void;
  onCreated: (created: JobTemplate) => void;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const orgs = useOrganizations();

  // Blank is the default, on the left; a file is chosen when there is one.
  const [source, setSource] = useState<'file' | 'blank'>('blank');
  const [name, setName] = useState('');
  const [description, setDescription] = useState('');
  const [organizationId, setOrganizationId] = useState('');
  const [file, setFile] = useState<File | null>(null);
  const [parsed, setParsed] = useState<ParsedTemplateFile | null>(null);
  const [fileError, setFileError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [submitted, setSubmitted] = useState(false);

  const pickFile = async (picked: File) => {
    setFileError(null);
    try {
      const result = parseTemplateFile(await picked.text());
      setFile(picked);
      setParsed(result);
      if (!name.trim() && result.name) setName(result.name);
      if (!description.trim() && result.description) setDescription(result.description);
    } catch (error) {
      setFile(null);
      setParsed(null);
      setFileError(
        error instanceof TemplateFileError
          ? t(`jobTemplates.add.errors.${error.problem}`)
          : error instanceof Error
            ? error.message
            : String(error),
      );
    }
  };

  const nameMissing = !name.trim();
  const canSubmit = !nameMissing && (source === 'blank' || !!parsed);

  const onSubmit = async (e: React.FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    setSubmitted(true);
    if (!canSubmit) return;
    setBusy(true);
    try {
      const body: UpsertJobTemplate = {
        name: name.trim(),
        description: description.trim() || null,
        mission_skeleton: source === 'file' && parsed ? parsed.skeleton : [],
        organization_id: organizationId || null,
      };
      onCreated(await apiClient.post<JobTemplate>('/job-templates', body));
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
    } finally {
      setBusy(false);
    }
  };

  return (
    <FormDialogFrame
      narrow
      open={open}
      title={t('jobTemplates.form.createTitle')}
      onSubmit={(e) => void onSubmit(e)}
      onClose={onClose}
      busy={busy}
      submitLabel={tc('action.add')}
      submitDisabled={!canSubmit}
      // Only the blank source shows a footer note (steps are added via the card's "Edit").
      footerCaption={source === 'file' ? undefined : t('jobTemplates.add.blankFoot')}
    >
      <SourceChoice
        label={t('jobTemplates.add.source')}
        value={source}
        onChange={setSource}
        options={[
          { key: 'blank', label: t('jobTemplates.add.sourceBlank') },
          { key: 'file', label: t('jobTemplates.add.sourceFile') },
        ]}
      />
      <TextField
        label={t('jobTemplates.form.name')}
        value={name}
        onChange={(e) => setName(e.target.value)}
        required
        autoFocus
        error={submitted && nameMissing}
        helperText={submitted && nameMissing ? t('jobTemplates.validation.required') : undefined}
        placeholder={t('jobTemplates.add.namePlaceholder')}
      />
      <TextField
        label={t('jobTemplates.form.description')}
        value={description}
        onChange={(e) => setDescription(e.target.value)}
        placeholder={t('jobTemplates.add.descriptionPlaceholder')}
      />
      <OrganizationSelect
        organizations={orgs.organizations}
        value={organizationId}
        onChange={(value) => setOrganizationId(value ?? '')}
      />
      {source === 'file' && (
        <FilePickField
          label={t('jobTemplates.add.file')}
          required
          accept=".json,application/json"
          file={file}
          testId="job-template-file-input"
          error={fileError}
          onPick={(picked) => void pickFile(picked)}
          summary={
            parsed && (
              <Chip
                label={t('jobTemplates.steps.countCaption', { count: parsed.skeleton.length })}
              />
            )
          }
        />
      )}
    </FormDialogFrame>
  );
}
