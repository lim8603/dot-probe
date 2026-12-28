# TASK-196 — 알람 · 거부 사유를 사용자 언어로

| 항목 | 값 |
|---|---|
| 상태 | **Done (#219)** — L1 ~ L4 · 설치 경로 거부 사유까지. 남은 것 = 운영자 롤백 거부(부르는 곳이 생길 때) · 로컬 스택에서 임무 이름 화면 확인(다음 스택 실행 때) |
| 담당 | Forge + Lux |
| Milestone | MS-007 · MS-005 |
| Intent | INT-002 · INT-006 |
| 유래 | #219 Master 「관제 알람 문구는 로그인한 사용자 언어로 처리 가능하지 않아?」 — Fleet 하위 축 거부 사유(「N mission(s) under way …」)가 영문, 알람 문장은 서버가 만든 한국어라 화면 언어와 따로 논다 |

## 실사 (#219)

- 등급 · 복구 방식은 서버가 코드만 보내고 콘솔이 번역한다(`fleet.json` `alarm.grade` · `alarm.recovery`).
- 알람 문장은 서버가 한국어로 만든다(`raise_fleet_alarm` · `raise_order_alarm` 발행 9곳 · `wire.rs` `AlarmLive.message`) → 콘솔 `OperationsPanel.tsx` 가 `alarm.message` 를 그대로 찍는다.
- 화면 언어는 머리의 전환기(`LanguageSwitcher`)로 바뀌지만 저장되지 않는다(`i18n.ts` `lng: 'ko'` · 감지 없음) — 새로 고침하면 한국어.
- 하위 축 거부 사유(`SafetyVerdict.reason`)는 자유 글 한 칸이다(ADR-048 §5 「운영자가 그대로 읽는다」).

## 결정 (Master #219 확정)

1. **알람 = 코드 + 값, 번역은 콘솔.** 서버는 `code` · `params`(주문 · 로봇 · 호스트 · 시각 등)를 보내고 콘솔이 현재 언어의 로캘 문장으로 채운다. 서버 문장은 키가 없을 때의 대체 문구로 남긴다.
2. **언어 = 로그인한 사용자의 설정.** 사용자 레코드에 언어를 저장하고 로그인 때 그 언어로 연다. 없으면 한국어.
3. **번역할 수 없는 글은 원문.** 로봇이 보고한 고장 문구 · 타사 SW 거부 사유는 원문 그대로. 우리 Fleet 의 거부 사유는 하위 축 계약에 **선택 칸 `reason_code` + 값**을 더해 번역한다(ADR-048 Amendment 3 · 채우지 않은 업체는 원문).

## 슬라이스

| # | 범위 | 게이트 |
|---|---|---|
| L1 ✅ | Fleet 알람에 `params` · 발행 9곳 코드 + 값 · openapi · 로캘 세 벌 문장 · 콘솔 「키 있으면 번역 · 없으면 원문」 | fleet 스위트 · tsc · eslint · vitest · 로캘 테스트 |
| L2 ✅ | 사용자 언어 저장 — Solution 사용자 레코드 칸 · 마이그레이션 · 로그인 응답 · 전환기가 저장 | solution 스위트 · e2e |
| L3 ✅ | 하위 축 `reason_code` + 값(ADR-048 Am.3) · Fleet 채움 · 에이전트 → Solution → 콘솔 전달 · order-sim 거부 사유도 | agent · solution 스위트 · 드릴 |
| L3b ✅ | 설치 경로의 거부 사유 — `InstallProgress` 세 칸 · Solution 409 | agent · solution 스위트 |
| L4 ✅ | 임무 이름 = 코드 + 값 · 영어 대체 · 임무 이벤트가 싣고 콘솔이 짓는다 | fleet 스위트 · vitest |

## L4 결과 (#219)

- Master 「권고대로」(설치 경로 거부 = 바로 · 임무 이름 = L4).
- 커밋 `82e83703`(Fleet) · `26553784`(콘솔).
- `MissionSpec` 에 `name_code` · `name_params`(serde 기본값 · 옛 원장 행은 코드 없이 읽혀 이름 원문). 이름 코드: `move` · `move_robot` · `job_template` · `sw_update` · `sw_update_robot`(로봇별 SW 업데이트 임무 · `fleet_core`) · `order`(모르는 종류). 운반은 운반물 · 장소뿐이라 코드 없음. 서버 이름은 영어 대체.
- 임무 이벤트(`MissionStarted` · `Completed` · `Failed`)가 `code` · `params` 를 싣는다(실패 원인 = 값 `error`) — L1 의 이벤트 두 칸 · 이력 색인 칸을 그대로 쓴다(스키마 변경 없음). 알람 고르기는 `kind` 라 섞이지 않는다.
- 콘솔 `eventDetail` 이 임무 이벤트면 `missionName.<code>`, 아니면 `alarm.message.<code>` · 로캘 세 벌.
- 확인: fleet 494(`PROBE_REQUIRE_DB=1`) · 단위 2(이름 코드 · 이벤트 코드 + 원인) 변이 실패 확인 · vitest 376(+2) · tsc · eslint · clippy · openapi 재생성. **로컬 스택 화면 확인은 안 했다** — 이벤트 두 칸 경로는 L1 화면 확인이 지났고, 다음 스택 실행 때 임무 이름을 본다.
- Fleet 코드에 남은 한국어 문자열 = 0(테스트 · 주석 제외).

## L3b 결과 (#219)

- 커밋 `6df397da` · ADR-048 Am.3 한 줄 `49c83a1d`.
- `InstallError::Held` 에 `code` · `report_failure` 가 오류를 받아 `INSTALL_FAILED` 프레임에 세 칸을 싣는다 · Solution `install_failure` 가 코드 있는 프레임을 `Refused`(409 본문 세 칸)로 — 콘솔은 이미 `errorText` 를 지난다.
- 운영자 롤백(`Rollback` RPC)은 Solution · 콘솔에 부르는 곳이 없어 `failed_precondition` 문장 그대로 둔다.
- 확인: agent 123 · Solution lib 188 · 단위 둘 변이 실패 확인.

## L3 결과 (#219)

- 커밋 `824260d2`(계약 · 에이전트 · 관제 · order-sim) · `0bd4c744`(Solution) · `65df0251`(콘솔) · ADR-048 **Amendment 3**. 같은 세션의 `RequestStop` 개정은 #144 매니페스트 절과 번호가 겹쳐 **Amendment 2** 로 바로잡았다.
- 사슬: `SafetyVerdict.reason_code` · `reason_params`(선택) → 에이전트(거부한 프로그램이 하나이고 코드를 줬을 때만 · 여럿이면 합친 문장) `ControlAck.reason_code` · `reason_params` · `retry_after_secs` → Solution 409 본문에 문장 곁 세 칸(`ApiError::Refused`) → 콘솔 `refusalText.ts` 가 `software.refusal.<code>` + 「N초 뒤 다시」로 채움 · 키가 없으면 원문.
- 첫 코드: Fleet `fleet_busy{missions, charging}` · order-sim `orders_in_flight{count}`.
- 확인: agent 122(하위 축 실물 order-sim 테스트가 `orders_in_flight` · `count` · `retry 30` 단언) · order-sim 66 · Solution 371 + 오류 본문 단위 테스트 · Fleet 판정 단위 테스트 · vitest 374. **Solution 이 에이전트 응답을 오류로 옮기는 몇 줄(`sw_operations::control`)은 가짜 에이전트가 없어 테스트로 지나지 않았다** — 실물 확인은 에이전트 드릴(R5)에서.
- 남은 둘은 Master 「권고대로」 → L3b · L4.

## L2 결과 (#219)

- 커밋 `f7dbdfec`(Solution) · 콘솔 커밋(아래 세션 로그).
- Solution: `users.language`(ko · en · zh · 비면 한국어 · 마이그레이션 0081 · CHECK) · 로그인 응답 · `/auth/me` 가 싣는다 · `PUT /auth/me/language`(모든 역할 · 본인만 · 204) · 갱신(refresh) 응답엔 없다(화면 언어를 건드리지 않는다). 테스트 `a_user_keeps_the_language_they_chose` · Solution 371.
- 콘솔: 저장 세션(`probe.auth`)의 사용자에 `language` · 로그인하면 그 언어로(없으면 한국어) · 새로 고침은 저장 세션의 언어로 연다 · 전환기가 고르면 화면 즉시 + 세션 + 서버 저장(실패해도 화면은 바뀜). 로그아웃은 언어를 그대로 둔다. e2e 한 건(임시 사용자 · 영어 선택 → 새로 고침 → 세션 지우고 재로그인 모두 영어 · 복원 코드를 빼면 실패 확인) · 전체 e2e 134 · vitest 372.

## L1 결과 (#219)

- 커밋 `d7f1556a`(서버 · 공용 크레이트) · `9f564e25`(콘솔) · `a6b6299c`.
- 두 경로 모두: 이벤트 알람(`ProbeEvent::AlarmRaised` · 주문 · 관제 자신)과 상주 알람(`probe_alarm::Alarm` · 상태 불일치 · 경로망 이탈)에 `params`. 실시간 목록(`AlarmLive`) · 타임라인 항목(`FleetEvent`) · 이력 행(`TimelineRow`)이 `code` · `params` 를 싣는다. 이력 색인(SQLite `ops_events`)은 두 칸을 더하고 옛 파일을 `ALTER` 로 보강한다.
- 한 코드의 다른 문장은 값 `variant` → i18next context(`order_payload_held_restart_suspect` · `fleet_crash_loop_none_held` · `robot_state_mismatch_*`).
- 서버 문장은 **영어 대체 문구**가 됐다(코드에 한국어 문구를 두지 않는다 · ADR-076). 부팅 stderr 도 영어.
- 콘솔 `alarmText.ts` — 활성 목록 · 로봇 팝업 · 타임라인 행 · 알람 띠 · 되감기 표지 · CSV 내보내기가 모두 이 도우미를 거친다. 키가 없는 코드(로봇 자신의 알람)와 옛 행은 원문.
- 확인: fleet 492 · core 442 · vitest(도우미 4 + 로캘 짝) · 로컬 스택 화면 — 한국어 12건 / 영어 전환 뒤 이번 실행의 알람 셋(운반물 잠금 · 연속 재시작 · 비정상 종료)이 영어, 이전 실행이 남긴 옛 행 10건은 원문.
- **남은 한국어(TASK-196 안에서 다룰 것)**: 서버가 짓는 **임무 이름**(`order_manager::mission_name` 「이동 …」 · 「작업양식 …」 · 「SW 업데이트 …(N대)」 · 「주문」) · 부팅 배너 등 stdout 문구. 임무 이름은 콘솔에 보이므로 L2 뒤 코드 + 값으로 옮길지 정한다.
