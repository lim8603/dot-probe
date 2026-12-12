# 코드 다이어트 감사 — `servers/solution/` (Forge · 읽기 전용)

2026-12-12 · 브랜치 `forge/task207-s22` · 범위 = `servers/solution/` 의 src · tests · bin · Cargo.toml.
범위에서 뺀 것: `robot_counters.rs` · `robot_counters/` · `tests/robot_counters*.rs` · `test_support/stand_in_fleet.rs` · `migrations/`. 지금 손보는 중인 카운터 코드다.

## 결론

- **바로 지울 수 있는 것**(Solution 안에서만 고치면 되는 것): 코드 약 **190줄**, 시험 약 **270줄**. 가장 큰 덩어리는 셋이다.
  - 옛 플릿용 호환 경로 둘: 티켓 없는 업데이트 신호, 세션 없는 플릿.
  - 쓰이지 않는 `fleet_client` 래퍼 둘.
  - 시험 준비 코드 중복.
- **다른 좌석과 함께 정해야 하는 것**: 코드 약 **150줄**. 콘솔이 부르지 않는 `environment-profile` 엔드포인트, 옛 배치 방식(legacy placement), 적재물 기한 스냅샷 이중 전송이다. 한쪽만 고치라고 권하지 않는다.
- **리뷰에서 자란 「드문 순서」 처리(종류 3)는 지울 것이 없다.** 살펴본 것은 모두 다음 셋 중 하나였다(아래 「남길 것」).
  - 조용히 틀린 값이 남는다.
  - 안전에 닿는다.
  - 되돌릴 수 없다(설치 · 라이브 고정).
  - 이미 「찾아서 보여 주기」 꼴이다.

## 항목 (줄 수 큰 순)

