# TASK-248 — Cargo 피처 정리 (줄이기 · 이름 · 숨은 피처)

| 항목 | 값 |
|---|---|
| 상태 | **Planned (#446)** — #439 Master 「피처랑 타겟도 정리」 → 빌드 표(`dev_environment_guide.md` §2-5)만 하고 「피처 자체의 정리는 표를 본 뒤 따로」로 세션 로그에만 남김 → #446 Master 「정리는 안 된 것 같아서 물어봤어 · 태스크로 올려」 |
| Milestone | MS-005 Fleet(관제 · 에이전트 · 주문 발생기 서버가 대부분) |
| 담당 | Forge + Sage · 로봇 서버 피처(`reflector` · `virtual`) = Pulse 확인 |
| 착수 시점 | **TASK-244(관제 코어 파일 분리) 창과 함께** — 둘 다 동작을 바꾸지 않는 구조 정리이고, Pulse 가 멈춘 창에서 빌드 · 게이트를 여러 번 돈다. 한 창에 묶으면 빌드 · 게이트 비용이 한 번이다 |
| 연결 | `dev_environment_guide.md` §2-5 빌드 표(정본 · 이 Task 가 끝나면 함께 고친다) · TASK-244 · TASK-246(빌드 표의 출처) · `gates.py` · `deploy/run-local-stack.ps1` · ADR-041(`insecure-plaintext`) |

## 1. 지금 모양 (2026-11-16 `37d29e26` · `cargo metadata --no-deps`)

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
- 게이트가 돌지 않는 조합은 깨져도 모른다 — `probe-tls --no-default-features --all-targets` 는 시험 둘(`handshake` · `cert_issue_cli`)이 `issue` 를 요구해 컴파일되지 않았다(#449 에 리뷰 R1 을 고치다 발견 · `[[test]] required-features` 로 고침 `586bb0d7`). S3 의 조합 게이트가 이런 자리를 잡는다.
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
- wasm 생성물 바이트가 같다(동작 불변) · WSL 전체 게이트 · Windows 서버 게이트 통과.
- 빌드 표의 피처 칸 = `cargo metadata` 실측(손으로 쓴 표와 실물이 어긋나지 않는다).
