import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
// 시안(AppShell)이 명시한 폰트. 테마는 처음부터 Pretendard 를 선언했지만
// 로드하는 곳이 없어 조용히 Roboto 로 떨어지고 있었다(#133 B37). 현장망은
// 인터넷이 없으므로 CDN 이 아니라 번들로 싣는다.
import 'pretendard/dist/web/variable/pretendardvariable-dynamic-subset.css'
import './i18n' // i18n 초기화 (App 렌더 전에 실행)
import App from './App.tsx'

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
)
