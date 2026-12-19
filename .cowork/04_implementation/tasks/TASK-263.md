# TASK-263 — 커널 크레이트의 초월함수를 순수 Rust `libm` 으로 (콘솔 WASM 과 서버가 같은 비트)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#574)** — S0 · S1 merge develop `a5db749a`(동일성 4,848 사례 · Windows · Linux 네이티브 · WASM 같은 비트 · libm + `powi` 곱셈 + `fma` · clippy 차단) → S2 = Pulse RT PC 재측정 · 판 비교는 범위만 → S3 Sage 리뷰 · 근거 = [TASK-263.md](TASK-263.md) |
| Milestone | MS-007 (콘솔과 서버의 판정 동일성) |
| Intent | INT-005 |
| 담당 | Forge(커널 · 시험) + Lux(콘솔 쪽 동일성 시험) + Pulse(`probe-motion` 로봇 실시간 경로 재측정) + Sage(리뷰) |
| 근거 | ADR-112 D4 · Master #570 「WASM으로 만든 이유가 … 같은 평가 능력이 있어야 시뮬레이션이 동일」 → 「응 libm으로 통일하고 Task로 등재해」 |

## 0. 왜

콘솔(WASM)과 서버(네이티브)는 같은 커널 코드로 판정한다(ADR-112). 그러나 초월함수는 네이티브에서 플랫폼 수학 라이브러리(MSVC CRT · glibc), WASM 에서 Rust 내장 구현으로 계산되어 마지막 비트가 갈릴 수 있다 — 경계에 걸린 간섭 · 충돌 판정이 양쪽에서 뒤집힌다. 같은 갈래가 #347(MSVC ↔ glibc · 리눅스에서만 드릴 빨강)에 이미 있었다.

## 1. 범위 (#570 · develop `bf80280d` 기준 · 시험 포함 셈)

| 크레이트 | 부르는 곳 | 실시간 경로 |
|---|---|---|
| `probe-math` | `hypot` 24 · `sin_cos` 18 · `atan2` 9 · `sin` 9 · `cos` 9 · `powi` 9 · `asin` 1 · `powf` 1 · `tan` 1 (`coord.rs` · `transform.rs` · `nurbs.rs`) | 서버 · 콘솔 |
| `probe-world` | `hypot` 22 · `atan2` 7 · `sin` 3 · `cos` 3 · `sin_cos` 3 · `powi` 2 (`interference.rs` 등) | 서버 · 콘솔 |
| `probe-motion` | `hypot` 2 | **로봇 실시간**(`probe-robot`) · 콘솔 |
| `probe-event` | 없음 | — |

- `+ − × ÷ sqrt` 는 IEEE 754 가 비트를 정하므로 그대로 둔다. `powi` 는 정수 거듭제곱(곱셈 되풀이)이라 S0 시험으로 두 쪽이 같은지 먼저 확인하고, 다르면 범위에 넣는다.
- 커널 밖(관제 교통 · 로봇 제어 등)의 초월함수는 범위가 아니다 — 콘솔이 같은 판정을 하지 않는다. 콘솔이 판정을 새로 하게 되면 그 판정을 커널로 옮기는 것이 먼저다(ADR-112 결과).

## 2. 조각

| 조각 | 내용 | 끝 게이트 |
|---|---|---|
| **S0** | **동일성 시험(빨강부터)** — 네이티브 시험이 커널의 대표 판정(좌표 변환 · NURBS 곡선 · 간섭 판정 · 경로 길이 등)을 고정 입력 묶음으로 계산해 결과 비트를 기준 파일로 쓰고, 콘솔 vitest(Lux)가 같은 입력을 WASM 으로 계산해 비트를 대조한다. 경계 입력(각도 ±π · 아주 작은 · 아주 큰 값 · 간섭 문턱 근처)을 넣는다. 지금 코드에서 Windows 기준과 WASM 이 갈리는 입력이 나오면 빨강 확인. | 시험만 |
| **S1** | 커널 크레이트가 `libm` 크레이트(순수 Rust · 워크스페이스 의존성)로 초월함수를 부르게 바꾼다 — `probe-math` 에 얇은 모듈 하나를 두고 세 크레이트가 그것을 쓴다 · 커널 크레이트마다 `clippy.toml` `disallowed_methods`(`f64::sin` 등)로 표준 메서드 호출을 막는다 · `gen:wasm`(SOURCE_HASH) 같은 커밋. | Windows 전체 · WSL 전체 · wasm clippy · S0 시험 초록 |
| **S2** | 기준값 다시 맞춤 — 정확한 값을 단언하던 시험 · 드릴 · 측정 기준(200 · 300 대 판의 수치 비교는 차이 범위 확인만) · **Pulse = `probe-motion` 이 든 로봇 실시간 경로의 RT PC 지연 재측정**(바뀌기 전과 같은 판 · 측정 창 규칙). | 드릴 · RT PC 측정 |
| **S3** | Sage 리뷰(렌즈 = 남은 표준 호출 · 비트가 달라질 남은 경로(`f32` · FMA · 정렬 순서) · 성능) → 처리. | 리뷰 처리 |

