import { useRef, type ReactNode } from 'react';
import { Alert, Box, Button, Stack, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { InsertDriveFileOutlined as FileIcon, UploadFile as UploadIcon } from '../icons';

/**
 * 파일 한 개 고르기 — 추가 다이얼로그의 「파일 선택」 줄 (디자인 2차 A · #195 3.1 재배치).
 *
 * 한 줄 = 왼쪽 글(고르기 전 「선택된 파일이 없습니다」 · 고른 뒤 이름 + `summary`) · 오른쪽 버튼(「파일 선택」 · 「교체」).
 * 읽기 · 분석 · 검증은 호출자가 `onPick` 에서 한다 — 이 조각은 input 과 표시만 맡는다.
 * 같은 파일을 다시 고를 수 있게 input 값은 매번 비운다.
 */
export default function FilePickField({
  label,
  required,
  accept,
  file,
  fileName,
  summary,
  error,
  testId,
  onPick,
}: {
  label: string;
  required?: boolean;
  accept: string;
  file: File | null;
  /** 표시 이름 — 기본은 `file.name`(서버 분석값으로 바꿔 보일 때 쓴다). */
  fileName?: string;
  /** 이름 아래 한 줄(칩 · 크기 등). */
  summary?: ReactNode;
  error?: string | null;
  testId?: string;
  onPick: (file: File) => void;
}) {
  const { t } = useTranslation('common');
  const input = useRef<HTMLInputElement>(null);
  return (
    <Stack spacing={1}>
      <Typography variant="caption" sx={{ fontWeight: 600, color: 'text.secondary' }}>
        {label}
        {required ? ' *' : ''}
      </Typography>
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
        <Stack
          direction="row"
          spacing={1.5}
          alignItems="center"
          sx={{ p: 1.25, border: 1, borderColor: 'divider', borderRadius: 1 }}
        >
          <FileIcon color="primary" />
          <Box sx={{ flex: 1, minWidth: 0 }}>
            <Typography variant="body2" fontWeight={600} sx={{ wordBreak: 'break-all' }}>
              {fileName ?? file.name}
            </Typography>
            {summary && (
              <Stack direction="row" spacing={0.75} sx={{ mt: 0.5 }} flexWrap="wrap" useFlexGap>
                {summary}
              </Stack>
            )}
          </Box>
          <Button size="small" onClick={() => input.current?.click()}>
            {t('file.replace')}
          </Button>
        </Stack>
      ) : (
        <Stack
          direction="row"
          spacing={1.5}
          alignItems="center"
          sx={{ p: 1.25, border: 1, borderColor: 'divider', borderRadius: 1 }}
        >
          <Typography variant="body2" color="text.secondary" sx={{ flex: 1, minWidth: 0 }}>
            {t('file.none')}
          </Typography>
          <Button variant="outlined" size="small" startIcon={<UploadIcon />} onClick={() => input.current?.click()}>
            {t('file.pick')}
          </Button>
        </Stack>
      )}
      {error && <Alert severity="error">{error}</Alert>}
    </Stack>
  );
}
