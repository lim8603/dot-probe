> TASK-262 S0 재집계(Forge #565 · develop `ef88bc37` · 분석 = 서브에이전트 Sonnet 읽기 전용 · Forge 검수 = TASK-262 §2A). 감사 원본 = `diet_audit_*.md`.

# TASK-262 S0 · 에이전트 · 플러그인 · 시뮬 · 도구 항목 다시 세기 (A 계열)

기준 = develop 머리 `ef88bc370` (2026-12-18) · 감사 = 12-12 `de5bd7fc`. 읽기 · grep · git log 만 했다(빌드 · 실행 없음). 줄 수는 `wc -l` 실측 또는 감사 값 인용(표시).

## 맨 위 결론

- 감사 항목 18개(A1 – A18) 전부 머리에 아직 있다. 12-12 뒤 53 커밋이 들어왔지만 감사 대상 경로를 건드린 것은 A10 의 드릴 파일(counters_drill · counters_store) 하나뿐이다. 나머지는 줄 번호만 조금 움직였거나 그대로다.
- 권고 분포: 지움 8(A2 · A3 · A5 · A6 · A11 · A12 · A15 · A16) · 합침 4(A4 · A7 · A8 · A9) · Pulse 확인 3(A13 · A14 · A10) · Master 결정 3(A1 · A17 · A18).
- 감사 문장 하나가 현재 문서와 어긋난다: 감사는 TASK-032 가 Planned 라고 썼다. `task_registry.md:81` 은 TASK-032 를 **Done**, `MS-004` 표(`MS-004_Robot_Control_Enrichment.md:83`)는 **Planned** 로 적어 둔다. 어느 쪽이 맞는지 Master 질문 전에 정리해야 한다(아래 결정 1).
- A3 를 지우면 `reqwest` 가 작업 공간에서 유일하게 쓰던 크레이트가 사라진다(`git grep reqwest -- '*.toml'` 이 이 크레이트의 Cargo.toml 하나뿐). 의존성 트리와 빌드 시간까지 줄어든다.
- A10 은 오늘(#566) 성격이 바뀌었다: D3 가 「S10 이전 옛 빌드」가 아니라 「출시된 가장 오래된 빌드(체인 신원을 가진 첫 빌드)」를 띄운다. 감사의 「출시 전 호환 장면」 논거는 약해졌다.

## 항목 표

| # | 상태 | 파일:줄 (머리 기준) | 12-12 뒤 변경 | 소비처 | 줄 수 | 권고 | 근거 |
|---|---|---|---|---|---|---|---|
| A2 | 있음 | `.cowork/tools/fleet_core_split.py` (854줄, 사용법 `:14`) | 없음 | 부르는 곳 = TASK-244 · REQ-176 · 리뷰 문서뿐. 코드 · 스킬 · 훅 · CI 0 | 854 | **지움** | TASK-244 Done · 경로가 `fleet_core.rs` 에 박힘 · git 이 기억함. 단 감사가 인용한 TASK-244 「다음 분리 때 독립 검사」(`TASK-244.md:159` 부근)가 다음 분리를 예고하면 그때까지 남김 — Forge 판단 |
| A3 | 있음 | `plugins/adapters/recording/probe-recording-influxdb/`(lib 14 · line_protocol 315 · sink 366 = src 695줄, 시험 포함) · `Cargo.toml`(워크스페이스 `:42`) · `core/probe-tests/src/plugin_inventory.rs:33` · `Cargo.lock:3251` | 없음 | 코드 소비처 0(저장소 전체 `git grep`). 문서 언급: `ports/probe-recording/src/recording.rs:141` 「Implementations: the InfluxDB line-protocol driver」· TASK-259 S3 · MS-014 `:15` | 695 + 크레이트 Cargo 21 (감사 추정 코드 ~400 · 시험 ~300 과 일치) | **지움** | Master #543(CON-004 개정)과 TASK-259 S3 가 「접기」로 정함. 포트 문서 한 줄(`recording.rs:141`)과 `plugin_inventory.rs` 한 줄 · 워크스페이스 한 줄 · lock 을 같이 고친다. `ports/probe-recording` 은 Pulse 범위(TASK-259 S3 담당 = Pulse · Forge)라 포트 개정과 충돌하지 않게 Pulse 에 한 줄 알림 |
| A4 | 있음 | `deploy/drills/r8_redundancy.py`(750) · `r10b_votes.py`(274) · `r11_replication.py`(327) · `r11b_failover.py`(413) · `r11c_rejoin.py`(494) | 없음 | 드릴 사용자 = 사람(`docker-compose.execution.yml:8` 이 r8 만 언급). 시험 없음 | 합침 ~150 (감사 인용). 확인: r10b `81-152` ↔ r11b `182-253` 72줄이 **글자까지 같다**(`diff` 0줄). 같은 이름 도우미: r10b · r11b 가 note · check · wait · secret · ota_public_key · launch · stop · log · saw · mark · build · fleet_env · start_solution 14개를 각자 가짐. r8 이 일부(note · check · secret · sql · wait · launch · fleet_env · ota_public_key · build), r11 이 note · check · sql · wait. r11c 는 이름이 겹치지 않음(다른 도우미) | **합침**(Pulse 확인: 드릴 도구 일부) | 이미 있는 관용구(`drill_preflight.py` · `robot_sim_orders.py` 를 여러 드릴이 import)를 따른다. 합친 뒤 드릴을 한 번씩 돌려야 확인되는데 드릴 창은 b322f2d3b 로 닫혔으니 지금은 돌릴 수 있다. 우선순위는 낮다(이득 150줄 · 실행 검증 비용) |
| A5 | 있음 | `deploy/purge-test-data.mjs`(136, 「one-off sweep」 머리 `:7-9`) · 같은 일을 API 로 하는 `deploy/purge-test-data-api.mjs`(232) | 없음 | `deploy/README.md:441-442` · `purge-test-data-api.mjs:4`(주석) · `client/e2e/seed-data.ts:12`(주석에 `purge-test-data*.mjs`) | 136 | **지움**(API 판 남김) | 파일 머리가 일회성이라 밝힘 · API 판이 디스크 자산까지 회수. 같이 고칠 곳: README 두 줄, api 판 주석, `seed-data.ts` 주석 한 줄. 미확인: 개발 DB 에 옛 잔여가 남았는지(감사와 동일) |
| A6 | 있음 | `servers/agent/examples/install_once.rs`(54) · `stage_once.rs`(60) · `Cargo.toml:131-142` 의 `[[example]]` 둘 · (`control_once.rs` 49 는 남김) | 없음 | 두 예제를 부르는 스크립트 · CI · README 0. `control_once` 만 `deploy/drills/agent_unit.sh:4,8` · `deploy/README.md:926-927` 이 씀. `stage_once` 라는 이름이 `tests/delivery_resume.rs:176` 에도 있으나 그 파일의 자체 함수라 무관. TASK-064 문서만 언급(기록) | 114 + Cargo ~12 | **지움** | TASK-064 때 Solution 화면 전 확인 도구. `cargo clippy --all-targets`(ci.yml:152)가 예제도 컴파일하니 지운 뒤 clippy 로 소비처 0 확인 가능 |
| A7 | 있음 | 시험 속 `ManagedEntry {` 필드 채우기 8곳: `src/autostart.rs:291` · `supervise.rs:950` · `peers/book.rs:111` · `control.rs:1273` · `install.rs:1053` · `tests/lower_axis.rs:191` · `oom.rs:23` · `restart.rs:42`(운영 쪽 생성은 `install.rs:369` · `manifest.rs:431` 로 별개). 정의 = `supervise.rs:38`, `impl` = `:118` | 없음 | 시험만 | 감사 ~100 (미확인). 필드 수는 감사가 17 이라 했으나 정의에서 `pub` 칸을 세면 11 로 보인다(숫자 불일치 · 「미확인」) | **합침**(시험용 생성자 + `..`) | 이득은 작고 시험만 바뀐다. 조용한 오류 위험 없음. 낮은 우선순위 · 시험 몫이니 S3 에서 같이 |
| A8 | 있음 | `servers/order-sim/src/http.rs:124(TokenType) · 137(Claims) · 154(Denial) · 178(TokenVerifier) · 270(with_cors) · 280(preflight)` · `servers/robot-sim/src/http.rs:51 · 60 · 72 · 93 · 196 · 205` · 세 번째 사본 `servers/fleet/src/ws_auth.rs:46(TokenType)`(495줄 파일) | 없음 | 두 시뮬 서버 · 각 `http.rs` 시험(order-sim 인증 시험은 감사 인용 `:453-580`) | ~90 (감사 인용 · 파일 길이: order-sim 593 · robot-sim 832) | **합침**(자리는 Forge 가 정함) | 보안 검사기가 세 군데 복제라 한 곳이 틀어지면 조용히 어긋난다. 합침이 기능 경계(`jsonwebtoken` 이 `serve` 기능 뒤)를 지켜야 한다는 감사의 한계 그대로 |
| A9 | 있음 | `deploy/drills/door_drill.py`(539) ↔ `link_loss_drill.py`(730): 둘 다 `settle`(door `:309` · link_loss `:348`) · `move`(`:298` · `:294`) 를 각자 가짐. `robot_sim_orders.py:111` 에 `last_frame` · `:125` `last_frame_robots` 이미 공용 | 없음 | 드릴 사람 실행 + 일부 시험(`deploy/drills/tests`) | ~70 (감사 인용) | **합침**(Pulse 확인 · 드릴 창 밖) | A4 와 같은 묶음. 우선순위 낮음 |
| A10 | **바뀜** | `deploy/drills/counters_drill.py`: 머리 설명 `:12`(`--run versions D3 the oldest build released on the same data folder, then this one again`) · `:23` · `:42-43` · `run_versions` `:609-632` · `--old-server` 인자 `:884` · `:908-909`. `deploy/drills/counters_store.py`: `read()` `:143-162` 의 `shape` 칸 유무 분기(`:160`) · 신원 없는 행 봐주기 `chain_problems` (`:176` 부근, `if body.chain_id and identity and ...`) | `387a2179e`(D3 가 「체인 신원을 가진 첫 출시 빌드」를 띄움 · 옛 빌드가 부품 교체를 하고 양쪽 빌드를 걸쳐 센다) · `76deb29ae`(D3 판정 시험 보강) · `c1304f44b`(D11 · 12-12 같은 날 이후) | 드릴 + `tests/test_counters_drill.py` + `deploy/robot-sim/counters-drill.toml`. 로봇 저장소 쪽: `plugins/adapters/maintenance/probe-maintenance-sqlite/src/lib.rs:52`(`SCHEMA_VERSION = 8`) · `:139-143`(`command.shape` 칸) · `:223` `add_command_shape` · `:679-692`(스키마 4 → 5 올리기 · `ALTER TABLE command ADD COLUMN shape`) · 시험 `tests.rs:719` | counters_drill 939 · counters_store 265. 지울 몫: `shape` 분기 3줄 + 옛 신원 봐주기 몇 줄(~10) + (D3 를 걷으면) `run_versions`~25 · `--old-server` ~5 · 시험. 감사의 ~35 와 같은 규모 | **Pulse 확인(결정)** | 오늘 바뀐 D3 는 「출시 전 호환 장면」이 아니라 「출시된 가장 오래된 빌드와 같이 쓰기」다. 첫 출시가 이 빌드로 정해지면 그 뒤 업그레이드 경로는 호환 경로가 아니라 **출시 뒤** 필수 장면이다(남김). 반대로 sqlite 업그레이드 단계(`add_command_shape` 등)는 Pulse 몫인 출시 전 호환 단계다 — Pulse 가 걷으면 `counters_store.py` 의 `shape` 분기와 신원 없는 행 봐주기만 같이 걷는다. D3 자체의 지움 여부는 「첫 출시 빌드가 무엇인가(S21 판)」 로 갈린다 |
| A11 | 있음 | `servers/agent/src/enrollment.rs:37-40`(`token_sha256` 의 `#[serde(default)]` + 「Empty in a file written before tokens」 주석) · `:177`(`Some(h) if h.token_sha256.is_empty() => false`) · 시험 `:334-353`(`an_owner_from_before_tokens_is_handed_one_by_enrolling_again`) · 정의 위 `proven_by` `:44-46`(이 줄은 남김) | 없음 | 호스트 안 파일 `enrollment.json`(`:21`). 운영 쓰는 곳은 `check` `:150` · `enroll` `:169` · `load` `:90-110`. 파일을 직접 만드는 스크립트 · 배포 설정 0(`git grep enrollment.json` = 문서 2 + 같은 파일) | ~4 코드 + ~21 시험 (시험 `:334-353` = 20줄) | **지움**(보안 항목 · 아래 거절 내용 참고) | 아래 별도 절 |
| A12 | 있음 | `servers/agent/src/health.rs:83-101`(`ManagedStatus` `:85` · `HealthFrame` `:96`) | 없음 | 정의뿐. `git grep -w ManagedStatus HealthFrame` = health.rs 의 정의 세 줄. 문서 언급 0 | ~19 | **지움** | 소비처 0. 지우면 `health.rs:15` 의 `use crate::supervise::SoftwareState;`(`:91` 에서만 쓰임)와 `HostIndicators` 쪽 사용 여부를 clippy 로 봐서 import 도 같이 정리 |
| A13 | 있음 | `plugins/strategies/localizations/probe-localization-reflector/src/fusion.rs:141(source_count) · 147(active_index) · 153(active_name) · 159(diagnostics) · 182(set_policy)` · `reflector.rs:78(last_result)` · `reflector_types.rs:100(within_radius)` | 없음 | 모두 시험만(운영 호출 0). 다만 `active_name` 은 `fusion.rs` 시험이 **10곳 이상** 쓴다(`:447 · 472 · 494 · 521 · 524 · 578 · 580 · 584 · 613 · 646 · 679…`), `active_index` 3 · `set_policy` 2 · `source_count` 1 · `diagnostics` 1 · `last_result` 1 · `within_radius` 1. `SourceDiagnostic` 타입도 `diagnostics` 만 쓴다 | ~30 (감사 인용) | **Pulse 확인** → 없으면 `#[cfg(test)]` 로 내리기 | 지울 수 없고 내리기만 된다: 시험이 `active_name` 으로 퓨전 상태를 확인하고 있어 지우면 시험이 눈을 잃는다. 이득은 공개 API 표면 축소뿐이라 우선순위 낮음 |
| A14 | 있음 | `deploy/rt-target/setup-4-docker.sh`(44줄) | 없음 | 부르는 곳 0(`git grep setup-4` = 스크립트 자신뿐). `deploy/rt-target/README.md` 의 순서 표에도 `rt_target_pc_guide.md` 에도 없음(`rt_target_pc_guide.md:540,561` 은 「Docker(WSL2) 비교」 · 「Execution tier」 언급으로 이 스크립트가 아님). 다른 단계 파일은 setup-1 · 2 · 3 · 5 가 있고 4 만 표 밖 | 44 | **Pulse 확인** | RT PC 게이트가 DB 를 Docker 로 띄우는지는 코드로 알 수 없다(헤더 「Docker for the data tier the test suites use」). 쓰면 표에 올리고, 아니면 지운다 |
| A15 | 있음 | `deploy/README.md:307`(`FLEET_PERSIST_PATH` 행 「Retired」) · `:670`(`REWIND_WINDOW_MIN` retired) · `deploy/.env.example:67`(`FLEET_PERSIST_PATH` 주석). 코드 쪽: `servers/fleet/src/bin/serve.rs:154-180`(두 변수 거절) · `:2483`(`reject_retired_persist_path`) · `:2782`(시험) | 없음 | 관제 기동 | 문서 ~5 · 코드 ~25 · 시험 ~10(관제 몫) | **지움**(관제 감사 몫과 함께 S2) | 출시 전 호환 경로(배포된 곳 없음). 단 `FLEET_PERSIST_PATH` 거절은 「옛 설정을 켠 운영자가 SQLite 에서 오더가 복원된다고 믿는 것」을 막는 시끄러운 거절이라 지우면 같은 변수가 조용히 무시된다. 출시 전 배포가 없어 위험은 0 에 가깝지만 Master 기준 「조용한 오류를 막는 처리는 남긴다」와 닿는 한 줄이라 보고에 밝힌다 |
| A16 | 있음 | ① `servers/robot-sim/Cargo.toml:42`(`rumqttd`, `[dev-dependencies]`) ② `plugins/adapters/eventstream/probe-event-stream-redis/Cargo.toml:15`(`tracing`; **경로가 감사와 다름** — 감사는 `event-stream/` 로 썼으나 실제 디렉터리는 `eventstream/`) ③ `plugins/adapters/interfaces/probe-fleet-interface-stub/Cargo.toml:13`(`serde`; 소스는 `serde_json` 만 씀) | 없음 | ① `git grep -w rumqttd -- servers/robot-sim` = Cargo.toml 한 줄뿐 ② `src` 에 `tracing` 0 ③ `src` 에 `Serialize`/`Deserialize`/`serde::` 0 | 3줄 | **지움** | 기능 통합(feature unification)으로 둔 줄일 수 있다 — ① 은 dev-dep 이라 같은 작업 공간의 `probe-fleet-interface-conduit` 가 `embedded-broker` 기능으로 같은 `rumqttd` 를 끌어올 수 있다. 줄을 지운 뒤 `cargo check --workspace --all-targets` 로 확인(감사의 미확인 그대로, 여기서도 실행하지 않았음) |

## A11 상세 — 지웠을 때 어떤 등록 파일이 거절되는가

(보안 항목이라 별도로 적는다. 코드 근거 = `servers/agent/src/enrollment.rs`.)

현재 동작:
- 등록 파일 `enrollment.json` 은 `{server_id, server_name, token_sha256}`(`Held` `:32-41`, `Owner` 가 `flatten`).
- `token_sha256` 은 `#[serde(default)]` 라 칸이 **없는** 파일도 읽힌다(빈 문자열). 그런 「토큰 이전 파일」이면:
  - `check`(`:150`) → `proven_by` 가 빈 칸이면 늘 거짓(`:45`) → 어떤 명령도 거절(소유자를 알려 줌).
  - `enroll`(`:169`)에서 같은 `server_id` 가 토큰 없이 다시 오면 `:177` 이 `keeps=false` 로 새 토큰을 **증명 없이** 준다. `server_id` 는 탐색 응답에 보이므로 아는 누구나 소유자가 된다(감사 설명 그대로).

지우면(`serde(default)` 와 `:177` 줄 제거):
- 거절되는 파일 = `token_sha256` 칸이 아예 없는 `enrollment.json`, 즉 72f3e4555(2026-09-27)보다 **이전에 쓴** 파일. 읽기 실패 → `Enrollment::unreadable`(`:113-127`)이 되어 소유자 `server_id = ""` · 이름 「an unreadable enrollment file」 · 빈 토큰이 되고, 로그에 `error` 가 남으며 **인수(take_over) 전까지 호스트가 명령을 받지 않는다**(`:86-87` · `:116-118` 메시지). `unreadable` 소유자의 `server_id` 가 `""` 라 어떤 실제 서버의 `enroll`(take_over 없음)도 `HeldBy` 로 막힌다(`:171-174`) — `:177` 줄이 없어도 증명 없이 새 토큰을 받는 경로가 없다.
- `token_sha256` 이 **빈 문자열로 명시된** 파일은 파싱은 되지만 `proven_by` 의 `!is_empty()` 검사(`:45`) 때문에 같은 모양으로 거절된다 — 이 줄(`:45`)은 지우면 안 된다(빈 토큰이 모든 토큰과 비교되어 열리는 구멍을 막는 줄이 이것).
- 시험 `an_owner_from_before_tokens_is_handed_one_by_enrolling_again`(`:334-353`)은 지우고, 파일이 읽히지 않으면 인수만 된다는 기존 시험(`damaged` `:311-326`)이 같은 경로를 커버한다. 새 시험 하나(「칸이 없는 파일은 unreadable」) 추가를 권한다.
- 실제 영향: 이 호스트 파일을 쓰는 곳은 에이전트뿐이고(배포 스크립트가 `enrollment.json` 을 만들지 않음) 출시 전이라 옛 파일이 있는 호스트는 개발 PC 외에 없다. 그 PC 의 에이전트는 Solution 화면에서 한 번 인수(take over)하면 된다 = 「감지 · 표시」.
- 권고: 지움. 위험 = 낮음(거절 쪽으로만 바뀜 · 조용한 오류 없음).

## A19 — 시더 둘

감사가 미확인으로 남긴 것: `deploy/seed-protocol-port.ps1`(816줄) 과 `deploy/seed_reference.py`(565줄) 를 하나로 합쳤을 때 줄어드는 양(「도구 ?」). 합치려면 PowerShell 시더의 드릴 장면(`-CurveDrill` 등)을 사양 TOML 로 옮겨야 하는데 그 비용을 못 셈.

코드로 답할 수 있는 것:
- 둘은 같은 순서로 Solution REST 에 넣는다. PowerShell: ① 관제 설치본(`:252`) ② 로봇 모델 · 운반물 · 로봇(`:312-400`) ③ 설비(`:404-512` · 컨베이어 · 랙 · 충전기 · 문) ④ 배경 지도(`:516`) ⑤ 솔루션 · 배치 · 승격(`:531-799`). Python 도 `fleet_install`(`:307`) · `upload_release`(`:341`) · `payloads`(`:209`) · `robots`(`:234`) · `units`(`:142`) · `background`(`:104`) · `solution`(`:368`) · `promote`(`:486`) · `start`(`:498`) 로 같은 일을 한다. 둘 다 이름으로 먼저 찾아 있으면 건드리지 않는다(PowerShell `Ensure` `:236`, Python 머리 설명).
- 겹침 대략: 고유 부분은 드릴 장면 데이터(PowerShell `:241-531` 의 손으로 그린 기하 약 290줄 + `-Redraw` 와 스위치 9개 `:139-153`)와 솔루션 처리 약 270줄. 순수 REST 배관(`Api` · `Find` · `Ensure` · `LiveOwner` · 승격 대기)은 PowerShell `:206-240` · `:533-540` 합쳐 ~50줄, Python `Api` `:50-92` · `live_owner` `:470` ~50줄 정도다. 즉 **합쳐서 줄어드는 양은 배관 ~50줄뿐**이고 나머지는 한쪽에만 있는 기능이다.
- 소비자: `seed-protocol-port.ps1` 은 드릴 약 13개의 머리 설명과 `handover_drill.py:139` · `layout_rollout_drill.py:61`(`SEED = REPO / "deploy" / "seed-protocol-port.ps1"` 로 직접 실행) · `drill_preflight.py:152,170` · `run-local-stack.ps1:64` · README `:182-225` · TASK-253 · TASK-226 등이 부른다. 합치면 이 모든 스위치(`-Redraw -CurveDrill -WorkDone ...`)의 호출 규약이 바뀐다. `seed_reference.py` 의 소비자는 ADR-100 · TASK-242 · `client/album/fleetMock.ts:14,66`(주석) · `solution-seed` 바이너리 흐름.
- 이미 정한 사실: ADR-100(`:29`)은 PowerShell 시더를 「저장소에 이미 있는 것」으로 꼽고 생성기를 Rust(`solution-seed`)로 정했다. 즉 Python 시더는 「생성기 산출물을 REST 로 넣는 전용」이고 PowerShell 은 「드릴 장면 전용」으로 의도적으로 나뉘어 있다(감사 서술과 일치).

실행이 필요한 것:
- 장면 하나를 사양 TOML 로 옮기고 `solution-seed` 가 같은 행을 만드는지 비교하려면 스택 기동 + 두 시더를 같은 DB 에 돌려 행 비교(`seed_reference.py` 를 PowerShell 시더가 만든 Solution 에 돌려 「바뀐 것 없음」이 나오는지)가 필요하다. 그 결과가 있어야 「합치면 얼마가 줄고 어느 드릴이 깨지는가」가 숫자로 나온다. 코드만으로는 못 낸다.
- 권고: **지금은 남김**(Master 결정 대상 아님 · 장기 · Forge 일정). 이득 ~50줄 대비 드릴 13개의 호출 규약 변경 비용이 크다. TASK-262 에서 제외하고 필요하면 별도 후속으로 둔다.

## 결정 대상 셋 — 사실 정리 (Master 질문 자료)

### 결정 1. A1 MPPI 주행 · 통행 격자 (TASK-032)
- 있음: `plugins/strategies/navigations/probe-navigation-hierarchical-mppi/`(src 4,145줄 = astar 940 · lib 30 · mppi 1,523 · node_link 872 · smoother 780, 시험 포함) · `plugins/strategies/perceptions/probe-perception-traversal-grid/`(src 1,250줄 + Cargo 15). 합계 약 5,400줄 + Cargo 23 · 15(감사 인용 코드 3,200 · 시험 2,200 과 일치).
- 소비처: 워크스페이스 `Cargo.toml:47-48` · `core/probe-tests/src/plugin_inventory.rs:38-39` · `plugins/README.md:16`. 크레이트를 의존하는 다른 크레이트는 없다. 문서 · 주석 언급: `ports/probe-navigation/src/lib.rs:73-74` · `ports/probe-perception/src/lib.rs:73-74` · `core/probe-runtime/src/config.rs:1358`(`"mppi"` 예시) · 시험 `:1835`(`type = "mppi"`) · ADR-014 `:134-135` · ADR-019 `:93` · ADR-096 `:39`(「이미 있는 곡선 장치 = 필렛 평활 · `DriveMethod::Curve`」) · `domain_model.md:48-49,86`.
- 로봇이 조립하지 않음: `servers/robot/src/factory.rs:216-224`(`build_navigation` 은 `"stub"` 만 받고 나머지 `UnknownKind`) · `:228-237`(`build_perception` 도 `"stub"` 만). 기본 모델 `servers/robot/models/virtual_default.toml:61,64` 이 둘 다 `stub`. 감사가 인용한 시험 `factory.rs:1498` 은 이번에 확인하지 않음.
- 걸린 이월: B80(`project_state.md:181`) = 이 크레이트의 설계 결함 셋(U턴 필렛 기하 · TwirlingCost/ConstraintCost 가 제어 축 뜻을 모름), 트리거 「이 크레이트를 로봇 모델에 처음 조립할 때」.
- **예정 작업이 걸려 있다**: `MS-015_Traffic_Policy.md:21` 의 **T11**(「MPPI 내비게이터 조립(TASK-032 플러그인) · 인지 출력 입력 · `Avoiding` 전이 …」 · 담당 「전부 Pulse」). 즉 로봇이 처음 이 크레이트를 조립하는 자리가 MS-015 에 명시돼 있다. 감사에는 없던 사실.
- TASK-032 상태 문서 불일치: `task_registry.md:81` 은 **Done**, `MS-004_Robot_Control_Enrichment.md:83` 표는 **Planned**, 별도 Task 문서 파일은 없음(`tasks/` 에 032 없음). 어느 쪽을 정본으로 볼지 먼저 정해야 한다.
- 지우면 바뀌는 것: 로봇 동작은 안 바뀐다(stub 만 씀). 바뀌는 것 = ① MS-015 T11 의 전제가 무너진다(다시 작성) ② B80 트리거 문구 수정 ③ ADR-014 · 019 · 096 · domain_model 문서 표현 수정 ④ `plugin_inventory.rs` · 워크스페이스 · lock · `plugins/README.md` ⑤ `probe-world` · `serde` 의존이 이 크레이트에서만 쓰였는지는 `Cargo.toml:13,16` 로 보면 의존만 있고, 다른 크레이트가 같은 걸 쓰면 영향 없음(미확인) ⑥ git 에서 되살릴 수 있음.
- 지우지 않으면: 코드 5,400줄이 컴파일 · clippy · 시험 시간을 계속 먹고, B80 결함이 조립 시점까지 안고 간다.

### 결정 2. A17 = C23 `REJECTION_DUPLICATE_ORDER`
- 위치: `proto/order.proto:62-65`(값 2 + 「No longer sent … Kept so a refusal from an older fleet still decodes」 주석 · 감사는 `servers/order-sim/proto/` 라고 썼으나 실제로는 저장소 루트 `proto/`) · `servers/order-sim/src/bin/serve.rs:697-701`(값 2 를 `ExternalIdConflict` 로 셈) · `ports/probe-host-interface/src/lib.rs:362`(`#[serde(alias = "DuplicateOrder")]`) + 시험 `:792` · `servers/fleet/src/order.rs:118`(같은 별칭).
- 관제는 값 2 를 더 보내지 않는다: `git grep` 에서 `REJECTION_DUPLICATE_ORDER` 는 `proto/order.proto` 정의와 order-sim 한 곳뿐. 별칭 두 곳은 **원장에 저장된 옛 이름 `DuplicateOrder`** 를 읽는 용도.
- 결정 문서: ADR-034 `:13`(Amendment 2026-09-27 #225 · Master 승인) — 「proto 값 2 는 옛 관제의 거절을 읽도록 번호만 남고, 원장에 저장된 옛 이름은 별칭으로 읽힌다」. 즉 일부러 남긴 것이고, 지우면 받아들인 결정을 뒤집는다(그래서 「결정」).
- 지우면 바뀌는 것: proto 값 2 를 `reserved 2` 로 바꾸고(`order.proto`) · order-sim `serve.rs:698-700` 의 두 줄 · 관제 `order.rs:118` + `host-interface lib.rs:362` 의 `alias` 두 줄 + 시험 `:786-795` · ADR-034 개정 문장 한 줄. 이 proto 의 생성 코드는 `tonic` 빌드로 재생성되므로 클라이언트 생성물(`gen:api*`)은 닿지 않을 가능성이 크나 **확인하지 않았다**. 출시 전이라 DB 에 `DuplicateOrder` 가 저장된 곳은 개발 DB 뿐(미확인).
- 줄 수: 코드 ~6 · 시험 ~10 · proto 4.

### 결정 3. A18 InfluxDB · Grafana 컨테이너 (MS-014)
- 위치: `deploy/docker-compose.yml`(159줄) 안 `influxdb`(`:47-69`, 이미지 `influxdb:2.7.12`) · `grafana`(`:70-98` 부근, `grafana/grafana:11.3.1`, Influx 를 `depends_on :91`) · 볼륨 셋(`:155-157`) · 머리 주석 `:6-7,18-19` · `deploy/grafana/provisioning/datasources/datasources.yml`(28줄 · 데이터 소스 둘 = `Probe InfluxDB` `:6-7` · `Probe PostgreSQL` `:17-18`) · `deploy/doctor.ps1:87,92` · `deploy/.env.example:22-34`(INFLUXDB 7줄 · GRAFANA 3줄) · `deploy/README.md:9-10,16,42-43` · `deploy/rt-target/setup-1-root.sh:13`(DB 분할 설명에 「SQLite / InfluxDB」).
- 쓰는 곳: InfluxDB 에 **쓰는 코드는 없다**(A3 와 같은 사실 · `probe-recording-influxdb` 가 쓰지만 소비자 0). Grafana 는 InfluxDB 와 Postgres 를 데이터 소스로 가진다. `docker compose up -d`(README `:33`)가 서비스 이름 없이 전체를 올리므로 지금도 두 컨테이너가 같이 뜬다. `drill_preflight.py:76` 의 `compose_up(services)` 와 `client/playwright.config.ts:12` · README `:652,:1005` 는 postgres · redis 만 지명해서 올려 영향 없음.
- 결정 문서: MS-014 `:15` 가 「grafana · influxdb 컨테이너와 `probe-recording-influxdb` 거취」를 열어 둠(MS-014 상태 Planned #218 · 트리거 #290). Master #543(CON-004 개정)은 「Probe 는 시계열 DB 를 요구하지 않음」 · 로봇 기록은 dot-logger 위임으로 정함. 즉 InfluxDB 쪽은 이미 정해졌고 **Grafana 를 남길지**만 열려 있다(Postgres 를 보는 대시보드는 여전히 가능).
- 지우면 바뀌는 것: compose 에서 두 서비스 · 볼륨 셋 삭제(~80줄) · `datasources.yml` 의 Influx 항목(또는 파일 전체) · `doctor.ps1:87` 서비스 목록 · `.env.example` 줄 · README 표 2행. 개발 PC 의 기존 볼륨은 남는다(사람이 정리). Grafana 를 남기면 Postgres 소스 하나만 남기고 Influx 소스 · 의존 줄을 지운다.
- 줄 수: 설정 ~80(감사 인용) — 실측 합계 = compose Influx 23줄 + Grafana 29줄 + 볼륨 3 · datasources 28 · .env 10 · README 2 · doctor 1~2.

## 확인하지 못한 것

- 빌드 · 시험 · 스크립트를 실행하지 않았다(지시). A16 의 의존성 3줄이 정말 안 쓰이는지는 `cargo check` 로만 확정된다(특히 ① `rumqttd` dev-dep 은 기능 통합 가능성).
- A7 필드 수(감사 17 · 내가 센 `pub` 칸 11)가 어긋난다. 어느 쪽이 맞는지 `ManagedEntry` 정의 전체를 읽지 않았다.
- A1 의 `factory.rs:1498` 시험 라인과 줄 수 분류(`#[cfg(test)]` 앞뒤)는 재측정하지 않고 감사 값을 인용했다. 파일 총계(4,145 · 1,250)만 새로 셌다.
- A2 의 「TASK-244 §기록 · 다음 분리 때 독립 검사」 문구는 `TASK-244.md:159` 가 `pub(super)` 관련 줄이라는 것만 확인했고, 감사가 인용한 문장 자체는 대조하지 않았다.
- A14 는 RT PC 게이트가 Docker DB 를 쓰는지 코드로 알 수 없다(Pulse).
- A17 의 생성물(`gen:api` · proto 재생성)이 값 2 를 참조하는지는 확인하지 않았다(`git grep` 로는 `proto/order.proto` 와 order-sim 뿐이어서 가능성은 낮다).
- TASK-032 의 Done/Planned 불일치가 어느 쪽 문서의 착오인지는 판정하지 않았다.
