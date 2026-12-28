# TASK-208 — 에이전트 관리 프로그램 자동 시작

| 항목 | 값 |
|---|---|
| 상태 | **Done (#285) — S1 – S5 · 리뷰 2026-10-11 002 처리 · R5 e2e 통과 · 전체 게이트 초록** · 설계 승인(Master 「권장안대로 · 에이전트는 멀티 OS · 에이전트 재시작 때 프로세스 목록을 보고 다시 띄울지는 옵션」) · 첫 지시 「자동 시작 · 지연 · 순서를 설정으로 · 기록된 대로만 · Solution 이 관리 · 공통 설정은 네트워크로 전파 · 하나만 다르면 그 에이전트만 오버라이드」 |
| 담당 | Forge + Lux(콘솔) + Sage |
| 유래 | TASK-195 P9b(#282) 조사 — 호스트를 다시 켜면 주행 서버를 띄우는 주체가 없다(에이전트는 기동 때 원장 프로그램을 띄우지 않고, 시작은 콘솔의 사람 조작뿐) |
| 근거 | ADR-048(원격 SW 운영 · Am.7 유닛) · ADR-083(에이전트 = 수행자) · 재기동 옵션 선례(마이그레이션 0080 · `Configure` · `resend_drifted_options`) |

## 1. 구조

```mermaid
flowchart LR
  subgraph Solution
    PKG["패키지 공통값<br/>(sw_packages 단위)<br/>autostart · delay · order"]
    INST["설치본 덮어쓰기<br/>(sw_instances 단위 · 칸마다 비울 수 있음)"]
    EFF["유효값 = 설치본 ?? 패키지 ?? 기본(끔)"]
    DRIFT["드리프트 재전송<br/>(재기동 옵션과 같은 길)"]
    PKG --> EFF
    INST --> EFF
    EFF --> DRIFT
  end
  subgraph Agent["에이전트 (호스트마다)"]
    LEDGER["managed.json<br/>항목마다 autostart · delay · order"]
    BOOT["부팅 시퀀스<br/>호스트 부팅마다 한 번"]
    LEDGER --> BOOT
  end
  DRIFT -- "Configure(유효값)" --> LEDGER
  LEDGER -- "HealthReport.managed 에 지닌 값" --> DRIFT
  BOOT -- "순서대로 Start" --> PROG["관리 프로그램"]
```

```mermaid
sequenceDiagram
  participant OS as 호스트 부팅
  participant A as 에이전트
  participant G1 as 순서 10 묶음
  participant G2 as 순서 20 묶음
  OS->>A: systemd 가 에이전트 기동
  A->>A: 이번 부팅의 첫 기동인가? (OS 마다 부팅 식별 · Q9)
  Note over A: 아니면 = 에이전트만 재시작 → 프로세스 목록에 있으면 그대로 · 없으면 옵션이 켜진 것만 띄움(Q10)
  A->>A: autostart = 켬 인 항목만 · order 오름차순 묶음
  A->>G1: 각자 delay 만큼 기다렸다가 Start
  G1-->>A: 준비(Alive ready) · 하위 축이 없으면 띄운 순간
  Note over A,G1: 상한(예: 60 s)을 넘기면 경고 남기고 다음 묶음으로
  A->>G2: 각자 delay 뒤 Start
```

## 2. 결정할 것 (권고)

| # | 무엇 | 권고 | 근거 |
|---|---|---|---|
| Q1 | 공통값의 단위 | **패키지(SW 종류)마다** — 「주행 서버는 켬 · 5 s · 순서 10」을 한 번 정하면 그 패키지를 가진 모든 호스트에 간다 | 설정은 프로그램에 대한 것이다. 「에이전트 공통」만으로는 어느 프로그램인지 말할 수 없다 |
| Q2 | 덮어쓰기의 단위 | **설치본(에이전트 × 패키지)마다 · 칸마다** — 지연만 바꾸면 나머지는 공통값을 따른다. 덮어쓰기를 지우면 공통값으로 돌아간다 | 「그 에이전트만」을 정확히 가리키는 행이 이미 있다(`sw_instances`). 운영 덮어쓰기 선례(ADR-068)도 「지우면 원래 값」 |
| Q3 | 아무것도 기록되지 않았을 때 | **띄우지 않는다** | 「기록된 대로만」. 새 패키지는 사람이 공통값을 정해야 자동 시작한다 |
| Q4 | 언제 자동 시작하나 | **호스트 부팅마다 한 번** — 에이전트만 재시작한 때는 Q10 을 따른다 | 유닛이 `KillMode=process` 라 에이전트 재시작 뒤에도 프로그램은 살아 있다. 사람이 정지한 프로그램을 에이전트 업데이트가 되살리면 안 된다 |
| Q5 | 순서와 지연을 함께 쓰는 법 | 순서 오름차순 묶음 · 같은 번호 = 함께 · **앞 묶음이 준비(Alive ready)되면 다음 묶음 차례** · 지연 = 자기 차례가 온 뒤 기다리는 시간 | 순서가 있는 이유는 의존(DB 뒤 관제)이다. 띄운 순간만 보면 순서는 지연과 다를 바 없다 |
| Q6 | 앞 묶음이 준비되지 않으면 | **상한(권고 60 s)을 넘기면 경고를 남기고 다음 묶음으로** · 실패한 프로그램은 상태 보고 + 재기동 옵션대로 | 하나가 막혀도 나머지(특히 주행 서버)는 일어나야 한다 — 무기한 대기 금지 |
| Q7 | Solution 이 닿지 않을 때 | 에이전트가 지닌 값(`managed.json`)대로 한다 | 무선 원칙 — 로봇은 Solution 없이 일어나야 한다 |
| Q8 | 전파 | 재기동 옵션과 같은 길 — `Configure` 에 세 칸을 더하고, 에이전트는 지닌 값을 보고에 싣고, Solution 은 다르면 다시 보낸다. 꺼져 있던 에이전트는 다시 붙을 때 받는다 | 이미 있는 연결이다. 「한 번 설정 → 모든 에이전트」가 이 드리프트 고리로 성립한다 |

| Q9 | 부팅 식별 (멀티 OS) | **OS 가 주는 부팅 단위 값만 쓴다**: 리눅스 `/proc/sys/kernel/random/boot_id` · macOS `kern.bootsessionuuid` · Windows 재부팅 때 사라지는 휘발성 레지스트리 키(`REG_OPTION_VOLATILE` · 서비스 = `HKLM` · 관리자 아닌 실행 = `HKCU`). 앞 둘은 데이터 폴더의 지난 값과 대조하고, Windows 는 키가 이미 있으면 같은 부팅. 읽지 못하면 「에이전트 재시작」으로 본다(Q10) | 벽시계로 계산한 부팅 시각(지금 − 가동 시간)은 쓰지 않는다 — 시간 동기화(ADR-080)가 벽시계를 옮기면 같은 부팅을 새 부팅으로 읽고, 사람이 정지한 프로그램을 되살린다(단조 시계 원칙). OS 별 코드는 Windows FFI 를 이미 허용하는 `probe-system` 에 둔다 |
| Q10 | 에이전트 재시작(같은 부팅) | **자동 시작 대상만 프로세스 목록을 검사한다**(`probe-system` `process_matches` = pid + 실행 파일 이름 · pid 재사용을 이름으로 막는다). 돌고 있으면 그대로 둔다 · 없으면 **옵션 `autostart_after_agent_restart`**(기본 끔)가 켜진 것만 순서 · 지연대로 띄운다. 옵션도 Q1 · Q2 처럼 공통값 + 덮어쓰기 | Master 「재시작할지 말지는 옵션」. 기본 끔 = 사람이 정지한 프로그램을 에이전트 업데이트가 되살리지 않는다 · 켜면 「에이전트가 죽은 사이 죽은 주행 서버」도 일어난다 |
| Q11 | 멀티 OS 일반 | 에이전트의 판단은 리눅스 · Windows · macOS 에서 같은 뜻이어야 한다 — 프로세스 검사 · 부팅 식별 · 준비 확인(하위 축 `Alive`)은 모두 OS 를 가리지 않는 경로로. 에이전트를 OS 기동 때 띄우는 것은 OS 몫(리눅스 = systemd 유닛 · Windows 서비스 = TASK-193 R13 · macOS = launchd) | Master 「에이전트는 설계 시 멀티 OS 에 대응」 |

## 진행

- **S1 · S2 Done (#282 `34b11e03`)** — `probe-system` `boot::check_boot`(리눅스 `boot_id` · macOS `kern.bootsessionuuid` · Windows 휘발성 키 `HKLM` → `HKCU` · 대조 로직은 OS 독립 함수) · 에이전트 `autostart` 모듈(설정 · 계획 · `Launcher` 위 실행기 · 상한 60 s · 준비 확인 500 ms) · `AgentControl` 실행자(이번 실행에서 다룸 · 하위 축 응답 · pid + 실행 파일 이름) · `Configure` · 보고 · 설치가 옵션을 이어받음 · `agent.proto` `AutostartOptions`. 검증: 에이전트 185 · `probe-system` 39(Windows 실제 휘발성 키 · 리눅스) · 변이 다섯 모두 잡힘 · WSL 드릴 `agent_autostart.sh`(출하 유닛 · 부팅 · 에이전트 재시작 둘 · 두 번째 부팅) PASS · 남은 것 0.
- **S3 Done (#282)** — 마이그레이션 0101(패키지 칸 넷 NOT NULL 기본 끔 · 설치본 칸 넷 NULL = 따름 · 범위 CHECK) · `entities/sw_autostart.rs`(유효값 · 패키지 · 설치본 GET/PUT · 감사 · 패키지 저장 = 그 패키지의 모든 설치본에 곧바로 보냄) · `send_options` 가 설정까지 싣는다 · 드리프트에 설정 비교(보고하지 않는 옛 에이전트 = 드리프트 아님) · 권한 = Administrator(재기동 옵션과 같은 단계 · `authz_sweep` 표). 검증: `sw_autostart` 2 · `agent_reporting` · `authz_sweep` · 변이 셋 잡힘(범위 검사 변이는 처음에 살았다 — DB CHECK 가 같은 422 를 내서. 시험이 칸 이름 문구까지 보게 함) · DB = `probe_solution_wsl_test`(Pulse 가 쓰지 않는 DB — 공용 `probe_solution_test` 는 Windows 게이트 때 Master 확인 뒤).
- **S4 Done (#284)** — 회신 38 구현. 서버: 마이그레이션 0102 — 목록 행에 값을 싣는다(`sw_packages_list.autostart` = 공통값 · `sw_instances_list.autostart` = 유효값, 에이전트가 띄우지 않는 행 = NULL · `autostart_overridden` = 덮어쓴 칸 이름) · 설치본 목록 필터 `agent_instance_id`(같은 호스트). 화면이 여러 행을 한 번에 읽는 세 자리(목록 열 · 「이 호스트 — 앞 · 함께 · 뒤」 · 저장 확인의 「그대로인 설치본」)가 이 칸으로 선다. 콘솔: `swAutostart.ts`(순수 함수) · `SwAutostartSection.tsx`(두 카드 공용) · 패키지 카드(칩 「호스트 n대」 · 다른 패키지 이웃 줄 · 저장 확인 대화) · 설치본 카드(칸마다 「이 설치본만」 스위치 · 「공통값 n」 · 이 호스트 이웃 줄 · 저장 알림) · 설치본 목록 「자동 시작」 열. **편집 = 카드의 「편집」 토글 하나**(시안은 구역마다 편집 버튼 — 같은 카드의 재기동 옵션과 같은 꼴 · 규칙 1 · 13) · 패키지 카드는 Administrator 가 누르면 자동 시작만 열린다(제조사 · 설명 = Developer). 에이전트 패키지 = 설치본에 에이전트 행이 있는 패키지 → 구역 없음. 검증: Solution `sw_autostart` 3 · vitest 458(새 8) · e2e 157(새 1 · 변이 둘 잡힘 — 그대로인 설치본 목록 비움 · 설치본 저장 건너뜀) · DB = `probe_solution_wsl_test` · e2e 는 새 DB `probe_solution_e2e_main`(개발 DB 에 0102 를 올리지 않으려고).
- **리뷰 2026-10-11 002 (REQ-059 · #284)** — 여섯 모두 실결함 · 고침: R1 · R2 `b67874c7`(차례가 오면 설정을 다시 읽음 · 이미 돌고 있는 것도 준비를 기다림) · R3 · R6 `19159892`(읽지 못한 기록 = 모름 · Windows 두 하이브) · R4 `9030a2eb`(Configure 5 초 상한 · 16 대씩 함께) · R5 `7de0ee54`(패키지 저장 실패 알림). 변이 여섯 모두 잡힘. **R5 e2e 는 아직 돌리지 않았다** — Pulse 가 로컬 스택 · `probe_solution` 으로 드릴 중.
- **S5 Done (#284)** — `deploy/README.md` 자동 시작 절(차례가 오면 다시 읽음 · 준비 관문 · 콘솔 자리 · 보내기 상한 · 읽지 못한 기록 · Windows 키 자리) · ADR-048 Am.8 「보강 (#284)」 다섯 줄.
- **마감 (#285)** — R5 e2e = `sw-packages.spec.ts:319` 통과(서버가 저장을 503 으로 거절 → 「요청이 실패했습니다」 · 편집 유지 · 다시 저장) · 전체 e2e 156 통과 · skip 1(실 order-sim 시험) · 게이트 = Windows gates.py 전부(`8c16b765`) · WSL 전체(`47982670` · 워크스페이스 3,678) · Windows 축소판(`47982670`).
- **곁 확인 (#282 Master 「다른 MS · TASK 에 같은 계획이 있었을 수도」)** — 같은 계획은 없었다. 이웃 셋: ① 기능 명세 S-AGT-01 「에이전트 부팅 후 자동 시작」 = 에이전트 자신(TASK-195 P9b 유닛) ② US-003 수용 기준 「시뮬레이션 모드 시작 시 관제 + 시뮬레이션 서버 자동 기동」 = 트리거가 솔루션 시작이고 아직 구현되지 않았다(솔루션 시작은 관제 설치본 검사와 로봇 인계만 하고 에이전트에 프로그램 시작을 보내지 않는다 — 관제 · 시뮬레이터가 이미 돌고 있어야 한다 · `solutions.rs` `start`) — 둘이 같은 프로그램을 띄워도 에이전트는 이미 도는 것을 건너뛴다 ③ TASK-150(Planned · 배포 개방성)의 매니페스트 「의존성」 = 시작 순서와 같은 뜻을 다르게 적을 수 있다 — TASK-150 을 열 때 의존성에서 순서를 끌어낼지 정한다.

## 3. 슬라이스

| S | 무엇 | 검증 |
|---|---|---|
| S1 | `probe-system` 부팅 식별(리눅스 · macOS · Windows) · 에이전트: `ManagedEntry` 네 칸(autostart · delay · order · after_agent_restart) · 부팅 시퀀스(첫 기동 판정 · 묶음 · 지연 · 준비 대기 · 상한 · 재시작 때 프로세스 검사) · `Configure` · 보고에 지닌 값 | 단위 시험(순서 · 같은 번호 · 지연 · 상한 · 같은 부팅 = 옵션대로 · 돌고 있으면 안 띄움) · Windows · WSL 양쪽 실행 · WSL 드릴(실제 유닛 · 지난 boot id 를 바꿔 부팅 흉내) |
| S2 | 계약: `agent.proto` `ConfigureCommand` · `ManagedSoftware` 네 칸(없음 = 「모름」 — 옛 에이전트 · 옛 Solution 섞임) | 섞인 버전 두 방향 시험 |
| S3 | Solution: 마이그레이션(패키지 공통값 · 설치본 덮어쓰기 칸) · 유효값 · 드리프트 재전송 · API | 통합 시험(공통값 하나 바꿈 → 두 에이전트 모두 받음 · 덮어쓴 하나만 다름 · 덮어쓰기 지움 → 공통값) |
| S4 | 콘솔: 패키지 화면의 공통값 · 설치본 화면의 덮어쓰기(「공통값 따름」 표시) — 디자인 요청 | e2e |
| S5 | 문서: `deploy/README.md` · ADR-048 개정 | — |