| # | 위치 | 무엇 · 왜 있나 | 종류 | 권고 | 절약(코드 / 시험) | 공유 계약 |
|---|---|---|---|---|---|---|
| 1 | `tests/agent_discovery.rs:27-57` · `agent_enrollment.rs:101-127` · `release_delivery.rs:56-96` · `sw_instances.rs:30-60` · `sw_update_install.rs:67-89` | `seed_release` 사본 다섯. 패키지 · 릴리즈 · 아티팩트를 넣는 같은 SQL이고 OS · 버전 · 반환값만 다르다 | 4 | 합치기 → `common::seed_release(pool, os, version) -> (release, artifact)` | 0 / ~110 | 없음 |
| 2 | `src/fleet_signal.rs:136-138, 210-226, 242-287, 316-320` · `sw_update_installer.rs:242, 223` 근처 `Owed.hold_ticket: Option` · `fleet_client.rs:905-932` `ticket: Option<Uuid>` | **티켓 없는 준비 신호**. 「티켓을 싣기 전의 플릿」(9bb1c71c5)을 위한 로봇 · 릴리즈 기준 판정, 티켓 없는 행에 티켓을 입히는 경로, `over()`. 지금 플릿은 언제나 티켓을 보낸다(`servers/fleet/src/bin/serve.rs:2086`) | 2 | 지우기. 티켓이 없으면 `invalid_argument`. `Option<Uuid>` → `Uuid` | ~40 / ~60 (`tests/fleet_signal.rs:406-462` 두 시험 + 티켓 없는 `signal()` 도우미를 `signal_for` 로) | proto의 `correlation_id` 를 필수로 읽게 된다. 플릿은 이미 지킨다. DB 열의 NULL 허용은 그대로 둔다(마이그레이션 손대지 않음) |
| 3 | `src/fleet_client.rs:848-903` | `report_software_update_installed` · `report_software_update_settled`. 호출하는 곳이 없다(저장소 전체를 찾음). 설치기는 `deliver_update_outcome` 을 직접 부른다(9c3922c1c 이후) | 1 | 지우기 | ~56 / 0 | 없음 |
| 4 | `src/entities/solutions.rs:1729-1785`(`set_profile`) · `:305-308` `SetProfile` · `:557` 라우트 | `PUT /solutions/{id}/environment-profile`. 콘솔이 부르지 않는다(TASK-180 Amendment 1 「서버 계약으로 남되 화면은 부르지 않는다」). 이 경로 말고는 생성 뒤 프로파일을 바꿀 길이 없다 | 1 | **결정 필요**(Master · Lux). 지우면 프로파일은 생성 때만 정한다 | ~65 / ~40 (`tests/lifecycle.rs:189, 214, 1194` · `solution_simulators.rs:142` · `authz_sweep.rs:229, 510`) | `generated.ts`(콘솔) · openapi |
| 5 | `src/fleet_client.rs:515-545`(`Unimplemented` 분기) · `fleet_session.rs`(「`None` = 세션 이전 플릿」) · `fleet_client.rs:493, 559, 1590, 1633` 의 `session: Option<Uuid>` | **세션 없는 플릿**(ADR-084 이전). `OpenSession` 이 없는 플릿과 세션 없이 일한다 | 2 | 지우기. `Unimplemented` 는 오류로 보고, 세션은 `Uuid` 로 | ~25 / ~20 (`tests/solution_overrides.rs:1097-1115`) | proto는 그대로. 대역 플릿의 `Sessions::Unknown`(`stand_in_fleet.rs`, 범위 밖 · 손보는 중)도 같이 지워야 하니 카운터 작업과 순서를 맞춘다 |
| 6 | `tests/fleet_signal.rs:135-153` · `sw_instances.rs:343-362` · `sw_update_install.rs:46-64` | `seed_robot` 사본 셋(카운터 시험의 사본 둘은 범위 밖) | 4 | 합치기 → `common` | 0 / ~38 | 없음 |
| 7 | `tests/*` 의 `spawn_agent` 여섯(`agent_discovery.rs:60` · `agent_enrollment.rs:46` · `fleet_rejoin.rs:167` · `host_clocks.rs:31` · `sw_update_install.rs:359` · `time_roles.rs:79`) | 에이전트 서버를 띄우는 준비 코드. 길이가 9 ~ 35줄로 서로 다르다 | 4 | 부분 합치기 | 0 / ~50 **(미확인: 본문 대조 안 함)** | 없음 |
| 8 | `src/entities/overlays.rs:669-678` · `:1023-1055`(`pose` · `offset` · 옛 `direct_comm` 제거) · `:1104-1108, 1174-1186`(옛 이름 `{placement}-{P}` 포트 입양) · 시험 `:1706-1730` 일부 | 은퇴한 필드를 「옛 편집기가 보낸다」고 보고 거절하거나 지우는 처리(bf69c793b · bb478902d · d6d0c4052) | 2 | 지우기. 입양은 **미확인**: 콘솔이 지금도 이 이름으로 물리 포트를 만드는지 확인한 뒤에 | ~30 / ~10 | 콘솔이 보내는 overlay 모양 |
| 9 | `src/entities/solutions.rs:733-746` · 호출 `:643, :903` · 본문 필드 `:218, :273` | `reject_world_pack_hash`: 「옛 클라이언트」 거절(ADR-067) | 2 | 지우기(필드는 serde 가 무시) | ~20 / ~20 (`tests/lifecycle.rs:679-700` 근처) | `generated.ts` 요청 스키마. 다시 만들 때 함께 |
| 10 | `src/fleet_client.rs:1518-1550`(+ `payload_deadline_configs`) | 적재물을 스냅샷 둘로 보낸다(기한 → 카탈로그). 「카탈로그 이전 플릿」 때문이다. 카탈로그 `PayloadConfig.max_exposure_secs` 가 같은 값을 싣는데, 플릿이 둘 다 소비한다(`servers/fleet/src/serve.rs:2754, 2761`) | 2 · 4 | **함께 정하기**: 플릿이 카탈로그에서 기한을 읽게 바꾼 뒤 `PayloadDeadlineSet` 을 은퇴 | Solution ~35 (+ 플릿 · proto) | proto · Fleet |
| 11 | `tests/assignments.rs:17-20` · `delete_contracts.rs:29-32` · `equipment_types.rs:16-19` · `map_pin.rs:18-21` · `policy_save.rs:17-20` · `type_swap.rs:18-21` | 로컬 `send`. `common::send` 와 글자 그대로 같다(다섯은 해시로, 하나는 눈으로 확인) | 4 | 지우고 `common::send` 사용 | 0 / ~24 | 없음 |
| 12 | `src/entities/capabilities.rs:67` · `fleet_client.rs:73` · 시험 `fleet_client.rs:1854-1858`, `capabilities.rs:149` | 「카탈로그 이전」의 구조형(object) 능력 항목을 검사 없이 통과시키고 플릿 전송에서 빼는 처리 | 2 | 지우기. object 는 422 | ~6 / ~8 | 콘솔이 문자열만 쓰는지는 **미확인** |
| 13 | `Cargo.toml` `[dev-dependencies]` | `tiny-skia` 는 시험 어디에서도 쓰지 않는다. `ed25519-dalek` · `hex` · `bcrypt` · `dxf` 는 일반 의존성과 기능까지 같아 중복이다 | 1 | 다섯 줄 지우기(`tokio` 의 `sync` · `probe-world` 기능 줄 · `probe-agent-server` · `tower` · `http-body-util` 은 남김) | ~6 / 0 | 없음 |
| 14 | `src/cad/mod.rs:95-100` `is_axis_aligned` · `src/seed/render.rs:39-43` `layout_svg` | 운영 코드에서 쓰지 않고 시험만 쓴다 | 1 | `is_axis_aligned` 는 지우기(시험은 `rotation_deg % 90` 을 직접 비교). `layout_svg` 는 시험이 `sheet_svg(…, Sheet::Layout, None)` 을 부르게 | ~10 / ~2 | 없음 |
| 15 | `src/agent_reporting.rs:335, 364-375`(`Unspecified` · `autostart: None` 은 어긋남 아님) · `:396-397` 주석 | 「옵션 · id 이전 에이전트」를 봐주는 처리 | 2 | 지우기(없으면 어긋남 → 다시 보냄). `RESEND_EVERY` 조절은 남긴다 | ~3 / ~4 (`tests/agent_reporting.rs:586-589`) | 에이전트 `HealthReport`(같은 Forge 소관이지만 proto) |
| 16 | `src/entities/robot_instances.rs:594-608` `restore_recorded_before` | 「복원이 컨트롤러를 지명하기 전」 감사 기록만 있던 복원을 다룬다. 오늘 WIP(21374aeca)에서 들어왔다 | 2 | **카운터 작업에 넘긴다.** 출시 전 개발 DB에만 있는 데이터다 | ~15 / ? | 카운터 작업 중 |
| 17 | `src/cad/mod.rs:76-77` · `solutions.rs:2347-2349` · `equipments.rs:333-338` | 「ADR-064 이전 발행본」 · 「열 이전 행」 · 「단위 포트 이전 행」의 serde 기본값과 `unwrap_or_default` | 2 | 그대로 둔다. 한 줄씩이고 입력 기본값 구실도 한다 | ~0 | 없음 |

