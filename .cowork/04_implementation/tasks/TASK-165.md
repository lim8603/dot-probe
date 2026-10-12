# TASK-165 — 승격 게이트 정직화 (검사 목록 · 현장 규칙 · 시뮬 결선)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#291)** — 잔여 주인 = S5 시뮬 결선 TASK-211 S7 · `evasion_space` · `push_chain_finite` TASK-134 · 135(보류 #233) 〔닫기 전: **In Progress (#211)** — S0 · S1 · S2 · S3 · S4 Done. 남은 것 = S5(MS-006 · TASK-134 트리거 대기)〕 |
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
| S1 | **있는 재료로 검사** — `robots_assigned` · `robots_fit_nodes` · `chargers_enough`(**기본값 = Master #209 현장 경험 「로봇의 70% 이상이 늘 일하는 것이 생산성에 좋다」 → 동시에 충전할 수 있는 몫은 30% → 충전기 ≥ ⌈0.3 × 배정 로봇 수⌉ · 경고 · 비율은 설정으로 오버라이드**) · `route_connected` 진단 구체화(SCC · 출구 0 노드) · `links_unique` · `link_speed_positive` · `links_not_crossing` · `port_reachable` 사유 · `rf_port_has_protocol` · `instruction_targets_resolve`. 각 항목 = 실패 픽스처 테스트 하나 + 시드 통과 확인 | **Done (#209)** — 아래 §S1 실물 |
| S2 | **기하** — 적재 풋프린트 계산(운반물 치수 + 슬롯 → 안 되면 칸) · `link_fits_two_robots` · `parallel_links_spaced` · 회전 반경 칸(로봇 모델 0076) + `turning_radius_fits` · 링크 폭 = **배경 벽 선분에서 자동 계산이 기본, 링크 카드 「폭」 칸은 덮어쓰기**(Master #209 「자동으로 안 해주면 입력하는 사용자는 없다」) · 둘 다 없으면 `skipped`(「폭을 알 수 없음」) + `two_way_link_wide`. 예외 허용은 S0 의 waiver 로 | **Done (#209)** — 아래 §S2 실물 · 적재 풋프린트는 S3 선언 뒤 |
| S3 | **선언 · 운영 토폴로지** — 솔루션이 다루는 운반물 선언(TASK-162 선언 축과 같은 꼴) + `payload_handling_covered` · 적재 풋프린트를 S2 봉투에 · `service_point` 편집기 왕복 손실 수리 + `wait_nodes_enough` · B9 `links_avoid_walls` · B74 관제 툴바 검색을 얹었다 | **Done (#210)** — 아래 §S3 실물 |
| S4 | **배터리 대략 모델** — 로봇 모델 가동 · 충전 시간 · `SwapStation` 예비 수 → `battery_swap_enough`(경고 · 공식 = Master #211 A 안) | **Done (#211)** — 아래 §S4 실물 |
| S5 | **시뮬 결선** — `replay` · `benchmark` · `contract` 실검사 · `evasion_space` · `push_chain_finite` | MS-006 · TASK-134 트리거 대기 |

## S0 실물 (#209)

- **서버** — 0075(`promotion_gates.checks` JSONB · bool 다섯 + `layout_integrity_detail` 은퇴 · 옛 행은 목록으로, 시뮬 셋은 `skipped` · `solutions.gate_waivers` · `solution_rows` 뷰 재정의) · `entities/gate_catalog.rs`(`CATALOG` 여섯 · `CheckResult` · `CheckStatus` 넷 · `passes` · `apply_waivers` · 단위 테스트 4) · `promotion_gates.rs`(`checks` 목록 · `CreateGate.checks: [{key, status, detail}]` — 모르는 key 422 · `GET /promotion-gate-catalog`) · `solutions::promote` → `layout_checks` 헬퍼(`route_connected` · `background_assembles` — 오버레이 없음/구조 실패는 실패, 그래프가 끊기면 조립은 `skipped`) + `pins_resolve` + 시뮬 셋 `skipped`(사유 「MS-006」) → `apply_waivers` · `PUT/DELETE /solutions/{id}/gate-waivers/{key}`(관리자 · 사유 필수 · 라이브 409 · 감사 `solution.gate.waive/unwaive`).
- **클라** — `PromotionGatePanel` 이 카탈로그로 판정 전 행을 세우고 기록이 오면 목록으로 그린다(그룹 다섯 머리 · 통과/실패/미실행(모래시계 회색)/예외(자물쇠) · 실패 사유 · 예외 사유 둘 다) · 실패 행의 「예외 허용」(사유 폼 → PUT) · 「예외 해제」 · 예외 뒤 강제 경로를 닫고 보통 실행으로 · **승격 성공 뒤 행이 「검증 진행 중…」에 머물던 기존 결함 수정** · `GATE_CHECKS` 은퇴 → `GATE_GROUPS` · 로케일 3벌.
- **검증** — 서버 314(+4 단위) · clippy `-D warnings` 0 · fmt 0 · tsc/eslint 0 · vitest 338 · **e2e 전체 107 통과 / 1 skip** + `solutions.spec` 신설 「게이트 실패 → 항목 예외 → 승격」 통과(7/7). 시드는 `force` 없이 그대로 승격된다.
- **곁가지** — `tests/versions.rs` 의 문 안 `withdraw` fn 이 `items_after_statements` 라 CI `-D warnings` 에 빨간불이었다(#208 미검증 커밋) → 모듈 수준으로 올림.

## S1 실물 (#209)

- **평가 모듈** `entities/gate_checks.rs`(신설) — 보강 오버레이 · 배정 · 충전기 수 · 비율 · 작업양식 골격을 `Inputs` 로 받아 순수 함수로 판정한다.
  오버레이가 없거나 구조 검증에 떨어지면 레이아웃을 읽는 항목 전부 `skipped`(사유 = 「오버레이가 먼저 구조 검증을 통과해야 합니다」).
  항목 아홉 = `robots_assigned`(배정 0대) · `robots_fit_nodes`(로봇 수 > 켜진 노드 수) · `chargers_enough`(경고 · 충전기 ≥ ⌈비율 × 로봇⌉ ·
  충전기 = `Charger` 종류 개체 배치 + 그 타입의 범용 배치 · 켜진 것만) · `links_unique`(같은 from→to 둘 · 역방향은 별개 차선) ·
  `link_speed_positive`(`speed_limit` 0 · 미지정은 통과) · `links_not_crossing`(경고 · 엄밀 교차 · T 접합 · 공선 겹침 — 노드를 공유하면 겹침만) ·
  `port_reachable`(접점 노드가 꺼져 있거나 들어오는 링크 0 · 노드 하나뿐이면 자기 자신) · `rf_port_has_protocol`(통신 ID 있고 규약 없음 —
  역방향 「규약 RF 인데 ID 없음」은 조립이 잡는다) · `instruction_targets_resolve`(선언 작업양식의 리터럴 `target` 이 노드 id · 포트 id · 포트 별칭
  중 하나 · `{자리}` 는 제외). 단위 테스트 10(실패 픽스처 항목마다).
- **`route_connected` 진단** — `overlays::route_graph_defect` 를 Kosaraju SCC 로 바꿨다. 본체 = 가장 큰 강연결 성분, 밖의 노드를 **고립 · 출구 없음 ·
  진입 없음 · 본체와 오가지 못함** 넷으로 갈라 이름을 적는다(옛 `ids[0]` 기준 편향 소멸).
- **비율 설정** — `solution_settings` 키 `gate.charger_ratio`(0..=1 · 0076 시드 `0.3` · 행이 없으면 코드 기본 0.3) · 설정 화면 「승격 게이트」 절
  (백분율 칸 + 계약 키 + 페이지 안내 s5).
- **결선** — `solutions::evaluate_gate`(레이아웃 쌍 + 핀 + S1 아홉 + 시뮬 셋 → 카탈로그 순 → waiver) · `charger_count`(`equipment_rows` 종류 조회) ·
  `declared_skeletons`(선언 양식 머리 본문). 카탈로그 15 항목(구성 3 · 경로 그래프 5 · 포트 지시서 4 · 시뮬 3). openapi · `generated.ts` 는 변화 없음(항목은 데이터).
- **테스트 픽스처** — `common::seed_roster`(모델 + 개체 한 대) · `common::promotable_overlay`(존 + 노드 하나). 승격하는 스위트 전부(lifecycle · protocols ·
  reference_sheet · e2e) 가 배정을 든다 — 이것이 S1 의 뜻이다(로봇 0대 승격이 픽스처에서도 사라졌다). 신설 통합 테스트 「빈 배정 → 실패 · 2대/1노드 →
  실패 · 1대/충전기 0 → 경고로 승격」. `client/e2e/solutions.spec` 두 흐름도 시드 데모 로봇 한 대를 배정하고 노드 하나를 둔다.
- **검증** — 서버 334(+20) · clippy `-D warnings` 0 · fmt 0 · tsc/eslint 0 · vitest 338 · e2e 전체 통과(§검증 표) · **데모 시드 재승격 실측**(라이브 시드를
  강제 삭제 후 재시드 → 15 항목 중 12 `passed` · 시뮬 셋 `skipped` · 실패 0).

## S2 실물 (#209)

- **평가 모듈** `entities/gate_geometry.rs`(신설) — 배정 모델의 봉투(`width_mm` × `depth_mm` → m) · 구동방식 · 회전 반경과, 핀한 배경의 **구조(벽) 선분**을 받아 넷을 판정한다.
  치수 없는 모델뿐이면 셋은 `skipped`(「폭 · 깊이 치수가 없습니다」). 단위 테스트 5.
  - `link_fits_two_robots` — 링크 길이 ≥ 2 × 외접 반지름(√(w²+d²)/2 · 제자리 회전이 쓸고 가는 원) · 가장 큰 모델 기준 · 짧은 링크를 길이와 함께 나열.
  - `parallel_links_spaced` — 노드를 공유하지 않고 15° 안으로 나란하며 투영이 겹치는 링크 쌍의 수직 간격 < 가장 넓은 폭 → 실패.
  - `two_way_link_wide` — 역링크 쌍마다 폭 = 링크 카드 `width`(m) → 없으면 **배경 벽에서 자동**(링크 양옆에서 가장 가까운 벽 · 투영이 겹치는 벽만 · 선을 가로지르는 벽은 옆벽이 아님) → 둘 다 없으면 쌍을 「알 수 없음」으로 세어 `skipped`. 필요 폭 = 2 × 가장 넓은 폭.
  - `turning_radius_fits` — 구동방식 미입력 모델이 있으면 `skipped`(이름) · 조향식인데 반경이 없으면 `skipped`(이름) · 제자리 회전 구동만이면 통과 · 조향식은 꺾임 θ(5° 미만 무시 · 되돌아가기 제외)마다 `R·tan(θ/2)` 가 앞뒤 링크 중 짧은 쪽보다 크면 실패.
- **재료 신설** — 로봇 모델 `turning_radius_mm`(0077 · 양수 · `robot_model_rows` 재정의 — `m.*` 는 생성 시점에 펼쳐진다) · 폼은 구동방식이 조향식일 때만 칸이 선다(규칙 24) · 상세 행도 같다. 링크 카드 「폭」(m · 비우면 「배경에서 자동」 placeholder · `validate_links` 음수 거부).
- **결선** — `map_versions::load_source`(`get_source` 의 본문을 재사용 함수로) + `structure_segments`(Structure 층 선분을 CRS 로 m 변환 · 원본을 못 읽으면 `Ok(None)` = 벽 미상 → 승격을 500 으로 죽이지 않는다) · `solutions::assigned_envelopes`(로스터 모델 조회) · `field_checks` 가 S1 뒤에 S2 를 잇는다. 카탈로그 19 항목. openapi · `generated.ts` 재생성(모델 칸).
- **적재 풋프린트는 넣지 않았다** — 어느 운반물을 이 솔루션이 나르는지의 선언이 없어(S3) 슬롯 × 운반물 치수를 계산할 근거가 없다. 지금 봉투는 로봇 단독이고, S3 선언이 서면 같은 자리에 더한다(모듈 머리 주석에 명시).
- **검증** — 서버 339(+5) · clippy `-D warnings` 0 · fmt 0 · tsc/eslint 0 · vitest 338 · e2e(§검증 표) · **데모 시드 재승격 실측** — 시드 모델에 치수(600 × 900) · 차동 구동을 주고 재시드 → 링크 길이 · 나란한 간격 · 회전 반경 통과, 양방향 폭은 역링크 3쌍의 양옆에 벽이 없어 「미실행」(데모 배경은 외곽 벽뿐 — 카드 「폭」이 답).

## S3 실물 (#210)

- **선언** — `solutions.payload_ids`(0078 · JSONB id 배열 · 0073 과 같은 꼴). 운반물은 버전이 없어 **핀이 없다** — 라이브도 선언을 그대로 읽는다. `payload_rows.solution_count` 가 선언된 타입의 삭제를 409 로 막는다(로봇 모델 ↔ 로스터와 같은 가드). 구성 탭 「운반물」 행(`MasterDeclarationRow` `pins={null}` — 핀 없는 기준정보의 모양). 복사본은 선언을 가져간다.
- **`payload_handling_covered`**(구성 · 차단) — `gate_checks.rs`. 선언 운반물마다 나를 로봇: `fork_stacked` → 로스터에 `forklift` 종류 · 그 밖 → `payload_slots` 켜진 셀이 있는 모델. 선언 없음 · 적재 방식 없음 = `skipped`(사유), 선언 id 가 안 풀리면 실패. **슬롯 종류 어휘는 세우지 않았다** — 판정 재료는 이미 있는 두 축(종류 · 슬롯 유무)으로 충분했고, 기계를 하나 더 지을 이유가 없었다(escape hatch 는 waiver).
- **적재 봉투** — `gate_geometry::loaded(robots, payloads)`: 적재 자리 모델은 `max(w, cols × 운반물 폭)` × `max(d, rows × 운반물 길이)`, `forklift` 는 팔레트가 포크 앞에 실려 `depth + 길이`(폭은 `max`). 이름에 「· 「운반물」 적재」가 붙어 실패 문구가 어느 짐 때문인지 말한다. 운반물 폭이 몸 가로 · 길이가 몸 세로라는 것은 **배치가 아니라 상한**(운반물을 어느 방향으로 싣는지는 칸이 없다 — 필요해지면 슬롯 방향이 재료). 치수 없는 운반물은 봉투를 못 넓히고 로봇 단독 봉투가 남는다.
- **`wait_nodes_enough`**(경로 그래프 · 경고) — 켜진 `service_point` 노드 ∪ 켜진 `wait` 존 안의 켜진 노드 < 배정 로봇 수. `Layout` 이 `service_points` · `wait_zones` 를 함께 읽는다.
- **`service_point` 왕복 수리** — 서버 `validate_nodes` 가 bool 검증 · 클라 `OverlayNode.service_point?` + `parseNode` 복원 + 노드 카드 「정비 · 대기 지점」 스위치(여럿이면 batch · 켜짐만 값을 둔다). 데모 월드 IR 은 충전 도크 셋에 플래그(플릿 · 콘솔 한 파일 두 소비자).
- **`links_avoid_walls`**(기하 · 차단 — B9) — 링크 선분 × `structure_segments` 엄밀 교차(노드에 닿는 벽은 아님). 배경을 못 읽으면 `skipped` · 구조 층이 없으면 통과. 문은 waiver 로.
- **관제 툴바 검색**(B74 · 디자인 ⓐ) — `FleetMap` 돋보기 → 표시 옵션과 같은 자리 · 같은 폭(238) 팝오버 · 이름/id 로 로봇 · 설비 · 노드 · 영역 · 빈 입력은 전체 · 고르면 `MapViewApi.centerOn` + 선택(로봇 팝업 / 객체 팝업 — 시안의 「강조 링만」 대신 구현이 이미 든 다섯 객체 팝업 관용구를 따랐다 · #198 방침) · 팝오버 닫힘. 계약 요청 없음. `icons.ts` 에 `Search`(icon-map `search` = `SearchOutlined`).
- **검증** — 단위 +4(handling · wait · loaded · walls) · 통합 신설 「선언 → 포크 로봇 없음 실패 → 삭제 409 → forklift + service_point 로 통과 · 왕복」 · 로케일 3벌(검사 3 · 통과 문구 3 · 「운반물」 · 「정비 · 대기 지점」 · 검색 6) · e2e 시드가 운반물(`standard_single` · 1200 × 1000)과 모델 슬롯 1 을 들고 솔루션이 선언한다 → 데모 재승격 실측(세션 로그 #210).

## S4 실물 (#211)

- **공식(Master #211 결정 · A 시간값 순환 모델)** — 로봇마다 `charge_time ÷ runtime` 만큼의 배터리가 늘 충전 중이므로 **필요 예비 = ⌈Σ 배정 수 × 충전 시간 ÷ 가동 시간⌉**. 용량 Wh · 평균 소비 W(B 안)는 현장이 잘 모르는 값이라 두 시간값으로 세웠다. `chargers_enough` 의 30% 는 그대로(#209).
- **재료 신설** — 로봇 모델 `runtime_min` · `charge_time_min`(0079 · 양수 · `robot_model_rows` 재정의) · `SwapStation` 종류 스키마(`spare_batteries` 필수 · `swap_time_min` 표시용) — 타입 스펙이 기본, 개체 `properties.spare_batteries` 가 덮어쓴다(escape hatch). 로봇 폼 「만충 가동 시간 · 충전 시간」 한 줄 + 상세 「배터리 주기」 행 · 로케일 3벌.
- **`battery_swap_enough`**(구성 · 경고) — `gate_checks.rs`. 교체장치 배치 0 = `skipped`(충전 방식) · 배정 모델에 시간값 없음 = `skipped`(모델 이름) · 예비 수 없음 = `skipped`(장치 이름 · 범용 배치 포함) · 예비 합 < 필요 = 실패(수식 그대로 문구). `AssignedModel` 이 이름 · 배정 수 · 시간값을 든다(`assigned_envelopes` 가 로스터 행을 모델별로 합산).
- **검증** — 서버 338(+3: 단위 2 · 통합 1 `promote_estimates_spare_batteries_from_the_battery_cycle` — 범용 배치 → 시간값 없음 skipped · 예비 0 → 실패(경고 · 승격은 된다) · 개체 덮어쓰기 1 → 통과) · clippy `-D warnings` 0 · fmt 0 · tsc/eslint 0 · vitest 338 · e2e = §검증 표.
- **데모 시드** — 모델에 480 / 120 분을 실었다(새 시드에만 — `ensure()` 는 있는 행을 안 고친다). 데모는 충전 방식이라 게이트 기록은 `skipped`(「교체장치 없음」)가 정직한 값이다.

## 경계

- 항목 신설은 **카탈로그 상수 + 평가 함수 하나 + 실패 픽스처 테스트 하나**로 닫는다. 스키마를 다시 열지 않는다.
- 재료가 없는 항목은 `skipped` 로 두지 `true` 로 두지 않는다 — 이 Task 의 존재 이유다.
- 포트를 보는 검사는 보강본만 읽는다(`DERIVED_PORT_KEYS` — 저장본을 읽으면 전부 통과).
- 기준정보 칸 신설(회전 반경 · 링크 폭 · 배터리 수치)은 계산으로 구할 수 없을 때만, 슬라이스마다 결정으로.

## 함정 (실사 #209)

- ~~`robot_assignments` 는 행 안의 `instances` 가 비면 422 지만 배열 자체가 `[]` 면 통과한다~~ → S1 `robots_assigned` 가 막는다(저장은 그대로 — 초안은 빈 채로 만들어진다).
- ~~`validate_links` 는 `speed_limit >= 0` 이라 0 이 통과한다~~ → 저장은 그대로 받고 S1 `link_speed_positive` 가 게이트에서 가른다(`None` = 미지정 = 통과).
- `WorldModel::validate` 는 노드 id 유일성만 보고 링크 id 는 안 본다(오버레이 층에서만 걸린다).
- ~~`service_point` 는 오버레이 계약에 없어 편집기 `parseNode` 가 복원하지 않는다 — 한 번 저장하면 사라진다~~ → S3 에서 계약 · 카드 · 검증으로 수리.
- ~~`route_graph_defect` 의 루트가 `ids[0]` 고정이라 사유가 첫 노드 기준으로 치우친다~~ → S1 에서 SCC 로 교체.
- e2e `solutions?filter[name]=` 는 LIKE 라 「(복사)」 잔재가 같이 잡힌다 — 시드 솔루션을 찾을 때 `lifecycle` 로 한 번 더 거른다(#209 S1 실측).
- e2e 시드는 `force` 없이 승격해 `promoted === true` 를 단언한다(`seed.setup.ts`) — S0 · S1 마다 시드부터 돌린다.

## 이월 · 후속

- ~~충전기 비율 기본값~~ → **#209 결정: 가동 70% 휴리스틱 → 충전기 ≥ 30% × 로봇 수(경고 · 설정 오버라이드)**. ~~링크 폭~~ → **#209 결정: 배경에서 자동 계산 기본 + 카드 칸 덮어쓰기**. ~~배터리 어림셈 공식~~ → **#211 결정: A 시간값 순환 모델**(§S4 실물).
- 회전 반경은 S2 가 세웠다(`turning_radius_mm`) — TASK-163 은 그 칸을 읽는다. 적재 풋프린트는 S3 이 `gate_geometry::loaded` 로 세웠다 — 슬롯 방향(운반물을 가로로 싣는가)은 칸이 없어 상한으로만 판정한다.
- 옆벽 판정은 근사다(벽 끝점의 수직 거리 · 투영 겹침만) — 굽은 복도나 기둥은 카드 「폭」으로 실측을 적는 것이 답이다.
