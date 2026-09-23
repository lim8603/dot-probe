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
import { PackFileError, parsePackFile, type ParsedPackFile } from './workInstructionMeta';

type PackDetail = components['schemas']['PackDetail'];

/**
 * 작업지시서 「+ 추가」 다이얼로그 (디자인 2차 A · 시안 `WorkInstructionMasterDetail`).
 *
 * 첫 칸 「원본」 = **팩 파일 임포트 | 빈 초안**. 파일이면 서버가 주는 꼴(`PackDetail` ·
 * `UpsertPack` · 스텝 배열)의 JSON 을 읽어 스텝을 싣고, 이름이 비어 있으면 파일의
 * 이름으로 채운다. 어느 쪽이든 `POST /work-instructions` 한 번으로 초안이 선다 —
 * 서버에 팩 파일 계약은 없어 임포트는 클라이언트 왕복이다(zip 팩 포맷 = `*`).
 */
export default function WorkInstructionAddDialog({
  open,
  onClose,
  onCreated,
}: {
  open: boolean;
  onClose: () => void;
  onCreated: (created: PackDetail) => void;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const orgs = useOrganizations();

  // 「빈 …」이 왼쪽 · 기본값이다(🧭 6차 16~19) — 파일은 있을 때 고르는 쪽.
  const [source, setSource] = useState<'file' | 'blank'>('blank');
  const [name, setName] = useState('');
  const [organizationId, setOrganizationId] = useState('');
  const [file, setFile] = useState<File | null>(null);
  const [parsed, setParsed] = useState<ParsedPackFile | null>(null);
  const [fileError, setFileError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [submitted, setSubmitted] = useState(false);

  const pickFile = async (picked: File) => {
    setFileError(null);
    try {
      const result = parsePackFile(await picked.text());
      setFile(picked);
      setParsed(result);
      if (!name.trim() && result.name) setName(result.name);
    } catch (error) {
      setFile(null);
      setParsed(null);
      setFileError(
        error instanceof PackFileError
          ? t(`workInstructions.add.errors.${error.problem}`)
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
      const created = await apiClient.post<PackDetail>('/work-instructions', {
        name: name.trim(),
        steps: source === 'file' && parsed ? parsed.steps : [],
        organization_id: organizationId || null,
      });
      onCreated(created);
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
      title={t('workInstructions.create.title')}
      onSubmit={(e) => void onSubmit(e)}
      onClose={onClose}
      busy={busy}
      submitLabel={tc('action.add')}
      submitDisabled={!canSubmit}
      footerCaption={t(source === 'file' ? 'workInstructions.add.fileFoot' : 'workInstructions.add.blankFoot')}
    >
      <SourceChoice
        label={t('workInstructions.add.source')}
        value={source}
        onChange={setSource}
        options={[
          {
            key: 'blank',
            label: t('workInstructions.add.sourceBlank'),
            help: t('workInstructions.add.sourceBlankHelp'),
          },
          {
            key: 'file',
            label: t('workInstructions.add.sourceFile'),
            help: t('workInstructions.add.sourceFileHelp'),
          },
        ]}
      />
      <TextField
        label={t('workInstructions.create.name')}
        value={name}
        onChange={(e) => setName(e.target.value)}
        required
        autoFocus
        error={submitted && nameMissing}
        helperText={submitted && nameMissing ? t('workInstructions.validation.required') : undefined}
        placeholder={t('workInstructions.add.namePlaceholder')}
      />
      <OrganizationSelect
        organizations={orgs.organizations}
        value={organizationId}
        onChange={(value) => setOrganizationId(value ?? '')}
      />
      {source === 'file' && (
        <FilePickField
          label={t('workInstructions.add.file')}
          required
          accept=".json,application/json"
          file={file}
          testId="work-instruction-file-input"
          error={fileError}
          onPick={(picked) => void pickFile(picked)}
          summary={
            parsed && (
              <Chip
                size="small"
                label={t('workInstructions.add.stepCount', { count: parsed.steps.length })}
              />
            )
          }
        />
      )}
    </FormDialogFrame>
  );
}
