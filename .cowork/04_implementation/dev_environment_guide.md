# 개발환경 구축 가이드 (Dev Environment Guide)

> **목표: 새 Windows 머신에서 저장소를 새로 받아, 이 문서만으로 현재 개발환경을 그대로 재현한다.** (#120 신설)
>
> 서드파티 인프라(PostgreSQL·Redis·InfluxDB·Grafana)는 **docker compose 가 유일 지원 경로**이며 이미지 태그는 패치 단위로 고정한다 — 정책 원문과 인프라 상세는 `deploy/README.md` §Dev-infra policy. 이 문서는 "머신 준비 → 클론 → 게이트 그린"까지의 **순서와 함정**을 다룬다.

---

## 0. 기준 스냅샷

2026-07-31 실측. 버전을 올릴 때는 게이트 통과 후 **단독 커밋**으로 올리고 이 표를 함께 갱신한다.

| 도구 | 기준 버전 | 고정 방식 |
|------|-----------|-----------|
| Git | 2.55+ | 부동 (최신 무방) |
| VSCode | 최신 | 부동 · 확장은 `.vscode/extensions.json` 추천 |
| Rust | **1.96.0** (stable) | **`rust-toolchain.toml`** (rustup 이 자동 설치) |
| protoc | 35.1 (winget) | 부동 — `proto/probe-proto` build.rs 가 요구 (§1-4 함정 필독) |
| Node.js | **24.x** | `client/package.json` `engines` (advisory) |
| Docker Desktop | 29.x | 부동 — **이미지 태그는 compose 에서 고정** |
| Playwright | 1.59.1 + chromium 번들 | `client/package-lock.json` |
| gh CLI | 2.97+ | 부동 (선택 — PR/이슈 작업 시) |
| PowerShell | 5.1 (Windows 내장) | doctor 스크립트가 5.1 호환 |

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

WSL2 백엔드 필요(설치가 재부팅을 요구할 수 있다). **라이선스 주의**: 개인 사용은 무료(Personal), 일정 규모 이상 기업 설비에서는 유료 — 회사 환경이면 Podman 등 대안 검토.

### 1-7. 브라우저

**E2E 용 별도 설치 불요** — Playwright 가 chromium 을 번들로 받는다(§2-2). 수동 확인용 브라우저는 아무거나.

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
```

---

## 3. 검증 — "현재처럼" 이 됐는가

### 3-1. doctor 스크립트

```powershell
powershell -ExecutionPolicy Bypass -File deploy/doctor.ps1
```

도구 존재·버전·데몬·compose 상태·protoc 실행 가능 여부를 일괄 점검하고 PASS/FAIL 로 답한다.

### 3-2. 게이트 (전부 그린이면 재현 완료)

**한 번에 = `python .cowork/tools/gates.py`**(#231) — 아래 명령을 꼬리표까지 그대로 돌리고 게이트마다 따로 판정한다(종료 코드 · 통과 · 실패 · 바이너리 수 · 로그 = `target/gates/`). `--only fmt,client` · `--skip rust` · `--list`. 새 테스트의 판별력은 **`python .cowork/tools/mutate.py <명세.json>`** — 한 줄 앵커를 틀리게 바꾸고 테스트가 잡는지(잡힘 · 살아남음 · 깨짐) 본 뒤 원본을 바이트 그대로 되돌린다(명세 모양 = 파일 머리).

⚠ **아래 명령의 꼬리표를 빼면 초록이 거짓말을 한다.** 셋 다 실측 이력이 있다(#146):

| 빼면 | 무슨 일이 나나 |
|---|---|
| `PROBE_REQUIRE_DB=1` | 통합 테스트가 **스킵되는데 `passed` 로 세어진다.** DB 없이 돌리면 **78건**이 그렇게 지나간다 |
| `--features serve` | agent 의 **아래 축·설치·mDNS 스위트가 통째로 안 돈다**(51 vs 72+13) |
| `tsc -b` 대신 `tsc --noEmit` | **파일을 하나도 안 본다**(프로젝트 레퍼런스라 맨 형식은 아무것도 로드하지 않는다). `--listFiles` 로 확인하면 매치 0 |

```bash
# 서버 (통합 스위트 — 전용 DB, skip-그린 방지 플래그 필수)
export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
# 관제 원장 스위트(ADR-077) — probe-timescale(5433) 의 전용 DB. 빈 볼륨 첫 기동 때 초기화 스크립트가 만든다
export TEST_FLEET_DATABASE_URL=postgresql://probe:probe@localhost:5433/probe_fleet_test
# 관제 재시작 복구 = 원장(ADR-077 ⑧). FLEET_PERSIST_PATH(옛 SQLite 저장소)는 은퇴 — 설정돼 있으면 관제가 기동을 거절한다
# 멀티캐스트(mDNS) 발견 테스트는 PROBE_REQUIRE_DB=1(아래) 이 서면 함께 돈다 — 그때 방화벽이 한 번 묻는다.
# 깃발 없이 돌리면 그 한 건만 `skipping` 을 찍고 건너뛴다(#209). 그 한 건만 켜려면 PROBE_TEST_MDNS=1.
export PROBE_REQUIRE_DB=1
cargo test -p probe-solution-server --tests
cargo test -p probe-fleet-server --features serve   # serve 없이는 원장 스위트(ledger_schema · ledger_intake · ledger_restart · ledger_retention)가 안 잡힌다
# agent 는 `serve` 가 기본 feature 가 아니다 — 빼면 통합 스위트가 안 잡힌다
cargo test -p probe-agent-server --features serve

# 워크스페이스 린트 (CI 와 같은 선)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
# 라이선스 · 금지 크레이트(암호 백엔드 = ring 하나) · 출처 — deny.toml. 취약점은 cargo audit(.cargo/audit.toml)
# 설치 = cargo install cargo-deny --locked. 의존성(Cargo.toml · Cargo.lock)을 바꾼 커밋 앞에서 돌린다
cargo deny check licenses bans sources

# Linux 검증(실행 티어 빌더 · 주행 서버 실시간 경로를 바꿨을 때) — deploy/README.md §Execution tier
docker compose -f deploy/docker-compose.execution.yml run --rm linux-build cargo test -p probe-runtime

# 클라이언트 (`--noEmit` 이 아니라 `-b` — 위 표 참조)
cd client
npx tsc -b --force && npm run lint && npx vitest run

# E2E (별도 터미널 3개: solution-serve-test · fleet-serve · vite — deploy/README.md 참조)
npm run e2e
```

---

## 4. 함정 모음 (전부 실측 이력 — 세션 번호는 세션 로그 참조)

| 함정 | 증상 | 대응 |
|------|------|------|
| protoc PATH 차단 (4551) | rust-analyzer 침묵 사망 · 빌드 실패 | §1-4 명시 경로 |
| vite 잔류 프로세스 | 5173 점유 시 **말없이 5174+ 로 이동** → Playwright 가 옛 코드를 테스트 | 기동 전 `netstat -ano \| grep :517` 후 잔존 프로세스 종료 |
| vite 는 IPv6 바인딩 | `curl 127.0.0.1:5173` 거부 → "안 떴다" 오판 | `localhost:5173` 으로 확인 |
| `PROBE_REQUIRE_DB` 누락 | 통합 테스트가 전부 skip 되고 **그린으로 보고** | 항상 `=1` 로 실행 |
| E2E 를 `solution-serve` 로 기동 | 셋업 실패로 전 spec 미실행 (의도된 fail-closed) | `solution-serve-test --features test-support,insecure-plaintext` |
| **`insecure-plaintext` 누락** (#129) | 서버가 *"PROBE_TLS_CERT and PROBE_TLS_KEY must be set"* 로 **기동 거부** | 로컬은 `--features …,insecure-plaintext`, 또는 `probe-cert-issue` 로 인증서를 만들어 `PROBE_TLS_CERT`/`_KEY` 설정 (ADR-041) |
| `PROBE_TLS_CA` + `http://` gRPC | 기동 거부 (의도) — 인증서를 갖춰 놓고 평문으로 나가지 않게 | `FLEET_GRPC_URL` 을 `https://` 로, 또는 TLS 변수를 비운다 |
| `JWT_SECRET` 불일치 | 관제가 401 재연결 루프 | Solution·Fleet 에 **같은 값** |
| `JWT_SECRET` 이 32바이트 미만 (#130) | *"JWT_SECRET must be at least 32 bytes, got N"* 로 기동 거부 | 32자 이상으로 (짧은 개발용 값이 그대로 안 먹는다) |
| **서버만 TLS 로 올림** (#130) | 콘솔이 계속 평문 주소를 두드린다 — 화면은 뜨는데 데이터가 안 온다 | `VITE_API_PROXY_TARGET` + `VITE_FLEET_WS_URL` + `VITE_ORDER_SIM_URL` **셋 다** + vite 프로세스에 `NODE_EXTRA_CA_CERTS`(절대경로) — `deploy/README.md` §웹 클라이언트도 함께 옮겨야 한다 |
| Redis 미기동 | `/rewind` 503 (나머지 정상) | `docker compose up -d redis` |
| 릴리즈 빌드 `--all-features` | 테스트 뒷문이 출하 바이너리에 포함 | 기본 feature set 으로 빌드 |

---

## 관련 문서

- `deploy/README.md` — 인프라 정책 원문 · 테스트 데이터 위생 · 데모 월드 기동
- `04_implementation/rt_target_pc_guide.md` — 실시간 타겟 PC(Linux + PREEMPT_RT) 구축 · 이 머신에서 SSH 로 붙어 쓴다
- `04_implementation/coding_convention.md` — 코드/커밋 규칙, 바이너리 명명(`<서버>-<동사>`)
- `06_evolution/project_state.md` §환경 메모 — 세션별 최신 운영 메모(이 문서보다 최신일 수 있음)
