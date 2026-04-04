import { ThemeProvider, CssBaseline, Typography, Box } from '@mui/material';
import probeTheme from './theme/theme';

function App() {
  return (
    <ThemeProvider theme={probeTheme}>
      <CssBaseline />
      <Box sx={{ p: 4 }}>
        <Typography variant="h5">Probe Client</Typography>
        <Typography variant="body2" color="text.secondary">
          Run <code>npm run storybook</code> to open Storybook.
        </Typography>
      </Box>
    </ThemeProvider>
  );
}

export default App;
