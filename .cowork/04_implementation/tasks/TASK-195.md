# TASK-195 — 주행 서버 실시간 경로 (ADR-078)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress — P1~P6 Done**(P1~P4 #221 · 리뷰 REQ-007 · P5 · P6 #240 ~ #249 · TPM = 장비마다 측정으로 판단 #249 Master) · **P7 장비 없이 되는 데까지 Done**(#250) · **남은 것 = P7 `ethercrab` 어댑터 + 실기 드릴**(트리거 = EtherCAT 장비 도착) · **P8 인증 자동화 · P9 설치 때 적용**(실물 PC · Pulse) |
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
| P9 | **◐ #280 — P9a Done · P9c 에이전트 보고 Done · 남음 = P9b · P9c Solution 판정 · 화면(아래 §진행)** · 설치 때 적용(Am.1 A3) — 프로필 적용(격리 · 메모리) · 주행 서버 · 에이전트 OOM 보호 · 에이전트의 메모리 · 스왑 · PSI 보고와 경고. **#278 Pulse 확인: 주행 서버를 띄우는 것은 에이전트 감독(`servers/agent/src/supervise.rs`)이고 systemd 유닛이 없다 → OOM 보호는 에이전트가 한다(메인 몫)**: 감독 대상 주행 서버 `oom_score_adj`(예 −900) · 에이전트 자신 보호 · `systemd-oomd` 정리 대상에서 둘 빼기 · 메모리 · 스왑 · PSI 보고와 경고. Pulse = RT PC 확인 드릴(메모리 압박 때 정리되는 쪽이 부가 프로세스인지) | 검증은 예 | 설치 드릴 · 에이전트 스위트 |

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
- **P7 진행 (#250 · Pulse)** — 버스 포트 앞의 정리 둘 Done + 버스 마스터 검토.
  - **브레이크 명령 API** `2602e0dc`: 안전 루프는 브레이크를 부르지 않는다 — 전체 정지 주기마다 「체결 요구」를 원자 변수에 쓰고 고장 분류를 읽기만 한다. 브레이크 드라이버는 제 장치 스레드(`RobotProcess::attach_brake`)가 가지고, 다음 쓰기에 `Engaged` 를 싣고 텔레메트리의 고장을 돌려보낸다. `BrakePort` 명령 = `&mut self` · 스텁 `Mutex` 퇴장 · **안전 루프 `permit_alloc` 예외 퇴장**(남은 예외 = 로그 하나) · 새 코드 `BRAKE_CONTROLLER_COMM_LOSS`(Danger) · 장치 스레드는 종료 뒤 한 번 더 쓰기(종료 때 체결). 실제 지연은 늘지 않는다 — 실 드라이버도 버스 I/O 를 제 스레드에서 하므로, 드라이버 안에 숨던 스레드 간 전달을 밖으로 꺼낸 것. `with_brake` · `BrakeBinding` 퇴장. 변이 = 종료 뒤 쓰기를 빼면 프로세스 시험 · MS-010 시험 실패.
  - **장치 연결 복구 분리** `623a8b54`: 연결형 장치 스레드는 실시간 밖에서 시작해 연결된 뒤에만 장치 I/O 우선순위 · 실시간 CPU 로 오르고, 복구(연결 · 재시도 대기 · 리셋 · 오류 대기) 전에 내려온다(`realtime::step_down` = SCHED_OTHER + 잡무 CPU = 온라인 − 격리 − 실시간 CPU). 주기 경로는 그대로. 검증 = 기록 장치로 「연결 · 끊기는 늘 실시간 밖 · 읽기는 늘 안」(끊기 앞 내려오기를 빼면 실패) · 실행 티어(SYS_NICE)에서 SCHED_FIFO 스레드가 SCHED_OTHER · 다른 CPU 로 내려옴. 스레드를 둘로 나누는 안(드라이버 소유권을 복구 스레드로 넘김)은 택하지 않았다 — 같은 효과에 드라이버 왕복과 스레드가 장치마다 하나씩 더 든다.
  - **버스 마스터 검토**(#248 Master 「기록해 두고 나중에」) — 결론 = **지금 바꾸지 않는다 · 자리는 이미 맞다.**
    - 안전 쪽 계약(장치마다 Copy 스냅샷 · 대기 없는 교환 · 장치마다 박동 · 침묵 알람)은 버스 마스터가 와도 그대로다. 바뀌는 것은 장치 쪽뿐 — 장치마다 스레드 대신 버스 스레드 하나가 한 주기에 모든 슬레이브를 교환하고, **슬레이브마다 지금과 같은 `publish` 클로저**(BMS feed · 스캐너 feed · 브레이크 `cycle`)를 부른다. 붙이는 자리 = `DeviceManager::add_publishing` 의 버스판(`add_slave`).
    - 얻는 것: 한 버스 주기 = 한 시점의 값(지금은 장치마다 따로 읽어 안전 루프가 BMS 와 접촉기를 다른 시점으로 섞을 수 있다 — 디바운스가 흡수해 결함은 아님) · 실시간 CPU 위 스레드 수 감소 · CPU 계획의 B 코어(버스 마스터 자리)에 버스 스레드 하나.
    - 박동은 **슬레이브마다** 그 슬레이브 교환이 성공했을 때만(EtherCAT 이면 working counter) — 그래야 침묵 알람이 장치 단위로 남는다. 복구는 버스 단위(링크 · 슬레이브 상태 기계)이고 이번 `step_down` 이 그대로 맞는다.
    - 버스 밖 장치(직렬 BMS · TCP 스캐너 · CAN 따로)는 지금처럼 장치 스레드 — 둘이 함께 산다.
  - **EtherCAT 마스터 포트** — **Master 결정(#250)**: ① 마스터 구현 = **순수 Rust**(후보 `ethercrab` 0.7.1 · MIT OR Apache-2.0 · Linux raw socket + io_uring) ② 시험할 EtherCAT 슬레이브 · 전용 NIC = **지금 없음** → 실기 검증은 장비가 들어온 뒤. 이어 Master 「만들자」 → **장비 없이 시험할 수 있는 데까지 Done**(ADR-006 Am.1):
    - `f9a64edc` 버스 실시간 등급 — `ThreadClass::Bus`(기본 85 · 안전 위) · **B 코어** = R 물리 코어 밖의 가장 작은 격리 CPU(`thread_siblings_list` 로 형제 판별 · 없거나 못 읽으면 R 을 함께) · `[realtime] bus_priority` · `bus_cpus`.
    - `64ab1676` 포트 — `FieldbusPort`(`Connectable` · 주기 = 교환 · `slave_ok` = 그 교환이 운전 상태로 실어 왔나 — `ethercrab` `tx_rx` 의 슬레이브별 상태와 맞춤 · `slave_io`) · `BusSlave`(decode · encode) · `StubFieldbus` + 핸들.
    - `8c44ce46` 런타임 — `RobotProcess::attach_fieldbus` · `bus_{bms,contactor,safety_scanner,brake,operating_switch}`(장치 스레드와 **같은 publish 함수** — `attach_*` 를 publisher 생성 + 붙이기로 나눔) · 슬레이브마다 박동 · 침묵 코드 · 같은 위치 두 번 거부. 관통 시험 = 스위치 입력 → 모드 · E-Stop → 브레이크 출력 · 빠진 슬레이브만 알람 · 링크 끊김 → 복구 · 종료 교환에 체결. 변이 = 실리지 않은 슬레이브도 돌리면 실패.
    - `af570ef4` 장치마다 스레드를 띄우던 릴레이 경로(`spawn_relay` · `SensorUpdateTask`) 퇴장 — 운영 사용처 0.
    - 검증: Windows · Linux 실행 티어 모두 `probe-runtime` 174 · `probe-device` 455 · clippy · SCHED 시험 둘.
  - **남은 것 = `ethercrab` 어댑터 + 실기 드릴** — 트리거 = EtherCAT 장비(슬레이브 · 전용 NIC) 도착. 어댑터 = `plugins/devices/` 에 `FieldbusPort` 구현(비동기 `tx_rx` 를 버스 스레드 안에서 · 슬레이브 상태 → `slave_ok`) · 드릴 = 버스 주기 지터(C3) · B 코어 실측.
- **P8 진행 (#278 · Pulse)** — 인증 자동화 코드 Done · 실물 PC 한 번에 돌아 기록이 나옴.
  - `0d77e434` 실시간 스레드 틱 계측(`probe_runtime::tick_stats` — 깨어남 · 실행 · 응답 시간 · 무잠금 · 무할당 히스토그램 · `TickTimer` 한 곳 · 안전 · 제어 · 장치 · 버스 마스터) + `robot-serve` `PROBE_TICK_REPORT`. `4ee15229` · `86e23e3d` · `8e61f458` `deploy/rt-target/certify.sh`(cyclictest 무부하 · 부하 → 추적(sudo 되면) → 주행 서버 무부하 · 부하 · `--quick` = 설치 확인 5 분 · 컨테이너가 떠 있으면 거부) + `certify-report.py`(C1 · C2 판정 · 플랫폼 식별 → `profile.md`).
  - 실물: `--quick` 합격(15:01) · 전체 `2026-10-10-full` 합격 → **`2026-10-10-full2` 합격이 대신한다**(추적 단계까지 무인 · 모든 부하 단계 같은 부하 · 리뷰 003 · 004 고침 뒤) — 숫자 = [rt_target_pc_guide.md](../rt_target_pc_guide.md) §0-4. 무부하 B 코어 쌍 99.9 % 125 – 136 µs 는 그 뒤 두 번 재현되지 않은 관찰.
  - 남은 것: 추적 단계를 sudo 암호 없이 돌리는 방법(지금은 기록에 「건너뜀」) · 주행 부하(관제 작업을 받아 달리는 동안)의 측정 · 알고리즘 실부하 전에는 잡무 CPU 사용률이 의미 없음(A5).
- **리뷰 = [REQ-007](../../members/sage/requests/REQ-007_task195_realtime_path.md)**(P1~P4 · ADR-079 ① · ②). 남은 것 = P5 · P6(실물 PC) · P7(`ethercrab` 어댑터 · 실기 드릴 — 장비 도착 뒤).
- **P9 진행 (#280)** — Master 「그렇게 가자」(분할 = P9a 지금 · P9c 에이전트 보고 지금 · P9b · P9c Solution 판정은 등재만).
  - **P9a Done** — 매니페스트 선택 칸 `memory_protected`(ADR-048 Am.7): 에이전트가 띄운 직후 `oom_score_adj` 를 쓴다(보호 −900 · 나머지 0 — 자식이 부모 값을 물려받으므로 0 도 쓴다) · 에이전트 자신 기동 때 −900 · 권한이 없으면 경고 + 그대로 기동 · 리눅스 밖 = 아무것도 안 함(`servers/agent/src/oom.rs`). 검증 = **WSL**(Ubuntu 24.04 · 6.18 · systemd): 에이전트 스위트 · 보통 프로그램은 에이전트 값과 무관하게 0 · 보호 프로그램 = root 면 −900 · root 아니면 그대로 기동 · **root + 500 MB cgroup 드릴**(300 MB 보유 대 끝없이 자라는 쪽 — 보호 없으면 보유 쪽 · 보호하면 자라는 쪽이 정리) · 보호를 빼는 변이에서 드릴 실패.
  - **〔드릴에서 발견〕 systemd `OOMPolicy=stop`(기본)** — 커널이 유닛 안의 프로세스 하나를 정리하면 systemd 가 유닛 전체를 멈춘다. 에이전트가 띄운 프로그램은 에이전트의 cgroup 안이므로, 부가 프로그램 하나의 OOM 이 에이전트와 주행 서버를 함께 멈춘다 → **P9b 의 에이전트 유닛에 `OOMPolicy=continue` 필수**(+ `OOMScoreAdjust=-900` · `ManagedOOMPreference=omit`).
  - **P9c 에이전트 보고 Done** — `probe-system` `MemoryIndicators.pressure`(리눅스 `/proc/pressure/memory` `some avg10` · I/O PSI 파서 공유) · `HostIndicators` 에 `optional double swap_in_use_ratio = 10` · `memory_pressure = 11`(비율 · 없음 ≠ 0 · 없어도 읽기 실패가 아님).
  - **남음** — **P9b** 에이전트 유닛(설치 형태 = TASK-193 R9 배포 문서 · ADR-083 호스트 키트와 함께) · **P9c Solution 판정 · 경고 · 화면** — Solution 은 지금 `HostIndicators` 의 값을 보관하지 않는다(revision · `degraded_reason` 만). 보관 · 문턱(`probe-system` 권장 문턱 표가 출발점) · 어디에 보일지(디자인 요청) 결정 필요 · Pulse RT PC 확인 드릴(PREEMPT_RT 위 같은 드릴).
  - **주행 서버 릴리즈 매니페스트(Pulse · Master 「권고대로」)** — `servers/robot/probe-manifest.json`: `probe-robot` · `robot-serve` · 인자 = 로봇 모델 `/etc/probe/robot/model.toml`(패키지 밖 — 로봇마다 다른 데이터라 업데이트 · 되돌리기가 건드리지 않게) · `peer_port` 21101 · `memory_protected: true`. 시험 = 에이전트 `the_drive_server_manifest_is_protected_and_names_the_robot_model`(파일이 없으면 주행 서버가 기동을 거부한다는 한 줄 · 실제로 경로를 밝히고 종료 1) · 주행 서버 `the_release_manifest_matches_the_default_package_and_port`(기본 패키지 이름 · 하위 축 포트와 대조). 이 템플릿을 릴리즈 압축 뿌리에 넣는 패키지 빌드는 아직 없다.
  - **📋 이월 — 로봇 모델 파일 `/etc/probe/robot/model.toml` 을 누가 놓는가**(Master) — 설치 키트 · 첫 설치 절차 · 관제/Solution 배포 중 어디가 놓고 바꾸는지 미정. 트리거 = P9b 에이전트 유닛 · 설치 형태(TASK-193 R9 · ADR-083 호스트 키트)를 정할 때 또는 주행 서버 릴리즈 패키지를 처음 만들 때. 그 전에는 매니페스트대로 설치하면 주행 서버가 기동을 거부한다.
