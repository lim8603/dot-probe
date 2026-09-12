import { useCallback, useEffect, useMemo, useState } from 'react';
import { Alert, Box, Button, Chip, CircularProgress, Stack, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { apiClient } from '../../api/client';
import { ApiError, type components } from '../../api/types';
import ConfirmDeleteDialog from '../../components/CrudForm/ConfirmDeleteDialog';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import VersionTab from '../../components/master/VersionTab';
import EditToggleBar from '../../components/master/EditToggleBar';
import ReferenceTable from '../../components/master/ReferenceTable';
import { pinNoteFor, sortNewestFirst, toVersionRow, type VersionRow } from '../../components/master/versionRows';
import { downloadJson, fileNameSafe } from '../../components/master/downloadFile';
import InstructionStepEditor from './InstructionStepEditor';
import { OrganizationSelect } from './OrganizationField';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import { useReferenceList, useVersionList } from './useVersions';
import {
  categoryChipColor,
  stepBody,
  toEditSteps,
  toStepInputs,
  type InstructionEditStep,
} from './workInstructionMeta';

type WorkInstructionPack = components['schemas']['WorkInstructionPack'];
type InstructionStep = components['schemas']['InstructionStep'];
type PackDetail = components['schemas']['PackDetail'];
type UpsertPack = components['schemas']['UpsertPack'];
type WorkInstructionVersion = components['schemas']['WorkInstructionVersion'];
type WorkInstructionReference = components['schemas']['WorkInstructionReference'];

interface Props {
  /** 선택된 팩(목록 행) — id 로 상세를 조회한다. 부모가 key={pack.id} 로 렌더. */
  pack: WorkInstructionPack;
  canWrite: boolean;
  /** 목록에 반영될 변화(명칭 · 버전 · 해시) 후 — 부모가 목록을 재조회. */
  onChanged: () => void;
  /** 삭제 성공 — 부모가 선택 해제 + 재조회. */
  onDeleted: () => void;
}

/** 읽기 스텝 시퀀스 — 편집 밖의 리치 본문. */
function StepReadList({ steps }: { steps: InstructionStep[] }) {
  const { t } = useTranslation('solution');
  if (steps.length === 0) {
    return (
      <Typography variant="body2" color="text.disabled">
        {t('workInstructions.steps.emptyRead')}
      </Typography>
    );
  }
  return (
    <Stack spacing={1.5}>
      {steps.map((step, index) => (
        <Box key={step.id} sx={{ border: '1px solid', borderColor: 'divider', borderRadius: 1, p: 1.5 }}>
          <Stack direction="row" spacing={1} alignItems="center">
            <Chip size="small" label={index + 1} sx={{ fontWeight: 700 }} />
            {step.step_type && (
              <Chip
                size="small"
                color={categoryChipColor(step.step_type)}
                label={t(`workInstructions.steps.categories.${step.step_type}`, step.step_type)}
              />
            )}
          </Stack>
          <Typography variant="body2" sx={{ mt: 1, whiteSpace: 'pre-wrap', lineHeight: 1.6 }}>
            {stepBody(step.parameters)}
          </Typography>
        </Box>
      ))}
    </Stack>
  );
}

/**
 * 작업지시서 상세 카드 — 넷 공통 버전 UX(TASK-177 S2 · 시안 `WorkInstructionMasterDetail`).
 *
 * `MasterDetailShell` 위에 선다: 헤더(명칭 · `v{n}` · 핀 n) → 탭 둘(구성 · 버전) → 속성(조직 ·
 * 버전 · 스텝 수 · 수정일) → 참조 솔루션 표 → 스텝. **카드는 읽기로 열리고** 헤더 「편집」이 명칭 ·
 * 조직 · 스텝을 풀며, 바닥 저장 막대가 핀 안내(「핀한 솔루션 n → 저장하면 v{n+1}」 / 제자리)를 든다.
 * 상세는 `PackDetail`(팩 + 순차 스텝)로 따로 조회하고 ETag 를 낙관적 잠금(If-Match)에 쓴다 —
 * 저장 시 서버가 해시를 재계산하고, 핀 규칙대로 제자리 또는 새 버전이 된다(ADR-065). 승인
 * 워크플로는 없다(0053). 삭제는 참조 솔루션이 있으면 서버 409.
 */
export default function WorkInstructionDetailPanel({ pack, canWrite, onChanged, onDeleted }: Props) {
  const { t, i18n } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();

  const [detail, setDetail] = useState<PackDetail | null>(null);
  const [etag, setEtag] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [name, setName] = useState('');
  const [orgId, setOrgId] = useState('');
  const [steps, setSteps] = useState<InstructionEditStep[]>([]);
  const [dirty, setDirty] = useState(false);
  const [busy, setBusy] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [editing, setEditing] = useState(false);
  const [tab, setTab] = useState('compose');

  const orgs = useOrganizations();
  const orgLabel = useOrganizationLabel(orgs.byId);
  const versions = useVersionList<WorkInstructionVersion>('work-instructions', pack.id);
  const references = useReferenceList<WorkInstructionReference>('work-instructions', pack.id);
  const versionRows = useMemo(
    () => (versions.items ? sortNewestFirst(versions.items).map(toVersionRow) : null),
    [versions.items],
  );

  const applyDetail = useCallback((data: PackDetail, nextEtag: string | null) => {
    setDetail(data);
    setEtag(nextEtag);
    setName(data.pack.name);
    setOrgId(data.pack.organization_id ?? '');
    setSteps(toEditSteps(data.steps));
    setDirty(false);
  }, []);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await apiClient.getWithMeta<PackDetail>(`/work-instructions/${pack.id}`);
      applyDetail(res.data, res.etag);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, [pack.id, applyDetail]);

  useEffect(() => {
    void load();
  }, [load]);

  const toastError = useCallback(
    (e: unknown) => {
      dispatch(notificationEnqueued(e instanceof Error ? e.message : String(e), 'error'));
    },
    [dispatch],
  );

  const head = detail?.pack.version ?? pack.version;
  const pinNote = pinNoteFor(references.items ?? [], head);

  const startEdit = () => {
    setTab('compose');
    setEditing(true);
  };
  const cancelEdit = () => {
    if (detail) applyDetail(detail, etag);
    setEditing(false);
  };

  const save = async () => {
    if (!canWrite || !name.trim()) return;
    setBusy(true);
    try {
      const body: UpsertPack = {
        name: name.trim(),
        steps: toStepInputs(steps),
        organization_id: orgId || null,
      };
      const res = await apiClient.putWithMeta<PackDetail>(`/work-instructions/${pack.id}`, body, {
        ifMatch: etag ?? undefined,
      });
      applyDetail(res.data, res.etag);
      setEditing(false);
      dispatch(notificationEnqueued(t('workInstructions.detail.saved'), 'success'));
      versions.refresh();
      references.refresh();
      onChanged();
    } catch (e) {
      if (e instanceof ApiError && e.status === 412) {
        dispatch(notificationEnqueued(t('workInstructions.detail.conflict'), 'warning'));
        setEditing(false);
        await load();
      } else {
        toastError(e);
      }
    } finally {
      setBusy(false);
    }
  };

  /** 되돌리기 — 옛 스냅샷이 머리가 된다(핀 없으면 제자리 · 있으면 v{n+1}, 서버 규칙). */
  const restoreVersion = async (row: VersionRow) => {
    try {
      const res = await apiClient.post<PackDetail>(`/work-instructions/${pack.id}/versions/${row.version}/restore`, {});
      dispatch(notificationEnqueued(tc('versions.restored', { from: row.version, to: res.pack.version }), 'success'));
      await load();
      versions.refresh();
      onChanged();
    } catch (e) {
      toastError(e);
      throw e;
    }
  };

  const remove = async () => {
    setBusy(true);
    try {
      await apiClient.del(`/work-instructions/${pack.id}`, { ifMatch: etag ?? undefined });
      setConfirmDelete(false);
      dispatch(notificationEnqueued(t('workInstructions.detail.deleted'), 'success'));
      onDeleted();
    } catch (e) {
      if (e instanceof ApiError && e.status === 412) {
        dispatch(notificationEnqueued(t('workInstructions.detail.conflict'), 'warning'));
        setConfirmDelete(false);
        await load();
      } else {
        toastError(e);
      }
    } finally {
      setBusy(false);
    }
  };

  if (loading) {
    return (
      <Box sx={{ display: 'flex', justifyContent: 'center', p: 4 }}>
        <CircularProgress />
      </Box>
    );
  }
  if (error) {
    return (
      <Box sx={{ p: 2.5 }}>
        <Alert severity="error">{error}</Alert>
      </Box>
    );
  }
  if (!detail) return null;

  return (
    <>
      <MasterDetailShell
        title={detail.pack.name}
        headerEditor={
          editing ? (
            <TextField
              size="small"
              fullWidth
              required
              label={t('workInstructions.detail.name')}
              value={name}
              error={!name.trim()}
              onChange={(e) => {
                setName(e.target.value);
                setDirty(true);
              }}
            />
          ) : undefined
        }
        // 머리 = `v{n}` + 핀 n. 해시는 화면에 없다(ADR-065 결정 4).
        titleAdornment={
          <Stack direction="row" spacing={0.5}>
            <Chip size="small" color="primary" label={`v${detail.pack.version}`} />
            {detail.pack.referenced_by_count > 0 && (
              <Chip
                size="small"
                variant="outlined"
                label={t('workInstructions.detail.pinnedBy', { count: detail.pack.referenced_by_count })}
              />
            )}
          </Stack>
        }
        subtitle={detail.pack.organization_id ? orgLabel(detail.pack.organization_id) : undefined}
        editing={editing}
        tabs={{
          value: tab,
          onChange: setTab,
          items: [
            { key: 'compose', label: tc('detail.compose') },
            { key: 'versions', label: tc('versions.tab'), count: versionRows?.length },
          ],
        }}
        onEdit={canWrite ? startEdit : undefined}
        footer={
          editing ? (
            <EditToggleBar
              pinNote={pinNote}
              head={head}
              onCancel={cancelEdit}
              onSave={() => void save()}
              saving={busy}
              saveDisabled={!dirty || !name.trim()}
            />
          ) : undefined
        }
        attributes={
          tab !== 'compose'
            ? undefined
            : [
                {
                  label: t('organizations.field.label'),
                  value: orgLabel(detail.pack.organization_id),
                  editor: editing ? (
                    <OrganizationSelect
                      organizations={orgs.organizations}
                      value={orgId}
                      onChange={(v) => {
                        setOrgId(v ?? '');
                        setDirty(true);
                      }}
                    />
                  ) : undefined,
                },
                { label: t('workInstructions.columns.version'), value: `v${detail.pack.version}` },
                { label: t('workInstructions.detail.stepCount'), value: String(detail.steps.length) },
                {
                  label: t('workInstructions.columns.updatedAt'),
                  value: new Date(detail.pack.updated_at).toLocaleString(i18n.language),
                },
              ]
        }
        extra={
          !editing && tab === 'compose' ? (
            <Stack direction="row" spacing={0.5}>
              {/* 내보내기 = 추가 다이얼로그의 파일 임포트와 같은 모양(pack.name · steps[step_type · parameters]) — 왕복한다(#195 8.3). */}
              <Button
                size="small"
                variant="text"
                sx={{ textTransform: 'none' }}
                data-testid="work-instruction-export"
                onClick={() =>
                  downloadJson(`${fileNameSafe(detail.pack.name)}-v${detail.pack.version}.json`, {
                    pack: { name: detail.pack.name },
                    steps: detail.steps.map((s) => ({ step_type: s.step_type, parameters: s.parameters })),
                  })
                }
              >
                {t('workInstructions.detail.export')}
              </Button>
              {canWrite && (
                <Button
                  size="small"
                  variant="text"
                  color="error"
                  sx={{ textTransform: 'none' }}
                  disabled={busy || detail.pack.referenced_by_count > 0}
                  title={detail.pack.referenced_by_count > 0 ? t('workInstructions.detail.referencedHint') : undefined}
                  onClick={() => setConfirmDelete(true)}
                >
                  {t('workInstructions.detail.delete')}
                </Button>
              )}
            </Stack>
          ) : null
        }
      >
        {tab === 'versions' ? (
          <VersionTab
            rows={versionRows}
            error={versions.error}
            label={t('workInstructions.versions.title')}
            canRestore={canWrite && !editing}
            restoreOutcome={pinNote ? { bump: true, next: head + 1 } : { bump: false, head }}
            onRestore={restoreVersion}
          />
        ) : (
          <Stack spacing={2}>
            <Stack spacing={0.5} data-testid="work-instruction-references">
              <Typography variant="subtitle2">{t('references.title')}</Typography>
              <ReferenceTable
                rows={
                  references.items
                    ? references.items.map((ref) => ({
                        solutionId: ref.solution_id,
                        solutionName: ref.solution_name,
                        lifecycle: ref.lifecycle,
                        version: ref.version ?? null,
                      }))
                    : null
                }
                error={references.error}
                latest={head}
              />
            </Stack>
            {editing ? (
              <InstructionStepEditor
                steps={steps}
                onChange={(next) => {
                  setSteps(next);
                  setDirty(true);
                }}
              />
            ) : (
              <Stack spacing={1.5}>
                <Typography variant="subtitle2">{t('workInstructions.steps.title')}</Typography>
                <StepReadList steps={detail.steps} />
                {!canWrite && (
                  <Typography variant="caption" color="text.disabled">
                    {t('workInstructions.detail.readonlyViewer')}
                  </Typography>
                )}
              </Stack>
            )}
          </Stack>
        )}
      </MasterDetailShell>

      <ConfirmDeleteDialog
        open={confirmDelete}
        targetName={detail.pack.name}
        onConfirm={() => void remove()}
        onClose={() => setConfirmDelete(false)}
        deleting={busy}
      />
    </>
  );
}
