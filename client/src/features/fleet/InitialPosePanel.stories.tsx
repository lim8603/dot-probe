import type { Meta, StoryObj } from '@storybook/react-vite';
import { Box } from '@mui/material';
import InitialPosePanel from './InitialPosePanel';

/**
 * InitialPosePanel — 초기 위치 지정 사이드 패널.
 * live/seed/unknown 출처 칩 + 수동 시드 입력.
 */
const meta: Meta<typeof InitialPosePanel> = {
  title: 'Fleet/InitialPosePanel',
  component: InitialPosePanel,
  args: {
    onSeed: (robotId, pose) => console.log('seed', robotId, pose),
    onClearSeed: (robotId) => console.log('clearSeed', robotId),
  },
  decorators: [
    (Story) => (
      <Box sx={{ width: 320, height: 480, border: '1px solid #ddd', p: 2 }}>
        <Story />
      </Box>
    ),
  ],
};

export default meta;
type Story = StoryObj<typeof InitialPosePanel>;

export const MixedSources: Story = {
  args: {
    rows: [
      { robotId: 'robot-a1b2c3', source: 'live', pose: { x: 1.5, y: 2.0, theta: 0 } },
      { robotId: 'robot-d4e5f6', source: 'seed', pose: { x: 4.0, y: 4.0, theta: 0.78 } },
      { robotId: 'robot-g7h8i9', source: 'unknown', pose: null },
    ],
  },
};

export const Empty: Story = {
  args: { rows: [] },
};
