# TASK-248 — Cargo 피처 정리 (줄이기 · 이름 · 숨은 피처)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#641)** — S0 판정 표 · S1 숨은 피처 닫음 `29e8ae7d8` · S2 – S3 바이너리 14 개와 스택 · e2e 서버를 봄(§8) |
| Milestone | MS-005 Fleet(관제 · 에이전트 · 주문 발생기 서버가 대부분) |
| 담당 | Forge + Sage · 로봇 서버 피처(`reflector` · `virtual`) = Pulse 확인 |
| 착수 시점 | **TASK-244(관제 코어 파일 분리) 창과 함께** — 둘 다 동작을 바꾸지 않는 구조 정리이고, Pulse 가 멈춘 창에서 빌드 · 게이트를 여러 번 돈다. 한 창에 묶으면 빌드 · 게이트 비용이 한 번이다 |
| 연결 | `dev_environment_guide.md` §2-5 빌드 표(정본 · 이 Task 가 끝나면 함께 고친다) · TASK-244 · TASK-246(빌드 표의 출처) · `gates.py` · `deploy/run-local-stack.ps1` · ADR-041(`insecure-plaintext`) |

## 1. 지금 모양 (2026-11-16 `49047ece` · `cargo metadata --no-deps`)

패키지 58 · 피처 34(패키지 11 개에 걸침).

| 패키지 | 피처 |
|---|---|
| `probe-agent-server` | `serve` · `insecure-plaintext` |
| `probe-fleet-server` | `serve` · `insecure-plaintext` · `test-support` |
| `probe-order-sim-server` | `serve` · `insecure-plaintext` · `dev-schedule` |
| `probe-robot-sim-server` | `insecure-plaintext` |
| `probe-solution-server` | `insecure-plaintext` · `test-support` |
| `probe-robot-server` | 기본 = `reflector` · `virtual` |
| `probe-runtime` | `test-support` |
| `probe-tls` | 기본 = `issue` · 선택 = `grpc` · `insecure-plaintext` |
| `probe-fleet-interface-conduit` | `embedded-broker` |
| `probe-world` | `wasm` · `openapi` · `seeded-protocols` · **숨은 넷**(`getrandom` · `js-sys` · `wasm-bindgen` · `serde-wasm-bindgen`) |
| `probe-event` | `wasm` · **숨은 넷**(같은 넷) |

## 2. 치르는 비용 (근거)

