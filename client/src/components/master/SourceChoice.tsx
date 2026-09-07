import { Box, Radio, Stack, Typography } from '@mui/material';

export interface SourceOption<K extends string> {
  key: K;
  label: string;
  help?: string;
}

/**
 * 「원본」 고르기 — 추가 다이얼로그 첫 칸의 라디오 카드 한 줄 (디자인 2차 A).
 *
 * 배경(파일 | 빈 배경) · 작업지시서(팩 파일 | 빈 초안) · 작업양식(JSON | 빈 골격)이
 * 같은 꼴을 쓴다. 고른 쪽만 아래 칸이 바뀌는 것은 호출자의 몫이다.
 */
export default function SourceChoice<K extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: K;
  options: SourceOption<K>[];
  onChange: (key: K) => void;
}) {
  return (
    <Box>
      <Typography variant="caption" sx={{ fontWeight: 600, color: 'text.secondary' }}>
        {label}
      </Typography>
      <Stack direction="row" spacing={1.5} sx={{ mt: 0.5 }}>
        {options.map((option) => {
          const active = value === option.key;
          return (
            <Box
              key={option.key}
              onClick={() => onChange(option.key)}
              sx={{
                flex: 1,
                display: 'flex',
                alignItems: 'center',
                gap: 1,
                p: 1.25,
                borderRadius: 1.5,
                border: 1.5,
                borderColor: active ? 'primary.main' : 'divider',
                bgcolor: active ? 'action.selected' : 'background.paper',
                cursor: 'pointer',
              }}
            >
              <Radio
                size="small"
                checked={active}
                sx={{ p: 0 }}
                inputProps={{ 'aria-label': option.label }}
              />
              <Box>
                <Typography variant="body2" fontWeight={600}>
                  {option.label}
                </Typography>
                {option.help && (
                  <Typography variant="caption" color="text.secondary">
                    {option.help}
                  </Typography>
                )}
              </Box>
            </Box>
          );
        })}
      </Stack>
    </Box>
  );
}
