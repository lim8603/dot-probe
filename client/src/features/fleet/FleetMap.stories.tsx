import type { Meta, StoryObj } from '@storybook/react-vite';
import { Box } from '@mui/material';
import FleetMap from './FleetMap';
import type { RenderRobot } from '../../render/MapRenderer';

/**
 * FleetMap — Canvas2D 실시간 로봇 렌더 (ui_spec §5.4).
 * live=실측(파랑/실선), seed=수동 시드(주황/점선/반투명) 구분.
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

const live = (robotId: string, x: number, y: number, theta: number): RenderRobot => ({
  robotId,
  x,
  y,
  theta,
  source: 'live',
});
const seed = (robotId: string, x: number, y: number, theta: number): RenderRobot => ({
  robotId,
  x,
  y,
  theta,
  source: 'seed',
});

export const LiveRobots: Story = {
  args: {
    robots: [live('robot-a1', 0, 0, 0), live('robot-b2', 5, 3, Math.PI / 2), live('robot-c3', 2, 6, Math.PI)],
  },
};

export const SeededRobots: Story = {
  args: {
    robots: [seed('robot-a1', 0, 0, 0), seed('robot-b2', 4, 4, Math.PI / 4)],
  },
};

/** 실측과 수동 시드가 섞인 상태 — 시각 구분 확인용. */
export const MixedLiveAndSeed: Story = {
  args: {
    robots: [live('robot-a1', 0, 0, 0), live('robot-b2', 6, 2, Math.PI / 2), seed('robot-c3', 3, 5, Math.PI)],
  },
};

export const Empty: Story = {
  args: { robots: [] },
};
