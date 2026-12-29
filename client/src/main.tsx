import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
// Pretendard is the font the design specifies. It is bundled rather than loaded from a CDN
// because site networks have no internet access.
import 'pretendard/dist/web/variable/pretendardvariable-dynamic-subset.css'
import './i18n' // Must run before App renders.
import App from './App.tsx'
import { fetchLaterScreens } from './app/laterScreens'
import { firstLanguageShown } from './app/store'
import { loadCurveKernel } from './features/layout/linkCurves'
import { startDevMeasureSweep } from './features/perf/devMeasureSweep'
import { startFramePerf } from './features/perf/framePerf'
import { askAgain } from './lib/askAgain'

startFramePerf()
if (import.meta.env.DEV) startDevMeasureSweep()
else fetchLaterScreens()

// The curve kernel loads before the first render so no screen draws a curved link straight first. A
// failed load is logged and the app renders anyway: curves then draw straight (`linkCurves`).
Promise.allSettled([
  askAgain(loadCurveKernel).catch((error: unknown) => console.error('curve kernel did not load', error)),
  firstLanguageShown,
]).then(() =>
  createRoot(document.getElementById('root')!).render(
    <StrictMode>
      <App />
    </StrictMode>,
  ),
)
