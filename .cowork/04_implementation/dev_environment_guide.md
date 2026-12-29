# 개발환경 구축 가이드 (Dev Environment Guide)

> **목표: 새 Windows 머신에서 저장소를 새로 받아, 이 문서만으로 현재 개발환경을 그대로 재현한다.** (#120 신설)
>
> 서드파티 인프라(PostgreSQL·Redis·InfluxDB·Grafana)는 **docker compose 가 유일 지원 경로**이며 이미지 태그는 패치 단위로 고정한다 — 정책 원문과 인프라 상세는 `deploy/README.md` §Dev-infra policy. 이 문서는 "머신 준비 → 클론 → 게이트 그린"까지의 **순서와 함정**을 다룬다.

---

## 0. 기준 스냅샷

2026-10-10 실측. 버전을 올릴 때는 게이트 통과 후 **단독 커밋**으로 올리고 이 표를 함께 갱신한다.

| 도구 | 기준 버전 | 고정 방식 |
|------|-----------|-----------|
| Git | 2.55+ | 부동 (최신 무방) |
| VSCode | 최신 | 부동 · 확장은 `.vscode/extensions.json` 추천 |
| Rust | **1.96.0** (stable) | **`rust-toolchain.toml`** (rustup 이 자동 설치) |
| protoc | 36.0 (winget) | 부동 — `proto/probe-proto` build.rs 가 요구 (§1-4 함정 필독) |
| Node.js | **24.x** (Windows 24.18 · WSL 24.21) | `client/package.json` `engines` `>=24` (advisory — 어기면 `npm ci` 가 `EBADENGINE` 경고만 낸다) |
| Docker Desktop | 29.7 (WSL2 엔진) | 부동 — **이미지 태그는 compose 에서 고정** |
| Playwright | 1.59.1 + chromium 번들 | `client/package-lock.json` |
| gh CLI | 2.100+ | 부동 (선택 — PR/이슈 작업 시) |
| PowerShell | 5.1 (Windows 내장) | doctor 스크립트가 5.1 호환 |
| WSL | Ubuntu 24.04 · 커널 6.18 · systemd | 리눅스 게이트 자리(§1-8 · §3-3) — 툴체인은 위와 같은 판 + wasm32 + wasm-pack 0.13.1 |

---

## 1. 설치 순서

의존 방향 순서다 — 앞 단계가 뒤 단계의 전제.

### 1-1. Git

```powershell
winget install Git.Git
```

커밋 메시지는 영문 (`coding_convention.md`). Git Bash 가 함께 설치된다 — AI 도구(Claude Code)의 셸이기도 하다.

### 1-2. VSCode + 확장

```powershell
winget install Microsoft.VisualStudioCode
```

클론 후 `probe.code-workspace` 를 열면 `.vscode/extensions.json` 의 추천 확장 설치를 VSCode 가 권한다. 핵심 4종:

| 확장 | 용도 |
|------|------|
| `rust-lang.rust-analyzer` | Rust 언어 서버 (§1-4 PROTOC 설정 필요) |
| `ms-playwright.playwright` | E2E 실행/디버그 |
| `docker.docker` | compose 스택 조작 |
| `anthropic.claude-code` | AI 협업 (이 프레임워크의 실행 도구) |

ESLint 확장은 **의도적으로 미사용** — 린트는 `npm run lint` 로만 돈다(게이트와 에디터의 판정 원천을 하나로 유지).

### 1-3. Rust (rustup)

```powershell
winget install Rustlang.Rustup
```

버전은 지정하지 않아도 된다 — 클론 후 첫 `cargo` 실행 시 루트의 `rust-toolchain.toml` 이 **1.96.0 + rustfmt + clippy** 를 자동 설치한다.

### 1-4. protoc ⚠ 함정

```powershell
winget install Google.Protobuf
```

`proto/probe-proto` 의 build.rs(tonic-build)가 protoc 을 요구한다. **이 머신 계열의 실측 함정**: winget 이 설치한 `protoc.exe` 가 **PATH 해석 경유 실행 시 응용프로그램 제어 정책에 차단**될 수 있다(os error 4551). 명시 경로 호출은 통과한다. 증상 = rust-analyzer 가 이유 없이 죽거나 `cargo build` 가 protoc 실패.

해법: `PROTOC` 환경변수(또는 rust-analyzer 설정)에 **명시 경로**를 준다. `.vscode/settings.json` 은 머신별 경로가 들어가므로 gitignore 대상 — 새 머신마다 아래를 생성한다:

```jsonc
// .vscode/settings.json (머신별 생성 — 커밋되지 않음)
{
  "rust-analyzer.cargo.extraEnv": {
    "PROTOC": "C:\\Users\\<user>\\AppData\\Local\\Microsoft\\WinGet\\Packages\\Google.Protobuf_Microsoft.Winget.Source_8wekyb3d8bbwe\\bin\\protoc.exe"
  },
  "rust-analyzer.check.extraEnv": { "PROTOC": "(위와 동일)" },
  // Fleet 서버의 serve feature 경로(serve.rs 등)를 분석 대상에 포함
  "rust-analyzer.cargo.features": ["serve"]
}
```

경로 확인: `Get-Command protoc` (PowerShell) / `which protoc` (Git Bash).

### 1-5. Node.js 24

```powershell
winget install OpenJS.NodeJS
```

클라이언트(React 19 + Vite)와 deploy 스크립트(`*.mjs`)가 사용한다.

### 1-6. Docker Desktop

```powershell
winget install Docker.DockerDesktop
```

WSL2 백엔드 필요(설치가 재부팅을 요구할 수 있다) — 엔진은 Docker Desktop 전용 배포판 `docker-desktop` 안에서 돈다(`settings-store.json` `WslEngineEnabled`). 게시 포트(5432 · 5433 · 6379 …)는 Windows 와 WSL 배포판 양쪽의 `127.0.0.1` 에서 닿는다. 배포판 안에서 `docker` 명령을 쓰려면 Settings → Resources → WSL integration 에서 그 배포판을 켠다(엔진은 하나 그대로 — 배포판에 엔진을 따로 설치하지 않는다). **라이선스 주의**: 개인 사용은 무료(Personal), 일정 규모 이상 기업 설비에서는 유료 — 회사 환경이면 Podman 등 대안 검토.

### 1-7. 브라우저

**E2E 용 별도 설치 불요** — Playwright 가 chromium 을 번들로 받는다(§2-2). 수동 확인용 브라우저는 아무거나.

### 1-8. WSL (리눅스 게이트 · 리눅스 전용 동작)

```powershell
wsl --install -d Ubuntu-24.04
```

배포판 안(일반 사용자 — root 로 운용하지 않는다. root 는 드릴처럼 권한이 필요할 때 `wsl -u root` 로만):

```bash
sudo apt-get install -y build-essential pkg-config libudev-dev protobuf-compiler python3
curl https://sh.rustup.rs -sSf | sh -s -- -y          # rust-toolchain.toml 이 1.96.0 을 가져온다
rustup target add wasm32-unknown-unknown --toolchain 1.96.0
curl https://rustwasm.github.io/wasm-pack/installer/init.sh -sSf | sh   # CI 의 wasm 잡과 같은 설치
curl -fsSL https://deb.nodesource.com/setup_24.x | sudo bash - && sudo apt-get install -y nodejs
```

`/etc/wsl.conf` 의 `[boot] systemd=true` 를 확인한다(systemd · `systemd-run` 이 리눅스 전용 동작 검증에 필요). 배포판에 Redis · Postgres 를 따로 설치하지 않는다 — 데이터 계층은 Docker 의 것 하나다(포트가 겹치면 배포판 서비스는 매 부팅 실패만 남긴다).

---

## 2. 저장소 준비

### 2-1. 클론 + Rust 빌드

```bash
git clone <repo-url> && cd dot-probe
# rust-toolchain.toml 이 1.96.0 을 자동 설치한 뒤 빌드
cargo build
```

`PROTOC` 이 필요한 첫 지점이다. 셸에서의 빌드가 4551 로 막히면 `PROTOC=<명시 경로>` 를 환경변수로 준다.

### 2-2. 클라이언트

```bash
cd client
npm ci                              # lock 파일 그대로 (npm install 아님)
npx playwright install chromium     # E2E 브라우저 번들
```

### 2-3. 인프라 기동 (compose 유일 경로)

```bash
cd deploy
cp .env.example .env                # 로컬 개발은 기본값으로 충분
docker compose up -d
docker compose ps                   # 5 서비스 (healthy) 대기
```

### 2-4. DB 준비 (1회)

```bash
# 스키마 적용 (개발 DB)
export DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution
cargo run -p probe-solution-server --bin solution-migrate

# 통합 테스트 전용 DB (없으면 통합 스위트가 개발 DB 를 오염시키지 않고 실패한다)
docker compose exec postgres psql -U probe -d probe_solution \
  -c 'CREATE DATABASE probe_solution_test OWNER probe;'
# 관제 원장 스위트용 probe_fleet_test(5433)는 빈 볼륨 첫 기동 때 초기화 스크립트(deploy/timescale/010_*)가 만든다
# WSL 리눅스 게이트(§3-3)는 따로 — Windows 와 같은 DB 를 동시에 쓰면 서로의 데이터를 지운다
docker compose exec postgres  psql -U probe -d postgres -c 'CREATE DATABASE probe_solution_wsl_test;'
docker compose exec timescale psql -U probe -d postgres -c 'CREATE DATABASE probe_fleet_wsl_test;'
```

시험 DB 이름은 `_test` 로 끝나야 한다 — 관제 원장 스위트는 다른 이름을 거부한다(개발 DB 보호). 마이그레이션은 시험이 접속할 때 스스로 적용한다.

### 2-5. 빌드 표 — 바이너리 · 피처 · 좌석 · 산출물 자리 (#439 · TASK-246 S0)

피처를 빠뜨리면 조용히 다른 것이 뜬다(`insecure-plaintext` 없이 = TLS 전용으로 기동 거부 #129 · `serve` 조합의 컴파일 오류를 WSL 게이트가 늦게 잡음 #436). **빌드 명령의 정본은 이 표다** — 스크립트(`run-local-stack.ps1` · `start-stack-*.ps1` · `gates.py`)가 이 표와 다르면 스크립트를 이 표에 맞춘다. 워크스페이스 58 패키지 · 바이너리 14 · 손으로 쓴 피처 22(2026-11-15 `cargo metadata`).

**바이너리**

| 바이너리 (패키지) | 피처 — 로컬 · 판 | 무엇에 | 빌드하는 좌석 |
|---|---|---|---|
| `solution-serve` (`probe-solution-server`) | `insecure-plaintext` (현장 = 없음 · TLS) | 로컬 스택 · 판의 Solution(8080 · 에이전트 27420 · 관제 신호 27421) | 메인 |
| `solution-serve-test` (같은 패키지) | `test-support,insecure-plaintext` | **e2e 전용** — 강제 삭제 경로가 있다(`solution-serve` 로는 e2e 셋업이 일부러 멈춘다 · §4) | Lux · 메인 |
| `solution-migrate` · `solution-seed` · `solution-sign-package` | 없음 | 스키마 · 시드 · 패키지 서명(로컬 스택이 `sign-package` 를 함께 빌드) | 메인 · `solution-sign-package` 는 Lux 도(e2e DB 에 녹화 재생 맵을 넣을 때 `seed_reference.py` 가 서명 — 키 = e2e 고정 개인키 시드 · Lux 의 `storages/` 에만 · #441) |
| `solution-openapi` · `fleet-openapi` | 없음 | `servers/<svc>/openapi.json` → `npm run gen:api[:fleet]`(§4 「openapi 재생성」) | 메인(아래 생성물 규칙) |
| `fleet-serve` (`probe-fleet-server`) | `serve,insecure-plaintext` · 판 = `--release` | 관제 | 메인 |
| `agent-serve` (`probe-agent-server`) | `serve,insecure-plaintext` | 에이전트 | 메인 |
| `order-sim-serve` (`probe-order-sim-server`) | `serve,insecure-plaintext,dev-schedule` | 판의 주문 발생기(파일 스케줄) | 메인 |
| `robot-sim-serve` (`probe-robot-sim-server`) | `insecure-plaintext` · 판 = `--release` | 판의 가상 로봇 N 대 | 메인 · Pulse |
| `robot-serve` (`probe-robot-server`) | 기본 = `reflector,virtual` · 실기 = `--no-default-features`(측위 전략도 함께 빠진다 · 반사판 맵을 현장 데이터에서 읽게 되면 `--no-default-features --features reflector` 로 바꾼다 · 이월 B14) | 로봇 서버 · RT PC | Pulse |
| `conduit-robot` (`probe-fleet-interface-conduit`) | 없음 | 이중화 드릴(`deploy/drills/r8_redundancy.py`) | 메인 |
| `probe-cert-issue` (`probe-tls`) | 기본 = `issue` | 로컬 인증서 발급 | 모두 |
| wasm `probe-world` (`wasm-pack` · `wasm32-unknown-unknown` · `--release`) | `wasm` | `client/src/wasm/probe-world/`(커밋 · ADR-096) ← `npm run gen:wasm` | 메인(아래 생성물 규칙) |

**라이브러리 피처**(바이너리를 직접 만들지 않는 것): `probe-world` `seeded-protocols`(핸드셰이크 · conduit · 가상 PIO · 로봇 · robot-sim 이 켬) · `openapi` · `wasm` · `probe-event` `wasm` · `probe-runtime` `test-support`(로봇 서버 시험) · `probe-fleet-server` `test-support` · `probe-tls` `grpc` · `issue` · conduit 과 VDA5050 의 `embedded-broker`(관제가 켬) · `probe-rest` `axum`(서버가 켬) · `probe-fleet-interface` `openapi`. 피처마다 켜는 곳과 끄면 빠지는 것 = [TASK-248.md](tasks/TASK-248.md) §6. 게이트의 피처 조합 = `gates.py` — 기본 · `--all-features` clippy 둘 · 관제 `serve`(출하 조합 · 평문 없음) clippy · 로봇 `--no-default-features` clippy 둘(`reflector` 없이 · 있이) · 관제 · 에이전트 시험 `serve,insecure-plaintext` · Solution `test-support` 의 시험 둘.

**생성물 규칙(누가 다시 만드는가)** — 서버 계약(REST · wasm 소스)을 바꾼 **메인이 같은 커밋에서** `openapi.json` · `client/src/api/generated*.ts` · `client/src/wasm/probe-world/` 를 다시 만든다. Lux 는 생성물을 고치지 않고, 계약이 필요하면 메인에 요청한다(TASK-246). 그래서 Lux 좌석이 빌드하는 Rust 는 e2e 용 `solution-serve-test` 와 e2e DB 시드용 `solution-sign-package` 둘이다(피처 없음 · 같은 패키지).

**산출물 자리(`target/`) — worktree 마다 따로 생긴다**

| 자리 | 경로 | 2026-11-15 | 지침 |
|---|---|---|---|
| 메인 | `D:\GitHub\lim8603\dot-probe\target` | 68.3 GB | 60 GB(Master #305 · #319 — 넘으면 묻지 않고 지운 뒤 알린다) |
| Pulse | `D:\GitHub\lim8603\dot-probe-pulse\target` | 48.4 GB | 60 GB(메인과 같게 · Pulse 마감 때 잰다) |
| Lux | `D:\GitHub\lim8603\dot-probe-lux\target` | 0 | 15 GB(`solution-serve-test` 하나) |
| WSL 클론 | `~/…/target` | — | 20 GB(§3-3) |

- **작업 트리(worktree)끼리 `CARGO_TARGET_DIR` 을 함께 쓰지 않는다** — 저장소 크레이트의 산출물 이름은 어느 트리에서나 같고 소스 경로도 상대 경로로 적힌다. cargo 는 파일 시각만 보고 새것인지 정하므로, **다른 트리의 소스로 만든 시험이 그대로 돌아 거짓 초록이나 거짓 빨강이 난다**(#632 에 확인). 서브에이전트에 준 트리 · 옛 커밋을 돌리는 임시 트리도 저마다 자기 `target/` 을 쓰고, 트리를 지울 때 함께 지운다. 의심되면 `cargo clean --workspace`.
- **측정 창(메인 판 · Pulse 지연 · RT 측정) 동안 Lux 는 무거운 실행(cargo · vite · tsc · eslint · vitest · e2e · 브라우저 · npm)을 하지 않는다** — `client/` 의 `.ts` · `.tsx` 편집 · 읽기 · git 브랜치 · 커밋은 된다(편집과 증분 타입 검사는 짧은 순간 부하 · 이 호스트 32 코어 · Master #439 「클라이언트 수정은 메인 흐름과 별개로」) · `.rs` 쓰기는 그대로 금지 · 창의 시작 · 끝은 메인이 「멈춤」 · 「재개」로 알린다(#439). 메인 · Pulse 의 빌드도 측정 창에는 하지 않는다.
- **측정 창에는 어느 좌석도 `.rs` 파일을 어디에도 쓰지 않는다** — 스크래치패드 초안도 편집기가 열어 rust-analyzer · cargo check 가 돌고 호스트 전체가 늦어진다(#388 에 스크래치패드 `.rs` 로 RT 초과 2). 그동안은 문서 · 설계만, 코드 초안은 측정이 끝난 뒤에 쓴다.

**Lux 의 e2e 는 판 스택과 따로 띄운다** — 판 스택이 8080 · 27420 · 27421 · 5173 · 개발 DB(`probe_solution`)를 쓰고, e2e 가 개발 DB 에 남긴 솔루션이 첫 화면을 차지한 일이 있었다(B147 ⑥).

```powershell
# Lux worktree 에서 — 포트 · DB · 저장소를 모두 판 스택과 다르게
$env:BIND_ADDR                = "127.0.0.1:8180"
$env:SOLUTION_AGENT_GRPC_ADDR = "127.0.0.1:27520"
$env:SOLUTION_FLEET_GRPC_ADDR = "127.0.0.1:27521"
$env:DATABASE_URL     = "postgresql://probe:probe@localhost:5432/probe_solution_e2e"   # 기동 때 스스로 마이그레이션
$env:OTA_STORAGE_ROOT = "storages/e2e/ota"
$env:MAP_STORAGE_ROOT = "storages/e2e/map"
# JWT_SECRET = 32 바이트 이상 아무 값 · OTA_PUBLIC_KEY = client/playwright.config.ts 머리 그대로
cargo run -p probe-solution-server --bin solution-serve-test --features test-support,insecure-plaintext
# client/ (대문자 드라이브 경로에서 — §4): vite 5273 · 프록시 → 8180
$env:E2E_VITE_PORT = "5273"
$env:VITE_API_PROXY_TARGET = "http://localhost:8180"
npm run e2e
```

`E2E_VITE_PORT` 를 주고 `VITE_API_PROXY_TARGET` 을 빠뜨리면 `playwright.config.ts` 가 시작을 거부한다(새 vite 가 판 스택의 8080 으로 프록시하는 사고 방지 · #441). vite 는 `--strictPort` 로 떠서 포트가 차 있으면 다음 포트로 옮기지 않고 바로 실패한다. **관제 주소도 판 스택과 다르다** — e2e · 사진첩의 vite 는 콘솔을 `ws://127.0.0.1:18081/ws`(아무것도 듣지 않는 자리 · `e2e/helpers.ts` `E2E_FLEET_PORT`)로 빌드하고, 시드가 먼저 대리 관제 설치 행(`e2e-stand-in-*`)을 모두 그 주소로 다시 가리킨다. 그 전에는 콘솔이 판 스택 관제 8081 에 다른 서명 키의 토큰으로 요청했다(#457 · #461). 다른 곳에서 띄워 둔 vite 를 재사용하면 그 vite 의 주소가 남으니 5273 이 비어 있는지 먼저 본다. 첫 바퀴 = 169 통과 · 1 건너뜀(살아 있는 order-sim 이 필요한 `simulation-sync.spec.ts`) · 9.1 분 · 개발 DB 변화 없음(#441 실측).

`probe_solution_e2e` 는 한 번 만든다: `docker compose exec postgres psql -U probe -d postgres -c 'CREATE DATABASE probe_solution_e2e OWNER probe;'`.

### 2-6. 로컬 스택의 로봇 링크 — 브로커 · 꾸러미 리스너 (ADR-053 · ADR-087 · TASK-202)

`deploy/run-local-stack.ps1 -Conduit` 이 관제(`Get-FleetEnv`)와 robot-sim 명단에 넣는 값이다. 현장 설정 = `deploy/README.md` §로봇용 꾸러미 리스너 · 계약 = `interface_contract.md` §3.3.1 · §4.7.

| 무엇 | 값 | 비고 |
|---|---|---|
| conduit 브로커(관제 내장) | `CONDUIT_MQTT_LISTEN=127.0.0.1:1883` | robot-sim 명단 `[fleet] brokers = ['127.0.0.1:1883']` |
| 꾸러미 리스너 | `CONDUIT_FILES_LISTEN=127.0.0.1:8443` | `CONDUIT_FILES_URL` 은 넣지 않는다 → 기본 주소 = 바인드 주소(`https://127.0.0.1:8443` · `-Plaintext` 면 `http://`) · 인계의 `url` = `<기본 주소>/files/v1/layout/<sha256>` |
| 관제 서버 인증서 | `PROBE_TLS_CERT` · `PROBE_TLS_KEY` = `deploy/certs/server.crt` / `.key` · `PROBE_TLS_CLIENT_CA` = `deploy/certs/ca.crt` | `-Plaintext` 면 셋 다 없다(평문 빌드 · 인증서 판정 없음). 서버 인증서는 `--host localhost --host 127.0.0.1` 로 낸 것이어야 로봇의 호스트 이름 검증을 지난다 |
| 로봇 인증서 | 명단(`storages/local-stack/robot-sim-roster.toml`)의 `ca` = `deploy/certs/ca.crt` · 로봇마다 `cert` / `key` = `deploy/certs/robot-<하이픈 없는 id>.crt` / `.key` | 브로커 접속과 꾸러미 받기가 **같은 인증서**를 쓴다. 없으면 스크립트가 `deploy/certs/ca.key` 로 발급하고, `ca.key` 도 없으면 멈춘다 |

- 확인 = `storages/local-stack/fleet.log` 의 `bundle files for robots on 127.0.0.1:8443, fetched at https://127.0.0.1:8443 (CONDUIT_FILES_LISTEN)` · `robot-sim.log` 의 `fleet link: robot <id> received layout <해시> (<지도>)`.
- 끝에서 끝 드릴 = `deploy/drills/layout_rollout_drill.py`(평문 conduit 스택 · 장면 1 연결 → 받기 → 디스패치 · 장면 2 다시 그림 → 예약 → 받기 → 교체 → 켜기 · 준비 명령은 파일 머리).
- 손으로 받아 볼 때는 로봇 인증서로(Python `ssl` · `deploy/certs/ca.crt` + `robot-<id>.crt` / `.key`) — 서비스 인증서(`fleet-client.crt` 등)는 403 이다. Windows curl 은 PEM 키를 못 읽는다(§4 「mTLS 로컬 스택 API 를 셸로 부름」).
- 기동 거절 셋(의도) — TLS 인데 `PROBE_TLS_CLIENT_CA` 없음 · `CONDUIT_FILES_LISTEN` 이 `0.0.0.0` · `::` 인데 `CONDUIT_FILES_URL` 없음 · `CONDUIT_FILES_URL` 의 스킴이 리스너와 다름(TLS 인데 `http://`).

---

## 3. 검증 — "현재처럼" 이 됐는가

### 3-1. doctor 스크립트

```powershell
powershell -ExecutionPolicy Bypass -File deploy/doctor.ps1
```

도구 존재·버전·데몬·compose 상태·protoc 실행 가능 여부를 일괄 점검하고 PASS/FAIL 로 답한다.

### 3-2. 게이트 (전부 그린이면 재현 완료)

**어디서 무엇을 (#287 Master 「승인」 — #285 잠정안을 확정)**. 같은 커밋 실측: WSL 전체 11 분 · Windows 전체 35 분 안팎(Solution DB 스위트 968 s ↔ WSL 110 s · 관제 151 s ↔ 130 s). **원인 확정(#287)** = 시험이 공용 DB 에 남긴 Running 솔루션 11 개(죽은 스탠드인 관제) × Windows 의 닫힌 포트 거절 2 s × 기준정보 저장마다 — DB 가 아니다. 시험 격리를 고친 뒤(`5df80d0b`) Windows Solution 스위트 = 바이너리 합 115 s(빌드 포함 151 s) ↔ WSL 89 s. 남은 차이는 일부러 죽은 주소에 접속하는 시험 몫이고 ADR-092 가 없앤다.

**현장 사실(Master #285)**: Solution · 관제 서버는 **Windows 서버에 설치하는 경우가 많고** 현장 리눅스는 드물다(현장엔 개발자가 없고 GUI · 매뉴얼대로 따라 하기 쉬움). 로봇은 리눅스. → **Solution · 관제 · 에이전트 스위트는 늘 Windows 에서도 돈다**(운영 OS 의 판정 · 셋 합쳐 5 분 안팎).

| 자리 | 언제 | 무엇 |
|---|---|---|
| **WSL 전체 = 기본 게이트**(§3-3) | 코드 변경마다 · 병합을 모은 뒤 한 번 | `gates.py` 전부 + 워크스페이스 + 로봇 no-default clippy + wasm |
| **Windows 서버 게이트** | 같은 때 나란히(DB 가 다르다) | `gates.py --only clippy,clippy-all-features,clippy-fleet-shipped,test-solution,test-solution-support,test-agent,test-fleet` + `cargo test -p probe-system --no-fail-fast` + e2e(화면 · Solution 변경 때) — Windows 전용 코드(`cfg(windows)`)는 이 크레이트들과 바이너리 몇 곳뿐이고 바이너리는 clippy 가 컴파일한다 |
| **Windows 전체** | OS 에 민감한 변경(경로 · 프로세스 · 서비스 · 레지스트리 · 파일시스템 · 개행) · `Cargo.lock` · `rust-toolchain.toml` 변경 때만 | `gates.py` 전부 + 워크스페이스 |
| CI 정기(2주) | CLAUDE.md §CI | 세 OS |

- 다른 세션(Pulse)이 아직 커밋하는 중이면 게이트를 시작하지 않는다 — 「끝」을 받고 병합한 뒤 한 번.

**좌석 셋의 게이트 단계(#439 · Master 「좌석이 늘어 게이트나 시험 확인이 늦으면 진도가 못 나간다」)** — 위 표의 「병합을 모은 뒤 한 번」을 네 단계로 나눠, 게이트가 메인 한 곳에 몰려 merge 를 막지 않게 한다.

| 단계 | 누가 · 언제 | 무엇 | 실측 |
|---|---|---|---|
| ① 좌석 자기 게이트 | 좌석이 merge 신호 전 | Pulse = 바뀐 로봇 크레이트 fmt · clippy `-D warnings`(+ 로봇 `--no-default-features`) · 시험(Windows 또는 RT PC) · Lux = tsc · eslint · vitest + 바뀐 화면의 e2e spec | — |
| ② 메인 merge 게이트 | merge 때마다 | 좌석이 돌지 않은 OS 에서 **같은 범위만** — Pulse → WSL 로봇 크레이트 fmt · clippy · 시험 · Lux → 클라이언트 tsc · eslint · vitest · 문서만 → 없음 | #439 merge 여섯 번 = 각 2 – 4 분 |
| ③ 메인 자기 코드 | 커밋 전 | 바뀐 크레이트 clippy 둘(기본 · `--all-features`) + 그 크레이트 전체 시험(`PROBE_REQUIRE_DB=1`) · 계약을 바꿨으면 생성물 + 클라이언트 tsc · vitest | 관제 ≈ 3.5 분 |
| ④ 하루 묶음 | 마감 때(그날 코드 merge 가 있었으면) | WSL 전체(위 표 첫 줄) · 서버 코드가 바뀐 날은 Windows 서버 게이트 · e2e 전체 = Lux 가 하루 한 번 | 11 – 35 분 |

- **무거운 검증은 묶음 끝에 한 번(Master #578 「너무 잦은 검증이 발목을 잡는 것 같아 … 한줄 고치고 시드랑 시뮬 돌리고 하지 말자」)** — 시드 다시 넣기 · 시뮬 · 드릴 · 규모 판 · 전체 게이트 · e2e 전체는 고칠 것을 모은 뒤 한 번 돌린다. 한 고침마다는 ③ 의 범위(닿은 크레이트 clippy · 단위 시험)까지. 나누는 것은 두 변경이 같은 판정을 함께 건드려 결과를 갈라 읽을 수 없을 때만. 좌석 · 서브에이전트 지시에도 같이 적는다.
- 측정 창(메인 판 · Pulse 측정)에는 ② – ④ 를 돌리지 않는다.
- ④ 가 빨강이면 그 범위 좌석의 지시 칸에 고침을 넣는다 — merge 를 되돌리지 않고 다음 커밋으로.
- 묶음을 기다리지 않는 것 = 위 표 「Windows 전체」의 조건(크로스 OS 위험 · `Cargo.lock` · 툴체인) — 그날 바로.

**한 번에 = `python .cowork/tools/gates.py`**(#231) — 아래 명령을 꼬리표까지 그대로 돌리고 게이트마다 따로 판정한다(종료 코드 · 통과 · 실패 · 바이너리 수 · 로그 = `target/gates/`). `--only fmt,client` · `--skip rust` · `--list`. 새 테스트의 판별력은 **`python .cowork/tools/mutate.py <명세.json>`** — 한 줄 앵커를 틀리게 바꾸고 테스트가 잡는지(잡힘 · 살아남음 · 깨짐) 본 뒤 원본을 바이트 그대로 되돌린다(명세 모양 = 파일 머리).

⚠ **아래 명령의 꼬리표를 빼면 초록이 거짓말을 한다.** 셋 다 실측 이력이 있다(#146):

| 빼면 | 무슨 일이 나나 |
|---|---|
| `PROBE_REQUIRE_DB=1` | 통합 테스트가 **스킵되는데 `passed` 로 세어진다.** DB 없이 돌리면 **78건**이 그렇게 지나간다 |
| `--features serve` | agent 의 **아래 축·설치·mDNS 스위트**와 관제의 원장 스위트가 **통째로 안 돈다** |
| `tsc -b` 대신 `tsc --noEmit` | **파일을 하나도 안 본다**(프로젝트 레퍼런스라 맨 형식은 아무것도 로드하지 않는다). `--listFiles` 로 확인하면 매치 0 |

```bash
# 서버 (통합 스위트 — 전용 DB, skip-그린 방지 플래그 필수)
export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
# 관제 원장 스위트(ADR-077) — probe-timescale(5433) 의 전용 DB(§2-4)
export TEST_FLEET_DATABASE_URL=postgresql://probe:probe@localhost:5433/probe_fleet_test
# 관제 재시작 복구 = 원장(ADR-077 ⑧). FLEET_PERSIST_PATH(옛 SQLite 저장소)는 은퇴 — 설정돼 있으면 관제가 기동을 거절한다
# 멀티캐스트(mDNS) 발견 테스트는 PROBE_REQUIRE_DB=1(아래) 이 서면 함께 돈다 — 그때 방화벽이 한 번 묻는다.
# 깃발 없이 돌리면 그 한 건만 `skipping` 을 찍고 건너뛴다(#209). 그 한 건만 켜려면 PROBE_TEST_MDNS=1.
export PROBE_REQUIRE_DB=1
cargo test -p probe-solution-server --tests
# serve 없이는 원장 스위트(ledger_schema · ledger_intake · ledger_restart · ledger_retention)가 안 잡힌다 ·
# insecure-plaintext 없이는 로컬 스택 바이너리가 TLS 전용으로 덮인다(§4) — gates.py 와 같은 꼬리표
cargo test -p probe-fleet-server --features serve,insecure-plaintext --no-fail-fast
# agent 는 `serve` 가 기본 feature 가 아니다 — 빼면 통합 스위트가 안 잡힌다
cargo test -p probe-agent-server --features serve,insecure-plaintext --no-fail-fast

# 워크스페이스 린트 (CI 와 같은 선)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
# 라이선스 · 금지 크레이트(암호 백엔드 = ring 하나) · 출처 — deny.toml. 취약점은 cargo audit(.cargo/audit.toml)
# 설치 = cargo install cargo-deny --locked. 의존성(Cargo.toml · Cargo.lock)을 바꾼 커밋 앞에서 돌린다
cargo deny check licenses bans sources

# Linux 검증 = §3-3 WSL 리눅스 게이트

# 클라이언트 (`--noEmit` 이 아니라 `-b` — 위 표 참조)
cd client
npx tsc -b --force && npm run lint && npx vitest run

# E2E (solution-serve-test 하나만 띄운다 — vite 는 Playwright 가 띄운다 · 실 관제(fleet-serve)를 띄우면 fleet-monitor.spec 의 이력 시험이 실 관제의 오늘 요약(0)을 읽어 실패한다 · #252)
# 라이브는 메인 관제 설치본이 있어야 한다(ADR-082 D10) — 시드는 시험 전용 경로 `POST /api/v1/test-support/stand-in-fleet-installs` 로
# solution-serve-test 안의 대역 관제(127.0.0.1 임의 포트 · 모든 호출에 답함)를 가리키는 설치본을 받아 쓴다(#253)
npm run e2e
```

**판정 요령** (`gates.py` 를 안 쓸 때도 같다)

- 게이트마다 **종료 코드를 따로** 본다. 출력을 `grep` · `head` · `tail` 로 거르면 컴파일 오류 · fmt diff 가 화면에서 사라져 「결과 없음」이 초록으로 읽힌다. 여러 게이트를 한 파이프에 묶지 않는다.
- 전 스위트 판정은 `cargo test --no-fail-fast` — 기본은 첫 실패 바이너리에서 멈춰 뒤 스위트가 안 돈 채 끝난다(합계가 줄어든 것으로만 보인다).
- 테스트가 정말 돌았는지는 건수가 아니라 **소요 시간**(또는 `PROBE_REQUIRE_DB=1`)으로 판정한다 — 일찍 돌아온 테스트도 `passed` 로 세어진다.
- feature 로 가린 모듈을 새로 부르는 코드를 넣었으면 **기능 없는** `cargo clippy -p <crate> --all-targets` 도 한 번 — `--all-features` 만 재면 기능 없는 빌드가 깨진 채 지나간다.
- 긴 스위트는 한 번 돌려 출력을 파일로 받고 여러 번 읽는다(같은 스위트를 파이프만 바꿔 다시 돌리지 않는다). 수정 뒤 재검증은 영향 크레이트만(`-p`).
- 포트를 여는 실행(서버 스위트 · 로컬 스택 · e2e · 드릴)은 Windows 방화벽 허용 창이 뜰 수 있다 — 시작 전에 알리고 묶어서 한 번에 돌린다. 창이 계속 뜨면 네트워크 프로필(`Get-NetFirewallProfile | select Name,NotifyOnListen`)을 확인한다(Public 은 따로 꺼야 한다 — 관리자).

### 3-3. 리눅스 게이트 (WSL)

리눅스에서 확인할 일은 자리가 넷이다. 상세는 각 자리의 문서가 정본이다.

| 자리 | 하는 일 | 하지 않는 일 |
|---|---|---|
| Windows (이 저장소) | 축소판 게이트(§3-2 — clippy 두 갈래 · 에이전트 · `probe-system`) · e2e · 로컬 스택 | 리눅스 전용 코드의 판정 |
| **WSL 클론** `~/src/dot-probe` | **기본 게이트**(§3-2 — `gates.py` 전부 · 워크스페이스 전체 · wasm) · 리눅스 전용 동작(OOM 점수 · PSI · systemd) · root 드릴 | 실시간 지연 측정(PREEMPT_RT 커널이 아니다) |
| 실행 계층 `linux-build` 컨테이너 | 고정 이미지가 필요할 때의 리눅스 빌드 · 시험 · 이중화 드릴(`deploy/README.md` §Execution tier) | 매일의 게이트 |
| RT PC | PREEMPT_RT 지연 측정 · 플랫폼 인증 · 실기 드릴(`rt_target_pc_guide.md`) | 메인의 게이트(메인 = WSL 클론) — RT PC 는 Pulse 전용(#277) · 메인이 쓰려면 Master 에게 먼저 묻는다 · RT PC 에 메인 사본은 두지 않는다 |

**클론 (1회)** — 원격은 GitHub 가 아니라 Windows 저장소다(인증 불필요 · 푸시 안 한 커밋도 가져온다). 푸시는 막는다.

```bash
mkdir -p ~/src && cd ~/src && git clone /mnt/d/GitHub/lim8603/dot-probe dot-probe
cd dot-probe && git remote rename origin win && git remote set-url --push win NO_PUSH
(cd client && npm ci)        # 리눅스용 node_modules — Windows 사본(/mnt/d/.../client)에서는 npm 을 돌리지 않는다
```

**한 바퀴** — 커밋된 상태를 잰다. 미커밋 변경은 오지 않는다(재기 전에 커밋하거나 아래 「빠른 확인」).

```bash
cd ~/src/dot-probe && git fetch win && git checkout -q --detach win/develop
export TEST_DATABASE_URL=postgresql://probe:probe@127.0.0.1:5432/probe_solution_wsl_test
export TEST_FLEET_DATABASE_URL=postgresql://probe:probe@127.0.0.1:5433/probe_fleet_wsl_test
export PROBE_REQUIRE_DB=1
python3 .cowork/tools/gates.py                          # fmt · clippy 셋(robot no-default 포함) · Solution · agent · fleet · workspace · tsc · eslint · vitest
cargo clippy -p probe-world --target wasm32-unknown-unknown --features wasm -- -D warnings
wasm-pack build core/probe-world --target web --features wasm && wasm-pack build core/probe-event --target web --features wasm
```

- **시간** — 첫 바퀴(빈 `target/` · `npm ci` 포함) 12 분(#280): Solution 2 분 · 관제 2.4 분 · agent 0.7 분. Windows 의 같은 묶음 33 분보다 짧다. `target/` 은 약 27 GB(배포판 안 ext4).
- **스크립트로 돌릴 때** — Windows 쪽에서 `wsl -e bash <스크립트>` 로 부르면 비대화형이라 `~/.profile` · `~/.bashrc` 를 읽지 않아 `cargo` 가 없다(종료 127 · gates.py 는 `FileNotFoundError`). 스크립트 머리에 `source ~/.cargo/env` 를 두고, 로그는 WSL 안에 쓴다(`exec > ~/gate-NNN.log 2>&1`). #310 에 이 줄이 없는 옛 스크립트를 옮겨 첫 실행이 0 분에 끝났다.
- **빠른 확인(미커밋)** — 한 크레이트를 커밋 전에 리눅스로 볼 때만 `/mnt/d` 소스를 직접 빌드한다: `cd /mnt/d/GitHub/lim8603/dot-probe && CARGO_TARGET_DIR=~/probe-target-wsl cargo test -p <crate>`. 다른 세션이 편집 중인 파일까지 잡힌다 — 판정은 클론에서.
- **root 드릴** — 빌드한 시험 바이너리만 root 로 돌린다(root 툴체인은 두지 않는다): `cargo test -p <crate> --test <t> --no-run` 이 찍는 경로를 `wsl -u root -e systemd-run --scope -p MemoryMax=… <바이너리> --ignored --exact <시험>` 으로. 메모리 상한 드릴은 `-p OOMPolicy=continue` 를 준다 — 기본 `stop` 은 스코프 안의 OOM 정리 하나에 스코프 전체를 멈춘다.
- **DB** — Windows 게이트와 동시에 돌려도 되도록 `*_wsl_test` 를 쓴다(§2-4). 같은 DB 로 동시에 돌리지 않는다.
- **Pulse 와 함께 쓰기 (#281 · Master 「조심하되 쓰지 말라는 뜻은 아님」)** — Pulse 는 메인 클론과 `*_wsl_test` DB 를 쓰지 않고, 자기 작업 트리를 `/mnt/d` 로 읽어 산출물을 `~/target-pulse` 에 둔다. 무거운 일(워크스페이스 빌드 · root 메모리 드릴) 전에 서로 확인한다 — Pulse 는 `pgrep -f "gates.py|cargo"`, 메인은 WSL 게이트 전에 `pgrep -f "target-pulse|systemd-run"` · 돌고 있으면 기다린다(Pulse 는 RT PC 로 돌려도 된다). root 메모리 드릴은 `systemd-run --scope -p MemoryMax=…` 상한 안에서만 — VM 메모리를 함께 쓴다. WSL 디스크는 커진 뒤 저절로 줄지 않으므로 각자 작업을 마칠 때 산출물 크기(`du -sh`)를 세션 로그에 적고 20 GB 를 넘으면 지운다. RT PC 에서 되는 리눅스 검증(측정 중이 아닐 때)은 Pulse 가 RT PC 를 먼저 쓴다.
- **알려진 빨강** — 없음. ~~`drive_drill::a_jerk_along_the_way_holds_round_the_drill_path` 리눅스에서만 1.66 배(#346)~~ → Pulse `a2f8b31d`(merge `29113ed2` #347)이 닫았다: 셰이퍼가 계단처럼 바뀐 목표를 두 틱 전 값과 가로질러 읽어 가속을 한 틱에 끊던 결함(두 OS 공통 · 리눅스는 libm ulp 차이로 그 경계에 닿았을 뿐) · WSL 전체 게이트 4,439 통과. 교훈 = Pulse merge 요청 전 리눅스 한 바퀴. `lower_axis` `robot_serve_answers_the_agent_and_stops_when_asked` 의 10 틱 실패(빠른 리눅스에서 준비 직후 정지 → 정지 절차의 틱만 남음)는 Pulse `c87fec80` 로 닫혔다(주기 기록이 스레드마다 10 틱을 넘은 뒤 정지 요청 · WSL 5/5).

---

## 4. 함정 모음 (전부 실측 이력 — 세션 번호는 세션 로그 참조)

| 함정 | 증상 | 대응 |
|------|------|------|
| PowerShell 변수 이름은 대소문자를 가리지 않는다 | 스크립트 안의 `$fork = "경로"` 가 매개변수 `[switch]$Fork` 를 덮어써 「String → SwitchParameter 변환 불가」로 멈춤 — 스위치를 주지 않아도 같다(`run-local-stack.ps1 -Conduit` 가 로봇 앞에서 멈춤 · #308) | 매개변수와 대소문자만 다른 지역 변수를 두지 않는다(`$firstModel`) · 스크립트를 고친 뒤 실제로 한 번 돌린다 |
| protoc PATH 차단 (4551) | rust-analyzer 침묵 사망 · 빌드 실패 | §1-4 명시 경로 |
| vite 잔류 프로세스 | 5173 점유 시 **말없이 5174+ 로 이동** → Playwright 가 옛 코드를 테스트 | 기동 전 `netstat -ano \| grep :517` 후 잔존 프로세스 종료 |
| vite 는 IPv6 바인딩 | `curl 127.0.0.1:5173` 거부 → "안 떴다" 오판 | `localhost:5173` 으로 확인 |
| **연결이 한 번 거절됨**(`ERR_CONNECTION_REFUSED` · 듣는 서버가 살아 있는데도) | e2e 가 드물게 「화면을 받지 못했습니다」로 실패 | Windows 가 새 연결을 잠깐 만들지 못함(WSAENOBUFS 10055 · 시스템 로그 Tcpip 4231 「임시 포트를 모두 사용」) → 브라우저가 127.0.0.1 로 다시 시도 → vite 는 `::1` 로만 들어 거절. 짧은 연결 33,200 번에 4 번 · 두 주소로 듣는 서버는 0 번(#702). 관제 · Solution 시험과 e2e 를 함께 돌릴 때 잦다. 되풀이해 통과하면 이것으로 보되, 이벤트 로그의 시각을 확인한다 |
| E2E 를 `solution-serve` 로 기동 | 셋업 실패로 전 spec 미실행 (의도된 fail-closed) | `solution-serve-test --features test-support,insecure-plaintext` |
| **`insecure-plaintext` 누락** (#129) | 서버가 *"PROBE_TLS_CERT and PROBE_TLS_KEY must be set"* 로 **기동 거부** | 로컬은 `--features …,insecure-plaintext`, 또는 `probe-cert-issue` 로 인증서를 만들어 `PROBE_TLS_CERT`/`_KEY` 설정 (ADR-041) |
| `PROBE_TLS_CA` + `http://` gRPC | 기동 거부 (의도) — 인증서를 갖춰 놓고 평문으로 나가지 않게 | `FLEET_GRPC_URL` 을 `https://` 로, 또는 TLS 변수를 비운다 |
| `JWT_SECRET` 불일치 | 관제가 401 재연결 루프 | Solution·Fleet 에 **같은 값** |
| `JWT_SECRET` 이 32바이트 미만 (#130) | *"JWT_SECRET must be at least 32 bytes, got N"* 로 기동 거부 | 32자 이상으로 (짧은 개발용 값이 그대로 안 먹는다) |
| **서버만 TLS 로 올림** (#130) | 콘솔이 계속 평문 주소를 두드린다 — 화면은 뜨는데 데이터가 안 온다 | `VITE_API_PROXY_TARGET` + `VITE_FLEET_WS_URL` + `VITE_ORDER_SIM_URL` **셋 다** + vite 프로세스에 `NODE_EXTRA_CA_CERTS`(절대경로) — `deploy/README.md` §웹 클라이언트도 함께 옮겨야 한다 |
| Redis 미기동 | `/rewind` 503 (나머지 정상) | `docker compose up -d redis` |
| 릴리즈 빌드 `--all-features` | 테스트 뒷문이 출하 바이너리에 포함 | 기본 feature set 으로 빌드 |
| **바이너리가 마지막 feature 빌드로 덮인다** | `cargo test -p probe-fleet-server --features serve`(평문 기능 없이) 뒤 `run-local-stack.ps1 -NoBuild -Plaintext` 가 *"PROBE_TLS_CERT … must be set"* 로 즉시 크래시. `agent-serve.exe` 도 같다 | `-Plaintext` 는 `-NoBuild` 를 빼고 다시 빌드시킨다. 드릴 · 스택 스크립트는 바이너리를 재사용하지 말고 자기 feature 로 빌드한다 |
| 실행 중인 exe 가 `target/` 을 잠금 | 빌드가 os error 5 · 옛 바이너리가 다시 뜬다 | **kill → build → start**. Windows 안에서 별도 `CARGO_TARGET_DIR` 을 만들지 않는다(수십 GB 곱절 — WSL 클론의 리눅스 `target/` 은 OS 가 달라 따로다 · §3-3) · 이미 생긴 큰 빌드 디렉터리는 크기와 함께 묻고 지운다 |
| `run-local-stack.ps1` 을 Bash 에서 부름 | 스택이 떠도 명령이 끝나지 않는다(자식이 파이프를 쥔다) | 백그라운드 + 출력 리다이렉트로 띄우고 `storages/local-stack/{fleet,solution,order-sim}.log` · `*.err.log`(관제 배너 · 알람) 로 기동 확인. `-RestartFleet` 도 `fleet.log` 로 간다. 다음 빌드 전 `-Stop` |
| mTLS 로컬 스택 API 를 셸로 부름 | Windows curl(schannel)은 PEM 클라이언트 키를 못 읽어 exit 58 · Git Bash 가 `/solutions/…` 인자를 Windows 경로로 바꾼다(`MSYS_NO_PATHCONV=1` 은 이번엔 스크립트 경로를 깬다) | 시나리오 전체를 Python 파일 하나로(ssl + urllib · `deploy/certs/ca.crt` + `client.crt`/`.key` · 토큰 캐시) |
| Git Bash 에서 `wsl -e bash /mnt/c/…` | 「No such file or directory」 — Git Bash 가 `/mnt/c/…` 를 `C:/Program Files/Git/mnt/c/…` 로 바꿔 넘긴다(게이트가 즉시 끝나 초록처럼 보일 뻔함) | 명령 앞에 `MSYS_NO_PATHCONV=1` · 판정은 로그 첫 줄의 커밋 해시와 `*_EXIT` 줄로 |
| 관제 시험에서 월드만 바꿈 | `install_world` 로 노드를 더한 월드를 넣어도 경로 계획기는 처음 월드 그대로 → 새 노드로 가는 일이 「경로 없음」 경보로 붙잡혀 아무것도 안 나간다(가드 결함으로 오인할 뻔함 · #303) | 그래프를 바꾸는 고정물은 `set_planner(AstarRouter::new(graph.clone()))` 를 함께 · 결과가 이상하면 `active_alarms()` 와 태스크 상태부터 찍는다 |
| 드릴 판정이 환경에 속는다 | Docker Desktop `network disconnect` 가 **게시 포트까지** 끊는다 · Git Bash 가 `taskkill /F` 의 `/F` 를 경로로 바꿔 아무것도 안 죽인다 · 로그 문자열에 ANSI 색 코드가 끼어 있다 · 에이전트가 띄운 자식이 상속 가능 소켓을 쥔다 · URL 의 `localhost` 는 새 연결마다 약 2 s(`::1` 먼저) | 끊긴 동안은 `docker logs --timestamps` 로 판정 · `MSYS_NO_PATHCONV=1` 또는 Python `subprocess` · `\x1b\[[0-9;]*m` 을 먼저 걷는다 · 새 소켓은 `socket2` 로 상속 끔 · 드릴 URL 은 `127.0.0.1`. 단 지연이 제품 결함을 드러낼 수도 있다 — 환경 탓으로 넘기기 전에 제품이 견뎌야 하는지 묻는다 |
| e2e 환경 | OTA 키가 다르면 `sw-packages` 성공 경로 한 건이 자동 skip · `FLEET_GRPC_URL` 을 넣으면 `fleet-monitor.spec` 의 두 번째 라이브 시작이 거절돼 60 s 타임아웃만 보인다 | `OTA_PUBLIC_KEY` = 스펙 머리의 픽스처 공개키(`client/e2e/sw-packages.spec.ts`) · `fleet-monitor.spec` 은 실 관제 없이 돈다 — 기록에 없는 env 를 넣지 않는다. 「기존 실패」를 빨간 채 두지 않는다 |
| openapi 재생성 | `solution-openapi` · `fleet-openapi`(`--features serve`)는 **stdout** 으로 낸다 — 그냥 돌리면 파일이 안 바뀐다 · 실패한 리다이렉트는 커밋본을 빈 파일로 덮는다 | 임시 파일로 받아 exit 0 일 때만 `servers/<svc>/openapi.json` 에 복사 → `npm run gen:api[:fleet]`. 관제 REST 추가 = `wire.rs` 구조체 · 데이터층 · `serve.rs` 라우트 · `openapi.rs` 스텁 + `paths` + `schemas` · 재생성 · 테스트 두 목록(`all_wire_schemas_are_registered` · 경로 목록) |
| client 에서 `prettier` 실행 | 설정 파일이 없어 기본값(큰따옴표)으로 전 파일 재포맷 | 포맷 게이트는 `eslint .` 하나 · 관례는 작은따옴표 · 2칸. 이미 돌렸으면 `git show HEAD:<path> > <path>` 로 원복 |
| 두 OS 게이트를 나란히 돌림 | 같은 PostgreSQL 을 나눠 써서 `too many clients already` 로 한 건이 떨어지고, `wait_bench` 의 틱 한도가 부하로 넘침 | 둘 다 끝난 뒤 그 실행 파일만 혼자 세 번 다시 돌려 가린다 |
| WSL 에서 `docker` | Docker Desktop 의 연결이 꺼져 있으면 「could not be found in this WSL 2 distro」 | 설정을 바꾸지 않고 `docker.exe` 를 부르는 `docker` 를 그 실행의 `PATH` 에만 둔다(경로는 `wslpath -w` · 환경 변수는 `WSLENV`) |
| vitest 를 저장소 루트에서 실행 | 가짜 `node_modules` 캐시가 남는다 | 언제나 `client/` 에서 |
| vitest 를 **소문자 드라이브** 경로(`d:\…` — VS Code 가 주는 작업 폴더)에서 실행 | 테스트 파일 전부가 `TypeError: Cannot read properties of undefined (reading 'config')`(`describe` 자리)로 실패 · 테스트 0 실행 · 또는 `Error: failed to find the current suite`(#468 Lux · `/d/` 에서 실행 · 같은 원인) — 경로 대소문자가 달라 vitest 모듈이 두 벌 올라오는 것으로 본다(#441) | `cd 'D:/…/client'`(대문자)에서 실행 · Git Bash 의 `/d/…` 도 셸의 시작 폴더가 소문자면 `d:/` 로 잡힐 수 있다(#439 메인 = 통과 · #442 메인 = 같은 `cd /d/…` 에서 63 파일 실패 → `cd "D:/…"` 로 564 통과) — 실행 머리의 `RUN v… <경로>` 드라이브 글자를 본다 · **`gates.py` 는 #458 부터 작업 폴더의 드라이브 글자를 스스로 대문자로 맞춘다**(#458 메인 = `gates.py` 로 같은 실패 재발 → `upper_drive`) |
| 목록 API 의 `page=1` | 첫 페이지가 비어 「데이터 없음」 오판 | 페이지는 **0-based** |
| MUI 요소를 역할로 찾음 | `Select` 는 숨은 input 이 라벨을 받아 `getByLabel` 실패 · `Typography` 는 heading 이 아니다 | `getByRole('combobox', { name })` · 다이얼로그는 `role='dialog'` |
| 프롭 이름 `valueOf` · `toString` | TS 가 JSX 프롭 전체를 거절(「The 'Object' type is assignable to very few other types」) | `Object.prototype` 멤버 이름을 프롭으로 쓰지 않는다 |
| 컴포넌트 파일에서 순수 함수 export · 렌더 중 `ref.current =` | `react-refresh/only-export-components` · `react-hooks/refs` | 순수 모듈로 옮긴다 · `useEffect` 안에서 갱신 |
| `const` 선언 순서 | `useMemo` 가 아래 `const` 를 참조하면 화면이 `ReferenceError` 로 통째 죽는데 tsc · eslint · vitest 는 전부 초록 | 훅을 옮기거나 새로 끼웠으면 브라우저(= Playwright)로 연다. `vite dev` 로그의 `ErrorBoundary caught:` |
| Docker · DB 실행 주체 | — | VSCode 확장(대화형)에서는 AI 가 직접 기동한다. 샌드박스 셸에서만 피한다(AF_UNIX 좀비 소켓 · 오류 1920 · 재부팅만 해소) |
| 동적 포트 범위 | Windows 49152– · Linux 32768– 에 걸린 리스너가 실기동에서만 bind 실패 | 새 리스너는 **32768 미만**(ADR-057). 테스트 픽스처 포트는 예외 |
| CI 결과 읽기 | 같은 브랜치 연속 푸시가 앞 실행을 `cancelled` 로 만들고 `gh run watch --exit-status` 는 exit 1 | `gh run view --json conclusion,jobs` 로 cancelled 와 failure 를 가른다. 잡 하나만 새 커밋으로 = `gh workflow run ci.yml --ref develop -f only=<job>` |
| 미푸시 세기 | `develop` 에 업스트림이 없어 `@{u}..HEAD` 가 실패 → stderr 를 세면 0 | `git log origin/develop..HEAD` |
| `target/` 크기 재기 | Git Bash `du -sh` 가 5 분 넘게 걸린다 | Sysinternals `du64 -nobanner -q -c target`(전체 경로 · 다른 점검과 한 명령에 묶지 않는다) |
| AI 자동 모드의 `-ExecutionPolicy Bypass` | 권한 판정이 실행 정책 우회를 막아 `deploy/*.ps1` 이 돌지 않음(#361) | 이 PC 의 CurrentUser 정책 = RemoteSigned 라 로컬 스크립트는 `powershell -NoProfile -File deploy/<스크립트>.ps1` 로 돈다 |

---

## 5. 편집 함정 (조용히 틀리는 것)

| 함정 | 증상 | 대응 |
|------|------|------|
| 줄 번호로 치환(`sed -i '256s/…'`) | 줄이 안 맞으면 오류 없이 무동작 · 앞 편집이 줄을 밀어 엉뚱한 줄을 지운다 | 고유 앵커 문자열로 고치고 고친 줄을 다시 읽는다. 배선을 새로 만들면 호출부가 생겼는지 따로 센다(안 불리는 공개 메서드도 컴파일된다) |
| 마크다운 표를 `perl s\|…\|…\|` 로 | 치환 구분자가 셀 구분자와 같아 다른 줄(문서 제목까지)을 덮는다 | 앵커 Edit 또는 Python `str.replace`(일치 1회 단언). 구조를 바꾼 뒤 `head -1` 과 줄 수 확인 |
| 로케일 JSON 재직렬화 | `JSON.parse → stringify` 가 접힌 객체를 펼쳐 무관한 diff 수십 줄 | 부모 블록에 앵커한 텍스트 치환만 · `diff --stat` 확인 |
| 로케일 블록을 파일 전체 첫 매치로 | 페이지마다 반복되는 하위 키(`versions` · `detail`)라 **앞 페이지 블록**을 덮는다 · 단독 스펙은 통과 | 페이지 블록 시작 인덱스부터 찾거나 그 블록에만 있는 이웃 키로 앵커. 로케일을 바꾼 뒤 **전체 e2e 한 번** |
| 로케일 파일을 `json.load` → `json.dumps` 로 다시 쓰기 | 키 몇 개를 더했는데 파일 전체의 줄 배치가 바뀌어 수백 줄 diff(#301 · 366 줄) | 줄 단위로 끼운다 — 그 블록에만 있는 이웃 키를 앵커로 찾고 들여쓰기를 따라 넣은 뒤 `json.loads` 로 검사만 한다 |
| `git merge -F -` | 표준 입력의 메시지를 읽지 않고 `could not read file '-'` 로 merge 를 시작하지 않는다(#301) | 메시지를 파일로 쓰고 `-F <파일>` · `git commit -F -` 는 된다 |
| 화면 낱말 교체 | e2e 가 문구를 하드코딩한 자리를 놓쳐 회귀가 남는다 | 같은 커밋에서 e2e 하드코딩을 함께 찾고 e2e 를 돌린다. 계약 식별자는 그대로 |
| macOS 전용 코드를 CI 없이 볼 때 (#293) | 로봇 서버 전체 `cargo check --target aarch64-apple-darwin` 은 `ring` · `libsqlite3-sys` 빌드 스크립트가 교차 C 컴파일러를 못 찾아 멈춘다(코드 문제 아님) | 그 코드가 든 **순수 Rust 크레이트만** 교차 타입 검사(`CARGO_TARGET_DIR=<스크래치> cargo check -p probe-runtime --target aarch64-apple-darwin` — 대상은 설치돼 있다 · 게이트 `target/` 잠금을 피해 따로) · 크레이트 전체 판정은 정기 CI |
| perl 로 한글 리터럴 | `use utf8` 없이 이중 인코딩 — 컴파일 · 단위 테스트는 모른다 | `use utf8` · 또는 Python |
| `Cargo.toml` 은 CRLF | `\n` 앵커 정규식이 0건 치환에 exit 0 | `\r?\n` 으로 잡고 개행을 보존 |
| Windows Python `write_text` | LF 파일이 통째 CRLF 로 바뀐다 | `read_bytes().decode()` / `write_bytes(s.encode())` 또는 `open(…, newline="")` |
| 긴 편집을 셸 heredoc 으로 | 본문 한 곳이 셸에 걸려 통째 실패 · 텍스트 모드 쓰기로 CRLF | 치환이 셋을 넘거나 블록이 길면 Write 로 만든 스크립트 파일을 실행하고, 파이썬은 바이트(`'rb'` · `'wb'`)로 읽고 쓴다(앵커마다 일치 1회 단언). Claude Code 에서는 heredoc 본문 40줄 초과를 PreToolUse 훅이 막는다(#353 · #356) |
| Rust 문자열의 `\` 줄 이음을 셸 heredoc 으로 넣음 | 백슬래시 · 줄바꿈이 빠져 한 줄 + 긴 공백(컴파일 통과 · 문구만 망가짐) | Edit 또는 파일로 쓴 스크립트에서 넣는다. 커밋 전 `git diff -U0 \| grep -nE '^\+.*"[^"]*[^ ] {6,}[^ ][^"]*"'` |
| `git ls-files '<dir>/*.md'` | `*` 가 `/` 를 건너 하위 폴더 파일까지 잡는다 | 일괄 치환 전 대상 목록을 눈으로 확인 |

---

## 관련 문서

- `deploy/README.md` — 인프라 정책 원문 · 테스트 데이터 위생 · 데모 월드 기동
- `04_implementation/rt_target_pc_guide.md` — 실시간 타겟 PC(Linux + PREEMPT_RT) 구축 · 이 머신에서 SSH 또는 Orca(`rtpc-orca`)로 붙어 쓴다
- `04_implementation/coding_convention.md` — 코드/커밋 규칙, 바이너리 명명(`<서버>-<동사>`)
- `06_evolution/project_state.md` — 활성 작업 · 제약(RT PC 사용 · CI 정기 실행)의 최신 상태
