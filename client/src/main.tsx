import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './i18n' // i18n 초기화 (App 렌더 전에 실행)
import App from './App.tsx'

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
)
