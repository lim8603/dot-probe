# TASK-192 — 서버 발 문구 다국어화 (ADR-076)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#595)** — S0 – S5 끝 · merge `3abd5655a` · Sage 리뷰 처리 · e2e · 게이트 초록 |
| 담당 | Forge + Lux + Sage |
| Milestone | MS-007 · MS-005 |
| Intent | INT-005 |
| 유래 | Master #213 「한국어 하드코딩도 다국어로」 → TASK-190 에서 동작 변경 몫을 떼어 냄 · [ADR-076](../../03_design_artifacts/adrs/ADR-076_Servers_Send_Message_Codes_Screens_Translate.md) |

## 대상 (#213 실측 · 테스트 제외 약 110줄)

| 자리 | 파일 |
|---|---|
| 승격 게이트 판정 문구 | `servers/solution/src/entities/gate_checks.rs` · `gate_geometry.rs` |
| 오류 응답 문장 | `servers/solution/src/entities/solutions.rs` · `world_ir.rs` 외 · `error.rs`(본문 모양) |
| 시드 라벨 | `servers/solution/src/entities/equipment_kinds.rs`(스키마 `title`) · `robot_models.rs`(전원 선택지) |
| 오버레이 검증 라벨 | `servers/solution/src/entities/overlays.rs` |
| 서버가 짓는 이름 · 알람 | `servers/fleet/src/fleet_core.rs` · `order_manager.rs` |
| 안내문 | `servers/order-sim/src/http.rs` · `bin/serve.rs` |
| OpenAPI `description = "…"` | 주석 성격 — **TASK-190 S4** 가 영문화한다(여기 대상 아님) |

## 대상 다시 셈 (#594 · 착수 전 · 코드로)

- 한국어 문장이 남은 운영 코드 = Solution 약 95줄 · order-sim 3줄. **Fleet 은 0** 이라 S5 의 Fleet 몫은 「서버가 짓는 영문 이름을 화면이 번역하는가」만 남는다(착수 때 확인).
  - `gate_checks.rs` 42 · `gate_geometry.rs` 17 · `solutions.rs` 14 · `equipment_kinds.rs` 9 · `world_ir.rs` 7 · `overlays.rs` 6 · `robot_models.rs` 2 · order-sim `http.rs` 2 · `serve.rs` 1(로그). 예제 도면 `gen_example_dxf.rs` 5 는 대상이 아니다.
- **S1 의 틀은 절반이 이미 있다** — Solution `error.rs` 의 `ApiError::Refused`(`reason_code` · `reason_params` · 영문 `error`)와 화면의 렌더, 로케일을 Rust 소스와 맞대는 시험(`client/src/locales/rustSource.ts`). S1 은 새로 만들지 않고 이것을 넓힌다. 칸 이름(ADR-076 의 `code` · `params` ↔ 지금의 `reason_code` · `reason_params`)은 하나로 맞춘다.

## 슬라이스 (#595 다시 나눔)

S0 에서 코드를 읽어 보니 틀이 위 「다시 셈」보다 더 있다 — 게이트 판정의 `detail_code` · `detail_params` 와 코드 26개(화면이 그린다) · 관제 임무 이름의 `name_code` · 설비 속성 라벨의 로케일. 그래서 남은 일은 아래다.

| # | 범위 | 게이트 |
|---|---|---|
| S0 | 다시 셈 · 칸 이름 · 인자 규칙 결정(ADR-076 결정 2 · 8 · 9) | — |
| S1 | 틀 — `ErrorBody` · `ApiError::coded`(어느 상태 코드에든) · `message_codes`(목록 하나 · OpenAPI `MessageCode`) · 화면은 `toApiError` 한 자리에서 번역 · 시뮬레이터 미지정이 첫 사례 | 바뀐 스위트 · vitest |
| S2 | Solution 의 한국어 문장 전부 — 게이트 판정(`gate_checks` · `gate_geometry`) · 월드 조립(`world_ir`) · 오버레이 검증(`overlays`) · 승격 · 롤백(`solutions`) · 인자 안의 메시지와 목록 줄임 | 서버 전 스위트 · e2e 게이트 |
| S3 | Solution 의 영문 오류 문장(약 360) 가운데 화면에서 사람이 만나는 것 → 코드. 먼저 갈래로 센다 | 서버 전 스위트 · e2e |
| S4 | 시드 라벨 영문(`equipment_kinds` · `robot_models`) — 화면은 이미 속성 키로 찾는다 | 시드 재적재 · e2e |
| S5 | Fleet · order-sim REST 오류가 지금은 본문이 맨 글자다 → `ErrorBody` 모양 + 코드 · 화면 `fleetRest` 가 같은 길로 번역 | Fleet · order-sim 스위트 · 드릴 단위 시험 · e2e 관제 |

