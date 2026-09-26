# TASK-195 — 주행 서버 실시간 경로 (ADR-078)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#220) — P1 · P2 Done** · 실물 PREEMPT_RT PC 는 Master 가 마련(P5 · P6 전제) |
| 담당 | Forge + Sage |
| Milestone | 미배정(MS-002 후속) |
| Intent | INT-003 |
| 유래 | [ADR-078](../../03_design_artifacts/adrs/ADR-078_Robot_Drive_Server_Targets_Linux_PREEMPT_RT.md) Accepted(#218 · Master 「가장 큰 결정」) |

## 슬라이스

| # | 범위 | 실물 PC 필요 | 게이트 |
|---|---|---|---|
| P1 | 실사 — `probe-runtime` 실시간 경로(안전 · 제어 · 장치 I/O)의 할당 · 잠금 · 막히는 호출 분포(파일별 · 타입 이름으로) | 아니오 | 실사 표 |
| P2 | 프로세스 설정 — `mlockall` · 스택 미리 닿기 · 스레드 우선순위 · CPU 고정 · RT 타겟 판별(`/sys/kernel/realtime` + 설정이 먹혔는가) · **실시간 기본값은 RT 타겟일 때만 자동 적용** · 실패 정책(실물 거부 · 개발 경고) · x86-64 · ARM64 공통(CPU 종속 금지) | 아니오(판별 · 폴백은 개발 환경에서 검증) | 단위 · 통합 |
| P3 | 잠금 없는 교환 — 실시간 ↔ 준실시간 ↔ 비실시간 사이를 SPSC 링 버퍼 · 삼중 버퍼로 · 주기 = 단조 절대 시각 | 아니오 | 스위트 · 결정론 게이트 |
| P4 | 강제 장치 — 할당 가드(예외 표시 블록만 허용) · clippy `disallowed_types` / `disallowed_methods`(실시간 모듈) | 아니오 | 가드가 걸린 스위트 |
| P5 | 원격 개발 환경 — 실물 PC 에 원격 빌드 · 실행 · 디버깅 · 지연 측정 도구 | **예** | 환경 문서 |
| P6 | 지연 드릴 — 부하를 건 채 주기 지터 분포(최대 · 99.9 %) · 실측으로 기본 예산 확정 | **예** | 드릴 기록 |
| P7 | 내부 버스 — **EtherCAT** 마스터 포트(ADR-006 장치 포트 자리 · 실시간 경로 규칙) → 다음 CANopen → CAN | 실기 검증은 예 | 어댑터 스위트 · 실기 드릴 |

## 진행

- **P1 Done (#220)** — 실사 = [TASK-195_p1_audit.md](TASK-195_p1_audit.md). 제어 매 tick 잠금 6 · 안전 잠금 2 + `Arc` 할당 1 · 모든 실시간 스레드 상대 `sleep` · 안전 판정 도메인 로직은 깨끗 · 장치 → 안전 · 제어 교환 없음. 판정 대기 = 조이스틱 등급 · attachment 자리 · 소프트웨어 E-Stop 이 안전 스레드에 닿지 않음(§7).
- **P2 Done (#220 `f5a089a6`)** — `core/probe-runtime/src/realtime.rs`. 모델 `[realtime]` 절: `mode` = `auto`(기본 · PREEMPT_RT 에서 모두 먹힐 때만) · `required`(실물 · 하나라도 안 되면 기동 거부) · `off`. 기동 때 `/sys/kernel/realtime` → `mlockall` → 임시 스레드로 SCHED_FIFO + CPU 고정 시험(실패면 메모리 잠금도 되돌림 — 반만 적용 금지) → 프로세스 전역 계획(`OnceLock`). 안전 80 · 장치 I/O 75(장치 · 릴레이) · 제어 70 이 진입 때 제 우선순위 · CPU 고정 · 스택 256 KiB 미리 닿기. CPU 기본 = 커널 격리 CPU(`isolcpus`). **실물 판별 = 설정 `mode`**(커널로 판별하면 비실시간 커널이 깔린 실물이 경고만 남기고 돈다 — R7 이 막으려던 경우). `probe-runtime` 은 `unsafe_code` forbid → deny + `realtime::sys` 에만 allow(`probe-system` 선례). 조이스틱은 걸지 않았다(P1 §7-1).
  - 검증: clippy `-D warnings` × x86_64-linux · aarch64-linux · windows · 단위 10(가짜 플랫폼으로 판정 전 경로) · Docker `rust:1.96-slim`(WSL2 커널 · 비 RT): 테스트 139 · `--cap-add SYS_NICE` 로 SCHED_FIFO 실제 적용(`#[ignore]` 테스트) · `required` = exit 1 거부 · `auto` = `off` 로 정상 종료. **RT 커널 위 활성 경로는 P5 실물 PC 에서.**
