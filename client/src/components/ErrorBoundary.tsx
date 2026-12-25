import { Component, useState, type ErrorInfo, type ReactNode } from 'react';
import { Box, Button, Stack, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { fetchAgain, ScreenNotFetched } from '../app/laterScreens';

interface ErrorBoundaryProps {
  children: ReactNode;
  /** Where the user is. Going elsewhere clears the error, so one screen's failure stays with that screen. */
  place?: string;
  /** Stands in a part of the window rather than filling it. */
  inset?: boolean;
  /** A way out beside the retry, where no menu is on screen. */
  exit?: ReactNode;
}

interface ErrorBoundaryState {
  error: Error | null;
}

interface FallbackProps {
  title: string;
  description: string;
  busy?: boolean;
  onRetry: () => void;
  inset?: boolean;
  exit?: ReactNode;
}

function Fallback({ title, description, busy, onRetry, inset, exit }: FallbackProps) {
  const { t } = useTranslation();
  return (
    <Box
      role="alert"
      sx={{
        height: inset ? '100%' : '100vh',
        display: 'flex',
        flexDirection: 'column',
        gap: 2,
        alignItems: 'center',
        justifyContent: 'center',
        p: 4,
      }}
    >
      <Typography variant="h5">{title}</Typography>
      <Typography variant="body2" color="text.secondary">
        {description}
      </Typography>
      <Stack direction="row" spacing={1}>
        {exit}
        <Button variant="contained" loading={busy} onClick={onRetry}>
          {t('error.retry')}
        </Button>
      </Stack>
    </Box>
  );
}

type SlotProps = Pick<ErrorBoundaryProps, 'inset' | 'exit'>;

/** Fallback UI, split out as a function component so it can use the i18n hook. */
function ErrorFallback({ onReset, ...slot }: SlotProps & { onReset: () => void }) {
  const { t } = useTranslation();
  return <Fallback title={t('error.title')} description={t('error.description')} onRetry={onReset} {...slot} />;
}

/**
 * Shown for a screen whose files did not come. The page is loaded anew only on a press, so a server that
 * keeps handing out a broken build cannot set it reloading for ever.
 */
function NotFetchedFallback({ error, onReset, ...slot }: SlotProps & { error: ScreenNotFetched; onReset: () => void }) {
  const { t } = useTranslation();
  const [busy, setBusy] = useState(false);
  const [silent, setSilent] = useState(false);
  const retry = async () => {
    setBusy(true);
    const outcome = await fetchAgain(error.load);
    if (outcome === 'fetched') onReset();
    // Stays busy until the new page takes over.
    else if (outcome === 'reload') window.location.reload();
    else {
      setSilent(true);
      setBusy(false);
    }
  };
  return (
    <Fallback
      title={t('error.notFetched')}
      description={silent ? t('error.serverSilent') : t('error.notFetchedWhy')}
      busy={busy}
      onRetry={() => void retry()}
      {...slot}
    />
  );
}

/**
 * Catches render-tree exceptions and shows the fallback UI in place of its children.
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

  componentDidUpdate(before: ErrorBoundaryProps, { error }: ErrorBoundaryState): void {
    // An error that came with the move is the new place's own.
    if (error && error === this.state.error && before.place !== this.props.place) this.reset();
  }

  componentWillUnmount(): void {
    this.forgetFailure();
  }

  /** Lets a screen that was not fetched be asked for again when it is next opened. */
  private forgetFailure() {
    if (this.state.error instanceof ScreenNotFetched) this.state.error.renew();
  }

  private reset = () => {
    this.forgetFailure();
    this.setState({ error: null });
  };

  render(): ReactNode {
    const { error } = this.state;
    const { inset, exit, children } = this.props;
    if (error instanceof ScreenNotFetched) {
      return <NotFetchedFallback error={error} onReset={this.reset} inset={inset} exit={exit} />;
    }
    if (error) return <ErrorFallback onReset={this.reset} inset={inset} exit={exit} />;
    return children;
  }
}
