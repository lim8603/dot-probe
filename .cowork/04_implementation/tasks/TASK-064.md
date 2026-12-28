# TASK-064 — `servers/agent` (발견 · 등록 · 헬스 · 원격 설치 · 코디네이션)

> **문서 역할:** Instance (상세 Task 문서). registry 본문은 요약 + 이 문서 포인터. 새 서버 크레이트라 다세션 Task 로 분리 관리(재발방지 규칙 R2).

| 항목 | 내용 |
|------|------|
| Task ID | TASK-064 |
| 제목 | `servers/agent` — 브로드캐스트 발견 · 등록 · 헬스 · 원격 설치 · 관리 대상 SW 코디네이션 |
| 관련 Milestone | MS-008 |
| 관련 Intent | INT-006 (AGT-001~009 · BR-AGT-01~03) |
| 담당 | Forge |
| 상태 | **Done (#157) — ①②③ (#142·#143·#144) · ④ 전부(a·b·c·d).** ④-a `OrderIntent` 4변형 포트 계약 (#151) · ④-b-① 작업양식 펼치기 (#153) · ④-b-②a 배차 전 로봇 핀 (#154) · ④-b-②b `service_point` 최근접 핀 이동 (#155) · ④-c 준비 신호→설치 트리거→완료 loopback + 전송 mTLS (#155·#156) · **④-d 콘솔 SW 업데이트 주문 다이얼로그 + Fleet `POST /orders` 브리지 (#157)** — 주문 하나가 사람 손에서 나 로봇을 업데이트하고 되돌린다(실 브라우저 E2E 6/6). ④ 상세 = [design_decisions_sw_update_order.md §5~§11](../../03_design_artifacts/design_notes/design_decisions_sw_update_order.md) · 이월 라우팅 = 아래 **§종결 (#158)**. ⚠ 실 3서버 왕복+실 mTLS 실기동은 **TASK-067** 로 이관 |
| 의존 | TASK-002, TASK-014, TASK-100, **TASK-159 Done** · 실질 선행 = **TASK-149**(서명 발급) |
| 근거 문서 | **ADR-048**(두 채널·두 국면·대리인) · **ADR-047**(발견·빌드 서명 키) · **ADR-046**(3층·권한 rung) · ADR-041(TLS·mTLS) · INT-006 |

---

## 개요

`probe-agent` 는 **장치마다 하나 도는 경량 데몬**이고, **심부름꾼이 아니라 대리인**이다
(Master #142 — *"agent 단어 그 자체로써의 행위"*). 위로는 Solution 에게 위임받고,
아래로는 그 위임을 근거로 관리 대상 SW 를 **명령하고 질의한다.**

**발견은 입구일 뿐 본체가 아니다** — INT-006 이 적은 *"관리 대상 SW 와 양방향 통신하는
**코디네이션 계층**"* 이 본체다. 이것이 없으면 `systemd` 로 충분하다.

**대리인의 성질 — 계약 세 줄이 이미 그렇게 적혀 있다**

| 조항 | 뜻 |
|---|---|
| **BR-AGT-01** — 안전 미충족 시 절대 진행 안 함 | **거부권**이 있다 |
| **BR-AGT-02** — 헬스체크 실패 시 자동 롤백 | 물어보지 않고 **스스로 수습**한다 |
| **ADR-047** — 설치 직전 스스로 재검증 | 보낸 쪽을 믿지 않는다 |

셋 다 심부름꾼이면 없을 조항이다. 그리고 **상위와 끊겨도 위임 범위는 끝낸다**(설치 도중
연결이 끊기면 롤백까지 마치고 나중에 보고).

---

## 실사 (#142)

| 확인 | 사실 |
|---|---|
| ✅ | `agent.proto` 는 **이미 컴파일된다** — `probe.agent` 가 `probe-proto` 에 생성돼 있다 |
| ⚠ | **구현은 0건** — `AgentService` 문자열이 리포 전체에서 doc comment 한 줄뿐 |
| ⚠ | **한 서비스에 두 방향이 섞여 있다** — `ReportHealth(stream)` 는 client-stream 이라 **agent 가 클라이언트**여야 하고, `ExecuteUpdate` 만 agent 가 서버다 |
| ⚠ | **어휘가 갈린다** — proto 는 `device_type`·`device_serial`, 원장은 `host_name`·`host_address`. 발견 응답에 필요한 **agent 버전·호스트 주소 칸이 없다** |
| ⚠ | **Solution 에 tonic 서버가 없다** — `tonic` 을 클라이언트로만 쓴다(`fleet_client`·`ordersim_client`). 등록 표면은 **신규 인바운드** |
| ⚠ | **`Fleet → Solution` 방향이 없다** — 안전 확보 신호가 갈 길이 없다 |
| ✅ | 받을 자리 = `sw_instances`(TASK-159) · 헬스 지표 = `probe-system`(문서가 소비자를 *"Agent telemetry"* 라 명시) · 서버 크레이트 선례 = `servers/order-sim` |
| ⚠ | `sw_packages.rs::deploy` 가 검증만 하고 `"agent rollout deferred to MS-008"` 을 반환한다 — **그 자리가 채워질 자리** |

---

## 구조

### ① proto 는 둘로 갈린다 — 보는 사람이 다르다

| 파일 | 누가 보나 | 성격 |
|---|---|---|
| `agent.proto` | **우리만** (Solution ↔ agent) | 내부 명령 표면 — `Announce`·`Register`·`ReportHealth`·**`Stage`**·**`Install`**·`Control`·`Rollback` |
| **`managed_sw.proto`** (신설 제안) | **타사 벤더** (agent ↔ 관리 대상 SW) | **공개 계약 3 RPC** — `ManagedSoftwareService` |

한 파일에 두면 *"인터페이스만 맞추면 된다"* 며 건네는 문서에 **우리 내부 원격 명령
표면까지 딸려 간다.** 벤더가 구현할 것은 **하나**여야 한다.

**아래 축 3 RPC 가 타사 계약의 전부다** (ADR-048 §Decision 5)

| RPC | 무엇 |
|---|---|
| `QuerySafety` | *"지금 정지·업데이트해도 되나?"* → `{ safe, reason, retry_after }` |
| `PushHostHealth` | agent → SW, 호스트 CPU·메모리·디스크 (SW 의 자기보호용) |
| `Alive` | 설치 후 **기동 확인** |

나머지(설치 폴더 · 압축 해제 · 설치 후 bat · 기동할 실행파일)는 **코드가 아니라
매니페스트 데이터**다. 타사는 셋을 구현하고 매니페스트를 쓴다.

### ② 크레이트·모듈

```mermaid
graph TB
  subgraph AG["servers/agent — 신설 (probe-agent-server · bin: agent-serve)"]
    LIB["lib.rs — 순수 도메인<br/>serve feature 없이 빌드·테스트"]
    ID["identity.rs — 이 호스트가 자기를 말하는 법"]
    MAN["manifest.rs — 설치 폴더·bat·실행파일·확인법<br/>(릴리즈가 든다)"]
    STG["stage.rs — ① 전송 국면<br/>받기·해시·보관 · 설치하지 않는다"]
    INS["install.rs — ② 설치 국면 상태 기계<br/>질의→해제→bat→exec→Alive→(실패 시 롤백)"]
    TR["trust.rs — OTA_PUBLIC_KEY 내장<br/>설치 직전 스스로 재검증"]
    SUP["supervise.rs — 기동·정지·재시작 (AGT-006)"]
    PEER["peers/ — 아래 축 클라이언트<br/>QuerySafety · PushHostHealth · Alive"]
    HL["health.rs — probe-system + peers 집약 → 보고 1건"]
    DISC["discovery/{udp,mdns}.rs"]
    BIN["bin/serve.rs — 배선"]
  end
  subgraph SOL["servers/solution — 확장"]
    SREG["agent/registry.rs — 인바운드 gRPC ⚠ 신규 표면"]
    SCMD["agent/commander.rs — Stage·Install·Control·Rollback"]
    SDISC["agent/discovery.rs — UDP 프로브 · mDNS 브라우즈 → 후보"]
    SWI["entities/sw_instances.rs ✅ + Staged"]
  end
  subgraph FL["servers/fleet — 확장"]
    SAFE["안전 판정 (위치·전원·작업·모드)"]
    HOLD["배차 보류"]
    SIG["→ Solution 신호 ⚠ 신규 방향"]
  end
  HL --> PEER
  INS --> TR
  INS --> MAN
  INS --> SUP
  SCMD --> SREG
  SIG --> SCMD
  SAFE --> HOLD
```

**층 배치 원칙** — `lib.rs` 는 `serve` feature 없이 선다. **설치 상태 기계 · 매니페스트
해석 · 안전 판정 조합**이 전부 순수 도메인이라 **소켓 없이 테스트**할 수 있고,
tonic · mDNS · 프로세스 기동만 feature 뒤로 간다(`servers/order-sim` 이 그 형상).

**대리인 성질이 사는 자리** — `trust.rs`(서버를 믿지 않는다) · `install.rs`(실패 시
스스로 롤백, 끊겨도 마무리) · `peers/`(거부를 받으면 진행하지 않는다). 이 셋이 없으면
심부름꾼이다.

### ③ 시퀀스

전체 흐름(전송 국면 · 설치 국면 · 두 채널)은 **ADR-048 §구조 그림**,
발견·승인·서명 검증은 **ADR-047 §구조 그림**이 든다. 여기서는 반복하지 않는다.

---

## 슬라이스

| | 무엇 | 판정 |
|---|---|---|
| **①-a** | ✅ **Done (#142)** — UDP 발견 → 후보 → 승인 → 원장 | 진짜 agent 를 띄워 스캔하면 후보로 뜨고, **승인 전에는 원장에 행이 없으며**, 승인하면 `source='Discovered'` 행이 선다 (통합 3건) |
| **①-b** | ✅ **Done (#142)** — mDNS 광고·브라우즈, 두 갈래 병렬 + 합병 | UDP 를 **아무도 없는 대역**(RFC 5737)으로 쏜 채 스캔해도 mDNS 로만 보이는 호스트가 후보로 선다 |
| **②-a** | ✅ **Done (#143)** — 아래 축 계약 + supervise. `managed_sw.proto` 공개 · order-sim 이 첫 관리 대상 SW | agent 가 기동·정지하고 `QuerySafety` **거부를 존중한다**. 실기동 3프로세스로 확인 |
| **②-b** | ✅ **Done (#143)** — 헬스 축. `health.rs` 집약 · `AgentReportingService` · **Solution 인바운드 gRPC**(47420, 별도 포트) · **한 틱이 두 방향** | agent 헬스가 Solution 원장에 흐른다. **4프로세스 실기동에서 `Unreachable` → `Running` 이 원장에 반영됐다** |
| **③-a** | ✅ **Done (#144)** — 전송 국면. `ReleaseDeliveryService`(Solution) · agent `trust`/`store`/`stage` · **TASK-149 `sign-package`** | **서명된 릴리즈를 CLI 로 만들어** 올리고, agent 가 당겨 받아 해시·서명이 맞을 때만 `Staged` 가 된다. **남의 키로 서명된 것은 거절되고 조각도 안 남는다**(실기동 양성 대조) |
| **③-b** | ✅ **Done (#144)** — 설치 국면. `manifest.rs`(아티팩트 안의 매니페스트) · `install.rs`(상태 기계 + 롤백) · `peers/book.rs` · 마이그레이션 0030(TASK-065 결속) | **실기동 관통** — 서명된 zip → 압축 해제 → 기동 → `Alive` → 포인터 이동. 업데이트가 **도는 프로세스에 안전을 묻고** 갈아 끼운다. 실패하면 **스스로 되돌아간다**(실기동에서 실제로 한 번 발생) |
| **④-a** | ✅ **Done (#151)** — `OrderIntent` 4변형 포트 계약(이동 주문 접수) | 포트가 4변형을 받는다 |
| **④-b** | ✅ **Done (#153·#154·#155)** — 작업양식 펼치기(①) + 배차 전 로봇 핀(②a) + `service_point` 최근접 핀 이동(②b) | SW 업데이트 주문이 로봇마다 최근접 service_point 로 핀된 주차·hold 미션(Order:Mission 1:N)으로 펴진다 |
| **④-c** | ✅ **Done (#155·#156)** — Fleet→Solution 준비 신호(①) + 신호→설치 트리거(②a) + 완료 loopback(③) + 전송 mTLS(②b) | 신호가 설치를 걸고, 설치 완료가 미션을 닫아 로봇이 복귀한다. **④ 백엔드 축 관통** |
| **④-d** | ✅ **Done (#157)** — 콘솔 [+ 주문 추가] SW 업데이트 주문 다이얼로그 + Fleet `POST /orders` 브리지(`OrderSource::Console` · `ws_router` TLS 상속 · admit 동기) | 콘솔이 SW 업데이트 주문을 낸다. **실 브라우저 E2E 6/6**(Chromium) |

**순서 근거** — ②가 없으면 ③의 안전 질의가 갈 곳이 없고, ④는 **TASK-166**(모드 축 분리)이
서야 안전 판정이 참이 된다(지금은 `ManualControl` 이 `Nominal` 이라 수동 키 로봇에 배차된다).

---

## 착수 시 정할 것

| | 결정 | 결론 |
|---|---|---|
| 1 | **`agent.proto` 정리 범위** | ✅ **①에서 전부 (#142).** 방향을 두 서비스로 가르고 어휘를 `host_*` 로 정정했다. 아무도 안 쓰고 있었으므로 공짜였다 |
| 2 | **Solution 인바운드 gRPC 의 포트·TLS** | ⏳ **②-a 에도 필요 없었다** — 발견도 제어도 **Solution 이 당기는 쪽**이다. 인바운드가 처음 필요해지는 것은 **헬스 스트림**이므로 **②-b** 로 미룬다. 의견은 그대로 **별도 포트 + mTLS**(axum 과 같은 포트에 얹으면 `insecure-plaintext` 경계가 흐려진다). 〔#143 추가〕 **아래 축은 이 규칙을 안 따른다** — loopback 평문이 기본이고 근거는 §②-a 실행 기록 ⓑ |
| 3 | **키 회전 완화책** (ADR-047 이 지목) | 키 **2개 동시 신뢰 창** — 회전이 재설치 순서에 의존하지 않게 |
| 4 | **TASK-149 선행 여부** | tracer 는 ①까지, **서명 검증 관통은 ③에서 TASK-149 와 한 슬라이스** — 안 그러면 검증 경로가 테스트 픽스처에서만 참이 된다 |

---

---

## 슬라이스 ①-a 실행 기록 (#142)

**선 것** — `proto/agent.proto` 재작성(두 방향 = 두 서비스 · `host_*` 어휘 · `Stage`/`Install` 분리) ·
`servers/agent` 신설(`probe-agent-server`, bin `agent-serve`) · `entities/agent_discovery.rs`(스캔 ·
후보 · 승인) · 통합 스위트 `tests/agent_discovery.rs`.

**검증** — solution **179** · agent **11**(순수 도메인 7 은 protoc·소켓 없이) · clippy `-D warnings` 0 ·
`fmt --check` 0 · `authz_sweep` 2/2(새 라우트 2건 등재).

**실기동** — `agent-serve` 를 띄워 `agent-id` 영속 · `netstat` 으로 **udp/47411 · tcp/47412 바인드 확인** ·
평문 경고 출력 확인. ⚠ **셸에서 살아 있는 프로세스에 UDP 왕복은 못 찍었다**(Git Bash `/dev/udp` 읽기가
돌아오지 않는다 — 도구 한계이지 결함 징후가 아니다). 프로토콜 왕복은 통합 테스트가 **진짜 응답자**로 덮는다.

**실행이 알려 준 것 3건**

| | 무엇 |
|---|---|
| ⓐ | **`authz_sweep` 이 순서 결함을 잡았다** — 스캔이 게이트를 지나면 **성공해 버려**(원장을 안 건드리므로 옳다) 스윕 규칙과 부딪혔다. 대상을 **본문으로 받아 검증**하게 고쳤고, 그게 API 로도 옳다(브로드캐스트는 서브넷을 못 넘으니 운영자가 대상을 적어야 한다) |
| ⓑ | **스윕 인벤토리가 주석 속 라우트 표기까지 잡는다** — 소스 텍스트 스캐너라 문서 문단이 걸렸다. 산문에서는 메서드 호출 형태를 쓰지 않는다 |
| ⓒ | **`unsafe` 가 워크스페이스 린트에 막혀** 테스트가 환경변수를 못 바꾼다 → 포트를 `ScanRequest.port` 로 받게 했고, 이것도 API 가 나아졌다(기본 포트를 못 여는 현장) |

## 슬라이스 ①-b 실행 기록 (#142)

**선 것** — `mdns-sd 0.20`(**Apache-2.0 OR MIT**, 카피레프트 트립와이어 통과) ·
agent `mdns.rs`(`_probe-agent._tcp` 광고, 인스턴스 이름 = `agent_id`) ·
Solution `browse_mdns` + `merge` · 두 갈래를 **`tokio::join!` 로 같은 창에서 병렬**.

**설계 판단 3건**

| | 무엇 |
|---|---|
| ⓐ | **TXT 는 읽을 수 있는 키로 싣는다.** 같은 내용을 protobuf 로 접어 한 칸에 넣으면 드리프트가 원천 봉쇄되지만, `dns-sd -B` 로 들여다볼 때 불투명해진다 — ADR-047 이 mDNS 의 강점으로 꼽은 *"도구가 많다"* 가 그 자리에서 사라진다. 대신 키를 **양쪽에 복제하고 단위 테스트가 같은지 단언**한다(이월 B23 관용구 + 가드) |
| ⓑ | **인스턴스 이름은 `agent_id`** — 호스트 이름을 쓰면 같은 이름의 기계가 둘 있는 현장에서 광고가 서로를 덮어쓴다 |
| ⓒ | **mDNS 실패가 스캔을 실패시키지 않는다.** 멀티캐스트를 막는 현장에서 UDP 는 멀쩡하다 — 한쪽이 죽었다고 전체를 세우면 사각이 둘인 설계가 자기를 배반한다. agent 기동도 같다 |

**ADR-047 정정 1건** — 초판의 *"발견 경로는 `sw_instances.source` 에 남는다"* 는 **한 호스트가
두 갈래로 동시에 답한다**는 실측으로 뒤집혔다. 원장은 `Discovered` 하나, 갈래는 후보의
`via`(합집합). ADR-047 §Decision 1 에 정정 박스를 달았다.

**검증** — solution **184** · agent **12** · 라이선스 게이트 2/2(`no_third_party_dependency_blocks_commercial_relicensing` ·
`probe_crates_declare_the_agpl`) · clippy 0 · fmt 0. **왕복 테스트 5회 연속 통과**(flaky 아님).
**실기동** = 바이너리에서 *"advertising over mDNS"* + **udp/5353 바인드 확인**.

> ⚠ **크로스 OS 미확인 — 9/1 CI 리셋 후 최우선 확인 대상.**
> 멀티캐스트는 인터페이스 선택·루프백·방화벽 동작이 OS 마다 다른데, **Windows 에서만
> 확인했다.** CI 정책의 「돌린다」 조건 2번(크로스 OS)·3번(의존성 변경)에 정확히 걸리는
> 변경인데 태울 분이 없었다. 리셋 후 첫 푸시에서 **Linux·macOS 의 `agent_discovery`
> 스위트**를 먼저 본다.

---

## 슬라이스 ②-a 실행 기록 (#143)

**선 것** — `proto/managed_sw.proto` **신설**(`probe.managedsw`, 3 RPC) · agent
`peers/{safety,client}.rs` · agent `supervise.rs`(원장 + 프로세스 감독) ·
`Control` RPC 관통 · order-sim `managed.rs`(**첫 관리 대상 SW**) + `serve_managed`.

**계약 판단 4건**

| | 무엇 |
|---|---|
| ⓐ | **`managed_sw.proto` 는 아무것도 import 하지 않는다.** `common.proto` 한 줄이면 벤더가 우리 envelope 를 받고, 거기서부터 어휘 전체가 딸려 간다. 상관 id 는 불투명한 문자열 한 칸으로 충분하다. 주석도 **영문** — 이 파일만 밖으로 나간다 |
| ⓑ | **아래 축은 loopback 평문이 기본.** 위 축(ADR-041 mTLS)과 규칙이 다른 것은 청중이 달라서다 — 타사에게 우리 CA 를 요구하면 계약 세 줄짜리 통합이 인증서 배포 사업이 된다. 실질 통제는 **바인드 주소**이고, 비-loopback 바인드는 경고를 낸다. 걸어야 하는 현장은 원장의 `peer_url` 로 건다 |
| ⓒ | **`peer_port = 0` 은 침묵이 아니라 선언이다.** 아래 축을 구현하지 않겠다는 답이므로 진행한다. 침묵과 같이 다루면 계약 미구현 SW 가 영원히 업데이트되지 않는다 |
| ⓓ | **`QuerySafety` 는 `Intent` 를 든다** — *"멈춰도 되나"* 와 *"4분간 없어도 되나"* 는 다른 질문이다. 단 order-sim 은 셋을 **같게** 판정한다(재시작도 진행 중 주문을 똑같이 잃는다) |

**닫히는 쪽으로 실패한다 (BR-AGT-01)** — 판정은 `peers/safety.rs` 에 **소켓 없이**
있다. 어려운 부분은 호출이 아니라 *"답을 못 받았을 때"* 이기 때문이다. `Unreachable`
(전송 실패·타임아웃)은 `Hold` 로 접힌다 — **죽은 프로세스와 바쁜 프로세스는 agent 에게
같은 침묵이고, 둘 중 하나는 지금 로봇을 움직이고 있다.**

**실행이 잡은 결함 2건 — 둘 다 「장부와 사실이 달랐다」**

1. **정지가 자리를 비웠다.** `stop` 이 프로세스 표에서 항목을 지워서, 방금 자기가 죽인
   것을 다음 조회에서 `Unreachable`(*"내가 못 본다"*)이라 답했다. 못 본 것이 아니라
   **자기가 내린 것**이다 → `Slot::{Running,Stopped}` 로 갈랐다. 첫 통합 시험이
   `Stopped` 를 기대했다가 `Running` 을 받아 드러났다.
2. **실기동에서만 나온 것** — 사람이 손으로 띄워 둔 order-sim 을 agent 가 `Alive` 로
   보고 `Running` 이라 보고하는데, **그 화면에서 정지를 누르면 아무 일도 안 하고
   `accepted=true`** 를 답했다. 운영자는 멈춘 줄 안다 → `SuperviseError::NotOurs`
   (*"이 agent 가 띄운 것이 아니다"*). 시험 7건 전부 그린인 상태에서 나왔다.

**시험 형상 1건** — 통합 시험의 자식 프로세스와 아래 축 표면을 **한 프로세스**로 묶었다.
갈라 두면 정지 시험이 거짓 통과한다(자식은 죽는데 표면은 살아서 `Alive` 에 답한다).
자식 대역은 **테스트 바이너리 자신**(`--ignored --exact linger`) — `sleep` 은 Windows 에
없고 `ping` 은 인자가 OS 마다 다르다.

**검증** — 워크스페이스 **2123** · agent **24 + 통합 7**(신규 lower_axis) ·
order-sim **55** · fleet **196** · clippy `-D warnings` **0**(워크스페이스 + serve 엣지 3종) ·
fmt 0. **실기동 3프로세스** = fleet + order-sim + agent 를 띄우고 gRPC 로 몰았다:
`GetStatus` 가 order-sim 을 **`Alive` 승격으로 `Running`** 이라 답하고(agent 가 안 띄웠는데도),
`Control(Stop)` 이 **진짜 order-sim 에게 51091 로 물어**(order-sim 로그: `safety asked
intent=Stop outstanding=0 safe=true`) 허가를 받은 뒤 손잡이가 없어 거부했으며,
`legacy-wcs` 는 실제로 기동·정지됐다.

**딸려 나온 것 — fleet 이 컴파일되지 않고 있었다 (#141 잔재)**

`5c4b99c`(TASK-161)가 `HostSystem::Simulator` 를 두 곳에 쓰면서 **import 를 빼먹었고**,
`--features serve` 빌드가 그 뒤로 한 번도 안 돌아 **`fleet-serve` 바이너리와 lib test 가
깨진 채 3일**이었다. CI 는 소진이라 못 봤고, 워크스페이스 기본 빌드는 이 코드에 닿지 않는다.
두 줄 고쳤고 fleet 196 그린. **원인은 CI 설정에도 있었다** — `ci.yml` 의 「server edges」
두 스텝에 **`probe-agent-server` 가 아예 없었다**(#142 가 만든 크레이트인데 등재를 안 했다).
둘 다 추가했다. ⚠ `.github/` 변경이라 **리셋 후 첫 푸시에서 확인 대상**.

**남긴 것 (②-b)** — `health.rs` 집약 · `agent.proto` 보고 서비스 · **Solution 인바운드
gRPC**(별도 포트 + mTLS). `PushHostHealth` 는 계약과 order-sim 쪽 구현이 서 있으나
**agent 가 아직 주기적으로 밀지 않는다** — 미는 쪽이 ②-b 다.

〔이월 후보 — Master 아이디어 #143〕 **agent 를 도커 이미지로 만들어 시뮬레이터마다
붙이는 형상**(주문 시뮬 + agent, 로봇 시뮬 + agent). 실호스트 없이 다호스트 발견·설치를
시험할 수 있다. **별도 논의 예정**(Master: *"이건 나중에 따로 이야기해보자"*).

---

## 슬라이스 ②-b 실행 기록 (#143)

**선 것** — `agent.proto` 에 **`AgentReportingService`**(client-streaming) · agent
`health.rs`(집약, 순수) + `reporting.rs`(루프) · **Solution `agent_reporting.rs`**
+ 인바운드 gRPC(47420) — **이 리포에서 Solution 이 서버가 되는 첫 자리**.

**설계 판단 4건**

| | 무엇 |
|---|---|
| ⓐ | **한 틱이 두 방향을 다 쓴다.** 호스트를 한 번 읽어 위로 보고하고 아래로 민다. 두 번 읽지 않는 이유는 비용이 아니라 **일관성** — 따로 읽으면 올라간 숫자와 내려간 숫자가 다른 순간이 생기고 대조하는 사람이 없는 결함을 본다 |
| ⓑ | **degraded 는 위로만 간다.** 위로는 *"연락은 되는데 관측이 고장 났다"* 가 정보지만, 아래로는 **침묵보다 나쁘다** — 0 을 받은 관리 대상은 호스트가 한가하다고 읽고 더 받아들인다 |
| ⓒ | **주기는 agent 가 정한다.** 아래 축 `HostHealthAck` 은 주기를 되돌려 주는데(벤더는 자기 부하를 안다) 위 축 `HealthAck` 은 안 한다 — Solution 은 이 agent 가 얼마나 자주 말해야 하는지를 agent 보다 잘 알지 못한다 |
| ⓓ | **`last_seen_at` 은 그 호스트의 모든 행, `state` 는 이름을 댄 행만.** 안 댄 것은 `Unknown` 으로 남는다 — *"연락은 되는데 이 설치본은 모른다"* 가 실제 상태다 |

**형상이 하나 강제됐다** — `SysinfoBackend` 가 **`Send` 가 아니다**(플랫폼 핸들).
그래서 샘플러를 **전용 OS 스레드**에 세우고 `watch` 로 최신 값만 넘긴다. 제약이
오히려 옳은 형상이었다: 표본 추출은 블로킹이고 보고는 비동기이며, 큐였다면 느린
샘플러 뒤로 **지난 순간의 CPU** 가 밀려 흐른다.

**중복 하나를 없앴다** — `GetStatus` 와 헬스 프레임이 `managed_snapshot()` **하나**에서
나온다. 두 경로가 같은 것을 말해야 하는데 갈라 두면 언젠가 한쪽만 고쳐진다.

**검증** — agent **32 + 통합 7** · 워크스페이스 clippy `-D warnings` 0 · fmt 0.
**실기동 4프로세스**(solution + fleet + order-sim + agent, 3초 주기):
`sw_instances` 행이 `Unknown` → **`Unreachable`**(order-sim 이 Fleet 부재로 죽어
`Alive` 무응답) → fleet·order-sim 기동 후 **`Running`** 으로 뒤집혔고 `last_seen_at`
이 매 틱 갱신됐다. **원장까지 관통 확인.**

⚠ **직접 관측하지 못한 것 1건** — 아래로 가는 `PushHostHealth` 는 order-sim 이
**압박 상황에서만 로그를 낸다.** 건강한 호스트에서는 남는 자국이 없어 전달을 눈으로
못 봤다(매핑·`should_push_down` 은 단위 테스트가 덮는다). 슬라이스 ③ 에서 수신 카운터를
붙일 때 함께 본다.

---

## 슬라이스 ③-a 실행 기록 (#144)

**선 것** — `proto/agent.proto` 에 **`ReleaseDeliveryService`** 신설(+ `SafetyBasis` ·
`InstallCommand.instance_config` 는 ③-b 를 위한 계약 조각) · Solution
`release_delivery.rs`(**같은 47420 포트**에 두 번째 서비스) · agent
`trust.rs`(회전 창) · `store.rs`(받는 자리 ≠ 보관 자리) · `stage.rs`(당겨 받기) ·
**`solution-sign-package`(TASK-149)** · agent example `stage_once`.

**설계 판단 4건**

| | 무엇 |
|---|---|
| ⓐ | **바이트는 당겨 온다**(D1). 밀면 페이싱이 보내는 쪽에만 있어 **디스크가 모자란 호스트는 거절할 방법이 없다.** 그리고 HTTP URL 로 받으면 그 URL 을 지킬 **두 번째 인증 체계**를 발명하게 된다 — ADR-047 §4 가 *"새 신뢰 체계를 만들지 않는다"* 고 적은 자리와 정면으로 어긋난다 |
| ⓑ | **받는 자리와 보관하는 자리를 가른다.** 전송은 끊기고, 같은 자리에 쓰면 **반쯤 받은 파일이 받아 둔 릴리즈처럼 보인다.** `releases/<id>/` 에 있다는 사실 자체가 *"검증됐다"* 를 뜻하게 두고, **이어받기는 하지 않는다**(중단 지점을 믿는 일이고 틀리면 해시가 마지막에야 말한다) → **#215 에서 뒤집었다**(PROP-003 D4): 해시가 조각 전체를 덮어 잘못 이어받아도 설치로 가지 않고, 치르는 값은 한 번 더 받는 대역폭뿐이다. 받는 자리와 보관하는 자리를 가르는 것은 그대로다 |
| ⓒ | **키는 목록이다.** 하나면 회전이 **재설치 순서에 의존한다** — 새 키로 서명한 릴리즈를 옛 키만 아는 agent 가 거부하고, 그 agent 를 고칠 경로가 바로 그것이다. 오타 하나는 **조용히 건너뛰지 않는다**(회전 창이 반으로 줄어든 채 기동한다) |
| ⓓ | **실패는 스트림의 마지막 프레임**이지 `Status` 가 아니다. 끊어 버리면 *"몇 바이트에서 무엇 때문에"* 가 함께 사라진다 |

**TASK-149 를 같이 세운 이유가 실측으로 증명됐다** — 서명 검증은 세 곳에 있었는데
**만드는 쪽이 없어 실물이 하나도 없었다**(KB #52). 도구를 세우고 굴리자 **계획에 없던
양성 대조**가 하나 나왔다: 앞선 verify 음성 대조에서 1바이트 붙인 아티팩트를 그대로
업로드했더니 서버가 **BR-SOL-04 로 422** 를 냈다.

**검증** — agent **50 단위 + 7 통합** · solution **190**(신설 `release_delivery` 4건 포함) ·
워크스페이스 clippy `-D warnings` **0** + serve 엣지 4크레이트 **0** · fmt **0**.

**실기동 (실 프로세스 4)** — `solution-sign-package keygen`/`sign` → REST 업로드(201,
Developer 좌석) → `agent-serve`(믿는 키) → **`stage_once` 로 실제 `Stage` RPC** →
`received 37/37` → 디스크에 `artifact.bin` + `meta.json`. **양성 대조**: 다른 키를 믿는
두 번째 agent(47512)에 같은 릴리즈를 시키자 *"signature does not verify against any
trusted key"* 로 거절하고 **`releases/` 자체가 생기지 않았다.** 실기동에 쓴 원장 행은
되돌려 놓았다(delta 0).

⚠ **남은 것 / 알고 있는 한계**

- **서명 검증은 전체 바이트를 메모리에 든다** — Ed25519 에 부분 검증이 없다. 상한은
  Solution 의 업로드 한도(256 MiB)이고, 더 커지면 **사전해시 서명**(Ed25519ph)으로
  가야 한다. 그것은 만드는 쪽·검증하는 쪽 셋이 **함께** 움직이는 변경이다.
- **`download_url` 은 비어 있어야 한다** — 값이 있으면 **거절한다**(조용히 무시하면
  운영자는 그 URL 에서 받았다고 믿는다). 외부 미러를 위한 계약 조각으로 남는다.
- **`stage_once` 는 example 이다** — 실제 호출자는 Solution 이고 그 화면은 TASK-160.

---

## 슬라이스 ③-b 실행 기록 (#144)

**선 것** — agent `manifest.rs`(자리 배치 · 경로 검사 · **아티팩트 안의 매니페스트**) ·
`install.rs`(상태 기계 + 자동 롤백 + 요청 롤백) · `peers/book.rs`(설치가 손잡이를
갈아 끼운다) · `supervise` 원장이 **쓰기 가능**해짐(설치가 `managed.json` 을 남긴다) ·
Solution 마이그레이션 **0030**(TASK-065 결속 FK 2 + 뷰 확장) · example `install_once`.

**Master 결정 2건이 설계를 바꿨다**

| | 무엇 |
|---|---|
| **압축 = zip** | *"범용적인 zip 으로."* `tar.zst` 의 이점(zstd 가 이미 트리에 있다)보다 **벤더가 Windows 에서 만들기 번거롭다**가 무거웠다 — 계약이 크면 아무도 안 붙는다 |
| **매니페스트가 릴리즈 안에** | *"특정 폴더 구조나 특정 txt 등이 반드시 존재하게"* · *"파일 이름은 반드시 같아야겠지?"* → **`probe-manifest.json`, 루트에 하나.** 이것이 메운 구멍이 실재했다 — `sw_packages` 에는 설치 절차를 담을 칸이 **하나도 없어서** 오늘 `InstallCommand.manifest` 를 채울 수 있는 사람이 없었다. 그리고 안에 두면 **서명이 절차까지 덮는다** (ADR-048 Amendment 1) |

**설계 판단 4건**

| | 무엇 |
|---|---|
| ⓐ | **포인터 이동이 설치의 마지막 동작이다.** 그 앞에서 실패하면 도는 것은 여전히 옛 판이고, 되돌릴 것도 **이미 디스크에 있다**. 되돌릴 재료는 **원장의 옛 줄**이라 Solution 이 닿지 않아도 롤백이 성립한다 |
| ⓑ | **첫 설치 실패는 되돌릴 곳이 없다** — 그때는 넣은 줄을 **뺀다**. 남겨 두면 agent 가 뜨지 않는 것을 관리 대상이라 믿고 매 틱 보고한다 |
| ⓒ | **명령의 매니페스트는 덮어쓰기가 아니다** — 비면 무시, 다르면 **거절**. 허용하면 인증된 호출자 하나가 임의의 실행파일을 돌리고 **서명이 아무것도 지키지 못한다** |
| ⓓ | **설치가 아래 축 손잡이를 갈아 끼운다.** 안 하면 다음 정지가 *"물어볼 상대가 없다"* 로 읽혀 **거부권 없이 멈춘다** — BR-AGT-01 이 조용히 무력해지는 자리 |

**실기동이 또 값을 했다 (실 프로세스 4)** — solution + fleet + agent + 설치된 order-sim.

1. **첫 설치가 실패하고 스스로 되돌아갔다** — order-sim 을 `insecure-plaintext` 없이
   빌드해 넣었더니 떠서 배너를 찍고 **TLS 없이 못 듣는다며 죽었다.** agent 는
   `Alive` 를 10초 기다린 뒤 `InstallRollingBack` → 첫 설치라 **줄을 빼고** 사유를
   남겼다. 계획한 시험이 아니라 **실수가 만든 진짜 실패**였고, 그래서 값이 있다.
2. **제대로 빌드한 판은 완주했다** — `InstallCompleted`, 설치된 order-sim 이
   `/state` 에 401(= 살아서 인증을 요구한다)로 답했다. `managed.json` 에 **개체값이
   환경변수로** 들어갔다(TASK-065 결정 2 관통).
3. **업데이트가 도는 프로세스에 안전을 물었다** — 2.0.0 → 2.0.1 에서 `QuerySafety` →
   정지 → 새 판 기동 → `Alive` → 포인터에 `previous_version: 2.0.0`.

⚠ **실기동이 드러낸 것 1건 — 이름은 세 곳에서 같아야 한다.** 릴리즈를
`probe-order-sim` 으로 올렸더니 업데이트가 **거절**됐다: 도는 order-sim 이
*"this endpoint serves `order-sim`"* 이라 답했기 때문이다(`managed.rs` 의
`PACKAGE_NAME` 자기 확인). 판정은 **옳게 닫혔지만**, 벤더가 자기 매니페스트에 적은
이름과 원장 이름과 **구현체가 자기를 부르는 이름**이 어긋나면 그 설치본은
*"멈출 수도 없는 상태"* 가 된다(정지도 같은 질의를 탄다). 〔후속 후보〕 이름 불일치를
**설치 시점에** 잡는 것 — 지금은 매니페스트 ↔ 원장만 대조하고, 아래 축이 자기를 뭐라
부르는지는 **첫 업데이트에서야** 드러난다.

**검증** — agent **72 단위 + 6 설치 통합 + 7 아래 축** · solution **193**
(`sw_instances` 결속 3건 신설) · 워크스페이스 clippy `-D warnings` 0 + serve 엣지 4 · fmt 0 ·
`openapi.json` + 클라 타입 재생성 · **tsc 0**.

**딸려 나온 것 1건** — 테스트 하네스의 **회수 순서가 거꾸로**였다.
`PLAIN_OWNED_TABLES` 가 `robot_models` 를 `robot_instances` **앞**에 두고 있어(개체가
모델을 물고 있는데) 결속 시험이 둘을 함께 심자마자 23503 으로 죽었다. 그 배열 옆에
*"순서가 계약이다"* 라고 적혀 있었고 **배열이 그 계약을 어기고 있었다** — 한 스위트가
둘 다 심은 적이 없어서 여태 안 터진 것이다.

---

## 슬라이스 ③ 착수 설계 (#144) — 두 국면

> **ADR-048 Accepted (#144, Master 승인).** ②가 아래 축 3 RPC 를 실물로 세운 뒤의
> 승격이라, 이 슬라이스는 **결정된 것을 구현**한다.

### ① 무엇이 새로 서는가

```mermaid
graph TB
  subgraph SOL["servers/solution — 확장"]
    REL["agent_reporting.rs 곁<br/><b>ReleaseDeliveryService</b><br/>바이트를 흘리는 서버 스트림"]
    SWI["entities/sw_instances.rs<br/>+ Staged 상태 · <b>결속 FK 2</b>"]
  end
  subgraph AG["servers/agent"]
    STG["<b>stage.rs</b> — 전송 국면<br/>받기 · 해시 · 서명 · 보관"]
    TR["<b>trust.rs</b> — OTA 공개키<br/>설치 직전 스스로 재검증"]
    INS["<b>install.rs</b> — 설치 국면 상태 기계<br/>안전→해제→bat→exec→Alive→(롤백)"]
    MAN["<b>manifest.rs</b> — 매니페스트 해석<br/>+ instance_config 주입"]
    STORE["<b>store.rs</b> — 디스크 배치<br/>staging/ · versions/ · current"]
    SUP["supervise.rs ✅<br/>기동·정지 (재사용)"]
    PEER["peers/ ✅<br/>QuerySafety · Alive (재사용)"]
  end
  subgraph TOOL["도구 — TASK-149"]
    SIGN["<b>sign-package</b> CLI<br/>서명을 <i>만드는</i> 쪽"]
  end
  STG --> TR
  STG --> STORE
  INS --> MAN
  INS --> TR
  INS --> STORE
  INS --> SUP
  INS --> PEER
  REL -.바이트.-> STG
  SIGN -.서명된 릴리즈.-> REL
```

**`lib.rs` 층 원칙 유지** — `manifest.rs`·`store.rs`·`install.rs` 의 **판정**은
`serve` 없이 선다(상태 전이 · 경로 계산 · 매니페스트 해석). 소켓·프로세스·파일 I/O 만
feature 뒤로 간다.

### ② 상태 기계 — 두 국면은 서로를 기다리지 않는다

```mermaid
stateDiagram-v2
  [*] --> Staging: Stage(release)
  Staging --> Staged: 해시 일치 + <b>서명 검증</b>
  Staging --> StageFailed: 불일치 / 끊김
  note right of Staged
    로봇은 계속 일한다.
    여기서 끝나도 아무것도 안 바뀐다.
  end note

  Staged --> SafetyCheck: Install(release)
  SafetyCheck --> Verifying: safe
  SafetyCheck --> Held: 거부 / <b>미도달</b>
  Verifying --> Extracting: 서명 <b>재</b>검증
  Extracting --> PostScript
  PostScript --> Starting
  Starting --> HealthCheck: Alive?
  HealthCheck --> Completed: ok
  HealthCheck --> RollingBack: 무응답 / 실패
  Extracting --> RollingBack: 실패
  PostScript --> RollingBack: 실패
  RollingBack --> Failed
  Completed --> [*]
```

**읽는 법** — 서명은 **두 번** 본다. 받을 때 한 번(썩은 것을 보관하지 않는다),
설치 직전에 또 한 번(디스크에 있던 사이에 바뀌었을 수 있고, **보낸 쪽을 믿어서
설치하는 것이 아니다** — ADR-047).

### ③ 결정 (AI 판단 — 근거 포함)

| # | 결정 | 왜 |
|---|---|---|
| **D1** | **바이트는 gRPC 로 당긴다** — Solution 에 `ReleaseDeliveryService.DownloadRelease`(서버 스트림) 신설. `StageCommand.download_url` 은 **비운 채 남긴다** | HTTP 로 받으면 ⓐ HTTP 클라이언트 의존이 새로 들고 ⓑ **두 번째 인증 체계**(능력 URL·단명 토큰)를 발명하게 된다. agent → Solution 방향은 **이미 서 있고**(②-b 리포팅) mTLS 신원이 거기서 이미 증명된다. `download_url` 은 외부 미러를 위한 **계약 조각**으로 남긴다 |
| **D2** | **안전의 근거를 명령이 들고 온다** — `InstallCommand.safety_basis` = `HUMAN_AT_SITE` / `FLEET_PREPARED` | **첫 설치의 미도달과 선언된 부재를 코드가 가르는 자리**(TASK-065 ⚠항). 원장에 그 패키지가 **없으면** 아래 축에 물을 상대가 없고, 그 침묵은 `peer_port=0` 의 침묵과 **다른 뜻**이다. `FLEET_PREPARED` 인데 물을 상대가 없으면 **Hold** — 안전 정보 0으로 설치가 나가지 않는다 |
| **D3** | **버전 디렉터리 + `current` 포인터** — `<install_dir>/versions/<version>/` 에 풀고 `current.json` 이 가리킨다 | 롤백이 **파일 복사가 아니라 포인터 되돌리기**가 된다. 심링크를 안 쓰는 이유는 Windows 에서 권한(개발자 모드)이 필요해서다 — 설치가 OS 정책에 걸리면 그 호스트는 고칠 수단까지 잃는다 |
| **D4** | **`instance_config` → `ManagedEntry.env`** (TASK-065 결정 2) | 서명 **밖**으로 나른다. #143 이 뚫어 둔 관(`ManagedEntry::env`)이 여기서 값을 한다. agent 는 **실제로 적용한 값을 원장에 남긴다** |
| **D5** | **TASK-149 `sign-package` CLI 를 ③-a 와 한 몸으로** | 지금은 키를 **쓰는 쪽만** 있다. 서명된 릴리즈가 하나도 없으면 **검증 경로가 테스트 픽스처에서만 참**이 된다 |
| **D6** | **키 2개 동시 신뢰 창** (착수 결정 3) | 공개키가 agent 바이너리·환경에 박히면 회전이 재설치 순서에 의존한다. `OTA_PUBLIC_KEY` 를 **목록**으로 읽는다 |

### ④ ✅ 압축 포맷 = **zip** (Master #144 확정)

> *"압축 포맷은 범용적인 zip 으로 해주고."*

**타사가 만들 물건의 포맷이라 계약이다**(ADR-048 §5 = *"나머지는 매니페스트 데이터"*).
`tar.zst` 는 zstd 가 이미 트리에 있다는 이점이 있었으나, **벤더가 Windows 에서 만들기
번거롭다**는 쪽이 무거웠다 — 계약이 크면 아무도 안 붙는다(ADR-048 §Decision Drivers).

⚠ **딸린 것 둘** — ⓐ 유닉스 실행 권한 비트는 zip 이 **선택적으로만** 나른다(`0o755` 를
안 싣는 압축기가 흔하다). 리눅스 호스트에서 실행파일 권한을 **설치 쪽이 세운다.**
ⓑ zip 해제는 **경로 탈출**(`../`)의 고전적 자리다 — 항목 경로를 설치 폴더 안으로
가두는 검사가 필수이고, 그 판정은 소켓 없는 층에 둔다.

### ⑤ 슬라이스 분할

| | 무엇 | 판정 |
|---|---|---|
| **③-a** | **전송 국면** — `ReleaseDeliveryService` · `stage.rs` · `trust.rs` · `store.rs` · **TASK-149 `sign-package`** | 서명된 릴리즈를 **CLI 로 만들어** 올리고, agent 가 당겨 받아 해시·서명이 맞을 때만 `Staged` 가 되며, **틀린 서명은 거부된다**(양성 대조) |
| **③-b** | **설치 국면** — `manifest.rs` · `install.rs` · 롤백 · `instance_config` · `sw_instances` 결속 FK(TASK-065) + `Staged` 상태 | 받아 둔 것이 깔리고 떠서 `Alive` 에 답한다. 실패하면 **스스로 이전 버전으로 되돌아간다** |

**순서 근거** — ③-b 의 첫 동작이 *"받아 둔 것을 푼다"* 라 ③-a 없이 설 자리가 없다.
그리고 ③-a 는 **로봇을 세우지 않는 국면**이라 실패해도 현장이 안 멈춘다 — 먼저 세워
두면 ③-b 의 실기동이 안전한 상태에서 시작된다.

---

## 슬라이스 ④ 실행 기록 (#151~#157) — 오더 축

> **상세는 [design_decisions_sw_update_order.md §5~§11](../../03_design_artifacts/design_notes/design_decisions_sw_update_order.md)**
> 과 각 세션 로그가 든다. 여기는 재개 핵심만 — registry 셀도 같은 서사를 든다(SSOT).

| 슬라이스 | 세션 | 무엇 | 상세 |
|---|---|---|---|
| ④-a | #151 | `OrderIntent` 4변형 포트 계약 — 이동 주문 접수 | 설계 §5 |
| ④-b-① | #153 | 작업양식 펼치기 엔드투엔드 — InitFleet 인계 → TemplateRegistry + `{자리}` 치환 → 미션 · `SubmitOrder` 전선 확장 D6 | 설계 §5 · 세션 #153 |
| ④-b-②a | #154 | 배차 전 로봇 핀 — intake 에서 지목 로봇을 미션 생성 즉시 `mission_robot` 선-바인딩 · `Move.robot` 소비처 · `UnknownRobot` · 배정 코드 무변경 | 설계 §6 · 세션 #154 |
| ④-b-②b | #155 | `service_point` 최근접 핀 이동 — `RouteNode += service_point` + `nearest_service_point`(그래프 거리) · 주차·hold 미션 · 전선 노출(`OrderKind += SOFTWARE_UPDATE`) · `NoServicePoint` | 설계 §6 · 세션 #155 |
| ④-c-① | #155 | Fleet→Solution 준비 신호(새 방향) — `fleet_signal.proto` · Solution 전용 포트 47421 · 코어가 hold 배차 시 신호 방출 · 마이그레이션 0035 | ADR-048 §B-2 · 세션 #155 |
| ④-c-②a | #156 | 신호→설치 트리거 — `sw_update_installer` 워커 · 해소 4단 · `stage_and_install` 추출(#146) · 마이그레이션 0036 · `SAFETY_BASIS_FLEET_PREPARED` | 설계 §8 · 세션 #156 |
| ④-c-③ | #156 | 완료 loopback — 설치 `installed` → `SoftwareUpdateInstalled`(기존 FleetService 재사용) → `complete_software_update` → hold 해제 → 로봇 복귀 | 설계 §9 · 세션 #156 |
| ④-c-②b | #156 | 전송 mTLS — 스킴 결정을 `probe_tls::grpc::endpoint_for` 한 곳으로 · 하드코딩 `http://` 4곳 교체 | 설계 §10 · 세션 #156 |
| ④-d | #157 | 콘솔 SW 업데이트 주문 다이얼로그 + Fleet `POST /orders` 브리지 — `OrderSource::Console`(B27) · `ws_router` TLS 상속(ADR-041) · admit 동기 · `process_order` 추출로 host-drain 과 한 벌(#146) · 실 브라우저 E2E 6/6 | 설계 §11 · **ADR-049** · 세션 #157 |

**④ 관통 서사** — 주문 하나가 **사람 손에서 나(④-d 콘솔) → 로봇마다 최근접 정비지점 주차·hold(④-b)
→ 준비되면 그 호스트 agent 에 설치(④-c) → 완료가 미션을 닫아 로봇 복귀(④-c-③).** B33 「관제 수동
발행」이 **ADR-049** 로 첫 실물이 됐다(`OrderSource::Console`).

---

## 종결 (#158) — 이월 라우팅

**TASK-064 Done (#157).** ①②③ · ④ 전부(a·b·c·d). 남은 것은 이 TASK 안에서 더 할 게 아니라 각
소유처로 넘어간다 — Done 태스크에 ⚠ 로만 매달아 두지 않는다(메모리 `dismissed-items-must-be-closed`·
`carryover-trigger-watch-is-ai-duty`).

| 이월 | 성격 | 소유처 |
|---|---|---|
| 실 3서버 다중프로세스 실기동(로봇 실제 왕복 + 실 mTLS 핸드셰이크 + 인증서) | 통합 검증 — ④-c/④-d·②-b/③ 공통 게이트(E2E 는 지금 Fleet WS·releases 를 mock) | **TASK-067** (Agent/HostSim E2E) |
| mDNS 크로스 OS 미확인(①-b, Windows 만 확인) · `.github/` server-edges 에 `probe-agent-server` 등재(②-a) 검증 | CI/크로스 OS 검증 | **9/1 CI 리셋 후 첫 푸시 최우선** — TASK-067 에 병기 |
| OrderDialog 나머지 3탭(운반·이동·작업양식) 주문 폼 · per-robot 거부 상세 | 관제 오더 UI | **TASK-060 B11** (오더/미션 추가 다이얼로그) |
| 이름 3곳 일치(원장·매니페스트·구현체 자기확인) · 설치 시점 이름 검사(③-b) | 매니페스트 수용 정책 | **TASK-150** |
| `muster_point`(집결지) | ④-b 주차·hold 설계 후속 | 도래 시 신규 슬라이스 |

⚠ **`peer_port=0` · `download_url` 계약 조각**은 결함이 아니라 대기 중 선언(메모리
`contract-fragments-over-notes` · `intentional-declarations-are-not-drift`).

---

## 범위 밖

- 발견 프로토콜·신뢰 근거의 **결정** — ADR-047
- 두 채널·두 국면·안전의 두 주인 — **ADR-048**
- OTA 안전 검사 순서·롤백 절차 — **TASK-065**
- 매니페스트 규격·타사 수용 정책 — **TASK-150**
- 서명 발급 도구·키 관리 — **TASK-149**
- 로봇 상태 축 분리 — **TASK-166** (④의 선행)
- 소프트웨어 3영역 화면 — **TASK-160**
