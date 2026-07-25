import type { Meta, StoryObj } from '@storybook/react-vite';
import { Box } from '@mui/material';
import FleetMap from './FleetMap';

/**
 * FleetMap — 관제 실시간 맵 (ui_spec §3.2.1).
 *
 * 배경 타일·오버레이는 선택된 라이브 솔루션에서 서버로 읽어 오므로, 스토리는
 * **네트워크가 필요 없는 빈 상태**만 다룬다. 로봇 마커 렌더는 편집기와 같은
 * `LayoutCanvas` 를 쓰고 브라우저 E2E 가 실서버로 검증한다.
 */
const meta: Meta<typeof FleetMap> = {
  title: 'Fleet/FleetMap',
  component: FleetMap,
  decorators: [
    (Story) => (
      <Box sx={{ width: 640, height: 420, border: '1px solid #ddd' }}>
        <Story />
      </Box>
    ),
  ],
};

export default meta;
type Story = StoryObj<typeof FleetMap>;

/** 가동 중인 라이브가 없을 때 — 설치 직후의 기본 화면. */
export const NoLive: Story = {
  args: {
    solutionId: null,
    mapId: null,
    robots: [],
    selectedRobotId: null,
    onSelectRobot: () => {},
  },
};
