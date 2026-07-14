import type { Meta, StoryObj } from '@storybook/react-vite';
import ConfirmDeleteDialog from './ConfirmDeleteDialog';

const meta = {
  title: 'Patterns/ConfirmDeleteDialog',
  component: ConfirmDeleteDialog,
  parameters: {
    layout: 'fullscreen',
    docs: {
      description: {
        component:
          '삭제 확인 다이얼로그 (TASK-058A ③ — CrudFormFrame 시안 `delete-confirm` 상태).',
      },
    },
  },
  args: {
    open: true,
    targetName: 'AMR-L200',
    onConfirm: () => {},
    onClose: () => {},
  },
} satisfies Meta<typeof ConfirmDeleteDialog>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** 삭제 요청 진행 중 — 버튼 스피너. */
export const Deleting: Story = {
  args: { deleting: true },
};