## 3. 확인

- 동일성은 「같은 코드」가 아니라 **같은 입력에 같은 비트**로 확인한다(S0 시험이 계속 남아 회귀를 막는다).
- 바꾼 뒤 시험이 움직인 값은 「차이가 마지막 비트 수준인가」를 보고 기준을 바꾼다 — 그보다 큰 변화는 결함으로 다룬다.

## 4. 기록

- #570 — 등재(Master 「응 libm으로 통일하고 Task로 등재해」 · TASK-262 S1 이 WASM 바인딩을 지웠다가 되돌리며 드러난 갈래 · ADR-112 D4).
- #574 — S0 Rust 쪽(`kernel_identity` 4,758 사례 · 문턱은 실행 때 이분법 · 기준 = Windows 네이티브 `core/probe-world/tests/kernel_identity.json` · export `kernelIdentity` · 콘솔 wasm gzip +78 KB 수용) `a94ccb23` · 빨강 재현(세 크레이트 모두 · 간섭 판정 포함) · S1 착수.
- #574 — S1 `4414c95c`: 세 크레이트의 초월함수 = `probe_math::float`(libm) · 크레이트마다 `clippy.toml` `disallowed-methods`. **원인은 libm 만이 아니었다** — libm 만으로 곡률 4 사례가 남았고 변수 지수 `powi` 를 고정 순서 곱셈(`float::powi`)으로 바꾸자 0(§1 의 「powi 는 S0 으로 먼저 확인」 = 다르다로 판정). 대조 = WASM ↔ 새 네이티브 기준 0 / 4,758.
- #574 — 교차 검토(서브에이전트 Fable · 독립 리뷰 아님) 처리 `1b2bda1a`: `mul_add` 도 `libm::fma` 로(네이티브 x86-64 는 CRT `fma` 를 불렀다 · 비트 이동 0) · libm `=0.2.16` 고정(올리면 기준 재기록 + gen:wasm 같은 커밋) · 빈 사례(어디서나 같은 답) 약 350 → 갈리는 입력 · `to_euler` 짐벌 락 결함 고침(roll = 0 · yaw = ∓2·atan2(x, w) · 빨간 되돌리기 시험 먼저 · 호출처 = 시험뿐) · 사례 4,848 · 대조 0.
- #574 — §3 판정(S1 이 움직인 네이티브 값 312 · 6 ULP 넘는 것 37): 1 ULP 208 · 2 ULP 44 · 나머지는 **식의 조건수** — 짐벌 락 오일러(위 결함 · 고침) · 정지점 곡률(1e28 – 1e30 대 · 「지날 수 없음」으로 같은 판정) · 0 근처 상쇄(`transform.inverse.y[21]` 768 ULP · 절대 크기 1e-16 대) · 문턱 스캔 한 걸음(`link_spans.lanes[13]`). libm 오차로 볼 큰 변화 없음 → 결함 아님 · 기준 다시 씀. 범위 밖으로 판정한 것 = 콘솔 편집기의 `Math.atan2`(만든 곡선이 저장되고 서버는 저장된 곡선을 판정).
- #574 — S1 게이트: Windows 전체(`1b2bda1a` · fmt · clippy 셋 · Solution 808 · 에이전트 195 · 관제 1,513 · 작업 공간 5,582 · tsc · eslint · vitest 966 · probe-system 48 · wasm clippy 모두 0 실패) · WSL 전체(같은 머리 · 작업 공간 5,595 · 관제 1,512/1 → 아래 · Solution 808 · 에이전트 199 · vitest 966 · wasm clippy · wasm-pack · **Linux 네이티브 동일성 시험 통과 = Windows 기준과 같은 비트**). 관제 1 실패 = `ledger_restart` 쉼 시간 상한 5 s 를 부하로 넘음(7,758 ms · 커널 무관 · 단독 3/3) → 상한 60 s `3366278e`. merge `a5db749a`.
- #574 — S2 판단: 로봇(`probe-robot`)은 곡선 · 운동학 · 좌표 변환에서 `probe-math` 를 제어 주기 안에서 부른다 → `fma` 가 소프트웨어(libm)로 바뀐 몫이 주기 비용을 움직일 수 있어 RT PC 재측정이 필요하다(Pulse · 📨). 판(200 · 300 대) 비교는 비트가 바뀌어 궤적이 갈리므로 옛 기준선과는 안정 기준의 범위로만 본다 — 새 판은 TASK-220 의 다음 판 창에서(이 Task 를 위해 따로 돌리지 않는다). 정확한 값을 단언하던 시험 = 깨진 것 0(기준값 다시 맞춤 = 동일성 기준 파일뿐).
