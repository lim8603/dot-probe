# TASK-193 — Fleet 부팅 시퀀스 · 종료 시퀀스 · 이중화

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#219)** — 결정 모두 확정 · R0~R4 Done · 다음 = R12 |
| 담당 | Forge + Sage |
| Milestone | MS-005 · MS-008 |
| Intent | INT-002 · INT-003 |
| 유래 | #218 Master 「재시작 자체를 별도 기능으로 분리하고 본격적으로 대비」 · 「재시작/시작 구분 없이 부팅 시퀀스 · 종료 시퀀스로 기능을 나누면 그대로 쓰인다」 · 「현장은 관제를 메인 · 백업으로 이중 설치한다 — 물리 호스트가 바뀌는 재시작에도 대응」 · 직전 결정 「Fleet 재시작 뒤 `InitFleet` 재전송 적용」은 이 Task 의 R3 으로 흡수 |
| 관련 | [ADR-077](../../03_design_artifacts/adrs/ADR-077_Fleet_Order_Ledger_Never_Loses_An_Order.md)(원장 = 복구 원천) · ADR-051(재시작 되찾기) · ADR-039 Am.4(월드 예약) · PROP-003(정지 순서 · Fleet 생존 관측) · TASK-169(예외 대기) |

## 1. 원칙

- **시작과 재시작을 나누지 않는다.** Fleet 은 늘 같은 **부팅 시퀀스**로 선다. 처음 켜진 Fleet 은 「원장이 비어 있는 부팅」일 뿐이다. 복구 경로가 매 부팅마다 돌기 때문에, 드물게만 도는 복구 코드가 검증 없이 썩는 일이 없다.
- **비정상 종료 = 종료 시퀀스를 건너뛴 것.** 부팅 쪽은 똑같이 돈다. 둘의 차이는 **기록과 알림**에만 남긴다(직전 실행이 깨끗이 끝났는가).
- **복구 원천은 셋이고 각자 한 가지를 맡는다.**

| 원천 | 맡는 것 | 이유 |
|---|---|---|
| 원장(TimescaleDB `ledger`) | 주문 · 미션 · 결속 · 예외 대기 · 수락 대기분 · **실행 기록(신설)** | 수락 · 보고 전에 커밋되므로(ADR-077) 정상 · 비정상 종료 모두에서 완전하다 |
| Solution 인계(`InitFleet`) | 월드 · 로스터 · 작업양식 · 적재물 기한 · 오버라이드 · 정책 | 설정의 주인은 Solution 이다. Fleet 이 사본을 들고 있으면 Fleet 이 꺼진 동안 바뀐 설정(솔루션 정지 · 승격)과 어긋난다 |
| 로봇 재접속 | 위치 · 실행 중 태스크 · 알람 | 로봇이 권위다(ADR-051 · ADR-054) |

- **재시작은 다른 호스트에서도 일어난다(이중화 · §9).** 부팅 시퀀스가 호스트에 묶인 것을 읽지 않으면, 같은 호스트의 재기동과 백업 호스트의 승격은 같은 길이다. 따라서 복구 원천 셋은 모두 **호스트 밖에** 있어야 한다.
- **Redis 는 복구 원천이 아니다.** Live Rewind 꼬리(보존 600 s · 틱 frame 은 밀리면 버림 · 원장보다 늦음)이고 ADR-077 ⑤ 가 「원장의 사본, 한 가지 일」로 정했다. 복구에 쓰면 두 번째 진실이 생긴다.

## 2. 부팅 시퀀스

```mermaid
stateDiagram-v2
  [*] --> 적재: 프로세스 기동
  적재 --> 인계대기: 원장 복원 · 실행 기록(직전 실행이 깨끗이 끝났나)
  인계대기 --> 되찾기: Solution 인계 도착(월드 · 로스터 · 양식 · 기한 · 오버라이드)
  인계대기 --> 되찾기: 인계 기한 초과 또는 인계할 솔루션 없음 → 부팅 월드 · 환경 로봇으로
  되찾기 --> 서비스: 로봇이 보고한 일 되찾음 · 창이 닫히면 남은 일은 예외 대기 또는 실패
  서비스 --> [*]: 종료 시퀀스
```

| 단계 | 하는 일 | 접수 | 틱 |
|---|---|---|---|
| ① 적재 | 원장 복원(지금 `restore_at_boot`) · 실행 기록에 새 epoch 행 · 직전 행이 `stopped_at` 없이 남았으면 「비정상 종료」 알람 + 기록 | `UNAVAILABLE` | 돌지 않음 |
| ② 인계 대기 | Solution 에 인계를 요청(§4)하고 기다린다. 직전 실행이 서비스하던 솔루션 · 정지 상태를 요청에 싣는다 | `UNAVAILABLE`(상위는 재시도 · 거절로 세지 않음) | 돈다 — 로봇 보고 · 알람만, 할당 없음 |
| ③ 되찾기 | 인계가 들어온 시각부터 claim window 를 잰다(지금은 복원 시각부터 → 인계가 늦으면 멀쩡한 일이 실패했다) | 연다 | 할당 · 되찾기 |
| ④ 서비스 | 평상시 | 연다 | 평상시 |

- 처음 켜진 Fleet 은 ①에서 복원할 것이 없고, ②에서 서비스할 솔루션이 없다는 답을 받아 곧바로 ③ · ④ 로 간다. 지금 동작(솔루션 시작 때 `InitFleet`)은 ② 에 온 인계 하나로 같은 길을 탄다.
- 현재 단계는 `GET /status`(신설 · 모든 토큰)로 드러낸다. 콘솔 표시는 디자인 요청으로 따로 보낸다.
- ① 적재 동안에는 gRPC · HTTP 가 아직 열리지 않는다(복원이 끝난 뒤 연다). 그래서 `GET /status` 의 단계는 `awaiting_handover` · `reclaiming` · `serving` 셋이다. ⓪ 대기(`standby`)는 R7 에서 더한다.
- 인계 대기는 `FLEET_SOLUTION_SIGNAL_ADDR` 가 있을 때만 한다. 기한은 단조 시계로 잰다(TASK-194).

## 3. 종료 시퀀스

```mermaid
sequenceDiagram
  participant OS as OS 신호 · 서비스 정지
  participant F as Fleet
  participant L as 원장
  participant R as 로봇
  OS->>F: SIGTERM · Ctrl-C · Windows 서비스 정지
  F->>F: 접수 닫음(UNAVAILABLE) · 새 할당 멈춤
  F->>F: 진행 중 틱 마무리
  F->>L: outbox 비움(보류 보고 · 스냅샷 커밋) · Redis 복사 마무리
  Note over F,R: 로봇에는 명령하지 않는다(D4) — 받은 경로 끝에서 멈춘다
  F->>L: 실행 기록 stopped_at · clean = true · 서비스 중 솔루션 · 정지 상태
  F->>OS: 종료(기한 안에 · 넘으면 그대로 끝냄 = 다음 부팅이 비정상으로 본다)
```