- 피처를 빠뜨리면 조용히 다른 것이 뜬다 — `insecure-plaintext` 없이 TLS 전용으로 기동 거부(#129) · `serve` 조합의 컴파일 오류를 WSL 게이트가 늦게 잡음(#436) · `serve` 가 `--workspace` 밖이라 #148 이후 컴파일되지 않던 일(state_archive #150).
- 같은 뜻의 피처가 크레이트마다 따로 있다 — `insecure-plaintext` 6 곳(모두 `probe-tls/insecure-plaintext` 를 넘기기만 함) · `test-support` 3 곳.
- 게이트가 돌지 않는 조합은 깨져도 모른다 — `probe-tls --no-default-features --all-targets` 는 시험 둘(`handshake` · `cert_issue_cli`)이 `issue` 를 요구해 컴파일되지 않았다(#449 에 리뷰 R1 을 고치다 발견 · `[[test]] required-features` 로 고침 `2b4fe46a`). S3 의 조합 게이트가 이런 자리를 잡는다.
- 숨은 피처 8 개 — `wasm = ["wasm-bindgen", …]` 처럼 `dep:` 없이 선택 의존성을 켜서 의존성 이름이 공개 피처가 됐다. `--features getrandom` 같은 뜻 없는 조합이 열려 있다.

## 3. 범위

- **한다**: 숨은 피처 닫기(`dep:` 문법) · 같은 뜻 피처의 이름과 넘김 맞추기 · `serve` 가 지금도 필요한지(서버 크레이트의 라이브러리 몫과 바이너리 몫이 갈리는 이유) 판정 · 피처 조합마다 컴파일되는지 게이트가 보는지 확인 · 빌드 표 · 스크립트 · CI 의 피처 문자열을 함께 고침.
- **하지 않는다**: 동작 변경 · 크레이트 쪼개기 · 합치기 · 의존성 버전 올리기.

## 4. 조각

- **S0** — 피처마다 ① 켜는 곳(빌드 표 · `gates.py` · `run-local-stack.ps1` · `start-stack-*.ps1` · `.github/workflows/*` · 드릴 스크립트) ② 끄면 무엇이 빠지는지(`cfg(feature)` 자리 수) ③ 판정(유지 · 이름 바꿈 · 합침 · 닫음) 표. 산출물 = 이 문서의 표.
- **S1** — 숨은 피처 8 개 닫기(`dep:`) · wasm 빌드(`npm run gen:wasm`) 결과 바이트 대조.
- **S2** — S0 판정 적용 · 커밋마다 fmt · clippy(작업공간 · all-features · 로봇 `--no-default-features`) · 바이너리 14 개 빌드.
- **S3** — 빌드 표 · 스크립트 · CI 문자열 갱신 · 남는 조합이 게이트에 들어 있는지 확인(`cargo hack` 도입 여부도 여기서 판정).

## 5. 확인 (끝났다고 말할 조건)

- 바이너리 14 개가 빌드 표의 피처 그대로 빌드되고, 로컬 스택(`run-local-stack.ps1`) · e2e 서버(`solution-serve-test`) · 판 스택이 뜬다.
- wasm 생성물이 같은 답을 낸다(커널 일치 시험 · 바이트 비교는 쓰지 않는다: 고치지 않은 소스도 다른 작업 트리에서 만들면 바이트가 달라진다) · WSL 전체 게이트 · Windows 서버 게이트 통과.
- 빌드 표의 피처 칸 = `cargo metadata` 실측(손으로 쓴 표와 실물이 어긋나지 않는다).

## 6. S0 의 판정 (#632 · develop `bc15352b4`)

피처 33 개(`default` 넷을 빼고) = 유지 25 · 닫음 8(숨은 것) · 이름 바꿈 0 · 합침 0. 표본 대조 = 패키지 59 · 키 37 · 숨은 것 8 · 관제 `serve` 84 줄 32 파일 · 로봇 `virtual` 86 줄 · `gates.py` 와 `ci.yml` 의 줄.

### 6-1. 피처 표
cfg = 주석을 뺀 `feature = "X"` 줄 수. 「시험 N 파일」은 파일 머리 `#![cfg]` 로 통째로 빠지는 것입니다. `Cargo` 는 다른 크레이트의 `Cargo.toml` 입니다. 드릴 스크립트는 `deploy/drills/` 아래입니다.

| # | 패키지 · 피처 (정의) | 켜는 곳 | 끄면 빠지는 것 | 판정 · 까닭 |
|---|---|---|---|---|
| 1 | agent `serve` (servers/agent/Cargo.toml:70) | gates.py:48,57 · ci.yml:162,193 · solution Cargo:139(dev) · r8_redundancy.py:349,357 · r11c_rejoin.py:193 · deploy/Dockerfile.agent:36 | cfg 45(16 파일) · 선택 의존 12 · 시험 11 파일(3,304 줄) · `agent-serve` · required-features 시험 · 예제(Cargo:112-136) | **유지** · 소켓 없는 순수 모듈을 따로 빌드한다고 크레이트 머리 문서가 적음 |
| 2 | order-sim `serve` (order-sim/Cargo.toml:42) | run-local-stack.ps1:381,398 · r8:351 · ci.yml:161,188 · agent Cargo:93(dev) | cfg 3 · 선택 의존 11 · `http` · `managed` 모듈 · 시험 1 파일(176 줄) · `order-sim-serve` | **유지** · 1 · 3 과 같은 모양. 끈 채 쓰는 다른 크레이트는 없음 |
| 3 | fleet `serve` (fleet/Cargo.toml:101) | gates.py:48,58 · run-local-stack.ps1:381 · drill_common.py:173 · r8:344,355 · ci.yml:160,187 | cfg 84(32 파일) · 선택 의존 22 와 `probe-rest/axum` · 시험 25 파일(12,453 줄) · `fleet-serve` | **유지** · `fleet-openapi` 가 기본 빌드에서 계약을 뽑도록 설계(fleet/src/openapi.rs:8-10) |
| 4 | solution `insecure-plaintext` (:68) | run-local-stack.ps1:382,390 · drill_common.py:175 · r8:346 · client/playwright.config.ts:20 | 자체 cfg 0 · `probe-tls` 로 넘김 | **유지** · 서버 5 곳이 같은 이름 · 같은 넘김(ADR-041) |
| 5 | agent `insecure-plaintext` (:87) | gates.py:48 · r8:349,357 · r11c:193 · Dockerfile.agent:36 | 위와 같음 | **유지** |
| 6 | fleet `insecure-plaintext` (:129) | gates.py:48 · run-local-stack.ps1:381 · drill_common.py:173 · r8:344,355 | cfg 2(fleet/src/bin/serve.rs:3019 `not` · :3026) | **유지** |
| 7 | order-sim `insecure-plaintext` (:59) | run-local-stack.ps1:398 · r8:351 | 자체 cfg 0 | **유지** |
| 8 | robot-sim `insecure-plaintext` (:16) | run-local-stack.ps1:377,402 | 자체 cfg 0 | **유지** |
| 9 | tls `insecure-plaintext` (core/probe-tls/Cargo.toml:32) | 4-8 의 넘김 | cfg 2(material.rs:215, :225 `not`) | **유지** · 넘김의 종착점 |
| 10 | fleet `test-support` (:133) | r8:345,356 뿐 | cfg 2(fleet/src/serve.rs:741, :971 `FLEET_TEST_STALL_FILE`) | **유지** · 드릴 훅 · 출하 금지 |
| 11 | solution `test-support` (:63) | playwright.config.ts:20 · client/e2e/auth.setup.ts:44 · deploy/README.md:385 · 빌드 표 · 수동 시험 | cfg 7(app.rs:110 강제 삭제 경로 · lib.rs:54 · serve.rs:45 · 시험 2 파일) · `solution-serve-test` | **유지** · e2e 전용 · 안전 분리 |
| 12 | runtime `test-support` (core/probe-runtime/Cargo.toml:44) | robot Cargo:103(dev) | cfg 1(attachment_runtime.rs:747 `detached`) | **유지** |
| 13 | order-sim `dev-schedule` (:70) | run-local-stack.ps1:398 · r8:351 | cfg 2(bin/serve.rs:783, :803). 끄면 `ORDER_SIM_SCHEDULE` 을 이름 밝혀 거절 | **유지** · ADR-070 · 조용한 오류를 막는 거절 |
| 14 | robot `reflector` (servers/robot/Cargo.toml:83, 기본) | 기본값 · robot-sim Cargo:26 | cfg 3(factory.rs:163, :195 `not`, :1486) · 의존 1 | **유지** · 측위 전략 · Pulse 확인(§6-4) |
| 15 | robot `virtual` (:85, 기본) | 기본값 · robot-sim Cargo:26. 끄는 곳: gates.py:60 · 실기 빌드 | cfg 86(대부분 factory.rs 75) · 가상 장치 의존 12 · 시험 3 파일(2,171 줄) | **유지** · 실기는 가상 장치를 빼야 함 |
| 16 | world `wasm` (core/probe-world/Cargo.toml:17) | client/scripts/gen-wasm.ts:18 · ci.yml:328 · dev guide §3-3 | cfg 1(lib.rs:22 `mod wasm`) · 의존 4 와 `uuid/js` | **유지** · ADR-096 · 112 |
| 17 | event `wasm` (core/probe-event/Cargo.toml:17) | ci.yml:331 · dev guide §3-3 | cfg 1(lib.rs:12) · 의존 4 | **유지** · 콘솔 산출물은 없지만 WASM 커널(probe-code-cleanup §4) |
| 18 | world `openapi` (:19) | solution Cargo:100 | cfg_attr 18(protocol.rs 15 · entity.rs 3) · utoipa | **유지** |
| 19 | fleet-interface `openapi` (:23) | solution Cargo:111 · fleet Cargo:11 | cfg_attr 26(policy.rs) | **유지** · 18 과 같은 이름 · 뜻 |
| 20 | world `seeded-protocols` (:21) | handshake Cargo:17 · conduit:59 · pio-virtual:18 · robot:101 · robot-sim:42 · solution:135 (모두 dev 의존) | cfg 1(lib.rs:20 `mod seeded`) | **유지** · 시험 자료를 출하에서 뺌 |
| 21 | rest `axum` (core/probe-rest/Cargo.toml:13) | solution Cargo:94 · order-sim:31 · fleet `serve` | cfg 2(lib.rs:5, :10) | **유지** |
| 22 | tls `issue` (:35, 기본) | 기본값 · dev 의존(conduit:68 · fleet:156 · robot:109 · robot-sim:49 · vda-robot:35). 서버 일반 의존은 `default-features = false` | cfg 4 · rcgen · time · `probe-cert-issue` · 시험 2 | **유지** · 출하 서버에서 rcgen 을 뺌 |
| 23 | tls `grpc` (:39) | solution:107 · agent:43,107 · order-sim:36 · fleet:45 | cfg 2(lib.rs:32, :35) · 의존 4 | **유지** |
| 24 | conduit `embedded-broker` (conduit/Cargo.toml:48) | fleet Cargo:68,147 · conduit:64(dev, 자기 자신) | cfg 2(lib.rs:99, :101) · rumqttd | **유지** · 로봇에 브로커를 넣지 않음 |
| 25 | vda5050 `embedded-broker` (:26) | fleet Cargo:70,149 | cfg 1(lib.rs:17) · rumqttd | **유지** · 24 와 같음 |
| 26-29 | world `getrandom` `js-sys` `wasm-bindgen` `serde-wasm-bindgen` | 직접 켜는 곳 0(`wasm` 을 거쳐서만) | cfg 0 | **닫음** |
| 30-33 | event 의 같은 넷 | 0 | cfg 0 | **닫음** |

공통 사항입니다.
- `gates.py:55` 의 `clippy --all-features` 는 모든 피처를 켭니다.
- `core/probe-tests/src/dependency_licenses.rs:112` 와 `NOTICE:92` 는 `cargo metadata --all-features` 를 씁니다(피처 이름에 의존하지 않음).
- `storages/bench/run-tools/start-stack-*.ps1` 은 git 밖이고 `cargo` · `--features` 줄이 없습니다.

### 6-2. 이름을 바꾸거나 합칠 곳
적용할 것은 없습니다. 「같은 뜻」 후보를 본 결과는 이렇습니다.
- `insecure-plaintext` 6 곳(tls 와 서버 5): 이름과 넘김이 이미 같습니다. Cargo 는 패키지를 넘는 합침이 없고, 서버마다 넘김 줄이 있어야 `-p` 로 켭니다.
- `test-support` 3 곳: 뜻은 모두 「출하하지 않는 시험 · 드릴 코드」입니다. 넘김이 없고 내용이 다릅니다.

나중에 뒤집을 때의 전수(참고):
- **`serve` 를 없애거나 기본값으로 할 때**
  - `Cargo.toml`: agent · order-sim · fleet 의 `[features]` 와 `required-features`(agent :112,117,123,129,136 · fleet :169 · order-sim :75) · solution :139 · agent :93
  - 소스: §6-1 의 cfg 132 줄(시험 머리 포함)
  - 게이트 · CI: gates.py:48,57,58 · ci.yml:154-193
  - 스크립트: run-local-stack.ps1:381,398 · drill_common.py:173 · r8_redundancy.py:344,349,351,355,357 · r11c_rejoin.py:193 · Dockerfile.agent:36 · agent_autostart.sh:8 · agent_unit.sh:7 · update_hold_drill.py:59
  - 주석: fleet bin/serve.rs:48 · tests/broker_load.rs:11 · ledger_unreadable.rs:8 · order-sim bin/serve.rs:17 · agent examples/control_once.rs:7 · agent lib.rs 머리 · fleet openapi.rs:8-10
  - 문서: deploy/README.md:420,483,520,740,936 · dev_environment_guide.md:83,188-190,197,300,315-317,412
- **fleet `test-support` 이름을 바꿀 때** — fleet/Cargo.toml:133 · fleet/src/serve.rs:741,971 · r8_redundancy.py:69(주석),345,356 · dev guide:197

`serve` 판정 근거: 「protoc 때문에 기본에서 뺀다」(ci.yml:154-156)는 워크스페이스 빌드에는 더 이상 맞지 않습니다. solution · robot 이 `probe-proto` 를 늘 끌어옵니다(solution Cargo:113 · robot:54). `-p probe-fleet-server` 처럼 한 패키지만 빌드할 때는 여전히 갈립니다. 없애는 것은 S0 범위를 넘는 구조 변경이라 유지를 권합니다.

### 6-3. 게이트가 빌드하지 않는 조합
`cargo tree` 로 풀린 피처를 확인했습니다. `--workspace --all-targets` 에서는 dev 의존 때문에 agent `serve` · order-sim `serve` · world `openapi,seeded-protocols` · tls `grpc,issue` 가 저절로 켜지고, fleet 은 아무것도 켜지지 않습니다.

| 조합 | 로컬 `gates.py` | CI | 비고 |
|---|---|---|---|
| **fleet `serve`, 평문 없음(출하)** | 없음 | ci.yml:160,187 | serve.rs:3019 의 `not` 갈래 포함. 로컬에서는 `run-local-stack.ps1` 을 `-Plaintext` 없이 돌릴 때만 빌드 |
| agent · order-sim `serve` 끔 | 없음 | ci.yml:165 `cargo build --workspace`(lint 없음) | dev guide:343 의 「기능 없는 clippy」는 `-p` 로만 성립 |
| robot `virtual` 만 · `reflector` 만 | 없음 | 없음 | `--features reflector`(가상 없음)는 실기에서 필요할 수 있는 조합 |
| `probe-rest` `axum` 끔 | 없음 | 없음(solution 이 켬) | `-p probe-fleet-server` 기본 빌드에서만 |
| tls `issue` 끔 | 없음(dev 의존이 켬) | 없음(루트 멤버라 기본값) | 드릴의 `cargo build -p` 서버 빌드에서만 |
| tls `grpc` 끔 · fleet-interface `openapi` 끔 · conduit 브로커 끔 | gates.py:60(robot 트리)에서 빌드됨 | | 문제 없음 |
| wasm32 + `wasm` | **gates.py 에 없음** | ci.yml:328,331 | dev guide §3-3 의 손 명령 |
| solution `test-support` 시험 **실행** | 컴파일만(all-features) | 실행 없음(ci.yml:287 에 피처 없음) | `test_support_gate.rs:51` `enabled` · `world_packs.rs:228` `producer` 는 손으로 돌려야만 돎 |

S3 권고: `cargo hack` 없이 `gates.py` 에 두 줄이면 가장 큰 둘이 막힙니다.
- `cargo clippy -p probe-fleet-server --features serve --all-targets -- -D warnings`
- `cargo test -p probe-solution-server --features test-support --test test_support_gate --test world_packs`

wasm32 clippy 추가는 타깃 설치를 전제로 하므로 따로 판단합니다.

### 6-4. 곁에서 본 것
- 빌드 표(dev guide §2-5)의 「실기 = `--no-default-features`」는 `reflector` 측위도 함께 뺀다. 실기 모델이 `reflector` 를 고르면 `FeatureDisabled` 로 멈춘다. 실기가 무엇을 고르는지는 Pulse 에 확인한다(S2 – S3).
- `fleet-openapi` 는 `serve` 없이 빌드된다. 빌드 표의 「`serve`」는 필수가 아니다(S2 – S3 에서 고침).

## 7. S1 (#632 `29e8ae7d8`)

숨은 피처 여덟을 `dep:` 로 닫았다. 피처 키 37 → 29 · `cargo tree --features wasm` 은 두 크레이트 모두 그대로 · `.wasm` 은 크기가 같고 바이트의 차례만 다름 · 커널 일치 시험 통과 · `--features getrandom` 은 이제 거절된다.

## 8. S2 – S3 에서 할 것
- (끝 · #632) `gates.py` 에 두 줄 `clippy-fleet-shipped` · `test-solution-support`: `cargo clippy -p probe-fleet-server --features serve --all-targets -- -D warnings`(출하 조합을 로컬 게이트가 한 번도 빌드하지 않는다) · `cargo test -p probe-solution-server --features test-support --test test_support_gate --test world_packs`.
- (끝 · #632) 빌드 표를 실물에 맞춤.
- (끝 · #639 · #641) 바이너리 14 개를 빌드 표의 피처대로 빌드함(API 문서 둘은 저장소와 같음) · 로컬 스택이 뜨고 로봇 둘이 인계를 받음 · e2e 서버로 e2e 전체 332 가운데 331 통과 · 건너뜀 1 · 두 OS 전체 게이트 실패 0(`4130742da`). 판 스택은 띄우지 않았다: 빌드 명령(`drill_common.py` 의 `build`)의 바이너리와 피처가 위의 것과 같다. `order-sim-serve` · `agent-serve` · `conduit-robot` 은 빌드만 봤다.
- **실기 빌드의 `reflector`(Pulse 의 답 · #632)**: 반사판 측위는 Must 요구라 필요한 쪽이 맞다. 다만 지금 맵은 코드에 적힌 임시 표식 셋이라, 켜면 로봇이 가짜 맵으로 위치를 계산할 수 있다. 그래서 실기 칸은 맵을 읽는 코드가 생길 때 바꾸고, 그때 임시 표식을 없애 맵이 없으면 기동을 거절하게 한다. 게이트에는 `clippy-robot-reflector` 를 더했다.
