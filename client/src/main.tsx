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
import { askUntilHere } from './lib/askAgain'

startFramePerf()
if (import.meta.env.DEV) startDevMeasureSweep()
else fetchLaterScreens()

/**
 * How long the first render waits for the curve kernel, ms: as long as it takes where the link is sound, so
 * that no curved link shows straight first. The monitor does not wait longer for it; its curves follow.
 */
const KERNEL_WAIT_MS = 1_000

Promise.allSettled([
  Promise.race([
    askUntilHere(loadCurveKernel, (error) => console.error('curve kernel did not load', error)),
    new Promise((resolve) => setTimeout(resolve, KERNEL_WAIT_MS)),
  ]),
  firstLanguageShown,
]).then(() =>
  createRoot(document.getElementById('root')!).render(
    <StrictMode>
      <App />
    </StrictMode>,
  ),
)
