import { useTranslation } from 'react-i18next';
import { apiClient } from '../../api/client';
import { type components } from '../../api/types';
import BlankOrFileAddDialog from './BlankOrFileAddDialog';
import { TemplateFileError, parseTemplateFile } from './jobTemplateMeta';

type JobTemplate = components['schemas']['JobTemplate'];
type UpsertJobTemplate = components['schemas']['UpsertJobTemplate'];

/**
 * "+ Add" dialog for job templates.
 *
 * A file may hold a `JobTemplate` as the server returns it or a bare skeleton array; its
 * `mission_skeleton` is used, and empty name and description fields take the file's values. A blank
 * source creates a template with no steps. Steps are edited later through the card's "Edit"
 * (`MissionSkeletonEditor`). The organization field is not in the mockup, but the edit form and
 * filters already handle organizations, so creation takes it too.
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
  return (
    <BlankOrFileAddDialog
      open={open}
      onClose={onClose}
      onCreated={onCreated}
      text={{
        title: t('jobTemplates.form.createTitle'),
        source: t('jobTemplates.add.source'),
        sourceBlank: t('jobTemplates.add.sourceBlank'),
        sourceFile: t('jobTemplates.add.sourceFile'),
        name: t('jobTemplates.form.name'),
        namePlaceholder: t('jobTemplates.add.namePlaceholder'),
        nameRequired: t('jobTemplates.validation.required'),
        file: t('jobTemplates.add.file'),
        // Only the blank source has a footer note (steps are added via the card's "Edit").
        foot: { blank: t('jobTemplates.add.blankFoot') },
        description: {
          label: t('jobTemplates.form.description'),
          placeholder: t('jobTemplates.add.descriptionPlaceholder'),
        },
      }}
      testId="job-template-file-input"
      parse={parseTemplateFile}
      fileProblem={(error) => (error instanceof TemplateFileError ? t(`jobTemplates.add.errors.${error.problem}`) : null)}
      facts={(parsed) => [t('jobTemplates.steps.countCaption', { count: parsed.skeleton.length })]}
      create={(fields, parsed) => {
        const body: UpsertJobTemplate = {
          name: fields.name,
          description: fields.description,
          mission_skeleton: parsed ? parsed.skeleton : [],
          organization_id: fields.organizationId,
        };
        return apiClient.post<JobTemplate>('/job-templates', body);
      }}
    />
  );
}
