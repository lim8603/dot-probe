import { Box } from '@mui/material';

/**
 * Probe 브랜드 마크 — 라운드 스퀘어 + 흰 링 도트 (AppShell 시안 `logoMark`).
 *
 * AppBar 로고와 빈 상태 일러스트가 **같은 마크**를 쓰도록 한 곳에 둔다. 빈 화면에
 * 아무 아이콘이나 놓으면 "이 제품의 화면"이라는 신호가 사라진다.
 */
export default function BrandMark({ size = 30 }: { size?: number }) {
  const dot = Math.round(size * 0.4);
  const ring = Math.max(2, Math.round(size * 0.1));
  return (
    <Box
      aria-hidden
      sx={{
        width: size,
        height: size,
        borderRadius: `${Math.round(size * 0.23)}px`,
        bgcolor: 'primary.main',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        flexShrink: 0,
      }}
    >
      <Box
        sx={{
          width: dot,
          height: dot,
          borderRadius: '50%',
          border: `${ring}px solid #fff`,
          boxSizing: 'border-box',
        }}
      />
    </Box>
  );
}
