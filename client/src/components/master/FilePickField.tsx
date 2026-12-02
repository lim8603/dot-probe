import { useRef, useState, type DragEvent } from 'react';
import { Alert, Box, Button, FormLabel, IconButton, Stack, Tooltip, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Close as CloseIcon, InsertDriveFileOutlined as FileIcon, UploadFile as UploadIcon } from '../icons';

/**
 * Single-file picker row: text on the left (placeholder, or the name plus `facts`) and a
 * pick/replace button on the right. Dropping a file on the row also picks it. The caller
 * reads, parses and validates in `onPick`. The input value is cleared each time so the same
 * file can be picked again.
 */
export default function FilePickField({
  label,
  required,
  accept,
  file,
  fileName,
  facts,
  error,
  testId,
  onPick,
  onClear,
}: {
  label: string;
  required?: boolean;
  /** Accepted formats; any file when omitted. */
  accept?: string;
  file: File | null;
  /** Displayed name; defaults to `file.name` (callers may show a server-parsed name). */
  fileName?: string;
  /**
   * What the file holds (format, size, a count), one secondary line under the name. Plain text, not
   * chips: these are facts about the file, with no state to colour.
   */
  facts?: readonly string[] | null;
  error?: string | null;
  testId?: string;
  onPick: (file: File) => void;
  /** Takes the picked file out again, with an X beside Replace; without it the file can only be replaced. */
  onClear?: () => void;
}) {
  const { t } = useTranslation('common');
  const input = useRef<HTMLInputElement>(null);
  const [dragOver, setDragOver] = useState(false);

  const dropProps = {
    onDragOver: (e: DragEvent) => {
      e.preventDefault();
      setDragOver(true);
    },
    onDragLeave: () => setDragOver(false),
    onDrop: (e: DragEvent) => {
      e.preventDefault();
      setDragOver(false);
      const dropped = e.dataTransfer.files?.[0];
      if (dropped) onPick(dropped);
    },
  };
  const rowSx = {
    p: 1.25,
    border: 1,
    borderRadius: 1,
    borderColor: dragOver ? 'primary.main' : 'divider',
    bgcolor: dragOver ? 'probe.bgSelected' : undefined,
  };

  return (
    <Stack spacing={1}>
      <FormLabel required={required} component="div" sx={{ typography: 'subtitle2' }}>
        {label}
      </FormLabel>
      <input
        ref={input}
        type="file"
        accept={accept}
        hidden
        data-testid={testId}
        onChange={(e) => {
          const picked = e.target.files?.[0];
          if (picked) onPick(picked);
          e.target.value = '';
        }}
      />
      {file ? (
        <Stack direction="row" spacing={1.5} alignItems="center" sx={rowSx} {...dropProps}>
          <FileIcon color="primary" />
          <Box sx={{ flex: 1, minWidth: 0 }}>
            <Typography variant="body2" fontWeight={600} sx={{ wordBreak: 'break-all' }}>
              {fileName ?? file.name}
            </Typography>
            {facts && facts.length > 0 && (
              <Typography variant="caption" component="p" color="text.secondary" sx={{ mt: 0.25 }}>
                {facts.join(' · ')}
              </Typography>
            )}
          </Box>
          <Button variant="outlined" color="inherit" onClick={() => input.current?.click()}>
            {t('file.replace')}
          </Button>
          {onClear && (
            <Tooltip title={t('file.remove')}>
              <IconButton aria-label={t('file.remove')} onClick={onClear} data-testid={testId ? `${testId}-clear` : undefined}>
                <CloseIcon fontSize="small" />
              </IconButton>
            </Tooltip>
          )}
        </Stack>
      ) : (
        <Stack direction="row" spacing={1.5} alignItems="center" sx={rowSx} {...dropProps}>
          <Typography variant="body2" color="text.secondary" sx={{ flex: 1, minWidth: 0 }}>
            {t('file.none')}
          </Typography>
          <Button variant="outlined" color="inherit" startIcon={<UploadIcon />} onClick={() => input.current?.click()}>
            {t('file.pick')}
          </Button>
        </Stack>
      )}
      {error && <Alert severity="error">{error}</Alert>}
    </Stack>
  );
}
