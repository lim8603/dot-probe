import type { Meta, StoryObj } from '@storybook/react-vite';
import { MenuItem, TextField } from '@mui/material';
import CrudFormDialog from './CrudFormDialog';

const meta = {
  title: 'Patterns/CrudFormDialog',
  component: CrudFormDialog,
  parameters: {
    layout: 'fullscreen',
    docs: {
      description: {
        component:
          '기준정보 생성/편집 다이얼로그 공통 프레임 (TASK-058A ③).\n\n' +
          '시각 기준 = Claude Design `CrudFormFrame.dc.html`(#087 JIT 시안). ' +
          '필드(children)와 react-hook-form + zod 배선은 호출자 소관 — ' +
          '레퍼런스 구현은 `features/master/EquipmentsView`.',
      },
    },
  },
  args: {
    open: true,
    title: '로봇 모델 추가',
    onSubmit: (e) => e.preventDefault(),
    onClose: () => {},
    // 실제 필드는 render 가 채운다 — args 타입 충족용 기본값.
    children: null,
  },
  render: (args) => (
    <CrudFormDialog {...args}>
      <TextField label="이름" required helperText="조직 내에서 고유해야 합니다" defaultValue="AMR-L200" />
      <TextField label="로봇 타입" select required defaultValue="AMR">
        {['AGV', 'AMR', '모바일 매니퓰레이터'].map((v) => (
          <MenuItem key={v} value={v}>
            {v}
          </MenuItem>
        ))}
      </TextField>
      <TextField label="설명" multiline minRows={3} helperText="선택 사항 — 목록과 상세 화면에 표시됩니다" />
    </CrudFormDialog>
  ),
} satisfies Meta<typeof CrudFormDialog>;

export default meta;
type Story = StoryObj<typeof meta>;

/** 생성 모드 (시안 `mode=create`). */
export const Create: Story = {};

/** 편집 모드 — 푸터 좌측 수정 캡션 (시안 `mode=edit`). */
export const Edit: Story = {
  args: {
    title: '로봇 모델 편집',
    footerCaption: '마지막 수정: 김운영 · 2026-07-10 14:22',
  },
};

/** 저장 중 — 스피너 + 폼 비활성 (시안 `saving`). */
export const Saving: Story = {
  args: { saving: true },
};

/** 낙관적 잠금 충돌(412) — 경고 배너 + 다시 불러오기 (시안 `conflict`). */
export const Conflict: Story = {
  args: {
    title: '로봇 모델 편집',
    conflict: true,
    onReload: () => {},
    footerCaption: '마지막 수정: 김운영 · 2026-07-10 14:22',
  },
};
