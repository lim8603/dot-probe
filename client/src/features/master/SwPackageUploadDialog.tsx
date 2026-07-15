import { useCallback, useEffect, useRef, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import {
  Alert,
  Box,
  Button,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Grid,
  IconButton,
  LinearProgress,
  MenuItem,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import {
  Close as CloseIcon,
  ContentCopy as CopyIcon,
  Delete as DeleteIcon,
  InsertDriveFileOutlined as FileIcon,
  UploadFile as UploadIcon,
} from '@mui/icons-material';
import { useTranslation } from 'react-i18next';
import { apiClient } from '../../api/client';
import { ApiError } from '../../api/types';
import { type components } from '../../api/types';
import { SW_TARGET_DEVICE_TYPES, formatFileSize } from './swPackageMeta';

type SwPackage = components['schemas']['SwPackage'];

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
 * SW 패키지 등록 다이얼로그 (TASK-058C, 시안 J4 `SwPackageUploadDialog`).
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
    name: z.string().trim().min(1, t('swPackages.validation.required')),
    version: z.string().trim().min(1, t('swPackages.validation.required')),
    target_device_type: z.enum(SW_TARGET_DEVICE_TYPES),
    signature: z
      .string()
      .trim()
      .min(1, t('swPackages.validation.required'))
      .regex(SIGNATURE_HEX_RE, t('swPackages.validation.signatureHex')),
  });
  type FormValues = z.infer<typeof formSchema>;

  const form = useForm<FormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: { name: '', version: '', target_device_type: 'server', signature: '' },
  });

  const [phase, setPhase] = useState<Phase>('form');
  const [file, setFile] = useState<File | null>(null);
  const [fileError, setFileError] = useState<string | null>(null);
  const [failDetail, setFailDetail] = useState<string | null>(null);
  const [uploaded, setUploaded] = useState<SwPackage | null>(null);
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
    body.set('name', values.name.trim());
    body.set('version', values.version.trim());
    body.set('target_device_type', values.target_device_type);
    body.set('signature', values.signature.trim());
    body.set('file', file);
    try {
      const created = await apiClient.postForm<SwPackage>('/sw-packages', body);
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
  const hashShort = uploaded?.package_hash.slice(0, 8) ?? '';

  return (
    <Dialog open={open} onClose={busy ? undefined : onClose} maxWidth="sm" fullWidth>
      <form onSubmit={(e) => void onSubmit(e)} noValidate>
        <DialogTitle sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
          {t('swPackages.upload.title')}
          <IconButton size="small" onClick={onClose} disabled={busy} aria-label={tc('action.close')}>
            <CloseIcon fontSize="small" />
          </IconButton>
        </DialogTitle>
        <DialogContent dividers>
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
                <Typography variant="caption" sx={{ fontFamily: 'monospace' }}>
                  {hashCopied ? tc('action.copied') : hashShort}
                </Typography>
                <IconButton
                  size="small"
                  aria-label={tc('action.copy')}
                  onClick={() => {
                    void navigator.clipboard?.writeText(uploaded.package_hash);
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

          <Stack spacing={2} sx={busy || done ? { opacity: 0.55, pointerEvents: 'none' } : undefined}>
            <Controller
              name="name"
              control={form.control}
              render={({ field, fieldState }) => (
                <TextField
                  {...field}
                  label={t('swPackages.upload.name')}
                  required
                  autoFocus
                  error={!!fieldState.error}
                  helperText={fieldState.error?.message ?? t('swPackages.upload.nameHelp')}
                />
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
                  name="target_device_type"
                  control={form.control}
                  render={({ field }) => (
                    <TextField {...field} select fullWidth label={t('swPackages.upload.target')} required>
                      {SW_TARGET_DEVICE_TYPES.map((target) => (
                        <MenuItem key={target} value={target}>
                          {t(`swPackages.targets.${target}`)}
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
                  slotProps={{ input: { sx: { fontFamily: 'monospace', fontSize: 13 } } }}
                />
              )}
            />
          </Stack>

          {busy && <LinearProgress sx={{ mt: 2 }} />}
        </DialogContent>
        <DialogActions sx={{ justifyContent: 'space-between', px: 3, py: 1.5 }}>
          <Typography variant="caption" color="text.disabled">
            {t('swPackages.upload.permissionNote')}
          </Typography>
          <Stack direction="row" spacing={1.25}>
            <Button onClick={onClose} disabled={busy} color="inherit" variant="outlined">
              {done ? tc('action.close') : tc('action.cancel')}
            </Button>
            <Button
              type="submit"
              variant="contained"
              disabled={busy || done}
              startIcon={busy ? <CircularProgress size={14} color="inherit" /> : undefined}
            >
              {busy
                ? t('swPackages.upload.submitting')
                : done
                  ? t('swPackages.upload.submitted')
                  : t('swPackages.upload.submit')}
            </Button>
          </Stack>
        </DialogActions>
      </form>
    </Dialog>
  );
}
