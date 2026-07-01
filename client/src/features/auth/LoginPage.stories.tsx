import type { Meta, StoryObj } from '@storybook/react-vite';
import { Provider } from 'react-redux';
import { MemoryRouter } from 'react-router-dom';
import { store } from '../../app/store';
import LoginPage from './LoginPage';

/**
 * LoginPage — 스플릿 로그인 (Claude Design 시안 핸드오프 구현).
 * 실제 store/Router 컨텍스트가 필요하므로 데코레이터로 주입.
 */
const meta: Meta<typeof LoginPage> = {
  title: 'Auth/LoginPage',
  component: LoginPage,
  parameters: { layout: 'fullscreen' },
  decorators: [
    (Story) => (
      <Provider store={store}>
        <MemoryRouter>
          <Story />
        </MemoryRouter>
      </Provider>
    ),
  ],
};

export default meta;

export const Default: StoryObj<typeof LoginPage> = {};
