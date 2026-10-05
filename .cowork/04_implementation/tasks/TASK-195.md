# TASK-195 — 주행 서버 실시간 경로 (ADR-078)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#221) — P1~P4 Done · 리뷰 REQ-007** · 실물 PREEMPT_RT PC 는 Master 가 마련(P5 · P6 전제) |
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
| P7 | 내부 버스 — **EtherCAT** 마스터 포트(ADR-006 장치 포트 자리 · 실시간 경로 규칙) → 다음 CANopen → CAN · 등급별 코어 배정(버스 · 안전 / 제어 · 알고리즘 — 격리 코어 안의 순서로, Am.1 A5) · **검토 대상(#248 Master)**: 장치 값 → 안전 스레드 경로를 버스 마스터가 한꺼번에 읽어 넘기는 방식(지금은 장치 스레드가 Copy 스냅샷을 대기 없는 교환으로 발행 — 같은 스냅샷을 버스 마스터가 발행하도록 바꾸는 자리) | 실기 검증은 예 | 어댑터 스위트 · 실기 드릴 |
| P8 | 인증 자동화(ADR-078 Am.1 A1 · A5) — 한 번의 실행으로 측정 절차 전체(기준선 · 추적 · 판정)를 돌려 플랫폼 프로필 기록을 만든다 · 로봇 설치용 짧은 확인 측정 모드 · 실제 실시간 스레드의 실행 · 응답 시간(C1 · C2 — 최소 격리 판정) · 실부하 잡무 CPU 사용률(최대 격리 · 최소 CPU 요구사항) | **예** | 실물 PC 에서 한 번에 돌아 기록이 나온다 |
| P9 | 설치 때 적용(Am.1 A3) — 프로필 적용(격리 · 메모리) · 주행 서버 · 에이전트 OOM 보호(`OOMScoreAdjust` · `systemd-oomd` 제외) · 에이전트의 메모리 · 스왑 · PSI 보고와 경고 | 검증은 예 | 설치 드릴 · 에이전트 스위트 |

## 진행

- **P1 Done (#220)** — 실사 = [TASK-195_p1_audit.md](TASK-195_p1_audit.md). 제어 매 tick 잠금 6 · 안전 잠금 2 + `Arc` 할당 1 · 모든 실시간 스레드 상대 `sleep` · 안전 판정 도메인 로직은 깨끗 · 장치 → 안전 · 제어 교환 없음. 판정 대기 = 조이스틱 등급 · attachment 자리 · 소프트웨어 E-Stop 이 안전 스레드에 닿지 않음(§7).
- **P2 Done (#220 `f5a089a6`)** — `core/probe-runtime/src/realtime.rs`. 모델 `[realtime]` 절: `mode` = `auto`(기본 · PREEMPT_RT 에서 모두 먹힐 때만) · `required`(실물 · 하나라도 안 되면 기동 거부) · `off`. 기동 때 `/sys/kernel/realtime` → `mlockall` → 임시 스레드로 SCHED_FIFO + CPU 고정 시험(실패면 메모리 잠금도 되돌림 — 반만 적용 금지) → 프로세스 전역 계획(`OnceLock`). 안전 80 · 장치 I/O 75(장치 · 릴레이) · 제어 70 이 진입 때 제 우선순위 · CPU 고정 · 스택 256 KiB 미리 닿기. CPU 기본 = 커널 격리 CPU(`isolcpus`). **실물 판별 = 설정 `mode`**(커널로 판별하면 비실시간 커널이 깔린 실물이 경고만 남기고 돈다 — R7 이 막으려던 경우). `probe-runtime` 은 `unsafe_code` forbid → deny + `realtime::sys` 에만 allow(`probe-system` 선례). 조이스틱은 걸지 않았다(P1 §7-1).
  - 검증: clippy `-D warnings` × x86_64-linux · aarch64-linux · windows · 단위 10(가짜 플랫폼으로 판정 전 경로) · Docker `rust:1.96-slim`(WSL2 커널 · 비 RT): 테스트 139 · `--cap-add SYS_NICE` 로 SCHED_FIFO 실제 적용(`#[ignore]` 테스트) · `required` = exit 1 거부 · `auto` = `off` 로 정상 종료. **RT 커널 위 활성 경로는 P5 실물 PC 에서.**
- **P3 진행 (#220)** — 교환 도구 `core/probe-runtime/src/exchange.rs`(`d4c78c08`): `latest`(SPSC 트리플 버퍼) · `broadcast`(SPMC — 읽는 쪽마다 트리플 버퍼 칸 · 비실시간 조회는 공용 peek 칸) · 대기 · 할당 · 재시도 없음 · `loom` 전 교차 검사(순서 약화 변이 → Causality violation 확인). 라이브러리 원칙 = 검증된 크레이트 먼저, 아주 가벼운 것만 직접(`triple_buffer` 는 MPL-2.0 이라 직접).
  - 잠금 7곳 → **운영 코드 잠금 0**: 워치 채널 4(자세 · 알고리즘 출력 셋 · `84b1428d`) · 안전 스냅샷(`47f144dd` — 매 주기 `Arc` 할당도 사라짐 · `arc-swap` 퇴장) · 조이스틱 명령(`d439fd40` — 쓰는 권한은 제어 핸들 → 조이스틱 스레드) · 배터리 · 접촉기(`19a9ca1b` — `SafetyInputs::new` 가 `SafetyFeeds` 를 함께 돌려줌, 쓰는 쪽은 하나). 남은 잠금 = 브레이크 스텁(`BrakePort` `&self` 명령 계약 → P7).
  - 주기 대기(`7eb8ffc8`) = 단조 절대 기한(Linux `clock_nanosleep` `TIMER_ABSTIME`) · 놓친 주기는 건너뜀 · 초과는 카운트(첫 번만 로그). 드릴(ignored): 10 ms × 100 tick(일 3 ms) = Linux 컨테이너 **1.000099 s** · Windows 1.0036 s.
  - **#221** `tick_into`(`22093def` — 이벤트를 콜백으로 넘김 · 대기 버퍼 64 미리 확보) · 명령 · 이벤트 · 내비 목표 큐 → `rtrb` SPSC(`6e99dea4` — 이벤트 큐 1024 · 수신자 복제로 둘이던 소비자를 브리지 하나로 · 가득 참은 카운트 · 첫 번만 로그). Linux(execution tier) 드릴 1.000091 s.
  - **#221 ADR-079 ① · ②**(`d23b9ff7`): `probe-robot::alarm` — 카탈로그 51(선언 순서 = 코드 번호 = 비트 · 추가만 · 이름 불변) · 활성 비트맵 512칸(64 B · `Copy`) · `AlarmTable`(카탈로그 기본 등급 + 모델 덮어쓰기 · 기동 때 한 번) · `AlarmFilter`(디바운스 — 흔들리는 원천은 통과 못 함 · 해제는 즉시). `SafetyMonitor::check_alarms` 가 원천마다 코드를 세운다(SoC · 온도 단계 · BMS 19 · 접촉기 12 + 융착 · 위반한 인터록 전부 · `ESTOP_REQUESTED` · `STOP_LATCHED` · `CRITICAL_FAULT`) — `check()` 는 그 최고 등급(기존 382 테스트 그대로 통과 = 등급 동일). 안전 스레드 = 원천 모음 → 디바운스 → 표로 등급 → 스냅샷에 비트맵 사본 · 대표 코드 · 브레이크는 `escalation`(코드) + `enforce`. 제어 = 안전 스레드 비트맵을 런타임 것과 합침(해제 전 주기의 `ESTOP_REQUESTED` 는 가림) → **코드마다 한 번** `AlarmRaised` / `AlarmCleared`(같은 알람 반복 없음 · 같은 등급 다른 알람은 따로). `SafetyAlarm { grade }` 퇴장. 안전 루프 패닉 = `SAFETY_LOOP_STOPPED`.
  - **P3 Done (#221)** — `PositionUpdated` 는 이벤트에서 빠지고 자세 + 속도가 최신값 `MotionSample` 로(`b74a6853` — 연속값은 큐에 넣지 않는다) · 교체 · 거절된 경로 `Vec` 은 반납 링(16)으로 브리지가 해제(`RobotRuntime::start_path` 가 안 쥔 버퍼를 돌려줌) · 비동기 쪽 끝단 = `ControlLink` 하나 · 모델 `[alarms.<코드>]` 등급 · 디바운스 덮어쓰기(`192ec20a` — 모르는 코드는 기동 거부 · 안전 스레드와 런타임이 한 표). 코드마다 값 칸은 소비자가 생기는 ADR-079 ④ 로.
- **P4 Done (#221 `362f79df`)** — ① 할당 가드 = `assert_no_alloc`(BSD-1-Clause): 안전 · 제어 루프의 매 주기 본문을 감싼다. 디버그 · 테스트는 할당 즉시 중단, 릴리스는 no-op. 테스트 바이너리(`probe-runtime` · `probe-tests`)와 디버그 `robot-serve` 가 할당자를 설치. 예외 표시(`permit_alloc`) = 로그 포맷 · 브레이크 포트(`&self` 명령 API → P7) · 반납 링 가득 참. ② clippy 금지 = `probe-runtime` · `probe-robot` 의 `clippy.toml`: `Mutex` · `RwLock` · `Condvar` · std `mpsc` · crossbeam 채널 · `thread::sleep` · `SystemTime::now`(테스트는 크레이트 머리에서 면제). 운영 예외 = tokio 쪽 모듈 둘(attachment · batch) · 장치 복구 경로(P7) · 비 Linux 대기 폴백 — 모두 이유를 단 `expect`. 둘 다 변이로 확인(할당 한 줄 → 테스트 중단 · `Mutex` 하나 → clippy 오류). 디버그 `robot-serve` 기동 · 동작 · 종료 정상. Linux(execution tier) 스위트 + 드릴 1.00008 s.
- **REQ-007 리뷰 처리 (#221)** — 실결함 4 고침(`ccf611f9` · `139b763b`) · 처리 = `members/sage/reviews/review_2026-09-26_004.md` §처리. 이어 Master 결정으로 정지 등급 코드의 등급 낮추기 거절(ADR-079 Am.1). **후속 과제 = 제3자 알람 계약 매뉴얼**(등급 행동 · 정지 등급 규칙 · 분류 · 복구 · 카탈로그 작성 · 코드 불변)을 어떻게 쓰고 배포할지(Master #221 「빡세게 써서 배포하는 방법」).
- **P5 진행 (2026-10-03 · 데스크탑 세션)** — 실물 PC 마련(Master · Ubuntu 26.04 · Ryzen 7 H 255 · 64 GB · NVMe 1 TB + 512 GB × 2). ADR-078 R2 의 **x86-64 기준선**. 절차 · 사양 · 실측 = **[rt_target_pc_guide.md](../rt_target_pc_guide.md)**(스크립트 `deploy/rt-target/`).
  - 됨: SSH 키 접속(`ssh rtpc`) · 설치 직후 점검(RT 커널 = Ubuntu Pro 없이 main 의 `linux-image-realtime`) · 디스크 배정(Master 승인 — `/data/build` · `/data/db`).
  - 됨(이어서): RT 커널 부팅 · 주소 고정(공유기 예약) · 소스 동기화(`git push rtpc` — Master 승인) · Rust 1.96 · `probe-runtime` 152 통과 + 실시간 드릴 둘 RT 커널 위 통과.
- **P6 진행 (2026-10-03)** — 튜닝 전 기준선 · 비교 측정 · 원인 추적(가이드 §5 · §6). 결과로 **ADR-078 Amendment 1**(Master 승인): 플랫폼 인증 · 코어 선택 규칙 · 로봇 메모리 정책 · 스크립트 관리. 스크립트 = `deploy/rt-target/`(README 가 순서 · 규칙).
  - CPU 활용 계획 확정(Master — ADR-078 Am.1 A5 · `docs/hardwares/realtime_cpu_core_planning.md`): 코어 0 = H0 · 1~5 = H · 6 = R · 7 = B(예비) · 형제 비움. **R 배정을 런타임에 앞당겨 구현** — 기본 고정 = 가장 작은 격리 CPU 하나(`realtime_core` · 전에는 격리 CPU 전체). 명시 `cpus` 는 그대로 덮어쓴다.
  - 됨 (#244 · Pulse): 격리 측정(R 75 µs · B 쌍 112~124 µs · 부하 10 분) · 메모리 정책 적용 · 조용한 측정(`quiet-for-measure.sh`) · **모든 CPU 동시 정지 1~2.3 ms 의 원인 = 펌웨어 SMI 묶음**(`watch-stalls.sh` 시각 대조) · **BIOS TPM 끄자 30 분 SMI 0 · 최대 35~100 µs**. 측정 스크립트 수정(격리 CPU 누락 · 디스크 쓰기 상한 8 MB/s). 가이드 §0-4 · §6-3~§6-5.
  - 됨 (#248 · Pulse): TPM 끔 SMI 0 누적 145 분 · 최종 측정 격리 CPU 최대 41~44 µs → 이 PC 는 BIOS TPM 끔으로 **플랫폼 프로필 합격**(가이드 §0-4).
  - **TPM 결정 (#249 Master)**: BIOS 의 TPM 끔은 **필수 설치 절차가 아니다**(이 미니 PC 의 사정 · 제조사 PC 가 모두 같지 않다). 플랫폼 프로필 · 설치 점검에는 가능하면 **TPM 켬 / 끔에 따른 SMI · 지터 검증 결과**를 넣고, 끌지는 그 장비의 측정으로 판단한다. 이번 측정은 이 미니 PC 의 검증 결과로 기록(가이드 §0-4 머리말 · §6-5).
  - 됨 (#249): 설치 점검 「TPM 켬 / 끔」 단계 = `deploy/rt-target/README.md` 8 단계 · `platform-check.py`(측정 둘을 나란히 · 예산 판정 · 이 PC 기록으로 검증 = 켬 부하 격리 1457 µs 불합격 / 끔 44 µs 합격) · 측정 기록 `system.txt` 에 TPM 상태 · `watch-stalls.sh` 의 fsync 를 감시 루프 밖으로(SMI 묶음의 다음 정지를 놓치던 사각).
  - 다음: P7.
- **리뷰 = [REQ-007](../../members/sage/requests/REQ-007_task195_realtime_path.md)**(P1~P4 · ADR-079 ① · ②). 남은 것 = P5 · P6(실물 PC) · P7(버스 포트 · 장치 복구 분리 · 브레이크 명령 API).
