import { Component, type ErrorInfo, type ReactNode } from 'react';
import { Box, Button, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

interface ErrorBoundaryProps {
  children: ReactNode;
}

interface ErrorBoundaryState {
  error: Error | null;
}

/** 폴백 UI — 훅(i18n)을 쓰기 위해 함수형으로 분리. */
function ErrorFallback({ onReset }: { onReset: () => void }) {
  const { t } = useTranslation();
  return (
    <Box
      role="alert"
      sx={{ height: '100vh', display: 'flex', flexDirection: 'column', gap: 2, alignItems: 'center', justifyContent: 'center', p: 4 }}
    >
      <Typography variant="h5">{t('error.title')}</Typography>
      <Typography variant="body2" color="text.secondary">
        {t('error.description')}
      </Typography>
      <Button variant="contained" onClick={onReset}>
        {t('error.retry')}
      </Button>
    </Box>
  );
}

/**
 * 전역 에러 바운더리 — 렌더 트리 예외를 잡아 폴백 UI 를 표시한다.
 * React 는 에러 캐치에 아직 클래스 컴포넌트를 요구한다.
 */
export default class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  state: ErrorBoundaryState = { error: null };

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo): void {
    // TODO(P-후속): 원격 로깅(OpenTelemetry) 연동 지점.
    console.error('ErrorBoundary caught:', error, info.componentStack);
  }

  private reset = () => this.setState({ error: null });

  render(): ReactNode {
    if (this.state.error) return <ErrorFallback onReset={this.reset} />;
    return this.props.children;
  }
}
