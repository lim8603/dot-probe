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
 * 작업양식 「+ 추가」 다이얼로그 (디자인 2차 A · 시안 `JobTemplateMasterDetail`).
 *
 * 첫 칸 「원본」 = **JSON 임포트 | 빈 골격**. 파일이면 서버가 주는 `JobTemplate` 꼴이나
 * 골격 배열을 읽어 `mission_skeleton` 을 싣고(빈 이름 · 설명은 파일 값으로), 빈 골격이면
 * 스텝 없는 양식이 선다. 스텝 편집은 상세의 「편집」(`MissionSkeletonEditor`)에서 한다.
 * 「조직」 칸은 시안에 없지만 편집 폼 · 필터가 조직을 이미 다루므로 생성에서도 받는다.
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

  // 「빈 …」이 왼쪽 · 기본값이다(🧭 6차 16~19) — 파일은 있을 때 고르는 쪽.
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
      // 파일 임포트에는 안내 줄이 없다(🧭 5차 · P2) — 빈 골격만 「스텝은 카드의 「편집」에서」를 든다.
      footerCaption={source === 'file' ? undefined : t('jobTemplates.add.blankFoot')}
    >
      <SourceChoice
        label={t('jobTemplates.add.source')}
        value={source}
        onChange={setSource}
        options={[
          {
            key: 'blank',
            label: t('jobTemplates.add.sourceBlank'),
            help: t('jobTemplates.add.sourceBlankHelp'),
          },
          {
            key: 'file',
            label: t('jobTemplates.add.sourceFile'),
            help: t('jobTemplates.add.sourceFileHelp'),
          },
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
                size="small"
                label={t('jobTemplates.steps.countCaption', { count: parsed.skeleton.length })}
              />
            )
          }
        />
      )}
    </FormDialogFrame>
  );
}
