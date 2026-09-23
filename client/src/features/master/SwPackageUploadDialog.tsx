import { useCallback, useEffect, useRef, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import {
  Alert,
  Box,
  Chip,
  Grid,
  IconButton,
  LinearProgress,
  MenuItem,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import {
  ContentCopy as CopyIcon,
  DeleteOutline as DeleteIcon,
  InsertDriveFileOutlined as FileIcon,
  UploadFile as UploadIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { apiClient, buildPageQuery } from '../../api/client';
import { ApiError } from '../../api/types';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';
import { SW_RELEASE_OS, formatFileSize } from './swPackageMeta';
import { MONO_FONT } from '../../theme/theme';

type SwPackage = components['schemas']['SwPackage'];
type SwReleaseDetail = components['schemas']['SwReleaseDetail'];

/** 서버 업로드 상한(sw_packages `MAX_UPLOAD_BYTES`) — multipart **전체 바디** 기준. */
const MAX_UPLOAD_BYTES = 256 * 1024 * 1024;
/** 파일 자체의 클라 상한 — 텍스트 필드·boundary 오버헤드 몫을 빼 둔다(경계 413 방지). */
const MAX_FILE_BYTES = MAX_UPLOAD_BYTES - 64 * 1024;
/** Ed25519 서명 = 64바이트 = hex 128자 (서버 verify_signature 와 동일 판정). */
const SIGNATURE_HEX_RE = /^[0-9a-fA-F]{128}$/;

interface SwPackageUploadDialogProps {
  open: boolean;
  onClose: () => void;
  /** 등록 성공 직후 호출 — 목록 새로고침용 (다이얼로그는 성공 배너를 유지). */
  onUploaded: () => void;
}

type Phase = 'form' | 'uploading' | 'verify-failed' | 'error' | 'success';

/**
 * 소프트웨어 등록 다이얼로그 (TASK-058C, 시안 J4 `SwPackageUploadDialog`).
 *
 * 골격은 [`FormDialogFrame`](../../components/CrudForm/FormDialogFrame.tsx)
 * (#093 슬롯화 — J4 가 CrudFrame 프레임에 정합하도록 설계된 시안)을 쓰고,
 * 여기서는 업로드 고유분(배너·파일 존·문구)만 조립한다.
 *
 * multipart 업로드 + Ed25519 서명 검증 결과 표시. 서버는 서명 검증 실패 시
 * 등록 자체를 거부하므로(BR-SOL-04) "실패했지만 저장됨" 상태는 없다 —
 * 422 = 검증 실패 배너(입력 유지), 성공 = 해시 + "서명 검증됨" 칩.
 *
 * 열 때마다 초기화가 필요하면 부모가 `key` 를 갈아끼워 리마운트한다
 * (SwPackagesView 참조 — 리셋 effect 없이 상태가 새로 시작된다).
 */
export default function SwPackageUploadDialog({
  open,
  onClose,
  onUploaded,
}: SwPackageUploadDialogProps) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');

  const formSchema = z.object({
    package_id: z.string().trim().min(1, t('swPackages.validation.required')),
    version: z.string().trim().min(1, t('swPackages.validation.required')),
    os: z.enum(SW_RELEASE_OS),
    signature: z
      .string()
      .trim()
      .min(1, t('swPackages.validation.required'))
      .regex(SIGNATURE_HEX_RE, t('swPackages.validation.signatureHex')),
  });
  type FormValues = z.infer<typeof formSchema>;

  const form = useForm<FormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: { package_id: '', version: '', os: 'linux', signature: '' },
  });

  // 계열 목록 — 릴리즈는 **계열 아래에** 등록된다(0031). 새 계열이 필요하면
  // 소프트웨어 화면에서 먼저 만든다(시안 도움말과 같은 문구).
  const [series, setSeries] = useState<SwPackage[]>([]);
  useEffect(() => {
    if (!open) return undefined;
    let cancelled = false;
    void apiClient
      .get<Paged<SwPackage>>(
        `/sw-packages${buildPageQuery({ page: 0, pageSize: 200, sort: 'name:asc', filters: {} })}`,
      )
      .then((paged) => {
        if (!cancelled) setSeries(paged.items);
      })
      .catch(() => {
        if (!cancelled) setSeries([]);
      });
    return () => {
      cancelled = true;
    };
  }, [open]);

  const [phase, setPhase] = useState<Phase>('form');
  const [file, setFile] = useState<File | null>(null);
  const [fileError, setFileError] = useState<string | null>(null);
  const [failDetail, setFailDetail] = useState<string | null>(null);
  const [uploaded, setUploaded] = useState<SwReleaseDetail | null>(null);
  const [hashCopied, setHashCopied] = useState(false);
  const fileInput = useRef<HTMLInputElement>(null);
  const copyTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(copyTimer.current), []);

  const pickFile = useCallback(
    (picked: File | null) => {
      if (!picked) return;
      if (picked.size > MAX_FILE_BYTES) {
        setFile(null);
        setFileError(t('swPackages.validation.fileTooLarge'));
        return;
      }
      setFile(picked);
      setFileError(null);
    },
    [t],
  );

  const onSubmit = form.handleSubmit(async (values) => {
    if (!file) {
      setFileError(t('swPackages.validation.fileRequired'));
      return;
    }
    setPhase('uploading');
    setFailDetail(null);
    const body = new FormData();
    body.set('package_id', values.package_id);
    body.set('version', values.version.trim());
    body.set('os', values.os);
    body.set('signature', values.signature.trim());
    body.set('file', file);
    try {
      const created = await apiClient.postForm<SwReleaseDetail>('/sw-releases', body);
      setUploaded(created);
      setPhase('success');
      onUploaded();
    } catch (error) {
      // 422 만 서명 검증 거부(BR-SOL-04) — 그 외(401/413/500/네트워크)는
      // 일반 실패 배너로 구분해, 문제없는 서명을 재확인하러 보내지 않는다.
      const isVerifyReject = error instanceof ApiError && error.status === 422;
      setFailDetail(error instanceof Error ? error.message : String(error));
      setPhase(isVerifyReject ? 'verify-failed' : 'error');
    }
  });

  const busy = phase === 'uploading';
  const done = phase === 'success';
  // 응답은 **릴리즈 전체**라 다른 OS 빌드도 함께 온다. 방금 올린 것은 이번에 고른
  // OS 의 빌드이므로 그것으로 좁힌다 — 첫 행을 집으면 남의 해시를 보여 줄 수 있다.
  const uploadedHash =
    uploaded?.artifacts.find((a) => a.os === form.getValues('os'))?.package_hash ?? '';
  const hashShort = uploadedHash.slice(0, 8);

  return (
    <FormDialogFrame
      open={open}
      title={t('swPackages.upload.title')}
      onSubmit={(e) => void onSubmit(e)}
      onClose={onClose}
      busy={busy}
      contentDimmed={busy || done}
      submitDisabled={done}
      cancelLabel={done ? tc('action.close') : tc('action.cancel')}
      submitLabel={
        busy
          ? t('swPackages.upload.submitting')
          : done
            ? t('swPackages.upload.submitted')
            : t('swPackages.upload.submit')
      }
      footerCaption={t('swPackages.upload.permissionNote')}
      belowFields={busy && <LinearProgress sx={{ mt: 2 }} />}
      banner={
        <>
          {(phase === 'verify-failed' || phase === 'error') && (
            <Alert severity="error" sx={{ mb: 2 }}>
              <Typography variant="body2" fontWeight={600}>
                {phase === 'verify-failed'
                  ? t('swPackages.upload.failTitle')
                  : t('swPackages.upload.errorTitle')}
              </Typography>
              <Typography variant="caption" component="div">
                {t('swPackages.upload.failCaption')}
              </Typography>
              {failDetail && (
                <Typography variant="caption" component="div" sx={{ mt: 0.5, opacity: 0.8 }}>
                  {failDetail}
                </Typography>
              )}
            </Alert>
          )}
          {done && uploaded && (
            <Alert severity="success" sx={{ mb: 2 }}>
              <Stack direction="row" spacing={1} alignItems="center" flexWrap="wrap">
                <Typography variant="body2" fontWeight={600}>
                  {t('swPackages.upload.successTitle')}
                </Typography>
                <Chip size="small" color="success" label={t('swPackages.upload.verifiedChip')} />
              </Stack>
              <Stack direction="row" spacing={1} alignItems="center" sx={{ mt: 0.75 }}>
                <Typography variant="caption" fontWeight={600} color="text.secondary">
                  SHA-256
                </Typography>
                <Typography variant="caption" sx={{ fontFamily: MONO_FONT }}>
                  {hashCopied ? tc('action.copied') : hashShort}
                </Typography>
                <IconButton
                  size="small"
                  aria-label={tc('action.copy')}
                  onClick={() => {
                    void navigator.clipboard?.writeText(uploadedHash);
                    setHashCopied(true);
                    clearTimeout(copyTimer.current);
                    copyTimer.current = setTimeout(() => setHashCopied(false), 1200);
                  }}
                >
                  <CopyIcon sx={{ fontSize: 14 }} />
                </IconButton>
              </Stack>
            </Alert>
          )}
        </>
      }
    >
      <Controller
        name="package_id"
        control={form.control}
        render={({ field, fieldState }) => (
          <TextField
            {...field}
            select
            label={t('swPackages.upload.series')}
            required
            autoFocus
            error={!!fieldState.error}
            helperText={fieldState.error?.message ?? t('swPackages.upload.seriesHelp')}
          >
            {series.map((pkg) => (
              <MenuItem key={pkg.id} value={pkg.id}>
                {pkg.name}
              </MenuItem>
            ))}
          </TextField>
        )}
      />
      <Grid container spacing={2}>
        <Grid size={{ xs: 12, sm: 6 }}>
          <Controller
            name="version"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                fullWidth
                label={t('swPackages.upload.version')}
                required
                placeholder="2.4.1"
                error={!!fieldState.error}
                helperText={fieldState.error?.message ?? t('swPackages.upload.versionHelp')}
              />
            )}
          />
        </Grid>
        <Grid size={{ xs: 12, sm: 6 }}>
          <Controller
            name="os"
            control={form.control}
            render={({ field }) => (
              <TextField
                {...field}
                select
                fullWidth
                label={t('swPackages.upload.os')}
                required
                helperText={t('swPackages.upload.osHelp')}
              >
                {SW_RELEASE_OS.map((os) => (
                  <MenuItem key={os} value={os}>
                    {t(`swPackages.os.${os}`)}
                  </MenuItem>
                ))}
              </TextField>
            )}
          />
        </Grid>
      </Grid>

      <Box>
        <Typography variant="caption" fontWeight={600} color="text.secondary">
          {t('swPackages.upload.file')} *
        </Typography>
        <input
          ref={fileInput}
          type="file"
          hidden
          onChange={(e) => {
            pickFile(e.target.files?.[0] ?? null);
            // 같은 파일을 다시 선택해도 change 가 발화하도록 값은 비운다
            // (제거 후 동일 파일 재선택 데드엔드 방지).
            e.target.value = '';
          }}
        />
        {file ? (
          <Stack
            direction="row"
            spacing={1.5}
            alignItems="center"
            sx={{ mt: 0.75, p: 1.25, border: 1, borderColor: 'divider', borderRadius: 1 }}
          >
            <FileIcon color="primary" />
            <Box sx={{ flex: 1, minWidth: 0 }}>
              <Typography variant="body2" fontWeight={600} sx={{ wordBreak: 'break-all' }}>
                {file.name}
              </Typography>
              <Typography variant="caption" color="text.secondary">
                {formatFileSize(file.size)}
              </Typography>
            </Box>
            <IconButton
              size="small"
              aria-label={t('swPackages.upload.removeFile')}
              onClick={() => setFile(null)}
            >
              <DeleteIcon fontSize="small" />
            </IconButton>
          </Stack>
        ) : (
          <Box
            onClick={() => fileInput.current?.click()}
            onDragOver={(e) => e.preventDefault()}
            onDrop={(e) => {
              e.preventDefault();
              pickFile(e.dataTransfer.files?.[0] ?? null);
            }}
            sx={{
              mt: 0.75,
              p: 3,
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              gap: 0.5,
              border: 2,
              borderStyle: 'dashed',
              borderColor: fileError ? 'error.main' : 'divider',
              borderRadius: 1,
              cursor: 'pointer',
              bgcolor: 'action.hover',
            }}
          >
            <UploadIcon color="action" />
            <Typography variant="body2" fontWeight={600}>
              {t('swPackages.upload.dropTitle')}
            </Typography>
            <Typography variant="caption" color="text.disabled">
              {t('swPackages.upload.dropSub')}
            </Typography>
          </Box>
        )}
        <Typography
          variant="caption"
          color={fileError ? 'error' : 'text.disabled'}
          sx={{ display: 'block', mt: 0.5 }}
        >
          {fileError ?? t('swPackages.upload.maxSize')}
        </Typography>
      </Box>

      <Controller
        name="signature"
        control={form.control}
        render={({ field, fieldState }) => (
          <TextField
            {...field}
            label={t('swPackages.upload.signature')}
            required
            placeholder="3f8a…c91e"
            error={!!fieldState.error}
            helperText={fieldState.error?.message ?? t('swPackages.upload.signatureHelp')}
            slotProps={{ input: { sx: { fontFamily: MONO_FONT, fontSize: 13 } } }}
          />
        )}
      />
    </FormDialogFrame>
  );
}
