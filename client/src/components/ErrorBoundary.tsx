import { Component, type ErrorInfo, type ReactNode } from 'react';
import { Box, Button, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

interface ErrorBoundaryProps {
  children: ReactNode;
}

interface ErrorBoundaryState {
  error: Error | null;
}

/** Fallback UI, split out as a function component so it can use the i18n hook. */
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
 * Global error boundary: catches render-tree exceptions and shows the fallback UI.
 * React still requires a class component to catch errors.
 */
export default class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  state: ErrorBoundaryState = { error: null };

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo): void {
    // TODO: hook remote logging (OpenTelemetry) in here.
    console.error('ErrorBoundary caught:', error, info.componentStack);
  }

  private reset = () => this.setState({ error: null });

  render(): ReactNode {
    if (this.state.error) return <ErrorFallback onReset={this.reset} />;
    return this.props.children;
  }
}
