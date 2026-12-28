# REQ-150 Lux — 잔량 하락 타임라인 · 보류 미션 정지 문구 · id 로 여는 크래시 루프 · 겹친 다시 읽기의 순서 · 저장 뒤 검색 유지

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #515(Lux #514 작업) |
| 범위 | `4fb86360`(충전기 밖 잔량 하락을 두 값 · 현장 확인 문구와 함께 타임라인에 · 충전 지연 경보에 대기 방전을 주행 방전 옆에) · `56325886`(보류 미션을 기다리는 솔루션 정지가 몇 개인지 · 사람이 운영 › 주문 · 보류에서 재개 · 정리해야 끝남 · 리뷰 2026-11-29 001 R2) · `9988a128`(알람 탭에서 연 크래시 루프가 설치를 id 로 읽음 · 첫 쪽 밖의 설치도 · 리뷰 002 R1) · `8b9c7c6f`(겹친 두 다시 읽기 중 늦게 시작한 쪽이 이김 · 다시 읽기 시작 뒤 한 보존 · 편집은 유지 · 002 R2) · `0e49c0d0`(정지 전에 보낸 크래시 루프 질의가 재시작이 시작한 질의의 진행 표시를 지우지 않음 · 002 R3) · `da39fdfd`(마스터 표의 안 쓰던 열 비교기 제거 · 콘솔이 모으는 목록의 이름 순서를 서버와 같게) · `573503d2`(저장 뒤 다시 읽기가 그때의 질의로 · 저장 중 친 이름 검색이 덮이지 않음 · 장비 e2e 간헐 실패). 고친 곳 = `client/src/features/fleet/{alarmText,crashLoops}.ts` · `client/src/hooks/useCrudResource.ts` · `client/src/features/master/SwInstancesPanel.tsx` · `client/src/components/CrudTable/{CrudTable.tsx,columnOrder.ts}` · `client/src/lib/nameOrder.ts` · `client/src/locales/{en,ko,zh}/fleet.json` · e2e `sw-packages` · `equipments`. 대조 기준 = `frontend_ux_conventions.md` · 리뷰 처리 절(2026-11-29 001 · 002) · 관제 경보 매개변수(`robot_soc_fell` · `robot_charge_trip_late` 의 `stand_pct_h`) |
| 렌즈 | 경합(겹친 요청 · 늦게 온 답이 새 상태를 덮는 길이 남았는가 · `useCrudResource` 의 시각 표시가 모든 쓰기 길에 붙는가) · 문구의 정확성(경보 매개변수가 빠지거나 단위가 다를 때 · 세 언어) · 정렬 일치(서버 정렬과 콘솔 정렬이 다른 이름 · 숫자 · 한글 · 대소문자) |
| 배경 | 리뷰 2026-11-29 002 의 R1 – R3 · 001 R2 화면 몫 · 200ab 고침에서 생긴 경보 두 종의 문구 · 장비 e2e 간헐 실패의 원인 |
| 기준점 | `3aee2725` — develop · 200ac 판정 기록 뒤 |

## 의심

- `useCrudResource` — 「쓰인 시각」 비교가 다시 읽기 · 보존 · 편집 · 삭제 네 길에 모두 쓰이는가. 시계는 단조인가(`Date.now` 면 벽시계 되돌림에서 뒤집힘).
- `573503d2` — 저장 뒤 다시 읽기가 「그때의 질의」를 읽는 시점: 저장 응답과 검색 입력의 디바운스가 겹칠 때 두 번 읽거나 한 번도 안 읽는가.
- `da39fdfd` 이름 순서 — 서버(ICU 정렬 · 숫자 자연 정렬 `f51daab9`)와 다른 입력(전각 숫자 · 공백 · 하이픈)에서 순서가 어긋나는가.
- `alarmText` — `robot_soc_fell` 의 `from_pct` · `to_pct` 가 없거나 숫자가 아닐 때 · `stand_pct_h` 가 없는 옛 경보(#512 전 기록)를 읽을 때.

## 알려진 한계

- 게이트 = Lux #514 기록(tsc · eslint · vitest · 해당 e2e) · 화면 사진첩은 이 범위에 없다.
