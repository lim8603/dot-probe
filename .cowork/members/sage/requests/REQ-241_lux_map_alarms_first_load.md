# REQ-241 관제 지도의 알람 로봇 · 알람 묶기 · 첫 화면 로딩 (TASK-266)

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #624 |
| 범위 | develop 의 merge `c162bc2ac` 가 들인 것 = `git diff c162bc2ac^1 c162bc2ac -- client servers`(파일 27). 화면 = `features/layout/LayoutCanvas.tsx` · `alarmMark.ts` · `features/fleet/alarmQueues.ts` · `AlarmQueueRow.tsx` · `OperationsPanel.tsx`. 첫 로딩 = `App.tsx` · `app/laterScreens.ts` · `i18n.ts` · `scripts/gzipBuild.ts`. 서버 = `servers/solution/src/serve.rs`(gzip 파일 내보내기). |
| 배경 | 문제가 난 로봇이 지도에서 먼저 보이게 하고, 한 줄로 막혀 선 로봇들의 알람을 맨 앞 로봇으로 묶고, 첫 화면이 받는 양을 줄였다. 정본 = `.cowork/04_implementation/tasks/TASK-266.md`(§2 지켜야 할 것 · §3 조각). 화면 규칙 = `.cowork/04_implementation/frontend_ux_conventions.md`. |
| 렌즈 | ① 알람이 있는데 지도나 목록에 나타나지 않는 길 · 묶으면서 알람이나 로봇이 빠지는 길(갈래 · 고리 · 앞 로봇이 사라짐) ② 그리기를 아끼려고 전 프레임의 그림을 그대로 쓰는 자리가 바뀐 상태를 놓치는 길 ③ 등급이나 뜻이 색으로만 갈리는 자리 ④ 뒤에 받는 화면 · 번역 묶음을 받지 못했을 때(배포로 파일 이름이 바뀜 · 통신 끊김) 화면이 서는 길 ⑤ `serve.rs`: 압축을 받지 않는 클라이언트 · 캐시 머리글(`Vary` · `ETag`) · 폴더 밖 경로 · 압축본만 낡는 길 |
| 이미 확인한 것 | tsc · eslint 0 · vitest 1,034 · e2e 323 통과(`simulation-sync.spec.ts` 는 돌리지 않음). 지도 그리기 p95 가 0.5 – 0.9 ms 늘어난 것은 Master 가 받아들였고 TASK-267 이 되돌린다. |
| 산출 | 지적마다 심각도 · 위치 · 순서 · 언제부터. 높음과 중간만 이 묶음에서 고친다. |
| 리뷰어 | 보고서에 모델을 적는다. REQ-240 을 먼저 본다. |
| 검증 제약 | REQ-240 과 같다(정적 리뷰만 · 빌드와 실행 없음 · `.rs` 를 쓰지 않음). |
