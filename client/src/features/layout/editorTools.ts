/**
 * 편집기 도구 목록 (`ui_spec` §4.2 — 9종 + 단축키).
 *
 * 059A tracer 는 선택·존·삭제 3종, 059B 스트림 A 가 노드·링크·포트·설비·측정
 * 5종을 켰다. 좌표계(`C`)만 남아 있다 — CRS 는 배경 파이프라인(스트림 B) 소관.
 * 잠긴 도구도 툴바에 자리를 잡아두는 이유는, 나중에 켜질 때 툴바를 재배치하지
 * 않기 위해서다 — 사용자가 외운 도구 위치가 슬라이스마다 흔들리면 안 된다.
 */
import type { SvgIconComponent } from '../../components/icons';
import {
  Adjust as NodeIcon,
  DeleteOutline as DeleteOutlineIcon,
  Input as InputIcon,
  LinearScale as LinearScaleIcon,
  Memory as EquipmentIcon,
  MyLocation as CoordinateIcon,
  NearMe as NearMeIcon,
  Pentagon as PentagonOutlinedIcon,
  Straighten as StraightenIcon,
} from '../../components/icons';

export type EditorToolId =
  | 'select'
  | 'zone'
  | 'delete'
  | 'node'
  | 'link'
  | 'port'
  | 'equipment'
  | 'coordinate'
  | 'measure';

export interface EditorToolEntry {
  id: EditorToolId;
  shortcut: string;
  icon: SvgIconComponent;
  /** 현재 슬라이스에서 동작하는가. false = 툴바에 보이되 잠김. */
  available: boolean;
  /** 독의 묶음 — 선택 | 그리기 | 삭제 | 조회. 묶음이 바뀌는 자리에 구분선이 선다. */
  group: 'select' | 'draw' | 'delete' | 'inspect';
}

// 순서 = 선택 | 그리기(영역 · 노드 · 링크 · 포트 · 설비) | 삭제 | 조회(좌표계 · 측정).
export const EDITOR_TOOLS: EditorToolEntry[] = [
  { id: 'select', shortcut: 'V', icon: NearMeIcon, available: true, group: 'select' },
  { id: 'zone', shortcut: 'Z', icon: PentagonOutlinedIcon, available: true, group: 'draw' },
  { id: 'node', shortcut: 'N', icon: NodeIcon, available: true, group: 'draw' },
  { id: 'link', shortcut: 'L', icon: LinearScaleIcon, available: true, group: 'draw' },
  { id: 'port', shortcut: 'P', icon: InputIcon, available: true, group: 'draw' },
  // 기준정보 「설비」(`navConfig.ts`)는 `Build` 다 — 저기는 원장, 여기는 맵에 놓는
  // 액션 하나라 디자인이 의도적으로 갈랐다. 통일하지 말 것 (대응표 §1↔§4).
  { id: 'equipment', shortcut: 'E', icon: EquipmentIcon, available: true, group: 'draw' },
  { id: 'delete', shortcut: 'Del', icon: DeleteOutlineIcon, available: true, group: 'delete' },
  { id: 'coordinate', shortcut: 'C', icon: CoordinateIcon, available: false, group: 'inspect' },
  { id: 'measure', shortcut: 'M', icon: StraightenIcon, available: true, group: 'inspect' },
];

/** 레이어 패널에 노출되는 오버레이 컬렉션 순서 (렌더 순서와 동일 — 존이 바닥). */
export const OVERLAY_LAYER_KEYS = ['zones', 'links', 'nodes', 'ports', 'equipments'] as const;

export type OverlayLayerKey = (typeof OVERLAY_LAYER_KEYS)[number];

/** 레이어 레일의 글리프 = 그 레이어를 그리는 도구의 글리프(icon-map §4 재사용 · 디자인 답 6). */
export const OVERLAY_LAYER_ICONS: Record<OverlayLayerKey, SvgIconComponent> = {
  zones: PentagonOutlinedIcon,
  links: LinearScaleIcon,
  nodes: NodeIcon,
  ports: InputIcon,
  equipments: EquipmentIcon,
};