## 종류별 합계 (Solution 혼자 지울 수 있는 것 / 함께 정할 것)

- **종류 1 · 죽은 코드**: 코드 ~72 · 시험 ~2. 함께 정할 것 = `environment-profile` 엔드포인트, 코드 ~65 · 시험 ~40.
- **종류 2 · 호환 경로**: 코드 ~95 · 시험 ~105.
  - #2 · #5 · #8 · #9 · #12 · #15 를 합친 값이다.
  - #5 는 대역 플릿과 함께 고쳐야 한다.
  - 함께 정할 것 = #10 적재물 이중 스냅샷 ~35. 카운터 작업에 넘길 것 = #16.
- **종류 3 · 드문 순서 처리**: 지울 것 0(아래 「남길 것」).
- **종류 4 · 중복**: 시험 ~220. 그중 ~50(#7)은 미확인.

## 남길 것 (살펴보고 남겨야 한다고 본 것)

- `fleet_witness.rs` 임대 · 재합류 판정(eb18ea342 · ea2197ed3 · b64a03b49): 이중화 쌍에서 둘 다 주 서버가 되는 일(split-brain)을 막는다. 안전과 라인 정지에 닿는다.
- 재고정 직후 덮어쓰기 막기(`solutions.rs:2931-3000` `lock_pinned_heads` · `refuse_a_resaved_protocol`): 고정한 프로토콜 내용이 라이브에서 몰래 바뀐다. 되돌릴 수 없다.
- 판정 뒤 저장된 배치가 전환을 막기(398f47d17 · `overlays.rs` 의 `FOR SHARE OF s`): 막지 않으면 꺼 둔 링크가 다시 열린다. 안전에 닿는다.
- `snapshot_order` · 오버라이드 세대(128b1acc5): 늦게 도착한 옛 스냅샷이 새 값을 덮는다. 조용히 틀린 값이다.
- `solution_stop.rs` 의 `mark_released(stop_version)`: 늦은 답이 새 정지를 「Stopped」로 만들면, 플릿이 아직 도는데 멈췄다고 보인다.
- `fleet_signal.rs` 의 권고 잠금(advisory lock)과 티켓 기준 `OutcomeOwedAgain`: 같은 업데이트를 두 번 설치하는 일을 막는다. 되돌릴 수 없다.
- 승격 게이트의 `policy_checks` · `job_templates_have_steps`: 이미 「찾아서 보여 주기」 꼴이다. 업그레이드 뒤 어휘가 바뀐 경우도 잡는다.
- 모델 오버라이드 삭제의 버전 검사(96533b1e5): 몇 줄이면 새 저장이 조용히 사라지는 일을 막는다.
- `POST …/sync-fleet` · `…/sync-simulation`: 콘솔에서 부르지 않지만, 조용한 어긋남을 바로잡는 유일한 수동 경로다. 남긴다. 다만 **콘솔에 누를 버튼이 없다는 점은 따로 알린다.**
- `install_signal` · `report_outcome`: 시험이 자기 행만 몰도록 둔 의도된 진입점이다.
- 시계 리뷰 R1 · R3 · R4 · R8(834fe1f3e): 작고 더하고 뺀 줄이 엇비슷하다. 지워도 아낄 것이 없다.
- `agent_reporting` 의 `RESEND_EVERY`: 적용에 실패하는 에이전트가 프레임마다 다시 보내게 만드는 일을 막는다.

## 미확인 · 한계

- 죽은 코드 탐지는 **이름 기준**이다. 크레이트 안에서 운영 코드의 출현 횟수를 셌다(주석 제외). 그래서 흔한 이름(`list` · `fetch` 등)과 겹치는 죽은 pub 함수는 놓쳤을 수 있다. 비공개 항목은 clippy `-D warnings` 가 잡는다고 보고 따로 보지 않았다.
- `gate_checks.rs` · `gate_geometry.rs` · `agent_discovery.rs` · `seed/*` 는 본문을 끝까지 읽지 않았다. 호환 낱말 검색과 커밋 기록으로만 훑었다.
- #7(`spawn_agent`)과 `seed_solution` · `teardown` · `seed_map` 사본(각 4 ~ 5개)은 본문이 같은지 대조하지 않았다.
- #8 입양 경로는 콘솔이 지금도 `{placement}-{P}` 이름을 만드는지 확인하지 않았다.
- #12 는 콘솔이 능력 목록에 object 를 쓰는지 확인하지 않았다.
- 빌드 · 시험은 돌리지 않았다(감사 지시). 줄 수는 모두 추정치다.
