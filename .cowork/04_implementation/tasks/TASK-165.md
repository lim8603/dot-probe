# TASK-165 — 승격 게이트 정직화 (검사 목록 · 현장 규칙 · 시뮬 결선)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#209)** — S0 Done. 다음 = S1(있는 재료로 검사) |
| 담당 | Forge + Lux |
| Milestone | MS-007 (Solution Client) · S5 는 MS-006 |
| Intent | INT-001 · INT-002 |
| 선행 | [ADR-075](../../03_design_artifacts/adrs/ADR-075_Promotion_Gate_Is_A_Check_List.md) Accepted (#209) · 실사 표(세션 로그 #209) |
| 후행 | TASK-134(회피 · 밀기) · MS-006 엔진 · TASK-163/164(가상 로봇 속성 — 회전 반경 · 적재 풋프린트가 같은 재료) |
| ADR | ADR-075 · ADR-020(개정) · ADR-072 · ADR-074 |
| 유래 | #141 신설(가짜 초록불 셋) → Master #141 「논의 후 결정」 → #209 논의(현장 목록 열여덟) |

---

## 배경

게이트 다섯 칸 중 셋이 `true` 하드코딩이고, 실검사는 두 칸 안에서 자라 왔다. Master 가 #209 에 현장에서 라이브로 넘어가면
안 되는 솔루션의 목록을 주었고, 그 열여덟 항목 중 **오늘 재료가 있는 것 · 재료가 없는 것 · 개념이 없는 것**을 실사로
갈랐다(ADR-075 §검사 카탈로그). 실사가 드러낸 것 — 로봇 치수는 저장만 되고 아무도 읽지 않는다 · 회전 반경 · 적재 풋프린트 ·
배터리 수치 · 교체장치 종류는 칸이 없다 · 규약 없는 RF 포트는 매체를 몰라 조용히 통과한다 · 로봇 0대 솔루션이 승격된다.

## 구조

```mermaid
flowchart LR
  P[POST /solutions/id/promote] --> C[catalogue: 검사 항목 상수<br/>key · group · severity]
  C --> E{항목마다 평가}
  E -->|재료 있음| R1[passed / failed + detail]
  E -->|재료·엔진 없음| R2[skipped + 사유]
  E -->|solutions.gate_waivers 에 있음| R3[waived + 사유]
  R1 & R2 & R3 --> G[promotion_gates.checks JSONB]
  G --> V{force_approved<br/>or 차단 항목에 failed 없음}
  V -->|예| L[draft → live]
  V -->|아니오| K[기록만 남고 전이 없음]
  G --> UI[PromotionGatePanel<br/>다섯 그룹 펼침 · 회색 = 미실행]
```

입력 재료 — 배정(`robot_assignments`) · 보강 오버레이(`enriched_overlay` · 포트 파생 키 포함) · 기준정보(로봇 모델 치수 ·
운반물 치수/`handling` · `charger` 설비) · 작업양식 `mission_skeleton` · 핀 다섯.

## 슬라이스 (tracer 순)

| # | 범위 | 상태 |
|---|---|---|
| S0 | **기록 재편** — 0075(`checks` JSONB · bool 다섯 + `layout_integrity_detail` 은퇴 · 옛 행 이관) · `solutions.gate_waivers` · 카탈로그 상수(key · 그룹 · 심각도) · `CreateGate` → 목록 · `passes` = 차단 failed 없음 · 시뮬 셋 = `skipped`(MS-006) · openapi + `generated.ts` · `GATE_CHECKS` 은퇴 → 서버 목록을 그룹으로 렌더(회색 미실행 · 예외 사유 표시 · 항목 「예외」 액션 = 관리자 + 사유 — 승격과 같은 자리) · 통합 테스트(lifecycle · gate · e2e.rs) + e2e 시드 · `solutions.spec` 유지 · `data_model.md` §2.13 | **Done (#209)** — 아래 §S0 실물 |
| S1 | **있는 재료로 검사** — `robots_assigned` · `robots_fit_nodes` · `chargers_enough`(**기본값 = Master #209 현장 경험 「로봇의 70% 이상이 늘 일하는 것이 생산성에 좋다」 → 동시에 충전할 수 있는 몫은 30% → 충전기 ≥ ⌈0.3 × 배정 로봇 수⌉ · 경고 · 비율은 설정으로 오버라이드**) · `route_connected` 진단 구체화(SCC · 출구 0 노드) · `links_unique` · `link_speed_positive` · `links_not_crossing` · `port_reachable` 사유 · `rf_port_has_protocol` · `instruction_targets_resolve`. 각 항목 = 실패 픽스처 테스트 하나 + 시드 통과 확인 | 대기 |
| S2 | **기하** — 적재 풋프린트 계산(운반물 치수 + 슬롯 → 안 되면 칸) · `link_fits_two_robots` · `parallel_links_spaced` · 회전 반경 칸(로봇 모델 0076) + `turning_radius_fits` · 링크 폭 = **배경 벽 선분에서 자동 계산이 기본, 링크 카드 「폭」 칸은 덮어쓰기**(Master #209 「자동으로 안 해주면 입력하는 사용자는 없다」) · 둘 다 없으면 `skipped`(「폭을 알 수 없음」) + `two_way_link_wide`. 예외 허용은 S0 의 waiver 로 | 대기 |
| S3 | **선언 · 운영 토폴로지** — 솔루션이 다루는 운반물 선언(TASK-162 선언 축과 같은 꼴) + `payload_handling_covered`(슬롯 종류 어휘) · `service_point` 편집기 왕복 손실 수리 + `wait_nodes_enough` | 대기 |
| S4 | **배터리 대략 모델** — 로봇 모델 용량 · 평균 소비 · 교체장치 설비 종류 · 예비 수량 → `battery_swap_enough`(경고 · 어림셈 공식은 Master 와 확정) | 대기 |
| S5 | **시뮬 결선** — `replay` · `benchmark` · `contract` 실검사 · `evasion_space` · `push_chain_finite` | MS-006 · TASK-134 트리거 대기 |

## S0 실물 (#209)

- **서버** — 0075(`promotion_gates.checks` JSONB · bool 다섯 + `layout_integrity_detail` 은퇴 · 옛 행은 목록으로, 시뮬 셋은 `skipped` · `solutions.gate_waivers` · `solution_rows` 뷰 재정의) · `entities/gate_catalog.rs`(`CATALOG` 여섯 · `CheckResult` · `CheckStatus` 넷 · `passes` · `apply_waivers` · 단위 테스트 4) · `promotion_gates.rs`(`checks` 목록 · `CreateGate.checks: [{key, status, detail}]` — 모르는 key 422 · `GET /promotion-gate-catalog`) · `solutions::promote` → `layout_checks` 헬퍼(`route_connected` · `background_assembles` — 오버레이 없음/구조 실패는 실패, 그래프가 끊기면 조립은 `skipped`) + `pins_resolve` + 시뮬 셋 `skipped`(사유 「MS-006」) → `apply_waivers` · `PUT/DELETE /solutions/{id}/gate-waivers/{key}`(관리자 · 사유 필수 · 라이브 409 · 감사 `solution.gate.waive/unwaive`).
- **클라** — `PromotionGatePanel` 이 카탈로그로 판정 전 행을 세우고 기록이 오면 목록으로 그린다(그룹 다섯 머리 · 통과/실패/미실행(모래시계 회색)/예외(자물쇠) · 실패 사유 · 예외 사유 둘 다) · 실패 행의 「예외 허용」(사유 폼 → PUT) · 「예외 해제」 · 예외 뒤 강제 경로를 닫고 보통 실행으로 · **승격 성공 뒤 행이 「검증 진행 중…」에 머물던 기존 결함 수정** · `GATE_CHECKS` 은퇴 → `GATE_GROUPS` · 로케일 3벌.
- **검증** — 서버 314(+4 단위) · clippy `-D warnings` 0 · fmt 0 · tsc/eslint 0 · vitest 338 · **e2e 전체 107 통과 / 1 skip** + `solutions.spec` 신설 「게이트 실패 → 항목 예외 → 승격」 통과(7/7). 시드는 `force` 없이 그대로 승격된다.
- **곁가지** — `tests/versions.rs` 의 문 안 `withdraw` fn 이 `items_after_statements` 라 CI `-D warnings` 에 빨간불이었다(#208 미검증 커밋) → 모듈 수준으로 올림.

## 경계

- 항목 신설은 **카탈로그 상수 + 평가 함수 하나 + 실패 픽스처 테스트 하나**로 닫는다. 스키마를 다시 열지 않는다.
- 재료가 없는 항목은 `skipped` 로 두지 `true` 로 두지 않는다 — 이 Task 의 존재 이유다.
- 포트를 보는 검사는 보강본만 읽는다(`DERIVED_PORT_KEYS` — 저장본을 읽으면 전부 통과).
- 기준정보 칸 신설(회전 반경 · 링크 폭 · 배터리 수치)은 계산으로 구할 수 없을 때만, 슬라이스마다 결정으로.

## 함정 (실사 #209)

- `robot_assignments` 는 행 안의 `instances` 가 비면 422 지만 배열 자체가 `[]` 면 통과한다 — 로봇 0대 승격의 원인.
- `validate_links` 는 `speed_limit >= 0` 이라 0 이 통과한다. `None` 은 미지정이므로 통과가 맞다 — 둘을 가른다.
- `WorldModel::validate` 는 노드 id 유일성만 보고 링크 id 는 안 본다(오버레이 층에서만 걸린다).
- `service_point` 는 오버레이 계약에 없어 편집기 `parseNode` 가 복원하지 않는다 — 한 번 저장하면 사라진다(S3 선행).
- `route_graph_defect` 의 루트가 `ids[0]` 고정이라 사유가 첫 노드 기준으로 치우친다 — S1 진단 구체화의 이유.
- e2e 시드는 `force` 없이 승격해 `promoted === true` 를 단언한다(`seed.setup.ts`) — S0 · S1 마다 시드부터 돌린다.

## 이월 · 후속

- ~~충전기 비율 기본값~~ → **#209 결정: 가동 70% 휴리스틱 → 충전기 ≥ 30% × 로봇 수(경고 · 설정 오버라이드)**. ~~링크 폭~~ → **#209 결정: 배경에서 자동 계산 기본 + 카드 칸 덮어쓰기**. 배터리 어림셈 공식 — S4 착수 때 Master 와 확정.
- 회전 반경 · 적재 풋프린트는 TASK-163(가상 로봇 속성)과 같은 재료 — 한쪽이 먼저 세우면 다른 쪽이 쓴다.
