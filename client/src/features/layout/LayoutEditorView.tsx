/**
 * 레이아웃 편집기 (TASK-059A, `ui_spec` §4 / ADR-020 / ADR-023).
 *
 * **레이아웃 = 애그리거트가 아니라 합성**이다 — 이 화면은 빈 캔버스가 아니라
 * 솔루션이 핀한 배경(전역 마스터, 불변) 위에 솔루션 소유 오버레이를 편집한다.
 * 배경 자체는 여기서 절대 수정되지 않는다(임포트는 기준정보 > 배경 소관).
 *
 * 이번 슬라이스(059A tracer) = **존 폴리곤 1종**. 나머지 도구 6종(노드·링크·
 * 앵커·장비·좌표계·측정)은 자리만 잡아두고 후속으로 넘긴다.
 */
import { useMemo, useState } from 'react';
import { useParams } from 'react-router-dom';
import { Alert, Box, Chip, CircularProgress, Stack, Typography } from '@mui/material';
import PushPinIcon from '@mui/icons-material/PushPin';
import { useTranslation } from 'react-i18next';

import LayoutCanvas from './LayoutCanvas';
import { formatCoordinate, formatScale } from './mapProjection';
import { useOverlayDocument } from './useOverlayDocument';
import { useSolutionPin } from './useSolutionPin';

export default function LayoutEditorView() {
  const { id } = useParams<{ id: string }>();
  const { t } = useTranslation('solution');
  const overlay = useOverlayDocument(id);
  const pin = useSolutionPin(id);

  const [selectedZoneId, setSelectedZoneId] = useState<string | null>(null);
  const [pointer, setPointer] = useState<number[] | undefined>(undefined);
  const [resolution, setResolution] = useState<number | undefined>(undefined);

  const selectionSummary = useMemo(() => {
    const zone = overlay.doc.zones.find((z) => z.id === selectedZoneId);
    return zone
      ? t('layoutEditor.status.selection', { name: zone.name, vertices: zone.polygon.length })
      : t('layoutEditor.status.noSelection');
  }, [overlay.doc.zones, selectedZoneId, t]);

  if (!id) return null;

  return (
    <Stack sx={{ height: '100%', minHeight: 0 }}>
      <Stack
        direction="row"
        alignItems="center"
        spacing={1.25}
        sx={{
          flex: 'none',
          px: 2.5,
          height: 56,
          borderBottom: 1,
          borderColor: 'divider',
          bgcolor: 'background.paper',
        }}
      >
        <Typography variant="subtitle1" fontWeight={700} noWrap>
          {pin.solutionName || t('layoutEditor.untitled')}
        </Typography>
        {pin.lifecycle && (
          <Chip size="small" label={t(`solutions.lifecycle.${pin.lifecycle}`, pin.lifecycle)} />
        )}
        <Box sx={{ width: '1px', height: 20, bgcolor: 'divider' }} />
        <PushPinIcon sx={{ fontSize: 15, color: 'text.disabled' }} />
        <Typography variant="body2" color="text.secondary" noWrap>
          {t('layoutEditor.backgroundPin', {
            name: pin.mapName,
            hash: pin.shortHash,
          })}
        </Typography>
        <Chip
          size="small"
          variant="outlined"
          label={t('layoutEditor.backgroundReadOnly')}
          sx={{ height: 20, fontSize: 11 }}
        />
      </Stack>

      {overlay.loadError && (
        <Alert severity="error" sx={{ borderRadius: 0 }}>
          {overlay.loadError}
        </Alert>
      )}

      <Box sx={{ flex: 1, minHeight: 0, position: 'relative' }}>
        {overlay.loading ? (
          <Stack alignItems="center" justifyContent="center" sx={{ height: '100%' }}>
            <CircularProgress size={28} />
          </Stack>
        ) : (
          <LayoutCanvas
            zones={overlay.doc.zones}
            selectedZoneId={selectedZoneId}
            onPointerMove={setPointer}
            onResolutionChange={setResolution}
          />
        )}
      </Box>

      <Stack
        direction="row"
        alignItems="center"
        spacing={1.25}
        sx={{
          flex: 'none',
          height: 30,
          px: 2,
          borderTop: 1,
          borderColor: 'divider',
          bgcolor: 'action.hover',
          fontVariantNumeric: 'tabular-nums',
        }}
      >
        <Typography variant="caption" color="text.secondary" noWrap>
          {formatCoordinate(pointer)}
        </Typography>
        <Typography variant="caption" color="text.disabled">
          ·
        </Typography>
        <Typography variant="caption" color="text.secondary" noWrap>
          {t('layoutEditor.status.zoom', { scale: formatScale(resolution) })}
        </Typography>
        <Typography variant="caption" color="text.disabled">
          ·
        </Typography>
        <Typography variant="caption" color="text.secondary" noWrap>
          {selectionSummary}
        </Typography>
      </Stack>

      {/* 선택 해제용 임시 핸들 — 도구/속성 패널은 2c-3 에서 붙는다. */}
      <Box sx={{ display: 'none' }} onClick={() => setSelectedZoneId(null)} />
    </Stack>
  );
}
