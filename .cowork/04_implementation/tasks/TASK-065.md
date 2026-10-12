# TASK-065 — OTA 배포 파이프라인 (첫 설치 · Safety Check → Install → Health Check)

> **문서 역할:** Instance (상세 Task 문서). registry 본문은 요약 + 이 문서 포인터.
> **#143 신설** — Master 질의(*"첫 설치는 기준정보를 통해 하나하나, 로봇·설비 번호를 입력하면서? 맞지?"*)가 이 TASK 의 첫 칸을 정확히 짚어 실사한 결과를 담는다.

| 항목 | 내용 |
|------|------|
| Task ID | TASK-065 |
| 관련 Milestone | MS-008 |
| 관련 Intent | INT-006 |
| 담당 | Forge |
| 상태 | **Done (#291)** — 잔여 주인 = 안전해질 때까지 기다리는 설치 TASK-197 A2-w · 무인 재설치 · 오프라인 반입 근거 TASK-150(Parked) 〔닫기 전: **In Progress — 결속 Done (#144)** · 실사 완료 (#143) · 착수는 TASK-064 ③ 과 한 몸이었다(#208 대조로 registry 와 맞춤)〕 |
| 의존 | TASK-017(보내는 쪽 Done) · **TASK-064 ③**(받는 쪽) · TASK-149(서명) · TASK-150(매니페스트) |
| 근거 문서 | ADR-046 §Decision 3 · ADR-047 · ADR-048 |

---

## 첫 설치는 어떤 모양인가 (#143 확인)

```mermaid
sequenceDiagram
    autonumber
    actor P as 사람 (현장)
    participant H as 로봇 호스트
    participant A as probe-agent
    participant S as Solution — 기준정보
    actor Ad as Administrator

    Note over P,H: ① 이 한 번만 원격이 아니다 (ADR-046 §Decision 3)
    P->>H: probe-agent 를 손으로 심는다
    A->>S: UDP 브로드캐스트 + mDNS 로 자기를 알린다 (ADR-047)
    S-->>Ad: 후보 목록 — 아직 원장이 아니다
    Ad->>S: 승인 → sw_instances 행 (source='Discovered')

    Note over Ad,S: ② 여기부터는 원격이다 — 그러나 호스트마다 한 번씩이다
    Ad->>S: 릴리즈 선택 + 「설치」 (TASK-160 인스턴스 영역)
    rect rgb(255, 236, 236)
    Note over Ad,S: ⚠ 여기서 "이 호스트는 몇 번 로봇인가" 가 정해진다.<br/>지금 그 값을 적을 칸도, 나를 칸도, 받을 쪽도 없다.
    end
    S->>A: Stage (파일만) → Install (agent.proto)
    A->>A: 서명 재검증 · QuerySafety · 설치 · 기동
    A-->>S: Alive → 상태 보고

    Note over Ad,S: ③ 그 뒤의 업데이트는 한 번에 여럿 (TASK-064 ④ 오더 축)
```

**읽는 법** — 사람이 하나하나 하는 구간은 **①과 ②**다. ③(관제 오더로 여러 대 순차
업데이트)이 가능한 이유는 그때는 **결속이 이미 끝나 있어서** 명령에 개체별 입력이
필요 없기 때문이다. 즉 *"첫 설치만 하나하나"* 는 사람이 게으르지 않아서가 아니라
**첫 설치에만 사람만 아는 값이 들어가기 때문**이다.

---

## 왜 첫 설치만 하나하나인가 — **물어볼 상대가 없다** (Master #143)

> *"업데이트와 설치는 다르니까, 설치때는 로봇, 장비 상태 이런걸 모르니까."*

이것이 번호 입력보다 앞서는 이유다. ADR-048 §3 은 설치 국면의 안전을 **두 주인의 AND**
로 정의했다 — 관제가 아는 넷(위치·전원·작업·모드) **AND** agent 가 아래 축으로 묻는 것
(오류·백업·로그). **첫 설치에는 둘 다 없다.**

| | 관제가 아는가 | 아래 축이 답하는가 | 그래서 |
|---|---|---|---|
| **첫 설치** | ❌ 그 호스트가 **어느 로봇인지 아직 모른다**. 개체가 원장에 결속되기 전이라 위치·전원·작업·모드를 조회할 대상 자체가 없다 | ❌ **구현체가 그 호스트에 아직 없다.** 계약을 구현할 소프트웨어를 지금 깔려는 참이다 | **사람이 유일한 판정자.** 그 사람은 방금 agent 를 손으로 심으러 거기 서 있었고, 로봇을 **눈으로 본다** |
| **업데이트** | ✅ 결속이 끝나 있어 조회된다 | ✅ 구버전이 돌고 있고 `QuerySafety` 에 답한다 | **기계가 판정한다** → 오더 하나로 여러 대 순차 진행이 성립한다(TASK-064 ④) |

**그래서 "사람이 클릭한다"(ADR-046 §Decision 3)는 편의 규정이 아니라 안전 규정이다.**
ADR-046 은 그렇게 정하기만 했고 **이유는 적지 않았다** — 그 이유가 이것이다.

> ⚠ **구현이 이미 걸려 있는 자리** — `peers::safety::decide` 는 *"물을 상대가 없으면
> 진행"* 이다(`peer_port = 0` = **구현하지 않겠다는 선언**, #143 슬라이스 ②-a).
> 그 규칙은 선언된 부재에 대해 옳지만 **첫 설치에 그대로 쓰면 위험하다** — 거기서의
> 부재는 선언이 아니라 *"아직 거기까지 안 갔다"* 이고, 빈 답을 `Proceed` 로 접으면
> **안전 정보 0인 채로 설치가 진행된다.** 슬라이스 ③ 의 `Install` 은 이 둘을 반드시
> 구별해야 한다: **선언된 부재 = 진행 · 미도달 = 사람의 클릭이 유일한 증거.**

---

## 실사 — 「번호를 입력한다」가 놓일 자리가 넷 다 비어 있다 (#143)

| # | 어디 | 지금 | 필요한 것 |
|---|---|---|---|
| ⓐ | **원장** `sw_instances`(0029) | `release_id` · `organization_id` · `host_name` · `host_address` · `source` · `state` · 시각 2칸. **로봇·설비 참조 0** | 이 설치본이 **어느 개체**인지 |
| ⓑ | **반대편 원장** `robot_instances`(0005·0021·0026) | `model_id` · `serial_number` · capability override · `seed_pose` · `organization_id`. **호스트 참조 0** | 이 로봇이 **어느 호스트**에 사는지 |
| ⓒ | **계약** `InstallManifest`(agent.proto) | `install_dir` · `post_install_script` · `executable` · `args` · `peer_port`. **호스트별 값을 나를 칸 0** | 설치할 때 **개체값을 주입**할 통로 |
| ⓓ | **받는 쪽** `robot-serve` | `argv[1]` = `ModelConfig.toml` — **모델**이지 개체가 아니다 | *"나는 몇 번 로봇인가"* 를 아는 경로 |

**ⓒ 는 이미 한 번 부딪혔다** — #143 이 agent 원장(`managed.json`)에 `env` 칸을 만들면서
코드에 *"슬라이스 ③ 의 `InstallManifest` 에는 이 칸이 없다 — 넓혀야 한다"* 를 적어 뒀다
(`supervise.rs::ManagedEntry::env`). **그 칸이 바로 번호가 흐를 관**이다. 계약 조각을
남겨 둔 것이 여기서 값을 한다.

**ⓐ·ⓑ 는 같은 사실의 양면이다** — 「호스트 ↔ 개체」 결속을 어느 쪽이 드느냐의 문제이고,
ADR-046 이 *"호스트는 아직 별도 테이블이 아니다 — 인스턴스가 들고 있는 좌표로 시작한다"*
고 적어 둔 자리와 맞닿는다. 결속이 1급이 되는 순간이 곧 **호스트를 테이블로 올릴 때**다.

---

## 결정 (#143 — Master 위임)

> Master: *"크게 바뀌는건 없을꺼고, 지금 이야기한건 적절히 처리해줘. 별로 논란의 여지도
> 없어보이니까."* → 아래 셋은 **AI 판단으로 확정**한다. 넷째(안전 검사 순서)는 슬라이스 ③
> 착수 시 코드와 함께 정한다.
>
> **신규 ADR 을 세우지 않는 이유** — 3층의 구조는 ADR-046 이 이미 들고 있고, 이것은 그
> 안에서 **인스턴스가 좌표를 하나 더 든다**는 확장이다. 파이프라인 결정은 이 TASK 가
> 주인이므로(registry §TASK-065) 여기가 정본이다.

### 1. 결속은 **`sw_instances` 가 든다** — 개체 쪽이 호스트를 들지 않는다

```sql
ALTER TABLE sw_instances
    ADD COLUMN robot_instance_id UUID REFERENCES robot_instances(id) ON DELETE RESTRICT,
    ADD COLUMN equipment_id      UUID REFERENCES equipments(id)      ON DELETE RESTRICT;

-- 한 설치본은 최대 한 대를 든다. 둘 다 NULL 이 정상이다 — 관제·주문 시뮬이 도는
-- 호스트는 어떤 기계도 아니다.
ALTER TABLE sw_instances ADD CONSTRAINT sw_instances_one_machine
    CHECK (num_nonnulls(robot_instance_id, equipment_id) <= 1);
```

**왜 이쪽인가** — 결속이 생기는 사건이 **설치**이고, 그 순간 만들어지는 행이
`sw_instances` 다. 반대로 `robot_instances` 에 호스트 칸을 두면 **소프트웨어보다 먼저
존재하는 기준정보에 소프트웨어 사실을 적는 것**이 되고, 로봇 한 대를 다른 호스트로
옮길 때 기준정보를 고치게 된다.

**FK 를 둘로 나눈 이유** — `(kind, id)` 다형 참조는 한 칸으로 끝나지만 **참조 무결성을
잃는다.** 이 스키마는 라벨 하나까지 `RESTRICT` 로 지키고 있어(ADR-030) 거기만 느슨하게
둘 이유가 없다. **이월 B13 의 설비 잔여가 `equipment_id` 로 같이 닫힌다.**

**호스트 1급화는 아직 아니다** — ADR-046 이 정한 트리거(*"여러 인스턴스가 한 호스트를
공유하는 사례가 실제로 보일 때"*) 그대로. 지금은 `host_name` 이 그 자리를 대신한다.

### 2. 개체값은 **매니페스트 밖**으로 나른다 — `InstallCommand.instance_config`

```proto
message InstallCommand {
  probe.common.MessageEnvelope envelope = 1;
  string release_id = 2;
  InstallManifest manifest = 3;   // 릴리즈가 든다 — 서명 대상 (BR-SOL-04)
  // 호스트마다 다른 값. **서명 밖이다** — 매니페스트에 넣으면 호스트 수만큼
  // 서로 다른 서명이 필요해지고, 그러면 릴리즈 하나에 서명 하나라는 전제가 깨진다.
  map<string, string> instance_config = 4;
}
```

agent 는 이것을 **`managed.json` 의 `env`** 로 흘려 자식 프로세스에 준다 — 그 관은
**#143 ②-a 에서 이미 뚫어 뒀다**(`supervise.rs::ManagedEntry::env`).

**서명 밖이어도 되는 근거** — 이 값은 서명된 채널이 아니라 **인증된 채널**로 지켜진다
(ADR-041 mTLS · 설치 권한 = Administrator). 그리고 agent 는 자기가 **실제로 적용한
값을 원장에 남긴다** — 나중에 *"그 로봇에 무엇이 심겼는가"* 를 서명이 아니라 기록으로
답한다. ⚠ 이 근거가 약해지는 지점(무인 재설치·오프라인 반입)은 TASK-150 이 든다.

### 3. 입력 시점은 **설치할 때** — 승인 때가 아니다

agent 승인 시점에는 **무엇을 깔지 아직 모른다.** 같은 호스트에 두 번째 소프트웨어를
깔 때는 **이미 있는 결속을 기본값으로 제시**하고 사람은 확인만 한다 — 다시 묻지만
다시 입력하게 하지는 않는다.

### 4. 안전 검사 순서·롤백 — 슬라이스 ③ 에서

ADR-048 §3 이 조건은 정했고 **순서**가 남았다. 그리고 §왜 첫 설치만 하나하나인가 의
⚠ 항(선언된 부재 ≠ 미도달)이 여기서 코드가 된다.

---

## ✅ 이미 닫힌 것 — 원격 설치의 트리거

**사람이 Probe 소프트웨어에서 클릭한다** (ADR-046 §Decision 3, Master #141 확정).
자동 배포는 이 결정에 없다.

> ⚠ **#143 정정** — ADR-046 §확인 이력과 `project_state.md` §다음 시작점이 *"그 트리거는
> TASK-065 가 정한다"* 로 **낡은 채 남아 있었다.** §Decision 3 을 확정한 `54f17a8` 이
> 확인 이력을 쓴 `f81252d` 보다 **8커밋 뒤**다 — 결정이 갱신될 때 그 결정을 「열려 있다」고
> 적어 둔 두 곳이 함께 안 움직였다. 둘 다 정정했다.

---

## 범위 밖

- 발견·신뢰 근거 — **ADR-047** · 두 채널·두 국면 — **ADR-048**
- 매니페스트 규격·타사 수용 정책·신뢰 모델 — **TASK-150**
- 서명 발급·키 관리 — **TASK-149**
- 받는 쪽 구현(`Stage`/`Install`/`Rollback`) — **TASK-064 ③**
