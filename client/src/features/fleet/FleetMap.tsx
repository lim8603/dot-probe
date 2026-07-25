import { useMemo } from 'react';
import { Box } from '@mui/material';
import { useTranslation } from 'react-i18next';

import EmptyState from '../../components/EmptyState';
import LayoutCanvas, { type RobotMarker } from '../layout/LayoutCanvas';
import { useMapBackground } from '../layout/useMapBackground';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import { EMPTY_OVERLAY } from '../layout/overlayTypes';
import type { OverlayLayerKey } from '../layout/editorTools';

/**
 * 관제 실시간 맵 (ui_spec §3.2.1).
 *
 * 편집기와 **같은 캔버스**를 읽기 전용으로 쓴다 — 배경 타일(ADR-028)·존·경로는
 * 이미 `LayoutCanvas` 가 그리고, 관제가 더 얹는 것은 로봇 레이어 하나다. 전용
 * 2D 렌더러를 따로 두면 좌표계·타일 피라미드·미니맵이 두 벌이 되고, ADR-023 이
 * 단일 엔진(OpenLayers)으로 정리한 결정과도 어긋난다.
 *
 * 배경·오버레이는 **선택된 라이브 솔루션**에서 온다: 솔루션이 핀한 배경의 최신
 * 발행 버전이 타일과 extent 를, 그 솔루션의 오버레이 문서가 존·경로를 준다.
 */
export interface FleetMapProps {
  /** 관제 중인 라이브 솔루션 — 없으면 빈 상태. */
  solutionId: string | null;
  /** 그 솔루션이 핀한 배경. */
  mapId: string | null;
  robots: RobotMarker[];
  selectedRobotId: string | null;
  onSelectRobot: (robotId: string | null) => void;
}

/** 관제는 편집 레이어 토글이 없다 — 전부 보인다. */
const ALL_VISIBLE: Record<OverlayLayerKey, boolean> = {
  zones: true,
  links: true,
  nodes: true,
  anchors: true,
  equipments: true,
};

export default function FleetMap({
  solutionId,
  mapId,
  robots,
  selectedRobotId,
  onSelectRobot,
}: FleetMapProps) {
  const { t } = useTranslation('fleet');
  const { background } = useMapBackground(mapId);
  const { doc } = useOverlayDocument(solutionId ?? undefined);

  const backgroundTiles = useMemo(
    () =>
      background && mapId
        ? { mapId, versionId: background.version.id, maxZoom: background.version.tile_max_zoom }
        : undefined,
    [background, mapId],
  );

  if (!solutionId) {
    return (
      <Box sx={{ height: '100%', p: 2 }}>
        <EmptyState title={t('empty.liveTitle')} description={t('empty.liveDescription')} />
      </Box>
    );
  }

  return (
    // `LayoutCanvas` 는 `position: absolute; inset: 0` 이다 — **positioned 조상이
    // 없으면 뷰포트 기준으로 펼쳐져 화면 전체를 덮는다**(헤더까지 가린다).
    // 캔버스를 놓는 쪽이 반드시 자리를 잡아 줘야 한다.
    <Box sx={{ position: 'relative', width: '100%', height: '100%' }}>
      <LayoutCanvas
        doc={doc ?? EMPTY_OVERLAY}
        selection={null}
        renderKey={0}
        tool="select"
        readOnly
        visibility={ALL_VISIBLE}
        extent={background?.extent}
        backgroundTiles={backgroundTiles}
        robots={robots}
        selectedRobotId={selectedRobotId}
        onSelectRobot={onSelectRobot}
      />
    </Box>
  );
}