- **공개 전에 꼭 있어야 하는 것** = 계약 모양이 바뀌는 S1 · S5 와 한국어가 남는 S2 · S4. S3 은 선택 칸을 더할 뿐이라 계약을 깨지 않지만, 한국어 화면에 영문 사유가 뜨는 것이라 같은 Task 에서 잇는다.
- 화면 쪽은 문구(로케일)와 번역 자리뿐이라 계약 커밋에 함께 넣는다. 보이는 모양이 바뀌는 것이 나오면 Lux 에 넘긴다.

## 경계

- 이미 저장된 판정 · 이름은 고치지 않는다(ADR-076 결정 3).
- 로그 · 개발자용 문자열은 영문이고 번역하지 않는다.
- 클라이언트의 한국어 하드코딩 5곳은 TASK-190 이 든다.

## 기록

- #595 S1 = 새 시험은 오류 상태 유지(`a_coded_error_keeps_its_own_status`) · 코드마다 세 언어 문구(`every_error_code_is_worded_in_every_language`) · 화면의 번역 자리(`client.test.ts` · `problemText.test.ts`). `simulation_not_draft` 는 코드만 있고 어느 언어에도 문구가 없어 영문으로 보이던 것 → 채움. `software.refusal` 의 Solution 자기 코드 넷은 `server` 로 옮김.
- #595 S2 = 게이트 사유 코드 79 개를 더함 · 항목마다 사유가 다른 목록은 항목을 메시지로 실음 · 긴 목록은 다섯과 나머지 수(롤백 때 바뀐 포트만 전부 — 다른 화면에서 볼 수 없다) · 한국어 금지 시험 `production_code_holds_no_korean`(고치기 전 83 줄로 실패).
- #595 S5 = 관제 138 자리 · 주문 시뮬레이터 6 자리를 `core/probe-rest` 의 `ErrorBody` 로 · 웹 틀이 스스로 내는 오류는 라우터 층 `json_errors` 가 감쌈(Solution 도 같은 층 · `/api/v1` 의 없는 경로 포함) · 코드 = 관제 25 · 주문 시뮬레이터 6.
- #595 S3 = 오류 사유 코드 244 개 · 영문만 둔 사유와 까닭 = [TASK-192_error_sentences.md](../../03_design_artifacts/design_notes/TASK-192_error_sentences.md) · 정책 거절을 영문 문장으로 해석하던 화면을 코드로 바꿈.
- #595 S4 = 시드 라벨 11 개 영문. 전원 선택지는 저장되는 값이라 옛 값도 화면 언어로 그린다.
- #595 교차 검토(서브 에이전트 · Fable medium · `f684763cf` 까지) = 높음 0 · 중간 0 · 낮음 6 → 넷 고침(없는 API 경로 · 주문 취소의 거절과 연결 실패 구분 · e2e 흉내 본문 · 중국어 낱말).
- 알고 두는 것 = 저장되는 실패 사유(업데이트 `failure_reason` · 배경 발행 작업의 `error`)와 다른 프로그램이 준 사유(`reason` 값)는 영문이다.
- Lux 에 넘길 것(화면) = ① 로그인 화면이 잠금(423)에도 일반 문장을 보여 잠긴 사람이 까닭을 모른다(문구는 있다) ② 에이전트 승인에서 「이 서버에 이미 등록, 설치본 없음」이면 가져오기 칸이 없어 풀 길이 없다 ③ 설정 저장 실패 · 되감기와 이력 실패가 까닭 없는 일반 문장이다.
- #595 Sage 리뷰 2026-12-23 002(REQ-217 · 중간 1 · 낮음 3) = R1 · R3 · R4 고침 `fd830a577` · R2 그대로(주문 시뮬레이터와 관제 사이에 중계기가 없다).
- #595 e2e 290 = 통과 288 · 건너뜀 1 · 실패 1(새 문구가 화면 제목과 겹침 → 문구를 바꾸고 그 스펙 묶음 32 통과). 그 뒤 화면 변경 = 주문 취소 실패 문구(vitest).
- #595 게이트 = Windows 서버(fmt · clippy 둘 0 · Solution 839 · agent 198 · 관제 1,631 · `probe-system` 48 · 드릴 단위 시험 283 · 실패 0) · WSL 전체(clippy 셋 0 · Solution 839 · agent 202 · 관제 1,631 · workspace 5,745 · tsc · eslint 0 · vitest 1,006 · 실패 0) @`fd830a577`.
