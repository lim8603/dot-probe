import { useEffect, useRef } from 'react';
import { Box, Typography, useTheme } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { CanvasRenderer } from '../../render/CanvasRenderer';
import type { RenderRobot } from '../../render/MapRenderer';

interface FleetMapProps {
  robots: RenderRobot[];
}

/**
 * 관제 실시간 맵 — CanvasRenderer(ui_spec §5.4)를 감싸는 React 뷰.
 * 렌더러 생성/파괴는 마운트 수명주기에, 위치 갱신은 robots prop 변화에 바인딩한다.
 * 마커 색은 테마에서 주입해 Chip 등 다른 UI 와 단일 출처를 공유한다.
 */
export default function FleetMap({ robots }: FleetMapProps) {
  const { t } = useTranslation('fleet');
  const containerRef = useRef<HTMLDivElement>(null);
  const rendererRef = useRef<CanvasRenderer | null>(null);
  const theme = useTheme();
  const liveColor = theme.palette.primary.main;
  const seedColor = theme.palette.warning.main;
  const bgColor = theme.palette.background.default;

  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;
    const renderer = new CanvasRenderer({ liveColor, seedColor, bgColor });
    renderer.initialize(container);
    rendererRef.current = renderer;
    return () => {
      renderer.destroy();
      rendererRef.current = null;
    };
  }, [liveColor, seedColor, bgColor]);

  useEffect(() => {
    rendererRef.current?.setRobotPositions(robots);
  }, [robots]);

  return (
    <Box sx={{ position: 'relative', width: '100%', height: '100%', minHeight: 0 }}>
      <Box ref={containerRef} sx={{ width: '100%', height: '100%' }} />
      {robots.length === 0 && (
        <Typography
          variant="body2"
          color="text.secondary"
          sx={{
            position: 'absolute',
            inset: 0,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            pointerEvents: 'none',
          }}
        >
          {t('robots.waiting')}
        </Typography>
      )}
    </Box>
  );
}