- 지금 Fleet 에는 신호 처리가 없다. 어느 종료든 kill 이고 outbox 도 비우지 않는다(#218 실사).
- 종료 시퀀스가 없어도 주문은 잃지 않는다(원장). 종료 시퀀스가 더하는 것은 ① 커밋 대기 보고를 비워 재시작 뒤 재발행을 줄이고 ② 깨끗한 종료 기록을 남기는 것이다.

## 4. 인계 — Fleet 이 청한다

```mermaid
sequenceDiagram
  participant F as Fleet (부팅 ②)
  participant S as Solution
  F->>S: RequestHandover(epoch, 직전 서비스 솔루션, 정지 상태)
  alt 그 솔루션이 Running
    S->>F: InitFleet(월드 · 로스터 · 양식 · 기한 · 오버라이드 · 정책)
  else Stopping
    S->>F: InitFleet → ShutdownFleet(정지를 다시 건다)
  else Stopped · 없음
    S-->>F: 인계할 솔루션 없음 → Fleet 은 Released 로 선다
  end
  Note over F,S: 답이 없으면 백오프로 재시도 · 인계 기한이 지나면 부팅 월드로 ③
```

- **왜 Fleet 이 청하나(D3)** — 부팅 시퀀스가 자기 의존을 스스로 채운다. Solution 이 epoch 를 폴링하면 ① 발견이 폴링 주기만큼 늦고(창이 60 s) ② 한 Fleet 에 `Running` 솔루션이 둘일 때(ADR-039) 누가 다시 보낼지 Solution 이 알 수 없다. Fleet 은 직전에 누구를 서비스했는지 실행 기록에서 안다.
- 운반로 = 이미 배선된 `FleetSignalService`(`FLEET_SOLUTION_SIGNAL_ADDR` · `FleetReleased` 옆). 주소가 없으면(개발 단독 기동) 인계 대기를 건너뛴다.
- 받은 `InitFleet` 은 지금과 같은 경로를 탄다. 같은 내용의 재전송은 결속 · 월드 해시 면에서 멱등이다(#218 실사). 부팅 월드 없이 복원된 일이 있을 때 월드가 예약으로만 들어가던 결함은 `637287da` 에서 고쳤다.

## 5. 실행 기록 (원장 신설 표)

`ledger.fleet_runs` — 부팅 한 번 = 한 행.

| 칸 | 뜻 |
|---|---|
| `epoch` | 부팅마다 새 UUID(지금 `fleet-epoch` 헤더와 같은 값) |
| `started_at` · `stopped_at` | 종료 시퀀스가 끝나면 `stopped_at` · `clean = true` |
| `serving_solution` · `stop_state` | 바뀔 때마다 갱신 — 다음 부팅의 인계 요청에 싣는다 |
| `world_hash` | 서비스하던 월드 — 인계로 온 월드와 대조(다르면 로그) |
| `version` | Fleet 빌드 |

- 비정상 종료 판정 = 직전 행의 `stopped_at` 이 비었다. 쓰임은 알람 · 운영 통계(가동률 · 비정상 종료 횟수)뿐이고 **부팅 경로를 바꾸지 않는다.**

## 6. 사라지는 것과 되돌아오는 자리 (#218 실사)

| 상태 | 지금 | 부팅 시퀀스 뒤 |
|---|---|---|
| 주문 · 미션 · 결속 · 예외 대기 · 수락 대기분 | 원장 | 그대로(① 적재) |
| 월드 · 로스터 · 양식 · 기한 · 오버라이드 | **사라짐 — 다시 보내는 코드가 없다** | ② 인계 |
| 서비스 중 솔루션 · 정지 상태(Draining/Released) | 사라짐 → 재시작 뒤 누구의 주문이든 받는다 | 실행 기록 → ② 인계 요청 |
| claim window | 복원 시각부터 → 인계가 늦으면 멀쩡한 일이 실패 | ③ 인계 시각부터 |
| 충전 사이클 · 교통 예약 · 경로 · breaker 카운터 | 사라짐 | 사라짐(로봇 보고 · 다음 틱이 다시 만든다) — 그대로 둔다 |
| Redis 스트림 | 키 유지 | 그대로(복구에 쓰지 않음) |

## 9. 이중화 — 메인 · 백업 (Master #218)

현장은 관제를 두 호스트에 깔고, 메인이 죽으면 백업을 곧바로 메인으로 올린다. 상용 이중화 솔루션(가상 IP · 감시 · 시작/정지 스크립트)을 쓰는 현장도 있다. 어느 쪽이든 **물리 호스트가 바뀌는 재시작**이다.

```mermaid
flowchart LR
  subgraph A["호스트 A (메인)"]
    FA["Fleet — 서비스"]
  end
  subgraph B["호스트 B (백업)"]
    FB["Fleet — 대기(리스 기다림)"]
  end
  L[("원장 DB<br/>호스트 밖 · 동기 복제")]
  S["Solution"]
  U["상위 MES"]
  R["로봇"]
  V{{"가상 IP 또는 두 주소"}}
  FA -- 리스 보유 --> L
  FB -. 리스 대기 .-> L
  U --> V
  R --> V
  S --> V
  V --> FA
  FB -. 승격 시 부팅 시퀀스 ②: 인계 요청 .-> S
```

**원칙 — 승격 = 부팅 시퀀스.** 백업은 떠 있되 부팅 ① 앞의 **⓪ 대기** 단계에 머문다. 리스를 얻으면 ① 적재부터 같은 길을 탄다. 전용 페일오버 코드를 따로 두지 않는다 — 매 부팅이 페일오버를 연습한다.

| 단계 | 하는 일 |
|---|---|
| ⓪ 대기(백업) | 원장에 붙어 **활성 리스**를 기다린다. 로봇 · 상위 · 접수 모두 닫혀 있다. 상태 = `standby`(`GET /status` — 상용 이중화의 감시가 읽는다) |
| 리스 획득 | ① 적재 → ② 인계 요청 → ③ 되찾기 → ④ 서비스. 실행 기록에 호스트가 바뀌었음(A → B)을 남기고 전환 알람 |

**리스 = 두 관제가 동시에 로봇을 움직이지 않게 하는 울타리(fencing).** VDA5050 에는 주인이 둘인 경우의 규칙이 없다. 로봇은 자기 토픽에 오는 주문을 누가 보냈든 따른다.

- 활성 Fleet 만 리스를 쥔다. 원장 DB 의 세션 잠금(advisory lock) 또는 만료 시각이 있는 리스 행으로 둔다(R7 에서 고른다). 쥔 쪽이 죽으면 세션이 끊겨 풀린다.
- **리스를 잃은 Fleet 은 스스로 멈춘다**(접수 닫기 · 로봇 명령 중단 · 대기로). 네트워크가 갈라져 살아 있는 메인이 DB 만 잃은 경우가 위험하다. 이때 계속 제어하면 백업과 둘이서 로봇을 움직인다.
- ⚠ **ADR-077 과 충돌한다** — 지금은 「DB 에 닿지 않아도 제어는 계속 · 접수만 거절」이다. 이중화 구성에서는 DB 를 잃는 것이 곧 리스를 잃는 것이므로 제어를 멈춰야 한다. 단독 구성은 지금 동작을 유지한다(H4).
- 상용 이중화 솔루션을 쓰더라도 리스는 둔다. 상용 쪽이 가상 IP 를 옮기는 판단과 우리 쪽이 로봇을 움직여도 되는지의 판단은 다른 층이고, 감시가 틀리는 경우(split brain)를 마지막에 막는 것은 원장 리스다. 상용 쪽의 시작/정지 스크립트는 우리의 부팅 · 종료 시퀀스를 그대로 부른다.

**호스트에 묶인 것 — 백업 호스트에서는 없다 (#218 실사)**

| 자리 | 지금 | 이중화에서 |
|---|---|---|
| 원장 DB | 관제 인스턴스당 TimescaleDB 하나(ADR-077) — 같은 호스트일 수 있다 | **호스트 밖**이어야 한다. 비동기 복제는 마지막 커밋을 잃을 수 있어 「오더를 잃지 않는다」와 어긋난다 → 공유 저장소 또는 동기 복제(H3) |
| MQTT 브로커 | Fleet 프로세스에 내장(ADR-053) — 로봇이 메인 호스트에 붙는다 | 승격한 Fleet 의 브로커로 로봇이 다시 붙어야 한다 — 가상 IP 또는 로봇에 두 주소(H5). 내장 브로커는 오히려 울타리가 된다(로봇이 붙은 브로커의 주인만 명령할 수 있다) |
| TLS 인증서 | 호스트별 | 서버 인증서의 이름(SAN)에 가상 IP · 공용 이름을 넣는다 |
| `FLEET_PERSIST_PATH`(옛 SQLite 저장소) | 은퇴 — 설정돼 있으면 관제가 기동을 거절한다(dev_environment_guide) | 해당 없음 |
| `REWIND_DIR` 되감기 구간 · 이력 색인 | 호스트 로컬 파일 | 잃어도 된다(표시용) — 승격 뒤 되감기는 그 시점부터. 원하면 공유 경로 |
| `WORLD_IR_PATH` 부팅 월드 · env 설정 | 호스트별 | 두 호스트가 같은 값을 갖게 배포(에이전트 · 설치 패키지) |
| 시뮬레이션 시계 | 부팅마다 0 부터 | 기한은 이미 벽시계로 다시 맞춘다. 두 호스트 벽시계는 NTP 로 맞춘다(리뷰 002 와 같은 축) |
| Redis | 키 유지 · 복구에 안 씀 | 공유든 호스트별이든 무관 |

**상대편이 새 호스트를 찾는 법**

- 로봇 · 상위 · Solution → Fleet: 가상 IP(상용 이중화) 또는 주소 둘. 상위는 이미 `fleet-epoch` 변화로 재시작을 알아채고 커서로 이어 받는다(S0-g) — 호스트가 바뀌어도 원장 `seq` 는 이어진다.
- Fleet → Solution: 인계는 Fleet 이 청하므로(D3) 승격한 쪽이 스스로 부른다. Solution 이 Fleet 을 폴링하는 방식이었다면 Solution 이 어느 호스트가 활성인지 알아야 했다 — D3 의 이유가 하나 더 생긴다.

## 10. 상용 이중화가 하는 일 (#218 조사) — 그리고 우리 자동 전환

Master #218: 상용 솔루션은 우리 프로세스와 네트워크를 감시해 동작한다. 상용 솔루션은 비싸므로, **없어도 되는 자동 전환을 옵션으로** 갖추면 강점이 된다.

| 요소 | 상용이 하는 방식 | 출처 |
|---|---|---|
| 노드 감시 | 노드끼리 하트비트. 망 둘(주 망 = 하트비트 + 데이터 미러 · 보조 망 = 하트비트만) | NEC EXPRESSCLUSTER |
| 프로세스 감시 | 가벼운 확인(서비스가 Running 인가 · 기본 5 s)과 무거운 확인(실제로 일하나 · 기본 60 s). 가벼운 것이 실패하면 곧바로 무거운 것 | Windows Failover Clustering `LooksAlive` · `IsAlive` |
| 제어 손잡이 | 자원마다 start · stop · monitor 스크립트(자원 에이전트) | Pacemaker OCF |
| 망 분리 판정 | 하트비트가 끊기면 「상대가 죽었나, 망이 갈렸나」를 제3자로 가른다 — 디스크 · ping 대상 · HTTP · 다수결 | EXPRESSCLUSTER 망 분리 해결 자원 |
| 두 쪽 동시 활성 방지 | 대기 쪽이 올라가기 전에 상대를 강제로 멈춘다(전원 · 스위치 차단 = STONITH) | Pacemaker · EXPRESSCLUSTER |
| 데이터 | 공유 디스크 또는 **호스트 간 미러(동기 · 비동기)** | EXPRESSCLUSTER 미러 디스크 · SIOS DataKeeper |
| 접속 주소 | 가상 IP 가 활성 노드로 옮겨 간다 | 공통 |
| DB 두 노드 | 주 · 대기 DB 를 동기 복제하고, 전환은 **리더 잠금을 쥔 쪽만** 주 DB 가 된다(Patroni) · 두 노드면 **제3의 감시자**가 승격을 정한다(pg_auto_failover monitor · repmgr witness). 대기가 뒤처져 있으면 동기 대상에서 빼되 **따라잡을 때까지 전환을 막는다**(데이터 유실 방지) | Patroni · pg_auto_failover |

**우리 자동 전환(옵션)** — 위의 요소를 우리 구성 요소로 채운다. 설정 `FLEET_HA = off | builtin | external`.

```mermaid
flowchart TB
  subgraph A["호스트 A"]
    FA["Fleet A (활성)"]
    DA[("DB A — 주")]
  end
  subgraph B["호스트 B"]
    FB["Fleet B (대기 ⓪)"]
    DB[("DB B — 동기 대기")]
  end
  W["감시자 = Solution 서버<br/>(제3의 호스트)"]
  FA <-- "하트비트 · 망 둘" --> FB
  FA -- "리스 갱신(예: 2 s 마다 · 10 s 만료)" --> W
  FB -. "리스 대기" .-> W
  DA == "동기 스트리밍 복제" ==> DB
```

| 부분 | 우리 방식 |
|---|---|
| 감시 | `GET /status` = 가벼운 확인(프로세스 · 부팅 단계 · 역할) + 무거운 확인(틱이 도는가 · 원장 커밋이 되는가 · 로봇 연결 수). 상용 솔루션도 같은 면을 읽는다 |
| 망 분리 판정 = 감시자 | **Solution 서버가 세 번째 표**다 — 이미 다른 호스트에 있고 두 Fleet 모두 이미 부른다(인계 · 신호). 리스는 감시자가 한 번에 한 노드에만 준다 |
| 두 쪽 동시 활성 방지 | 리스 만료 전에 갱신하지 못한 활성 노드는 **스스로 멈춘다**(접수 닫기 · 로봇 명령 중단 · ⓪ 대기로 — Patroni 의 watchdog 과 같은 규율). 대기 노드는 리스 만료 + 여유 뒤에만 얻는다. 전원을 끊는 STONITH 는 우리 몫이 아니다(상용 몫) |
| 데이터 | §11 의 두 방식 중 현장이 고른다 |
| 승격 | 부팅 시퀀스 ①~④ 그대로. ① 앞에 「자기 DB 를 주 DB 로 승격」(§11-b 만) |
| 복귀 | 옛 활성 노드는 돌아와도 **대기로만** 선다(자동으로 주인을 되찾지 않는다). DB 는 새 주 DB 에서 다시 받아 대기로 붙는다 |
| 상용 솔루션이 있을 때 | `external` — 전환 판단과 가상 IP 는 상용 쪽, 우리는 시작 · 정지 = 부팅 · 종료 시퀀스, 감시 = `GET /status`. 리스는 그래도 쥔다(마지막 울타리) |

## 10-b. 장애 유형별 동작 (Master #218 현장 분포)

| 순위 | 장애 | 동작 |
|---|---|---|
| 1 (가장 많음) | **SW 오류로 프로세스가 죽음** — 호스트는 멀쩡 | 먼저 **같은 호스트에서 다시 띄운다**(부팅 시퀀스 그대로 · 창 안에 N 번까지). 그래도 죽으면 전환. 상용도 같은 순서(자원을 같은 노드에서 재시작 → 실패하면 전환)다. ⚠ 같은 데이터가 죽음을 부르면(특정 주문 · 미션) 백업도 같은 SW 라 똑같이 죽는다 → 부팅 시퀀스에 **반복 죽음 감지**(직전 실행들이 같은 자리에서 짧게 끝났으면 그 항목을 격리하고 알람) |
| 2 | **메인 호스트 자체 고장**(SSD · HDD 노후 등) | 전환 — 이 절의 본래 경로 |
| 3 | **정전** — 두 대가 거의 함께 꺼진다 | UPS 가 신호를 주면 OS 가 서비스를 정지 → **종료 시퀀스**(§3)가 돈다. 우리가 따로 할 것은 UPS 소프트웨어가 부르는 OS 종료에 제때 응답하는 것뿐이다. Windows 는 종료 때 서비스에 주는 시간이 짧으므로 종료 시퀀스는 **원장 비우기 → 실행 기록**을 먼저 하고 기한을 둔다. 전원이 돌아오면 두 대가 함께 부팅 → 리스를 얻은 쪽이 활성(직전 활성이 주 DB 이므로 보통 그쪽) |

## 11. 원장 DB 배치 — 두 방식 (Master #218 H4)

| | a. 공용 DB 호스트 (H3 권고) | b. 관제마다 자기 DB (Master 제기) |
|---|---|---|
| 모양 | 두 Fleet 이 호스트 밖의 DB 하나를 쓴다 | 각 Fleet 호스트(또는 관제마다 별도 호스트)에 DB 가 있고, 주 → 대기로 **동기 스트리밍 복제**(PostgreSQL 기본 기능) |
| 호스트 수 | Fleet 둘 + DB 하나(+ 그 DB 의 이중화는 또 따로) | Fleet 둘(DB 동거) — 감시자는 Solution |
| 리스 자리 | DB 세션 잠금으로도 된다 | DB 가 둘이라 DB 에 둘 수 없다 → **감시자 필수** |
| 전환 때 데이터 | DB 는 그대로 | 대기 DB 를 주로 승격(`pg_promote`) — 동기 복제라 커밋 유실 없음 |
| 대기가 죽었을 때 | 영향 없음 | 주 DB 의 쓰기가 동기 대기에 막힌다 → 대기를 동기 대상에서 빼고 계속 쓴다 · **대기가 따라잡을 때까지 자동 전환 금지**(pg_auto_failover 규칙) · 알람 |
| 약점 | DB 호스트가 단일 장애점(그 DB 도 이중화해야 한다) | 복제 설정 · 복귀 절차(`pg_rewind` 또는 다시 받기)를 우리가 감싸야 한다 |

- **b 는 H2(자동 전환)의 전제와 맞물린다** — 상용 솔루션의 「미러 디스크형」과 같은 자리를 PostgreSQL 복제로 채우는 것이고, 호스트 두 대(+ 이미 있는 Solution)로 끝나므로 상용 없이 파는 구성의 기본형이 된다.
- a 는 현장에 DB 전용 호스트나 DB 이중화가 이미 있을 때.
- 둘 다 부팅 시퀀스 ① 은 「내가 쓰는 원장을 읽는다」로 같다. 차이는 ① 앞의 DB 승격 한 걸음과 리스 자리뿐이다.

## 12. 로봇 쪽 (Master #218 H5)

Master 현장 경험(TCP 로 프로토콜을 직접 구현하던 때): **로봇이 서버**이고 관제가 로봇에 접속했다. 로봇에 메인 · 백업 관제의 IP 를 미리 적어 두고 인증을 통과시켰다 → 로봇은 전환과 무관하게 돌고, 활성 관제만 접속한다. 지금은 MQTT 라 그 모양 그대로는 아니다(Master #218).

- 원칙만 옮긴다 — **로봇은 메인 · 백업 둘을 미리 알고, 둘 다 인증한다.** 우리 conduit(ADR-053)에서는 로봇 · Fleet 모두 브로커에 나가 붙고 브로커는 Fleet 에 내장이므로, 로봇이 **메인 · 백업 브로커 주소 둘**을 들고 두 관제의 서버 인증서가 같은 CA 로 서명되면 된다.
- 활성 관제의 브로커만 떠 있으므로(대기는 ⓪ 에서 브로커를 열지 않는다) 로봇은 살아 있는 쪽에 붙는다 — 이것이 로봇 쪽 울타리다.

## 13. Master 질문에 대한 답 (#218)

**D3 — 누구에게 요청하나.** 그 Fleet 을 관리하는 **Solution 서버**다. Fleet 은 이미 Solution 에 신호를 보내는 주소(`FLEET_SOLUTION_SIGNAL_ADDR` — 정지 완료 `FleetReleased` · 업데이트 준비 신호가 쓰는 길)를 갖고 있다. 부팅 ② 에서 이 길로 「나 방금 떴다(epoch) · 직전에 서비스하던 솔루션은 X 였다 — 인계를 다시 달라」를 보내면, Solution 이 X 가 `Running` 인지 보고 `InitFleet` 을 보낸다.

**D5 — 인계 기한 · 부팅 월드.**
- **부팅 월드** = Fleet 이 Solution 없이 기동할 때 스스로 읽는 월드 파일(`WORLD_IR_PATH` 환경 변수). 개발 · 단독 실행용이고, 현장 구성에는 없다(월드는 Solution 이 인계로 준다).
- **인계 기한** = 부팅 ② 에서 Solution 의 인계를 기다리는 시간. 원안은 「기한이 지나면 부팅 월드로 진행」이었다.
- **고친 권고**: 현장 구성(부팅 월드 없음)에서는 기한이 지나도 **진행하지 않는다** — 월드 · 로스터 없이 설 수 있는 것이 없다. 알람을 올리고 계속 재시도한다(원장의 주문은 그대로 안전하고 상위는 `UNAVAILABLE` 을 받아 재시도한다). 부팅 월드가 설정된 개발 구성만 기한 뒤 부팅 월드로 진행한다. 기한 기본값 30 s 는 알람 시각으로 쓴다.

**H4 — 리스를 잃는 일이 있나.** 규칙을 **다수결**로 둔다 — 표는 셋(활성 Fleet · 대기 Fleet · 감시자 Solution). 활성 Fleet 은 **자기 표 + 나머지 둘 중 하나**에 닿으면 계속 돈다.

| 상황 | 활성 Fleet |
|---|---|
| Solution 서버가 죽음 | 대기 Fleet 에 닿으므로 **계속 돈다** |
| 대기 호스트가 죽음 | Solution 에 닿으므로 **계속 돈다** |
| 활성 호스트만 망에서 떨어짐(둘 다 안 닿음) | 멈춘다 — 이때는 대기가 Solution 과 다수를 이뤄 승격한다. 멈추는 쪽이 고립된 쪽이다 |

즉 멈추는 것은 **활성 쪽이 스스로 고립된 경우뿐**이고, 그때 멈추지 않으면 두 관제가 함께 로봇을 움직인다. 고객이 보는 멈춤은 전환 시간뿐이다. 단독 구성(H2 기본 off)에는 리스가 없다 — ADR-077 그대로 DB 가 없어도 제어를 계속한다.

**W1 — 감시자 = Solution + Agent.** 그렇게 짠다. 각 Fleet 호스트의 **에이전트**가 상용 이중화의 「자원 에이전트」 자리를 맡는다.

| 에이전트가 하는 일 | 상용에서의 자리 |
|---|---|
| Fleet 프로세스 감시 — 가벼운 확인(살아 있나) · 무거운 확인(`GET /status` · 틱 · 원장 커밋) | LooksAlive · IsAlive |
| 같은 호스트 재기동(창 안 N 번 · R12) | 자원 재시작 |
| 하트비트를 Solution 과 상대 호스트 에이전트에 | 노드 하트비트 · 망 둘 |
| Solution(감시자)의 리스 판정을 받아 Fleet 에 승격 · 강등 지시 | start · stop |

Solution 은 이미 전체 에이전트를 관리한다(TASK-194 · 에이전트 기본 구성). PROP-003 의 「Fleet 생존 관측」(둘째 조각)도 이 길로 풀린다.

**에이전트 실사(#218)** — 설계는 「에이전트가 Fleet 을 띄운다」인데 코드는 아직 거기에 못 미친다.

| 자리 | 지금 | 필요한 것 | 슬라이스 |
|---|---|---|---|
| 기동 | `managed.json` 에 등록된 프로그램을 Solution 의 `Control` 로 시작 · 정지 · 재시작(`servers/agent/src/supervise.rs`). 개발 스택은 `run-local-stack.ps1` 이 직접 띄운다 | 그대로 | — |
| 정지 | 강제 종료뿐(「정상 정지 신호는 아직 없다」) | 정상 정지 요청 → 기한 뒤 강제 종료(D6) | R4 |
| 죽음 감지 · 재기동 | 스스로 죽으면 상태만 바뀐다 | 창 안 N 번 재기동 · 반복 죽음 판정 | R12 |
| 하위 축(`managed_sw.proto`) | Fleet 은 `QuerySafety` · `Alive` · `PushHostHealth` 를 구현하지 않는다 | Fleet 이 구현한다. `Alive` 의 「준비됨」은 ② 이상(프로세스가 떠서 복원을 마침)이다 — ④ 로 두면 Solution 이 꺼져 인계를 기다리는 동안 에이전트가 설치 실패로 보고 되돌린다 | R4 |

**W2 — 따라잡지 못하는 경우.** 열린 시나리오로 남긴다(R14). 후보: 대기 DB 가 메인의 WAL 을 놓쳐(보존 넘김) 스트리밍으로는 영원히 못 따라잡음 → 새로 받기(base backup) 필요 · 그동안은 보호 없는 단독 상태(알람) · 그 사이 메인이 죽으면 「강제 승격 + 유실 범위 확인」 절차(상위와 `seq` 대조 · order-sim 식 재조회)를 사람이 밟는다.

## 14. R1 코드 설계 (#218)

| 자리 | 무엇 |
|---|---|
| 마이그레이션 `0002_fleet_runs.sql` | `ledger.fleet_runs(epoch uuid PK, host text, version text, started_at timestamptz DEFAULT now(), stopped_at timestamptz, clean bool DEFAULT false, serving_solution text, stop_state text, world_hash text)` — 시각은 DB `now()` 한 원천(TASK-194 컨벤션) |
| `ledger.rs` | `begin_run(epoch, host, version) -> Option<PreviousRun>`(직전 행을 읽고 새 행을 한 트랜잭션에) · `note_service(epoch, serving, stop_state, world_hash)` · `end_run(epoch)`(R4 가 부른다) |
| epoch 한 값 | 지금 `OrderGrpc::new` 가 속에서 새 UUID 를 만든다 → 부팅이 한 번 만들고 실행 기록 · `fleet-epoch` 헤더 · 인계 요청(R3)이 같은 값을 쓴다 |
| 기동 순서 | 원장이 닿으면(부팅 때 또는 늦게) 복원 **앞에서** `begin_run`. 직전 행이 `stopped_at` 없이 남았으면 「관제가 비정상 종료됐다」 알람(`fleet_unclean_stop` · 호스트 · 직전 시작 시각) — 부팅 경로는 바꾸지 않는다 |
| 서비스 상태 기록 | `BeginService` · 정지 상태 변화 · 월드 설치 때 `note_service` — R3 인계 요청이 이 값을 싣는다 |
| 적재물 기한 앵커(TASK-194 T0 남은 것) | 벽시계 앵커를 DB `now()` 기준으로 — 다른 호스트로 승격해도 호스트 시계 차이가 기한에 들어가지 않게 |

## 15. R4 코드 설계 (#219 · 승인)

**실사 (#219)** — Fleet `serve.rs` 에 신호 처리가 없고 `serve()` 는 gRPC · HTTP 를 `select!` 로 끝까지 돌린다. `ledger.end_run` 은 있지만 부르는 곳이 없다. outbox 는 채널을 닫고 비울 수단이 없다. 에이전트 `supervise.stop` 은 강제 종료뿐이고(`control.rs` Stop · Restart, `install.rs` 세 곳이 같은 함수), 하위 축은 order-sim 만 구현한다(루프백 평문 21091). Windows 에서 `CTRL_SHUTDOWN_EVENT` 는 서비스만 받으므로, 에이전트의 자식 프로세스인 Fleet 은 OS 종료 때 신호를 받지 못한다 — D6 의 RPC 경로가 Windows 의 실제 정지 경로다.

```mermaid
sequenceDiagram
  participant S as Solution 콘솔
  participant A as 에이전트
  participant F as Fleet
  participant L as 원장
  S->>A: Control(STOP · RESTART) 또는 설치 중 옛 버전 정지
  A->>F: QuerySafety(intent)
  F-->>A: safe · reason (도는 미션 · 충전이 있으면 거부 — PROP-003 P2)
  A->>F: RequestStop(grace_secs) — 선택 RPC
  alt 구현함 · accepted
    F-->>A: accepted
    F->>F: 종료 시퀀스(아래)
    F->>L: end_run(clean = true)
    F-->>A: 프로세스 종료
    A->>A: grace 안에 끝났으면 그대로 · 넘으면 강제 종료
  else UNIMPLEMENTED · 거부 · 무응답
    A->>F: 강제 종료(지금과 같다)
  end
```

**Fleet 종료 시퀀스 — 입구 둘, 몸통 하나**

| 순서 | 무엇 | 코드 자리 |
|---|---|---|
| 입구 | OS 신호(Ctrl-C · Unix SIGTERM/SIGINT · Windows Ctrl-Break/Close) 또는 `RequestStop` → 같은 트리거 하나 | `bin/serve.rs` `shutdown_signal()` · 하위 축 서비스 |
| ① | 단계 = `stopping` — 접수 닫음(gRPC `UNAVAILABLE` · `POST /orders` 503, R2 관문 재사용) · `GET /status` 는 계속 답함 | `BootPhase::Stopping` |
| ② | 관제 루프에 `Shutdown` — 진행 중 틱을 마치고 새 할당 없이 마지막 스냅샷을 outbox 에 넘긴 뒤 outbox 를 닫는다. 로봇에는 명령하지 않는다(D4) | `ServerCommand::Shutdown(oneshot)` |
| ③ | outbox 작성자가 남은 것을 커밋하고 끝날 때까지 기다린다 | `ledger_outbox` 작성자 `JoinHandle` |
| ④ | 녹화 구간 · 타임라인 색인 닫기(있으면) | recorder · index 핸들 |
| ⑤ | `end_run(epoch)` — `stopped_at` · `clean = true` | `ledger.rs` |
| ⑥ | 리스너 닫고 종료(tonic `serve_with_shutdown` · axum `with_graceful_shutdown`) | `serve.rs` `serve()` |
| 기한 | ①~⑥ 전체를 단조 시계로 잰다. `RequestStop` 의 `grace_secs` 가 있으면 그보다 2 s 짧게, 없으면 `FLEET_SHUTDOWN_DEADLINE_SECS`(기본 20). 넘으면 그대로 끝낸다 → `stopped_at` 이 비어 다음 부팅이 비정상 종료로 본다 | — |

- Redis 복사(`ledger_stream`)는 기다리지 않는다 — 복구 원천이 아니고(§1) 다음 부팅의 작성자가 이어 복사한다.

**Fleet 하위 축 (`ManagedSoftwareService`)** — 루프백 평문 `FLEET_PEER_ADDR`(기본 `127.0.0.1:21062`, ADR-057 대역 · order-sim 선례).

| RPC | Fleet 의 답 |
|---|---|
| `QuerySafety` | 도는 미션 · 충전이 없을 때만 `safe`(PROP-003 P2) · 다른 `package_name` 이면 거부 |
| `Alive` | `ready` = 단계가 인계 대기 이상(②) · `detail` = 단계 이름 · `stopping` 이면 `ready = false` |
| `PushHostHealth` | 받는다 · 메모리 90 % · 디스크 5 % 경고 로그(order-sim 과 같은 문턱) · 마지막 수신 시각을 남긴다(PROP-003 「Fleet 생존 관측」의 재료) |
| `RequestStop`(신설 · 선택) | 받으면 종료 시퀀스 시작 · `accepted = true` 를 곧바로 답한다 |

**에이전트** — `supervise.stop` 을 「정상 정지 요청 → grace 안에 끝나기를 기다림 → 넘으면 강제 종료」로 바꾼다. 하위 축이 없거나(`peer_port = 0`) `UNIMPLEMENTED` · 거부 · 무응답이면 지금처럼 곧바로 강제 종료한다. Stop · Restart · 설치 세 곳이 모두 이 함수를 탄다. grace 는 매니페스트 데이터 `stop_grace_secs`(기본 30 · ADR-048 「나머지는 데이터」). 이전 에이전트가 띄운 프로세스(핸들 없이 pid 만 앎)는 지금처럼 `stop` 대상이 아니다(`NotOurs` · 강제 종료만) — 구현 때 정리.

**계약 변경 (`managed_sw.proto` · ADR-048 Am.1)** — 필수 셋 + **선택 하나**.

```proto
// Optional. "Stop the way you stop cleanly, then exit." Answer at once; the
// agent waits up to grace_secs for your process to exit and kills it after
// that. Not implementing it is an answer: UNIMPLEMENTED means an immediate
// kill, as before.
rpc RequestStop(StopRequest) returns (StopAck);

message StopRequest {
  string request_id = 1;
  string package_name = 2;
  Intent intent = 3;
  uint32 grace_secs = 4;
}
message StopAck {
  string request_id = 1;
  bool accepted = 2;   // false = kill me now
  string detail = 3;
}
```

- 옛 계약으로 만든 타사 SW 는 tonic 이 알아서 `UNIMPLEMENTED` 를 돌려주므로 바뀌는 것이 없다. order-sim 은 구현하지 않고 둔다 — 「선택 RPC 를 빼도 된다」의 실물 증거가 된다.

**결정 (Master)**

| # | 질문 | 권고 |
|---|---|---|
| Q1 ✅ | Fleet 의 `QuerySafety` | **이미 결정 — PROP-003 P2**: 도는 미션 · 충전이 없을 때만 안전(「진행 중 미션 N건 · 충전 M대 — 솔루션을 먼저 정지하세요」 · 재시도 30 s). 솔루션 정지(graceful = 일을 비움) → Released → `QuerySafety` 허용 → `RequestStop` → 종료 시퀀스(프로세스를 깨끗이 내림)로 한 흐름이다. OS 신호는 묻지 않고 곧바로 종료 시퀀스 |
| Q2 ✅ | 계약 변경 모양 | **확정(#219 권고대로)** — `RequestStop` + 매니페스트 `stop_grace_secs` · ADR-048 Am.1 |
| Q3 ✅ | Windows 서비스 래퍼 | **확정(#219 권고대로)** — R13(정전 · UPS)로 미룬다 |

**게이트** — Fleet: 루프 `Shutdown` 이 outbox 를 비우고 끝남 · `stopping` 에서 접수 거절 · `RequestStop` → `fleet_runs.clean = true` · 기한 초과 시 `clean = false` 남음. 에이전트: 가짜 하위 축(구현 / `UNIMPLEMENTED` / 무응답) 셋에서 정상 종료 · 강제 종료 갈림(`tests/lower_axis.rs`). 드릴: 로컬 스택에서 `RequestStop` 으로 멈춘 뒤 재기동 → 비정상 종료 알람 없음 · kill 뒤 재기동 → 알람 있음. fmt · clippy · 전 스위트(`PROBE_REQUIRE_DB=1`).

## 16. R12 설계 — 같은 호스트 재기동 · 반복 죽음 (#219 · Master 승인 대기)

**실사 (#219)** — 에이전트는 자기가 띄운 프로세스가 스스로 죽으면 다음 상태 조회 때 `try_wait` 로 알아채고 `Stopped` 로 보고할 뿐, 다시 띄우지 않는다(`supervise.rs` `tracked_state`). 상태는 `Running` · `Stopped` · `Unreachable` · `Unresponsive` 넷(`agent.proto` `SoftwareState`)이고 Solution(`agent_reporting.rs` · `sw_instances.rs`)과 콘솔(`SwInstancesPanel.tsx` · 로캘 세 벌 · icon-map §19)까지 이어진다. Fleet 은 다시 떠도 같은 부팅 시퀀스를 타고, 직전 실행이 깨끗하지 않았으면 스스로 「비정상 종료」 알람을 올린다(R1).

```mermaid
stateDiagram-v2
  [*] --> 실행: 에이전트가 기동
  실행 --> 정지: 에이전트가 정지(정상 정지 · 강제 종료)
  실행 --> 정지: 스스로 끝남 · 종료 코드 0
  실행 --> 재기동대기: 스스로 죽음 · 종료 코드 ≠ 0 또는 신호
  재기동대기 --> 실행: 백오프(1 s → 2 → 4 … 30 s) 뒤 다시 기동
  재기동대기 --> 반복죽음: 창(10분) 안 재기동 3번 초과
  반복죽음 --> 실행: 운영자 「기동」(횟수 초기화)
  반복죽음 --> 정지: 운영자 「정지」
```

| 자리 | 무엇 |
|---|---|
| 감시 | 에이전트가 1 s 마다 자기가 띄운 프로세스의 종료를 본다(핸들 있는 것만 — 에이전트 재시작 뒤 pid 만 아는 프로세스는 지금처럼 `Unresponsive` · `Unreachable` 판정) |
| 정책 | 매니페스트 데이터 `restart`: `on_failure`(기본) · `never`. 종료 코드 0 은 스스로 끝낸 것이라 다시 띄우지 않는다(예: 현장에서 Ctrl-C 로 Fleet 을 내림) |
| 백오프 · 창 | 1 s 에서 두 배로 30 s 까지 · 10분 창 안 3번을 넘으면 **반복 죽음** — 재기동을 멈춘다(격리). 값은 매니페스트로 바꿀 수 있다 |
| 보고 | `SoftwareState` 에 `SOFTWARE_CRASH_LOOP`(반복 죽음) 추가 · 재기동할 때마다 에이전트 로그 · 반복 죽음은 Solution 에 알림(콘솔 알림 목록) |
| 풀기 | 운영자가 「기동」을 누르면 횟수를 지우고 다시 띄운다. 「정지」면 정지로 남는다 |
| 콘솔 | 설치본 상태 「반복 죽음」 — 아이콘은 icon-map 에 없으므로 **디자인 요청 30**, 그동안 글자만 |

**결정 (Master)**

| # | 질문 | 권고 |
|---|---|---|
| Q1 | 재기동 정책의 기본값 — 모든 관리 대상인가, 우리 SW 만인가 | **모든 관리 대상에 `on_failure` 기본 · 매니페스트 `restart: never` 로 끔**. 에이전트는 대리인이고(ADR-048), 되살아난 프로그램의 안전은 그 프로그램의 부팅이 책임진다(Fleet = 부팅 시퀀스). 끄고 싶은 업체는 데이터 한 줄로 끈다 |
| Q2 | 반복 죽음 기준 | **10분 안 3번 초과 → 재기동 멈춤 + 알림**. 상용 이중화(§10)의 「창 안 N 번 뒤 다른 노드로」와 같은 모양이고, 이중화 구성에서는 이 판정이 R10 자동 전환의 입력이 된다 |
| Q3 | 종료 코드 0 | **다시 띄우지 않는다** — 스스로 끝낸 것(사람이 현장에서 내림 · 종료 시퀀스)을 되살리면 사람의 정지를 덮는다 |

**게이트** — 에이전트: 죽는 자식(종료 코드 ≠ 0)이 백오프로 다시 뜸 · 코드 0 은 그대로 정지 · 창 안 3번 초과 → 반복 죽음 · 「기동」으로 풀림 · `never` 는 다시 띄우지 않음. Solution: 새 상태 저장 · 알림. 드릴: 로컬 스택에서 에이전트가 Fleet 을 띄우고 Fleet 을 kill → 다시 뜸 · 인계 · 비정상 종료 알람.

## 7. 결정 (Master)

| # | 결정 | 권고 |
|---|---|---|
| D1 ✅ | 시작 · 재시작 구분 없이 부팅 시퀀스 하나 · 종료 시퀀스 하나 | **확정(#218)** |
| D2 ✅ | 복구 원천 = 원장 · Solution 인계 · 로봇. Redis 제외. 정상/비정상은 기록 · 알림만 가른다 | **확정(#218)** |
| D3 ✅ | 인계는 Fleet 이 **Solution 서버에** 청한다(`RequestHandover` · §13) | **확정(#218)** |
| D4 ✅ | 종료 시퀀스에서 로봇에 명령하지 않는다(받은 경로 끝에서 멈춤) | **확정(#218)** |
| D5 ✅ | 인계 기한 30 s — 현장 구성은 기한이 지나도 진행하지 않고 알람 · 재시도, 개발 구성(부팅 월드)만 진행(§13) | **확정(#218)** |
| D6 ✅ | 정지 경로 둘 — Fleet 이 OS 신호(Ctrl-C · SIGTERM · Windows 서비스 정지)로 종료 시퀀스를 돌리고, 에이전트는 하위 축에 **정상 정지 요청 RPC**(선택 · 미구현 `UNIMPLEMENTED` 이면 지금처럼 강제 종료)를 먼저 보낸 뒤 기한이 지나면 강제 종료한다 | **확정(#218 「R4 는 권고대로」)** — Windows 에서 남의 프로세스에 Ctrl-C 를 보내는 길은 콘솔 공유가 필요해 불안정하다 · RPC 는 OS 와 무관 · 외부 업체 계약(ADR-048)이라 선택으로 둔다 |

**이중화 (§9)**

| # | 결정 | 권고 |
|---|---|---|
| H1 ✅ | 이중화 형태 = 메인 · 백업(active-standby) | **확정(#218)** |
| H2 ✅ | 자동 전환 = 옵션 · **기본 off**(실물 호스트가 하나 더 필요) | **확정(#218)** |
| H3 ✅ | 비동기 복제 금지 · 별도 DB 호스트 또는 동기 복제 | **확정(#218)** |
| H4 ✅ | 리스(다수결 · §13)를 잃으면 멈춤(이중화 구성만 · ADR-077 개정) · DB 배치 a/b · 기본형 b | **확정(#218)** |
| H5 ✅ | 로봇 쪽 = 메인 · 백업 주소를 미리 적어 두고 인증(Master 현장 방식 · §12) | **확정(#218)** — 우리 구성에서의 모양은 W4 |

**자동 전환 세부 (§10 · §11)**

| # | 결정 | 권고 |
|---|---|---|
| W1 ✅ | 감시자 = Solution 서버 + 각 호스트 에이전트(§13) | **확정(#218)** |
| W2 ✅ | 대기 DB 가 **뒤처진 동안에만** 자동 전환을 보류한다(확정 #218 · 못 따라잡는 경우 = R14 시나리오). 동기 복제가 정상인 평소에는 커밋이 대기 DB 에 닿아야 끝나므로 대기는 늘 최신이고 전환은 곧바로다. 뒤처짐은 대기가 꺼졌다 돌아와 따라잡는 중일 때만 생긴다 — 그때 메인이 죽으면 자동 전환하지 않고 알람, 사람이 「유실 가능성을 알고 승격」할 수 있다 | **뒤처진 동안만 보류** — 「오더를 잃지 않는다」 |
| W3 ✅ | 옛 활성 노드는 돌아와도 대기로만(자동 되찾기 없음) | **확정(#218)** |
| W4 ✅ | 로봇 연결 — ADR-053 유지 + 로봇에 메인 · 백업 브로커 주소 둘 · 같은 CA | **정리(#218)** — Master: 로봇이 서버인 방식은 TCP 직접 구현 때의 것, MQTT 에서는 그 개념이 아니다. 원칙(둘을 미리 알고 인증)만 옮긴다 |

D1 · D2 · H1 · H2 · H4 는 ADR 로 올린다(재시작 · 이중화 모델 — 운영 · 신뢰성 · 안전 세 축, 되돌리기 어렵다).

## 8. 슬라이스

| # | 범위 | 게이트 |
|---|---|---|
| R0 ✅ | 부팅 월드 없이 복원된 일이 있을 때 인계 월드가 예약으로만 들어가던 결함 — `637287da` | 코어 테스트(옛 코드 실패 확인) |
| R1 ✅ #218 | 실행 기록 표(`0002_fleet_runs`) · 부팅 ① 기록(부팅 때 · 늦게 닿을 때) · 비정상 종료 알람 `fleet_unclean_stop` · `fleet-epoch` = 실행 epoch — 실물 두 번 기동(강제 종료 사이)으로 확인. 서비스 상태 기록(`note_service`)은 소비자인 R3 과 함께 · 적재물 기한 앵커는 R1b | 원장 스위트 |
| R2 ✅ #218 | 부팅 단계(`BootPhase` = 인계 대기 · 되찾기 · 서비스) — 코어가 인계 전에는 주문을 들이지 않고(큐에 남음 · `FleetNotReady` 로 거절하지 않음) 할당 · 충전 사이클도 멈춤 · claim window 는 인계 시각부터 · 런타임이 인계 기한(`FLEET_HANDOVER_DEADLINE_SECS` 기본 30 · 단조 시계)을 재고 부팅 월드가 있으면 진행, 없으면 `fleet_handover_overdue` 알람 뒤 계속 대기 · 관제 루프가 단계를 `watch` 로 게시 → gRPC `SubmitOrder` `UNAVAILABLE`(`fleet is starting…`) · `POST /orders` 503 · `GET /status`(단계 · epoch · 호스트 · 버전 · 서비스 중 솔루션 · 기한 초과). 재시작 드릴은 R3 뒤(인계 요청 없이는 현장 구성이 인계를 받지 못한다) | fleet serve 스위트 · 변이 3건 |
| R3 ✅ #218 | 인계 요청 — proto `FleetSignalService.RequestHandover`(epoch · 직전 서비스 솔루션) · Solution `fleet_handover`(직전이 Running → 그것 · Stopping → `InitFleet` + `ShutdownFleet` · 그 밖 → 가장 최근 Running · 없으면 `HANDOVER_NONE`, 인계를 마치고 답) · Fleet `handover`(1 s 두 배 30 s 재시도 · 없음 → Released 로 서서 접수 엶) · 실행 기록에 서비스 기록(`serving_solution` · `stop_state` · `world_hash`, 원장이 늦으면 5 s 재시도) · **로컬 스택 드릴**: 기동 = `last=None` → 최근 Running 인계 · `-RestartFleet` = 비정상 종료 알람 + `last=직전 솔루션` → 1.7 s 에 인계 · 되찾기 창은 인계 뒤 60 s | Solution · Fleet 스위트 · 드릴 |
| R4 ✅ #219 | 종료 시퀀스 — `800c726a`(에이전트 정상 정지 · `RequestStop` · `stop_grace_secs`) · `9df0bc61`(Fleet 신호 · `RequestStop` → 한 시퀀스 · `stopping` 단계 · outbox · 녹화기 기다림 · `end_run` · 기한 · 하위 축 21062). **로컬 스택 드릴**: 일이 돌 때 `QuerySafety` 거부(「2 mission(s) under way …」) · `Alive` 준비됨(`reclaiming`) · `RequestStop` → 168 ms 에 종료 · `fleet_runs.clean = true` → 재기동은 알람 없이 복원 · 인계 / `-RestartFleet`(kill) → 다음 부팅 「관제가 정상 종료되지 않았습니다」 알람. Windows 서비스 래퍼 = R13 | 스위트 · 로컬 스택 드릴(정상 종료 / kill 둘 다) |
| R5 | 드릴 — mTLS 스택에서 주문을 넣는 중 Fleet 정상 종료 · kill 각각 → 인계 · 되찾기 · 집계 일치 | 드릴 기록 |
| R6 | 콘솔 — 부팅 단계 · 비정상 종료 · 호스트 전환 알람 표시(디자인 요청) | tsc · eslint · vitest · e2e |
| R7 | 활성 리스 — 원장 잠금 · ⓪ 대기 단계 · 리스를 잃으면 스스로 멈춤(이중화 구성만) · 실행 기록에 호스트 | 원장 스위트 · 두 프로세스 테스트(한쪽만 제어) |
| R8 | 이중화 드릴 — 두 호스트(또는 두 프로세스 + 가상 주소 · **Master #218: 백업 호스트를 `fleet-backup` 도커 컨테이너로 세우고 그 안에 에이전트를 설치해 에이전트 · Fleet 이중화를 함께 시험** — 망 분리는 `docker network disconnect` 로 흉내, 방식 b 는 컨테이너마다 DB · 동기 복제. Linux 컨테이너라 Windows 서비스 정지 · UPS(R13)는 여기서 못 본다) · 메인 kill → 백업 승격 · 로봇 재접속 · 주문 집계 일치 · 네트워크 분리(메인이 DB 만 잃음) → 메인이 멈춤 | 드릴 기록 |
| R9 | 배포 문서 — 두 호스트 설치 · 인증서 SAN · 시간 동기화(TASK-194) · 원장 DB 배치 a/b · 상용 이중화 연동(시작/정지 = 시퀀스, 감시 = `GET /status`) | 문서 |
| R10 | 자동 전환(builtin) — 감시자 리스(Solution) · 하트비트 망 둘 · 스스로 멈춤 · `FLEET_HA` | 두 프로세스 + 감시자 테스트 · 드릴 |
| R11 | 관제마다 자기 DB — 동기 복제 설정 · 승격(`pg_promote`) · 뒤처짐 감시 · 복귀(다시 받기) | 두 DB 드릴(전환 전후 `seq` 연속 · 유실 0) |
| R12 | 같은 호스트 재기동 먼저(창 안 N 번) · 반복 죽음 감지와 격리 | 죽는 항목을 넣은 드릴 |
| R13 | 정전 — UPS 신호 → OS 종료 → 종료 시퀀스가 Windows 서비스 종료 시간 안에 끝남 · 두 대 동시 부팅 | 드릴 |
| R14 | 시나리오 — 대기 DB 가 못 따라잡는 경우(WAL 유실 → 다시 받기 · 보호 없는 구간 · 그때 메인이 죽으면 강제 승격 + 유실 범위 확인) | 시나리오 문서 · 드릴 |
