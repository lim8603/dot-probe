# 코드 다이어트 감사 — 에이전트 · 시뮬레이터 · 플러그인 · 도구 (Forge · 읽기 전용)

2026-12-12 · 브랜치 `forge/task207-s22` · 범위 = `servers/agent/` · `servers/order-sim/` · `servers/robot-sim/` · `plugins/adapters/` · `plugins/strategies/` · `deploy/` 의 스크립트 · `.cowork/tools/` 의 파이썬 도구.
범위에서 뺀 것: `plugins/devices/`(로봇 쪽 장치 드라이버 · Pulse) · `servers/robot/` · `client/`. 그리고 `plugins/adapters/` 안의 **conduit · maintenance-sqlite** 는 Pulse 가 같은 날 이미 감사했다(`pulse/diet` · `pulse/diet-l1` · 세션 로그 2026-12-12_003). 거기서 나온 gRPC 전송 은퇴(L1 · ADR-052 Am.4)는 Master 가 정했고 Pulse 몫이라 여기서 다시 세지 않는다.

## 결론

- **바로 지울 수 있는 것**(이 범위 안에서 고치면 되는 것): Rust 코드 약 **630줄**, 시험 약 **420줄**, 스크립트 · 도구 약 **1,200줄**. 가장 큰 덩어리는 넷이다.
  - 쓰는 곳이 없는 기록 어댑터 `probe-recording-influxdb`(코드 ~400 · 시험 ~300). TASK-259 S3 와 CON-004 개정(#543)이 이미 접기로 정했다.
  - 끝난 일회성 도구 `fleet_core_split.py`(854줄 · TASK-244 Done).
  - 이중화 드릴 다섯이 서로 베낀 도우미(~150)와 order-sim · robot-sim 의 토큰 검사기 사본(~90).
  - 에이전트 시험의 `ManagedEntry` 필드별 생성 사본 여덟(~100).
- **결정 필요**: 가장 큰 것은 로봇 주행 참조 크레이트 둘(MPPI 주행 · 통행 격자), 코드 약 **3,200줄** · 시험 약 **2,200줄**이다. 로봇이 조립하지 않는다(`servers/robot/src/factory.rs:216` 가 `"stub"` 만 받는다). 하지만 MS-004 TASK-032 가 Planned 이고 이월 B80 이 걸려 있어 Master 가 정할 일이다. 나머지는 작다: 카운터 드릴 D3(옛 빌드 장면), compose 의 InfluxDB · Grafana 컨테이너, order-sim 의 `DUPLICATE_ORDER` 대응.
- **리뷰에서 자란 「드문 순서」 처리(종류 3)는 지울 것이 없다.** 살펴본 것은 모두 다음 셋 중 하나였다(아래 「남길 것」).
  - 조용히 틀린 값이나 조용한 멈춤이 남는다.
  - 보안 · 소유에 닿는다.
  - 되돌릴 수 없다(반쯤 설치된 소프트웨어).

## 항목 (줄 수 큰 순)

| # | 위치 | 무엇 · 왜 있나 | 종류 | 권고 | 절약(코드 / 시험) | 공유 계약 |
|---|---|---|---|---|---|---|
| 1 | `plugins/strategies/navigations/probe-navigation-hierarchical-mppi/`(크레이트 전체) · `plugins/strategies/perceptions/probe-perception-traversal-grid/`(크레이트 전체) | 로봇용 MPPI 국소 주행과 통행 격자. 쓰는 크레이트가 없다(통행 격자는 MPPI 만 쓴다). 로봇 조립은 `navigation` · `perception` 에 `"stub"` 만 받고 `"mppi"` 는 거절한다(`factory.rs:216-237` · 시험 `:1498`). 기본 모델도 `stub`(`servers/robot/models/virtual_default.toml:61, 64` 「mppi assembly is a follow-up」). 이월 B80 이 이 크레이트의 설계 결함 셋을 「처음 조립할 때」로 걸어 두었다 | 1 | **결정 필요**(Master · Pulse). 예정된 구현(MS-004 TASK-032 Planned)이라 죽은 코드로 단정하지 않는다. 지우면 git 기록에서 되살리고, B80 트리거는 「다시 꺼낼 때」로 바꾼다 | ~3,200 / ~2,200 (+ Cargo 38 · 워크스페이스 2 · `core/probe-tests/src/plugin_inventory.rs:38-39`) | `ports/probe-navigation` · `probe-perception` 문서 주석과 `core/probe-runtime/src/config.rs:1358, 1835` 의 `"mppi"` 예시 · ADR-014 · ADR-096 의 언급 |
| 2 | `.cowork/tools/fleet_core_split.py` | `fleet_core.rs` 분리 도구(TASK-244 S1 · S2). TASK-244 는 Done(#542)이다. 경로가 `servers/fleet/src/fleet_core.rs` 에 박혀 있다. 부르는 곳은 TASK-244 · REQ-176 · 리뷰뿐이다 | 1 | 지우기. TASK-244 §기록에 「S5 독립 검사 = 다음 분리 때」가 있으니, 다음 분리 계획이 있으면 그때까지 남긴다(Forge 판단) | 도구 ~854 / 0 | 없음 |
| 3 | `plugins/adapters/recording/probe-recording-influxdb/`(크레이트 전체) | 로봇 시계열을 InfluxDB 로 보내는 기록 어댑터. 쓰는 크레이트가 없다(저장소 전체를 찾음). CON-004 개정(#543 · 로봇 기록은 dot-logger 에 맡기고 Probe 는 시계열 DB 를 요구하지 않음)과 TASK-259 S3 「연결 전인 `probe-recording-influxdb` 접기」가 이미 정했다 | 1 | 지우기. 정한 일을 지금 하는 것이다. dot-logger 를 기다릴 이유가 없다(소비자 0) | ~400 / ~300 (+ Cargo 21 · 워크스페이스 · 인벤토리 각 1) | 없음. 포트 `ports/probe-recording` 은 Pulse 범위라 그대로 둔다 |
| 4 | `deploy/drills/r8_redundancy.py` · `r10b_votes.py` · `r11_replication.py` · `r11b_failover.py` · `r11c_rejoin.py` | 이중화 드릴 다섯이 도우미를 서로 베꼈다: `note` · `check` · `wait` · `sql` · `secret` · `ota_public_key`(셋이 글자까지 같음) · `launch` · `stop` · `log` · `saw` · `mark` · `build` · `start_solution` · `fleet_env`. r10b ↔ r11b 는 연속 166줄이 같다(r10b `81-152` = r11b `182-253`) | 4 | 공용 모듈 하나로 합치기. 이미 있는 관용구(`drill_preflight.py` · `robot_sim_orders.py` 를 여러 드릴이 import)를 따른다 | 도구 ~150 / 0 | 없음 |
| 5 | `deploy/purge-test-data.mjs` | psql 로 개발 DB 의 시험 잔여 행을 지우는 **일회성** 청소기. 파일 머리가 「강제 삭제 API 이전에 쌓인 것을 한 번 쓸어 내는 도구」라고 적고 있다. 같은 일을 API 로 하는 `purge-test-data-api.mjs` 가 있고, 그쪽이 디스크 자산까지 회수한다 | 1 · 4 | 지우기(API 판만 남김). README `:438-447` 도 함께 고친다 | 도구 ~136 / 0 | 없음 |
| 6 | `servers/agent/examples/install_once.rs` · `stage_once.rs` · `Cargo.toml:131-142` | 손으로 `Install` · `Stage` 를 한 번 부르는 예제. Solution 화면이 생기기 전(TASK-064)의 확인 도구다. 지금 부르는 절차가 없다. `control_once` 는 드릴 `agent_unit.sh` 가 쓰므로 남긴다 | 1 | 지우기 | ~126 / 0 | 없음 |
| 7 | `servers/agent/src/{autostart.rs:290, supervise.rs:949, peers/book.rs:110, control.rs:1273, install.rs:1053}` · `tests/{lower_axis.rs:191, oom.rs:22, restart.rs:41}` | 시험마다 `ManagedEntry` 를 필드 17개로 하나하나 채운다. 사본 여덟이다(전부 시험 몫) | 4 | 시험용 생성자 하나(이름 · 실행 파일만 받음)와 구조체 갱신 문법(`..`)으로 줄이기 | 0 / ~100 **(미확인: 사본마다 다른 필드를 세지 않음)** | 없음 |
| 8 | `servers/order-sim/src/http.rs:43, 120-226, 268-292` · `servers/robot-sim/src/http.rs:37, 45-136, 194-217` | JWT 검사기(`TokenType` · `Claims` · `Denial` · `TokenVerifier`)와 CORS(`with_cors` · `preflight`)를 두 시뮬레이터가 각자 가진다. 본문이 거의 같다. 관제 `servers/fleet/src/ws_auth.rs` 에 세 번째 사본이 있다 | 4 | 한 곳으로 합치기(자리는 Forge 가 정함). order-sim 의 인증 시험 9개(`http.rs:453-580`)도 함께 옮긴다 | ~90 / 0 (시험은 옮길 뿐) | 토큰 모양(Solution 이 발급). 바뀌지 않는다. 관제 사본은 관제 감사 몫 |
| 9 | `deploy/drills/door_drill.py` ↔ `link_loss_drill.py` | 프레임 읽기 · `settle` · 알람 대조 · 마무리 블록이 약 90줄 겹친다(door `89-125, 296-340` ↔ link_loss `160-235, 292-366`) | 4 | 공용 모듈(`robot_sim_orders.py` 에 이미 `last_frame` 이 있다)로 합치기 | 도구 ~70 / 0 | 없음 |
| 10 | `deploy/drills/counters_drill.py:12, 39, 503-524, 721, 745` · `counters_store.py:143-160`(옛 스키마 · `shape` 칸 유무 분기) · `:165-170`(신원 없는 행 봐주기) | 카운터 드릴 **D3 = 옛 로봇 빌드(S10 이전 · 스키마 3)를 같은 데이터 폴더로 띄우는 장면**. TASK-207 §13.10 은 「첫 출시 = S21 판 이상」으로 정했다. S10 이전 빌드가 현장에 나갈 일은 없다. D3 는 Pulse 가 목록으로 올린 maintenance-sqlite 업그레이드 단계(출시 전 호환 7)를 실물로 증명하는 장면이다 | 2 | **결정 필요**(Pulse 와 함께). sqlite 업그레이드 단계를 걷으면 D3 와 `--old-server` 도 함께 지운다. S24 드릴 창에서 옛 빌드를 만드는 일도 사라진다 | 도구 ~35 / 0 (+ S24 드릴 한 장면) | 로봇 저장소 스키마(Pulse) |
| 11 | `servers/agent/src/enrollment.rs:37-39`(`#[serde(default)]` · 주석) · `:177` · 시험 `:334-353` | **토큰 이전 소유 파일** 봐주기. 토큰 칸이 빈 소유자 파일이면, 같은 `server_id` 로 다시 등록하는 서버에게 증명 없이 새 토큰을 준다(72f3e4555 의 이행 경로). `server_id` 는 탐색 응답에 보이는 값이다. 그래서 이 경로는 「`server_id` 를 아는 누구나 소유자가 된다」는, 토큰이 막으려던 구멍을 옛 파일에 한해 남긴다. 출시 전이라 그런 파일이 있는 호스트가 없다 | 2 | 지우기. 그런 파일은 읽기 실패 → 「인수(take-over) 전까지 명령을 받지 않음」(이미 있는 `unreadable` 경로)이 된다 = 감지 · 표시 | ~4 / ~21 | 없음(호스트 안 파일) |
| 12 | `servers/agent/src/health.rs:83-101` | `ManagedStatus` · `HealthFrame`. 아무도 쓰지 않는다(정의뿐 · 2a04b7231 이후). 보고는 proto 타입을 바로 쓴다 | 1 | 지우기 | ~17 / 0 | 없음 |
| 13 | `plugins/strategies/localizations/probe-localization-reflector/src/fusion.rs:141-182`(`source_count` · `active_index` · `active_name` · `diagnostics` · `set_policy`) · `reflector.rs:78` `last_result` · `reflector_types.rs:100` `within_radius` | 운영 코드에서 부르지 않고 시험만 부른다(로봇 서버 포함 저장소 전체) | 1 | Pulse 확인(로봇 쪽 진단으로 쓸 계획이 있는지). 없으면 지우고 시험은 내부 상태를 직접 본다 | ~30 / ? | 없음 |
| 14 | `deploy/rt-target/setup-4-docker.sh` | RT PC 에 Docker 를 까는 4단계 스크립트. `rt-target/README.md` 의 순서 표(1 – 10단계)에도, `rt_target_pc_guide.md` 에도 없다. 부르는 곳 0 | 1 | **미확인** → Pulse: RT PC 게이트가 Docker DB 를 쓰면 표에 넣고, 아니면 지운다 | 도구 ~44 / 0 | 없음 |
| 15 | `deploy/README.md:307, 670` · `deploy/.env.example:68` | 은퇴한 환경 변수(`FLEET_PERSIST_PATH` · `REWIND_WINDOW_MIN`)를 설정하면 관제가 기동을 멈춘다는 안내. 옛 배포의 설정이 남았을 때를 위한 처리다. 관제 코드 쪽(`servers/fleet/src/bin/serve.rs:154-180, 2483, 2782`)은 범위 밖이다 | 2 | 관제 감사와 함께 지우기(코드 ~25 · 시험 ~10 은 관제 몫) | 문서 ~5 / 0 | 없음 |
| 16 | `servers/robot-sim/Cargo.toml:42`(`rumqttd` dev) · `probe-event-stream-redis/Cargo.toml:15`(`tracing`) · `probe-fleet-interface-stub/Cargo.toml:13`(`serde`) | 크레이트 코드 어디에서도 쓰지 않는 의존성(MPPI 의 `probe-world` · `serde` 는 #1 과 함께) | 1 | 세 줄 지우기 | ~3 / 0 | 없음 |
| 17 | `servers/order-sim/src/bin/serve.rs:697-701` · `proto/order.proto:62-65` | 「옛 관제가 같은 거절을 `DUPLICATE_ORDER` 로 부른다」며 값 2 를 `ExternalIdConflict` 로 센다. 지금 관제는 값 2 를 보내지 않는다(저장소 전체를 찾음) | 2 | **결정 필요**(작음). ADR-034 #225 개정이 「proto 번호 · 원장 별칭은 옛 관제를 읽으려고 남긴다」고 적었다. 지우면 proto 값 2 는 `reserved` 로, 관제 원장의 별칭도 함께 지운다(관제 감사) | ~2 / 0 | proto `RejectionReason` · 관제 원장 |
| 18 | `deploy/docker-compose.yml:6-7, 18-19, 47-98` · `deploy/grafana/provisioning/datasources/datasources.yml` · `deploy/doctor.ps1:87` · `.env.example` 의 INFLUXDB 줄 | InfluxDB · Grafana 컨테이너. InfluxDB 에 쓰는 곳이 없다(#3). Grafana 는 InfluxDB 와 Postgres 를 본다 | 1 | **결정 필요**: MS-014 가 「influxdb 컨테이너와 `probe-recording-influxdb` 거취」를 열어 두었다. InfluxDB 는 #3 과 함께 지우고, Grafana 를 남길지는 MS-014 관측성 결정에 따른다 | 설정 ~80 / 0 | 없음 |
| 19 | `deploy/seed-protocol-port.ps1`(816줄) ↔ `deploy/seed_reference.py`(565줄) | Solution REST 로 설치 · 모델 · 로봇 · 설비 · 솔루션 · 승격을 차례로 넣는 시더가 둘이다. PowerShell 쪽은 드릴 장면(두 칸 · `-CurveDrill` · `-ShadowDrill` 등) 전용이고, Python 쪽은 ADR-100 사양 시드 전용이다 | 4 | **결정 필요**(장기 · Forge 일정). 드릴 장면을 사양 TOML 로 옮기면 시더가 하나가 된다. 장면마다 손으로 그린 기하라 옮기는 비용이 크다 | 도구 ? **(미확인)** | 없음 |

## 종류별 합계 (이 범위 혼자 지울 수 있는 것 / 함께 정할 것)

- **종류 1 · 죽은 코드**: Rust 코드 ~545 · 시험 ~300 · 도구 ~990.
  - #3 · #6 · #12 · #16 의 Rust 와 #2 · #5 의 도구를 합친 값이다.
  - 확인이 필요한 것 = #13(~30 · Pulse) · #14(~44 · Pulse).
  - 결정 필요 = #1 코드 ~3,200 · 시험 ~2,200, #18 설정 ~80.
- **종류 2 · 호환 경로**: 코드 ~4 · 시험 ~21(#11).
  - 함께 정할 것 = #10 드릴 ~35(Pulse sqlite 업그레이드 단계와 함께) · #15 문서 ~5(관제 코드와 함께) · #17 ~2(proto · 관제 원장).
- **종류 3 · 드문 순서 처리**: 지울 것 0(아래 「남길 것」).
- **종류 4 · 중복**: 코드 ~90 · 시험 ~100 · 도구 ~220(#4 · #9). #7 은 미확인. 결정 필요 = #19.

## 남길 것 (살펴보고 남겨야 한다고 본 것)

- 이벤트 스트림의 12월 리뷰 수정 넷(fdc8cbd73 · 67c40f25f · c457dd5cb · 0548829b9 · `probe-event-stream-redis/src/lib.rs` 의 `APPEND_ONCE` 스크립트): 늦게 도착한 묶음, 뒤로 간 Redis 시계, 머리 해시가 지워진 경우를 다룬다. 저장소에는 머리 해시를 지우는 코드가 없다. 그래도 영속 없이 다시 켜진 Redis(예고 없는 전원 끊김)가 같은 모양을 만든다. 막지 않으면 다음 생산자의 프레임이 「옛 실행」으로 버려져 콘솔이 **조용히 멈춘다**. 무언정지 금지에 닿는다.
- 에이전트 소유 · 등록 판정(72f3e4555 소유 토큰 · 4c81c63ed Solution 인증서만 등록): 보안이다. 단, #11 의 토큰 이전 이행 경로는 빼낸다.
- 에이전트 기동 순서(c98de4032 · `autostart.rs:224-250`): 차례가 올 때 옵션을 다시 읽고, 이미 돌고 있는 프로그램도 준비될 때까지 기다린다. 어기면 꺼 둔 프로그램이 켜지거나, 의존하는 프로그램이 먼저 뜬다. 조용히 틀린 순서다. 몇 줄뿐이다.
- 에이전트 설치 · 되돌리기(`install.rs:449, 485, 748-830`): 반쯤 설치된 소프트웨어는 되돌릴 수 없다(파일 머리 「halfway is the worst state」).
- 에이전트 시간 역할(463425faf): 동기 확인 뒤에만 성공으로 답한다. 조용히 틀린 시계를 막는다.
- 에이전트 탐색의 「모르는 판의 질의에도 답한다」(`discovery.rs:6-14`) · 매니페스트 「모르는 스키마 판은 추측해 읽지 않는다」(`manifest.rs:77, 523`): 출시 **뒤** 원격 업데이트(OTA)를 위한 판 차이 규칙이다. 출시 전 호환 경로가 아니다.
- robot-sim 중계의 끊긴 동안 바이트 붙잡기(7fecdbdae): 시뮬레이터가 무선 끊김을 흉내 내는 충실도다(「시뮬은 흉내 내고 보고한다」).
- `probe-fleet-interface-vda5050`(코드 ~820 · 시험 ~900): 관제가 아직 잇지 않는다(크레이트 머리 「nothing in the workspace publishes these messages yet」). 그래도 VDA5050 3.0 지원은 도메인 원칙이고 MS-011 에 예정되어 있다. 예정된 구현으로 본다.
- `probe-fleet-interface-stub`: 관제 `FLEET_STUB_ROBOTS`(로컬 스택 · `r8_redundancy.py`)와 관제 시험이 쓴다. 그 안의 시험 전용 빌더(`with_completions_in_state` · `with_max_velocity`)는 의도된 시험 진입점이다.
- 오케스트레이션 전략 셋(`probe-scheduler-greedy` · `probe-router-astar` · `probe-traffic-basic`): 관제 `serve` 와 관제 시험이 쓴다.
- 기능 플래그(`serve` · `insecure-plaintext` · `dev-schedule` · `embedded-broker`): 모두 빌드 · 스크립트 · 문서에서 쓴다.
- `.cowork/tools` 의 나머지 열둘: 진입점 문서 · 스킬 · 훅 · 절차가 부른다. 주석 도구 다섯(`comment_lint` · `comment_only_diff` · `dump_comments` · `recomment` · `doc_sections`)은 TASK-190 이 끝났어도 살아 있는 스킬 `code-comments` 의 절차다. `seat.py` · `review.py` 의 하위 명령도 모두 문서에서 부른다.
- 참조가 0 인 드릴 셋(`link_switch_off_drill.py` · `run_manifest.py` · `signal_field.py`): 각자 시험이 있고 커밋 기록상 #497 · #476 · #459 에서 쓴 검증 자산이다. 지우지 말고 `deploy/README.md` 의 드릴 목록에 올린다.
- `deploy/squash_migrations.py`: 출시 전에 마이그레이션을 바탕 하나로 접는 도구다. 출시 전 정책 그 자체다.
- `Dockerfile.agent`: 호스트 복제 감지를 한 PC 에서 재현하는 검증 전용 파일이다(ADR-059).

## 미확인 · 한계

- 죽은 코드 탐지는 **이름 기준**이다. 저장소 전체(Rust · 스크립트 · 문서 · CI)에서 같은 이름의 출현을 셌고, 운영 코드(시험 · 예제 · `#[cfg(test)]` 모듈 제외)만 따로 셌다. 그래서 흔한 이름과 겹치는 죽은 pub 함수는 놓쳤을 수 있다. 비공개 항목은 clippy `-D warnings` 가 잡는다고 보고 따로 보지 않았다.
- 미사용 의존성(#16)은 크레이트 코드의 이름 출현으로만 판정했다. 기능 통합(feature unification) 때문에 둔 줄인지는 빌드로 확인하지 않았다.
- #1 의 줄 수는 `#[cfg(test)] mod tests` 앞뒤로 잘라 셌다. MPPI 를 실제로 쓸 계획(TASK-032 의 시기)은 확인하지 않았다.
- #7 은 사본마다 다른 필드 값을 세지 않았다. 생성자 하나로 몇 줄이 남는지는 추정이다.
- #8 의 공용 자리(새 크레이트 · 기존 core 크레이트의 모듈)는 정하지 않았다. order-sim 은 `jsonwebtoken` 을 `serve` 기능 뒤에 두므로, 공용 자리도 기능 경계를 맞춰야 한다.
- #5 는 개발 DB 에 옛 잔여 행이 아직 남았는지 확인하지 않았다.
- #10 은 Pulse 의 `pulse/diet-l1` 이 sqlite 업그레이드 단계 · `command.shape` 칸을 어떻게 걷는지 본문까지 대조하지 않았다(C3-3 커밋 제목만 봄).
- 드릴 · 도구의 파이썬 시험(`deploy/drills/tests` 등 약 3,200줄)은 어떤 게이트(`gates.py` · CI)도 돌리지 않는다. 손으로만 돈다. 다이어트 항목은 아니지만 관찰로 남긴다.
- `servers/agent/src/{control,supervise,install}.rs` 와 `servers/order-sim/src/lib.rs` 는 본문을 끝까지 읽지 않았다. 호환 · 드문 순서 낱말 검색과 커밋 기록(에이전트 70 · order-sim 58 · robot-sim 41 커밋)으로만 훑었다.
- 빌드 · 시험 · 도구 실행은 하지 않았다(감사 지시). 줄 수는 모두 추정치다.
