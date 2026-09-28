# TASK-197 — 에이전트 = 수행자 (MCP 처럼 자기 일만 · 수정할 일이 거의 없게)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#229) — A0 · A1 Done(드릴 개편 남음)** — ADR-083 · Master 「승인」 |
| 담당 | Forge + Sage |
| Milestone | MS-008 · MS-005 |
| Intent | INT-006 · INT-008 |
| 유래 | #228 Master 원칙 「에이전트는 수행만 · 판단은 Solution」 → #229 Master 「에이전트는 마치 MCP 처럼 자기 할 일만 하는 애플리케이션으로 · SW 업데이터들이 그렇듯이 수정할 일이 거의 없게」 |
| 관련 | ADR-047 · ADR-048 · ADR-080 · ADR-081 D9 · TASK-193 R11c · 리뷰 2026-09-28 001 R1 · R4 · **TASK-065**(OTA 파이프라인 「Safety Check → Install → Health Check」 · In Progress — I-w 의 원래 자리) |
| 경위 | 에이전트 본체는 MS-008 · TASK-064(#142~#157) · TASK-065 로 INT-006 을 따라 만들었다. 표류는 그 뒤 **다른 Task 가 에이전트를 빌려 쓴 자리**에서 났다 — TASK-194(시간 · #221) · TASK-193(DB 복귀 · #227)이 호스트에서 할 일을 에이전트에 얹었고, 그때 INT-006 비목표(관리 SW 내부 로직)와 대조하는 절차가 없었다. A5 얼림 규칙(에이전트 rpc 추가 = ADR)이 그 대조를 강제하는 장치다 |

## 1. 목표 한 줄

에이전트를 **한 번 크게 고치고 얼린다**. 에이전트에는 원시 동작만 남기고, 판단은 Solution(또는 관제)으로 옮긴다. 제품 지식(PostgreSQL · 관제 원장 · 시간 정책)은 **서명된 패키지**로 옮겨서, 기능이 바뀌면 에이전트가 아니라 패키지를 업데이트한다.

## 1-b. 처음 정의 (INT-006 · 개념 설계)

- 「장치별 SW 의 버전 관리 · 업데이트 배포 · 실행 상태 관리를 맡는 **경량 데몬**」 · 「단순 프로세스 관리자가 아니라 관리 대상 SW 와 양방향 통신하는 **코디네이션 계층**」(헬스 전파 · 「지금 멈춰도 안전한가」 질의).
- 비목표 = 「관리 대상 SW 내부의 비즈니스 로직 — **에이전트는 SW 의 라이프사이클과 헬스만 관여**」 · 기준정보와 배포 명령은 Solution(INT-001).
- 요구 AGT-001~009 = 등록 · 목록 보고 · ZIP 수신과 설치 · 안전 확인 뒤 업데이트 · 진행 보고 · 실행/정지/재시작 · 헬스 보고 · 롤아웃 채널 · 「자동 롤백 **또는** 배포 중단 신호 보고」.
- 개념 설계 원문(`imported_context/probe_concept_design.md`) 대조 (#229):
  - §1.1.5 · §99.25 = 「설치 · 업데이트 · 실행 상태 관리 · 패키지 수신 · 목록 보고 · 안전 규칙 기반 업데이트」 — 도구 모양과 맞다.
  - §8.3 Step 4 · 발명신고서 초안 「능동형 OTA」의 「에이전트의 자율 판단」 — **Master 해설(#229)**: 에이전트가 스스로 안전을 판정한다는 뜻이 아니다. 에이전트가 관리 SW 에 「너 안전하니? 업데이트해야 하는데 안전해지면 알려줘 — 기다릴게」 → (기다림) → 「안전하다고 했으니 이제 너를 종료하고 업데이트할게」로 진행하는 것을 그렇게 표현했다. 즉 **판단은 관리 SW 가, 에이전트는 묻고 기다리고 수행한다** — 이번 원칙과 같은 모양이다.
  - 구현과의 차이 = **「기다린다」가 없다**. 지금 `Install` 은 `QuerySafety` 를 한 번 묻고 거절이면 곧바로 실패로 돌려준다(`install.rs:424-430` → Solution `sw_update_installer.rs:209` 는 `failed` 로 기록 · 아무도 다시 시도하지 않는다). 관리 SW 가 보낸 `retry_after_secs` 는 화면 문구에만 쓰인다. 로봇은 관제가 서비스 지점에 세운 뒤(`RobotReadyForUpdate`) 설치 명령이 오므로 대개 첫 질문에 통과하지만, 관제 · 서버 같은 다른 관리 SW 는 거절되면 그걸로 끝이다 → **I-w 로 채운다**(§5).
  - §8.4.2 「업데이트 중 서버 연결이 끊기면 롤백 후 이전 버전 유지」 = 설치 원자성 — 유지.
  - §8.4.3 「주행 SW 자동 재시작(최대 3회) · 실패 시 관제에 재시작 실패 보고」 = 재기동은 에이전트 · 그 뒤는 **보고** — M-a 와 맞다.
  - §21 「자동 중단/롤백 트리거 = 에이전트 헬스체크 실패 또는 Crash Loop 감지 · **모든 승격 · 중단 · 롤백 결정은 Event Log 와 감사 로그에**」 — 되돌림 결정은 중앙 기록 대상이다 → M-a(Solution 이 정하고 기록)와 맞다.
  - §8.3 Step 3 「솔루션 서버가 스케줄에 따라(즉시 또는 예약) 전송」 — 스케줄의 주인은 Solution. ⑤ 는 Solution 이 정한 스케줄을 에이전트가 보관 · 실행하는 것(Solution 이 없어도 도는 몫만)이라 주인은 그대로다.
- 그 뒤 붙은 것 = 시간 동기화(ADR-080 · #221) · DB 복귀(ADR-081 D9 · #227). 둘 다 처음 정의의 비목표(관리 대상의 내부 로직)에 걸친다 — 이번 재편이 처음 정의로 돌아가는 셈이다.

## 2. 실사 (#229 · 감사 = 분석 에이전트 · 주 세션 확인)

| 축 | 지금 모양 | 판정 |
|---|---|---|
| 관리 SW 축 — `GetStatus` · `GetHostInfo` · `Stage` · `Install` · `Control` · `Configure` | 매니페스트가 데이터이고 특정 제품 이름이 없다(`manifest.rs:1-5`). 호출자가 무엇을 언제 할지 정한다 | **이미 MCP 도구 모양** — 유지 |
| DB 복귀 — `SetDatabaseRole` + `dbrole.rs` · `dbwatch.rs`(1,069줄) + `sqlx` | 역할만 받고 5 s 마다 두 DB 를 읽어 **스스로 판정 · 되감기 · 원장 기록** | **판단 + 도메인 결합(높음)** · 리뷰 R1 · R4 가 이 자리에서 났다 |
| DB 복귀 명령 — `DatabaseControl.stop/start/rewind/basebackup` | 호출자가 준 argv 를 그대로 실행(`dbwatch.rs:163-185`) | **보안 결손** — 사실상 `RunCommand` 표면 |
| 시간 — `SetTimeRole` · `ResyncTime` · `GetTimeStatus` + `timesvc.rs`(707줄) | 역할은 Solution 이 정하지만 ADR-080 정책(`local stratum 10` · `makestep` · w32time 레지스트리 · 방화벽 규칙 이름)이 코드에 있다 | **도메인 결합(중간)** · 기능마다 rpc 와 모듈이 는다 |
| 크래시 루프 자동 되돌림 — `roll_back_on_its_own`(`control.rs:516-554`) | 에이전트가 스스로 이전 버전으로 되돌린다 | **판단** · 한편 운영자 `Rollback` rpc 는 Solution 에 부르는 곳이 없다 |
| 재기동 · 백오프 · 반복 죽음 판정(`restart.rs`) | 정책 on/off 는 Solution · 수치는 코드 상수 | 급한 동작 = 원칙의 예외 — **유지** |
| 하위 축 안전 거부(`peers/safety.rs`) | 관리 SW 가 판정하고 에이전트는 루프백으로 중계 | 「안전하면 멈춤」은 원자 동작 — **유지** |
| 등록 · 소유 토큰(`enrollment.rs`) | 신뢰 앵커 | **유지** |
| 설치 전제 검증 · 첫 설치 `admit()` · 설치 원자성 | 원시 동작의 전제 · 사후 조건 | **유지** |
| 정리 | 스테이징분 · 옛 버전 삭제, 관리 항목 제거 원시 동작이 없다 | **빠진 원시 동작** |

결론: 관리 SW 축은 이미 수렴했다. 기능마다 rpc 가 늘어나는 곳은 **호스트 기능(DB · 시간)** 이고, 판단이 쌓이는 곳도 거기다. 소비자가 이미 둘(DB · 시간)이라 하나의 추상으로 묶을 조건이 섰다.

## 3. 목표 구조 — 표준 동작 (#229 Master 개정)

초안은 패키지 매니페스트가 이름 있는 동작(`db-rejoin` 등)을 선언하게 했다. Master 개정(#229) = **동작을 선언하지 말고 표준화한다** — 관제든 타사 SW 든 같은 표준 동작으로 관리하고, 에이전트는 도구로만 남는다. 제품 지식은 「무엇을 실행할지」를 고르는 Solution 과, 실행되는 서명된 파일(패키지 안) 쪽에 있다.

```mermaid
flowchart LR
  subgraph SOL["Solution — 판단 · 기록 · 알람"]
    W["감시자 (리스 · 짝)"]
    OPS["SW 운영 (설치 · 되돌림 · 정리 · 스케줄)"]
    TR["시간 역할"]
  end
  subgraph AG["에이전트 — 표준 동작만 (얼린 표면)"]
    direction TB
    T1["① 파일 받기 (Solution → 호스트 · 이어 받기 · 서명 검증)"]
    T2["② 파일 보내기 (호스트 → Solution · 허용 경로만)"]
    T3["③ 설치본 수명 (압축 해제 · 포인터 · 되돌림 · 제거 · 정리)"]
    T4["④ 지정 파일 실행 + 결과 회신"]
    T5["⑤ 스케줄 실행 (디스크에 보관 · Solution 없어도 돈다)"]
    T6["⑥ 관리 SW 실행 · 감시 · 재기동"]
    T7["관측 · 신뢰 (상태 · 호스트 정보 · 시계 읽기 · 건강 보고 · 등록)"]
  end
  subgraph PKG["서명된 패키지 — 제품 지식 (벤더 · 우리 같은 규칙)"]
    FL["관제 릴리즈 (fleet-serve db-rejoin …)"]
    HK["호스트 키트 (시간 스크립트 …)"]
    V3["타사 SW (자기 스크립트)"]
  end
  SOL -- "명령 (무엇을 · 언제)" --> AG
  AG -- "결과 · 관측 보고" --> SOL
  T4 -- "서명된 파일 + 인자" --> PKG
```

| 표준 동작 | 지금 rpc | 바뀌는 것 |
|---|---|---|
| ① 파일 받기 | `Stage` · `DownloadRelease` | 그대로(이어 받기 · 서명 검증 · 디스크 검사) |
| ② 파일 보내기 | 없음 | **신설** — 로그 · 진단 · 덤프 회수. 관리 SW 설치 폴더 · 에이전트 로그 폴더 안만 · 에이전트 신원(키 · 토큰)은 제외 · 크기 상한 · 스트림 |
| ③ 설치본 수명 | `Install` · `Rollback` | `Remove` · `Prune` **신설**. 압축 해제는 `Install` 안에 둔다(떼면 설치 원자성 · 실패 되돌리기를 잃는다) · 실행할 프로세스가 없는 도구 패키지(호스트 키트) 허용 = 매니페스트 `executable` 을 선택으로 |
| ④ 지정 파일 실행 | 없음(`post_install_script` 만) | **신설 `Exec`** — (설치본, 패키지 안 상대 경로, 인자, 제한 시간) → 출력 스트림 + 종료 코드. 해석은 Solution |
| ⑤ 스케줄 실행 | 없음 | **신설** — Solution 이 항목(④ 실행 · ③ 정리 · ⑥ 시작/정지)과 시각 · 주기를 내려 주고, 에이전트는 디스크에 두고 때가 되면 실행 · 결과는 쌓아 두었다가 보고 스트림으로 |
| ⑥ 관리 SW 실행 · 감시 | `Control` · `Configure` · 재기동 루프 | 그대로 · 크래시 루프 자동 되돌림만 Solution 으로(M-a) |
| 관측 · 신뢰 | `GetStatus` · `GetHostInfo` · `ReadClock` · `ReportHealth` · `Enroll` · `Leave` | 그대로 |
| — | `SetDatabaseRole` · `SetTimeRole` · `ResyncTime` · `GetTimeStatus` | **걷는다** — ④ 와 패키지로 |

- **「지정 파일 실행」과 「임의 명령 실행」의 경계 = 서명**. ④ 가 실행하는 것은 서명 검증을 거쳐 설치된 패키지 안의 파일뿐이다 — `cmd` · `powershell -Command` · `sh -c` 같은 시스템 해석기에 문자열을 넘기는 길은 두지 않는다. 스크립트는 확장자로 해석기를 고정해(`.ps1` → `powershell -File` · `.sh` → `sh`) 파일 경로만 넘긴다. 인자는 셸 없이 argv 로 · 실행 직전 파일 해시를 다시 대조한다(설치 뒤 바꿔치기 차단). 지금의 `DatabaseControl` 임의 argv 결손이 이 규칙으로 닫힌다.
- **MCP 대응**: 에이전트 = 도구 몇 개(①~⑥)를 노출하는 서버 · 무엇을 언제 부를지는 Solution. 벤더는 새 계약 없이 자기 패키지에 스크립트를 넣으면 된다.
- 한 설치본에 ④ 는 하나씩 · 설치 · 제거 중엔 거절 · 제한 시간 초과는 프로세스 트리째 종료.
- **얼림 규칙**: 에이전트 rpc 를 더하려면 ADR 이 필요하다. 새 기능은 패키지 안 파일 + Solution 쪽 호출로 싣는다.

## 4. DB 복귀 — 판정을 Solution 으로 (R11c 재설계)

지금은 에이전트가 두 DB 를 읽고 판정한다. 감시자는 **누구에게 리스를 줬는지** 이미 알고 있으므로, 관제가 자기 DB 사실만 보고하면 감시자가 판정할 수 있다.

```mermaid
sequenceDiagram
  participant FA as 관제 A (옛 활성)
  participant AA as 에이전트 A
  participant S as Solution 감시자
  participant FB as 관제 B (새 활성)
  Note over FA: 호스트 A 가 멈춤
  FB->>S: ClaimLease → 허락 (세대 g)
  FB->>FB: promote_if_standby
  FB->>S: RenewLease + own_db {primary, timeline 2, promoted: true}
  Note over S: g 의 타임라인 = 2 (리스 승격)
  Note over FA: 호스트 A 복귀 · 에이전트가 관제 A 재기동 → ⓪ 대기
  FA->>S: ClaimLease + own_db {primary, timeline 1}
  S-->>FA: 거절 (held)
  Note over S: A 는 보유자가 아니고 A 의 DB 가 주 DB · 1 < 2 → 옛 주 DB (두 번 연속)
  S->>AA: Exec(관제 A 설치본, "fleet-serve", [db-rejoin, --peer, url, --data-dir, dir])
  AA->>AA: 서명된 관제 릴리즈의 파일 실행
  AA-->>S: 결과 {how: rewind, diverged_lsn, discarded_bytes}
  S->>S: 짝 기록에 남김
  S-->>FB: 다음 LeaseAnswer 에 알림 → 관제 B 가 fleet_db_rejoined 알람
```

| 누가 | 무엇을 |
|---|---|
| 관제(DB 를 쓰는 쪽) | 자기 DB 사실 보고 — `ClaimLease` · `RenewLease` 에 `own_db {role, timeline, promoted}`. 승격은 지금처럼 관제가 한다 |
| 감시자(Solution) | 판정 · 명령 · 기록 · 알람 전달. 옛 주 DB = 보유자가 아닌 호스트의 DB 가 주 DB 이고 타임라인이 보유자의 리스 승격 타임라인보다 작음(두 번 연속) |
| 관제 릴리즈 | `fleet-serve db-rejoin` 하위 명령(`dbrole` · `dbwatch` 의 멈춤 → 되감기 → 안 되면 다시 받기 → 시작 코드가 여기로 옮겨 온다) |
| 에이전트 | 표준 동작 ④ 실행 + 결과 회신만. `SetDatabaseRole` · `dbrole.rs` · `dbwatch.rs` · `sqlx` 의존 제거 |

리뷰 2026-09-28 001 이 여기서 풀린다:

- **R1(치명)** — 승격 당시 관제 B 의 DB 가 이미 주 DB 였으면(`promoted: false`) 감시자가 직전 보유자와 대조한다. 직전 보유자가 B 면 정상 재취득이고, 아니면 **설명 없는 승격**으로 짝에 표시한다 · 자동 복귀 명령을 내지 않는다 · 사람이 정한다. 「행이 있으면 되감는다」는 증명 행 자체가 없어진다.
- **R4** — 에이전트 쪽 12배 대기 타이머가 없어진다. 감시자는 B 의 승격 보고가 도착하기 전에는 판정하지 않는다.
- 관제 원장의 `ledger.db_promotions` · `ledger.db_rejoins` 는 걷는다(새 마이그레이션으로 제거). 기록의 자리는 Solution 짝 기록이다.
- Solution 이 없는 동안에는 복귀가 기다린다(#228 Master — 급하지 않다).
- 짝 행의 `main_db` · `backup_db` 에서 명령 칸(stop · start · rewind · basebackup argv)은 걷고, `url` · `data_dir` · `bin_dir` 만 매개변수로 남긴다.

## 5. 나머지 이동

| # | 항목 | 옮긴 뒤 |
|---|---|---|
| M-a | 크래시 루프 자동 되돌림 | 에이전트는 `SOFTWARE_CRASH_LOOP` 를 보고만 한다. Solution 이 되돌릴지 정하고 `Rollback` 을 부른다(이 rpc 에 첫 소비자가 생긴다). 판단에 필요한 사실(관제 원장이 이미 새 버전으로 마이그레이션됐으면 옛 버전은 원장을 못 읽는다 — ADR-077 Am.1 호환 창)은 Solution 에만 있다. 정책 값 `on_failure_rollback` 은 Solution 의 동작으로 뜻이 옮겨 가고 칸은 그대로다 |
| M-b | 시간(ADR-080) | `timesvc.rs` 를 **호스트 키트 패키지**로 옮긴다: 동작 `time-serve {upstream}` · `time-follow {server}` · `time-resync` · `time-status`(출력 해석은 Solution). 에이전트에서 rpc 셋과 모듈을 걷는다. 호스트 키트는 에이전트 설치본에 함께 들어가 첫 설치 때 등록되고, 이후에는 일반 SW 업데이트 경로를 탄다. TASK-194 T4 실 서비스 드릴 **전에** 옮긴다 — 드릴에서 나올 수정이 에이전트 재배포가 아니라 키트 업데이트가 되도록 |
| I-w | 안전해질 때까지 기다리는 설치(개념 §8.3 Step 4 · Master 해설 #229) | `Install` 에 선택 칸 「안전해질 때까지 기다림 · 기한」. 에이전트는 관리 SW 가 준 `retry_after_secs` 간격으로 `QuerySafety` 를 다시 묻고, 안전하다는 답이 오면 그때 멈추고 설치한다 · 기한이 지나면 실패로 보고. 기다리는 설치는 디스크에 두어 에이전트 재시작 · Solution 끊김에도 이어진다(스테이징분은 이미 디스크에 있다) · 기다리는 동안의 상태(누가 왜 거절했나)는 `GetStatus` · 보고 스트림으로. 판단은 여전히 관리 SW 의 답이다 — 벤더 계약(`managed_sw.proto`)은 바뀌지 않는다. 기다림의 취소는 Solution 명령으로 |
| M-c | 빠진 원시 동작 | `Remove`(관리 항목 제거 · 설치 폴더 정리) · `Prune`(스테이징분 · 현재와 직전을 뺀 옛 버전 삭제). 무엇을 언제 지울지는 Solution 이 정한다 |
| — | 유지 | 재기동 · 백오프 · 반복 죽음(수치만 `Configure` 로 뺄지는 소비자가 생길 때) · 하위 축 안전 거부 중계 · 등록 · 토큰 · 서명 재검증 · 설치 전제 · 원자성 · 첫 설치 `admit()`(설치 안전 조건 · ADR-048 D1) · 관측 보고 · 발견 |

현장에 배포된 에이전트가 아직 없으므로 호환 층 없이 교체한다.

## 6. 슬라이스

| # | 내용 | 게이트 |
|---|---|---|
| A0 ✅ #229 | 표준 동작 ④ `Exec`(서명된 패키지 안 파일만 · 해석기 고정 · 실행 직전 서명 아티팩트의 같은 항목과 바이트 대조) · 같은 패키지의 설치 · 되돌림 · 실행 겹침 거절. 도구 패키지(`executable` 선택)는 첫 소비자인 A3 로 · Solution 클라이언트는 첫 소비자인 A1 로 | 거절 테스트(패키지 밖 경로 · 경로 탈출 · 바꿔치기된 파일 · 시스템 해석기) · 제한 시간 = 프로세스 트리 종료 · 동시 실행 거절 |
| A1 | DB 복귀 이동(§4) — 관제 `own_db` 보고 · `fleet-serve db-rejoin` · 감시자 판정 · 명령 · 기록 · 알람 전달 · 에이전트 DB 코드 제거 · 원장 두 표 제거 | 리뷰 R1 · R4 재현 테스트가 옛 코드에서 실패 · 드릴 `r11c_rejoin.py` 개편 통과 |
| A2 | 크래시 루프 되돌림 이동(M-a) | 원장 호환 창 밖 버전으로는 되돌리지 않는 테스트 |
| A3 | 시간 → 호스트 키트(M-b) · 도구 패키지(매니페스트 `executable` 선택) | T3 테스트 이전 · Windows · Linux 두 벌 |
| A2-w | 안전해질 때까지 기다리는 설치(I-w) | 거절 → `retry_after` 뒤 재질의 → 안전 답에 설치 · 기한 초과 = 실패 보고 · 에이전트 재시작 뒤에도 기다림 유지 · 취소 명령 |
| A4 | `Remove` · `Prune`(M-c) · ② 파일 보내기 · ⑤ 스케줄 실행 | 현재 · 직전 버전은 지우지 않는 테스트 · 허용 경로 밖 · 에이전트 신원 파일 전송 거절 · 스케줄은 에이전트 재시작 뒤에도 돈다 |
| A5 | 얼림 — `agent.proto` 머리에 규칙 · ADR-083 에 표면 목록 | — |

순서 = A0 → A1 → (TASK-193 §22 · M5 · R9 로 복귀) → A2 · A2-w → A3(T4 전) → A4 → A5.

## 6-b. A1 진행 (#229)

- **A1-1 ✅** `161ea173` — `fleet-serve db-rejoin --local <url> --peer <url>`(에이전트 `dbrole` · `dbwatch` 의 멈춤 → 되감기 → 다시 받기 → 시작을 판정 없이 옮김) · 마지막 줄 = 결과 JSON · 실패만 종료 코드 1 · 이미 대기면 `none`. **DB 명령(docker · systemd 등)은 인자가 아니라 관제 설치본의 환경 변수**(`FLEET_DB_STOP` · `START` · `REWIND` · `BASEBACKUP` JSON 배열 · `FLEET_DB_DATA_DIR` · `FLEET_DB_BIN_DIR`) — 인자로 받으면 서명된 관제 바이너리가 임의 명령 통로가 되어 ADR-083 D2 가 무너진다. 테스트가 결과 JSON 을 읽는 쪽 결함(빈 칸 생략 ↔ 필수 칸)을 잡았다.
- **A1-2 · A1-3 · A1-4 ✅** `e7aaa26a` — 아래 설계대로 구현(감시자 판정 · `Exec` · `fleet_pair_events`(Solution `0091`) · 알림 → 알람 · 확인 · 에이전트 `SetDatabaseRole` · `dbrole` · `dbwatch` · `sqlx` 제거 · 관제 원장 두 표 제거(`0009`) · 짝 DB 설정 = URL 만). 리뷰 2026-09-28 R1 · R4 해소(변이 확인). **남음 = 드릴 `r11c_rejoin.py` 개편**(관제를 에이전트가 서명 릴리즈로 설치 · `FLEET_DB_*` 는 설치본 개체값으로).
- **A1-2 설계** — 대기 관제는 활성의 박동이 들리는 동안 감시자에게 청하지 않으므로(R10b-2) 옛 주 DB 사실을 실어 보낼 호출이 없다 → `FleetWitnessService.ReportDatabase`(대기 루프가 갱신 주기마다) · `ClaimLease` · `RenewLease` 에 `own_db {역할 · 타임라인 · 이번 리스로 승격했나}` · 감시자는 보유자의 리스 타임라인을 짝 기록에 남기고(직접 승격 = 정상 · 직전 보유자의 재취득 = 정상 · 그 밖 = 설명 없는 승격) 보고가 두 번 연속 「보유자 아님 · 주 DB · 타임라인이 작음」이면 그 호스트 에이전트에 `Exec`(관제 설치본 · 경로 비움 = 설치본 자신의 실행 파일 · `db-rejoin --local --peer`).
- **A1-3 설계** — 결과는 Solution 짝 기록(새 표) · 알람은 `LeaseAnswer` 알림 → 활성 관제가 `fleet_db_rejoined` 를 올리고 다음 갱신에 확인. `Exec` 경로 비움 = 설치본의 실행 파일(Solution 이 OS 별 파일 이름을 몰라도 된다).
- **A1-4 예정** — 에이전트 `SetDatabaseRole` · `dbrole` · `dbwatch` · `sqlx` 제거 · Solution 역할 밀어주기 제거 · 짝 DB 칸의 명령(`control`) 제거(URL 만 남김) · 관제 원장 `db_promotions` · `db_rejoins` 제거 마이그레이션 · 드릴 `r11c_rejoin.py` = 관제를 에이전트가 서명 릴리즈로 설치한 뒤에만 `Exec` 가 돈다(드릴 개편 필요).

## 7. 결정 (Master)

- **#229 Master 「승인」** — 전체 방향 · §3 표준 동작(Master 개정: 선언 동작 대신 표준화) · §4 · §5 M-a · M-b · M-c · I-w · §6 순서 → ADR-083 · ADR-048 Am.5 · ADR-080 · ADR-081 D9 #229 개정.
