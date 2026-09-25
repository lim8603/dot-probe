import { useCallback, useEffect, useRef, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import {
  Alert,
  Chip,
  Grid,
  IconButton,
  LinearProgress,
  MenuItem,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { ContentCopy as CopyIcon } from '../../components/icons';
import { useTranslation } from 'react-i18next';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import FilePickField from '../../components/master/FilePickField';
import { apiClient, buildPageQuery } from '../../api/client';
import { ApiError } from '../../api/types';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';
import { SW_RELEASE_OS, formatFileSize } from './swPackageMeta';
import { MONO_FONT } from '../../theme/theme';
import { fs } from '../../theme/tokens';

type SwPackage = components['schemas']['SwPackage'];
type SwReleaseDetail = components['schemas']['SwReleaseDetail'];

/** Server upload limit (`MAX_UPLOAD_BYTES` in sw_releases), measured on the whole multipart body. */
const MAX_UPLOAD_BYTES = 256 * 1024 * 1024;
/** Client limit for the file itself, leaving room for text fields and boundaries so a file at the limit does not get 413. */
const MAX_FILE_BYTES = MAX_UPLOAD_BYTES - 64 * 1024;
/** Ed25519 signature = 64 bytes = 128 hex characters; same check as the server's `verify_signature`. */
const SIGNATURE_HEX_RE = /^[0-9a-fA-F]{128}$/;

interface SwPackageUploadDialogProps {
  open: boolean;
  onClose: () => void;
  /** Called right after a successful registration so the list reloads; the dialog keeps its success banner. */
  onUploaded: () => void;
}

type Phase = 'form' | 'uploading' | 'verify-failed' | 'error' | 'success';

/**
 * Add-release dialog: multipart upload plus the Ed25519 signature verification result.
 *
 * The frame is `FormDialogFrame` and the file row is the shared `FilePickField` (drag and drop
 * included); this component assembles only banners and text.
 *
 * The server refuses registration when the signature fails to verify, so there is no "failed but
 * saved" state: 422 shows the verification-failure banner (input kept), success shows the hash and
 * a "signature verified" chip.
 *
 * State is not reset on open; the parent remounts the dialog by changing its `key`.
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

  // Packages to register under; a release always belongs to a package. A new package is created
  // on the software screen first.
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
  const copyTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(copyTimer.current), []);

  const pickFile = useCallback(
    (picked: File) => {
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
      // Only 422 means the signature was rejected. Everything else (401, 413, 500, network) gets the
      // general failure banner, so a valid signature is not sent back for rechecking.
      const isVerifyReject = error instanceof ApiError && error.status === 422;
      setFailDetail(error instanceof Error ? error.message : String(error));
      setPhase(isVerifyReject ? 'verify-failed' : 'error');
    }
  });

  const busy = phase === 'uploading';
  const done = phase === 'success';
  // The response is the whole release, including other OS builds. Pick the build for the OS just
  // chosen; taking the first row could show another build's hash.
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
                <Chip color="success" label={t('swPackages.upload.verifiedChip')} />
              </Stack>
              <Stack direction="row" spacing={1} alignItems="center" sx={{ mt: 0.75 }}>
                <Typography variant="caption" fontWeight={600} color="text.secondary">
                  SHA-256
                </Typography>
                <Typography variant="caption" sx={{ fontFamily: MONO_FONT }}>
                  {hashCopied ? tc('action.copied') : hashShort}
                </Typography>
                <IconButton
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
            helperText={fieldState.error?.message}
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
                placeholder={t('swPackages.upload.versionPlaceholder')}
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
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

      <FilePickField
        label={t('swPackages.upload.file')}
        required
        file={file}
        error={fileError}
        onPick={pickFile}
        summary={
          file && (
            <Typography variant="caption" color="text.secondary">
              {formatFileSize(file.size)}
            </Typography>
          )
        }
      />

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
            helperText={fieldState.error?.message}
            slotProps={{ input: { sx: { fontFamily: MONO_FONT, fontSize: fs.body } } }}
          />
        )}
      />
    </FormDialogFrame>
  );
}
