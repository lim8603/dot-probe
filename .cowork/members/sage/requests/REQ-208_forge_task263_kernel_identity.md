# REQ-208 TASK-263 S0 · S1 — 콘솔 WASM 과 서버가 같은 비트를 내는가 (커널 초월함수 libm 전환)

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #574 |
| 범위 | develop `90684a08..8d32f153` — 동일성 시험 `a94ccb23`(`core/probe-world/src/kernel_identity.rs` · `tests/kernel_identity.rs` · 기준 `tests/kernel_identity.json` · export `kernelIdentity`) · Lux vitest `b3bda220`(`client/src/wasm/kernelIdentity.test.ts`) · libm 전환 `4414c95c`(`probe_math::float` · 세 크레이트 `clippy.toml`) · 교차 검토 처리 `1b2bda1a`(`fma` · `to_euler` 짐벌 락 · 빈 사례) · 관제 시험 상한 `3366278e` · merge `a5db749a`. 생성물(`client/src/wasm/probe-world/`)은 범위 밖. |
| 렌즈 | ① 커널 세 크레이트(`probe-math` · `probe-world` · `probe-motion`)에 표준 초월함수 · `powi` · `mul_add` 호출이 남았는가, clippy 가 실제로 막는가 ② 비트가 아직 갈릴 수 있는 남은 경로 — `f32` · 컴파일러의 FMA 축약 · 정렬 · `HashMap` 순서 · 커널 밖에서 커널로 들어오는 값 · 플랫폼 상수 ③ 동일성 시험이 빈 검증이 되는 곳(어디서나 같은 답만 내는 사례 · 자기 자신을 기준으로 삼는 곳) · 경계 입력이 판정 경로에 실제로 닿는가 ④ 기계적 교체로 뜻이 바뀐 곳(인자 순서 · `powi` 대체의 음수 · 0 · 큰 지수 · `to_euler` 짐벌 락 처리의 정확성) ⑤ 성능 — 로봇 실시간 경로(`probe-robot` 이 제어 주기 안에서 `probe-math` 를 부른다)에서 소프트웨어 `fma` · libm 함수의 비용(RT PC 실측은 Pulse 몫 · 코드로 보이는 위험만) ⑥ 주석 규칙(`code-comments` + `probe-code-comments`). |
| 배경 | ADR-112 D4 · TASK-263 §1 – §4. 빨강 = WASM ↔ Windows 네이티브 312 / 4,758 → 고친 뒤 0 / 4,848 · Linux(WSL) 네이티브도 같은 기준과 일치(#574 게이트). 서브에이전트 교차 검토(Fable) 한 번을 거쳤다 — 그 지적은 `1b2bda1a` 에서 처리했고, 이 요청은 그 결과를 전제하지 않는다. 고치지 않고 남긴 판단 = 콘솔 편집기의 `Math.atan2`(곡선을 만들 때의 입력 · 저장된 곡선을 서버가 판정) · 동일성 모듈이 네이티브 바이너리에도 컴파일됨 · 콘솔 wasm 의 크기 증가(gzip +78 KB 수용). 보고서는 요청 하나에 하나. |
