# REQ-146 Lux — 목록 새로 읽기 · 편집기 복귀 검색 · 처리율 메뉴 Tab · 알람 문구 · 크래시 루프 알람

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #508(Lux 작업) |
| 범위 | `71376242` · `2c58c183`(리뷰 2026-11-28 001 R3 – R5) · `e1a26546` · `2d3864f8` · `4c86643a` · `e8ef7155`(새 관제 알람 문구 · 세 언어) · `d85780fc` · `29539055`(에이전트 크래시 루프를 종 · 알람 탭에 · 리뷰 004 R4). 고친 곳 = `client/src/hooks/useCrudResource.ts` · `client/src/features/{fleet,master}/…` · `client/src/features/fleet/crashLoops.ts` · `client/src/locales/{ko,en,zh}/*.json` · `client/e2e/sw-packages.spec.ts`. 대조 기준 = 리뷰 처리 절(004 R4 · 2026-11-28 001 R3 – R5) · `frontend_ux_conventions.md` · ADR-076(i18n) |
| 렌즈 | 데이터 정확성(새로 읽기가 그동안의 편집을 덮는 길) · 「모름」과 「없음」의 구분(Solution 이 답하지 않을 때) · 알람 문구가 조치를 바르게 가리키는가(같은 장면의 다른 코드와 갈리는가) · 수명(구독 · 폴링 · 탭 숨김) |
| 배경 | 크래시 루프는 설치 화면에만 보이고 종 · 알람 탭에는 뜨지 않았다(무언정지). Master 결정 = 콘솔이 Solution `GET /sw-instances?filter[state]=CrashLoop` 을 10 s 마다 읽어 합침 |
| 기준점 | `1aff3784` — develop · Lux 브랜치들의 분기점 |

## 의심

- `crashLoops.ts` — 감시 저장소 수명: 마지막 구독이 끊기면 답을 잊는다. 종과 알람 탭이 번갈아 마운트될 때 한 번 「모름」으로 깜빡이는가.
- `SoftwareView` 가 router state 를 한 번 읽고 비운다 — 뒤로 가기 · 새로 고침에서 거르기가 사라지는 것이 의도인가.
- 종 숫자 = 관제 알람 + 크래시 루프 수. 경고 제외 설정에서도 센다 — 등급 칸에는 넣지 않는다. 숫자와 탭 칸 수가 늘 같은가.
- `useCrudResource.ts` `refresh()` — 보존 행의 keep · update · remove 를 새로 읽은 결과에 다시 얹는 순서.
- 새 알람 문구 여덟(`fleet_estop_latch_unread` · `_not_saved` · `fleet_ledger_restore_stalled` · `fleet_handover_failed` · `fleet_stop_waiting` · `fleet_world_swap_waiting` 등)의 params 가 서버가 싣는 이름과 같은가.

## 알려진 한계

- 비활성 탭에서 돌아오면 바로 한 번 묻는다 · 그 사이 Solution 이 못 받은 에이전트 보고는 Solution 의 1 분 재확인을 따른다.
- 서버가 이제 글자 칸을 숫자 인식 순서로 정렬한다(`f51daab9`) — 콘솔의 쪽 안 정렬 도우미와의 관계는 Lux 판단 대기.
