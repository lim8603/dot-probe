# 조직 ↔ 제조사 — 두 축 정리 (#146 논의)

> **근거 노트(번호 없는 문서)** — 현재 결정의 정본 = ADR-030 Amendment 1. 이 문서는 그 결정에 이른 논의 기록이며, 정본과 다르면 정본이 맞다.

> 상태: **결정됨 (2026-08-09 #146)** — ADR-030 Amendment 로 접히면 이 파일은 퇴장한다.
> 발의: Master #146. 대상: #145 가 내린 「설치본이 조직을 각자 든다」의 근거.

---

## 0. Master 질문 (원문)

> *"조직 = 소유의 개념이라면, 여러 회사의 로봇들이 섞인다고 해도 그 소유는 변하지 않으니,
> 조직을 개별적으로 변경되게 풀어줄 게 아니라, 오히려 제조사(메이커) 속성을 별개로
> 두었어야 하는 게 아닌가?"*

---

## 1. 실측 — 지금 코드가 실제로 이렇다

### 조직 (`organization_id`) — **9종, 전부 개체 층**

`users` · `maps` · `robot_instances` · `payload_instances` · `equipments` ·
`work_instruction_packs` · `job_templates` · `solutions` (0026) + `sw_instances` (0029).
전부 nullable · `ON DELETE RESTRICT`.
**모델·카탈로그 층에는 없다** — ADR-030 축 3 이 그렇게 갈랐다.

### 제조사 — **로봇 모델 한 곳뿐, 자유 문자열**

| 자리 | 있나 | 형태 |
|---|---|---|
| `robot_models.manufacturer` | ✅ | `VARCHAR(200) NOT NULL` — 자유 문자열 |
| `equipments` | ❌ | 모델 층 자체가 없다(개체 한 표) |
| `payloads` | ❌ | |
| `sw_packages` (계열) | ❌ | 칸 = `name` · `target_device_type` · `description`. **#145 ⓓ 에서 「공급사 칸」 기각** (트리거 = 두 번째 공급사 계열 등록) |

### ⚠ 그런데 그 자유 문자열이 **이미 프로토콜 계약**이다

`Vda5050Header` 의 필수 필드가 **`manufacturer` + `serialNumber`** 다
(`probe-fleet-interface-vda5050/src/types.rs:13`) — VDA5050 3.0 의 AGV identity 쌍.
`solution/src/fleet_client.rs:138` 이 `m.manufacturer` 를 조인해 Fleet 으로 넘긴다.

**즉 제조사는 「있으면 좋은 표시 칸」이 아니라 이미 나가고 있는 계약값이다.**
지금 그 계약값이 오타 하나로 갈라지는 자유 문자열에 실려 있다.

---

## 2. #145 에서 무슨 일이 있었나 — 한 문장에 두 축이 겹쳤다

#145 Master 교정 원문:

> *"조직은 말 그대로 라벨이야. A공장 1층에 B로보틱스·C로보틱스 로봇이 함께 돌면
> **조직이 셋 섞이고(솔루션 = A공장 · 로봇 개체 = 각 제조사)**, HW 회사와 SW 회사가
> 다를 수도 있다."*

괄호 안이 갈린다 — **왼쪽은 소유(A공장), 오른쪽은 제조사(B·C로보틱스).**
같은 `organization_id` 칸에 두 뜻이 들어갔고, **"섞인다"를 만든 것은 제조사 쪽**이었다.

소유로만 읽으면 안 섞인다. A공장 바닥의 로봇은 누가 만들었든 **A공장 것**이다.
→ **Master 이번 지적이 맞다.**

---

## 3. ADR-030 도 두 읽기를 들고 있었다

| 위치 | 문장 | 읽기 |
|---|---|---|
| §Context | *"용도 중립 그룹/식별 라벨. **고객사로 고정하지 않고** 사용자가 자기 단위로 정해 쓴다"* | **자유 라벨** |
| §축 3 | *"판별 원칙 하나로 갈린다 — **이 데이터는 특정 현장·고객의 것인가**, 벤더 카탈로그인가"* | **소유** |

#145 는 앞쪽을 집어 「각자 든다」를 정당화했고, 스키마는 뒤쪽으로 서 있다.
**#141 교훈 ①과 같은 부류** — 한 문장이 두 가지로 읽히면 하나는 근거 없는 결정이 된다.

⚠ 단, ADR-030 축 1 이 기각한 것은 **소유라는 뜻**이 아니라 **격리·권한·과금 집행**이다.
「조직 = 소유자 라벨이되 아무것도 막지 않는다」는 ADR-030 과 충돌하지 않는다.

---

## 4. 구조

### 지금

```mermaid
graph TB
  subgraph CAT["카탈로그 층 — 벤더가 만든 것 · 조직 없음"]
    RM["robot_models<br/>manufacturer ✅ 자유문자열"]
    PK["sw_packages 계열<br/>제조사 ❌ (#145 기각)"]
    PL["payloads<br/>제조사 ❌"]
  end
  subgraph INS["개체 층 — 현장의 것 · organization_id 9종"]
    RI["robot_instances<br/>organization_id"]
    EQ["equipments<br/>organization_id<br/>제조사 ❌ · 모델 층 없음"]
    SI["sw_instances<br/>organization_id<br/>설치본마다 각자 (#145)"]
  end
  RM -->|model_id| RI
  PK -->|release/artifact| SI
  RI -.결속 0030.-> SI
  EQ -.결속 0030.-> SI
```

**문제**: 개체 층 칸 하나(`organization_id`)가 *"누구 것이냐"* 와 *"누가 만들었냐"* 를
같이 받는다. 카탈로그 층에 후자의 자리가 로봇에만 있고 설비·SW 에는 없기 때문이다.

### 확정 (#146)

```mermaid
graph TB
  ORGS["organizations — 회사 명부<br/>A고객사 · B로보틱스 · C로보틱스"]

  subgraph CAT2["카탈로그 층 — manufacturer_id"]
    RM2["robot_models"]
    PK2["sw_packages 계열"]
  end
  subgraph INS2["개체 층 — organization_id (소유자)"]
    EQ2["equipments<br/>소유자 + manufacturer_id"]
    RI2["robot_instances<br/>소유자"]
  end
  subgraph HOST["호스트 — 조직이 붙는 유일한 자리"]
    AG["probe-agent 인스턴스<br/>organization_id = A고객사"]
    OT["같은 호스트의 다른 설치본<br/>조직 = agent 에서 상속"]
  end

  ORGS ==>|제조사| RM2
  ORGS ==>|제조사| PK2
  ORGS ==>|제조사| EQ2
  ORGS ==>|소유자| RI2
  ORGS ==>|소유자| EQ2
  ORGS ==>|소유자| AG
  AG -->|상속| OT
  RM2 --> RI2
```

**한 줄**: **제조사도 조직이다** — 같은 명부를 가리키는 **역할 칸이 둘**일 뿐이고
(`organization_id` = 소유자 · `manufacturer_id` = 제조사), 둘 다 라벨·필터로 똑같이 쓴다.
그리고 **조직이 붙는 자리는 호스트 하나**다.

---

## 5. 결정 (2026-08-09 #146 · Master)

### D1 — 조직의 뜻 = **소유자** ✅

ADR-030 §Context 의 *"고객사로 고정하지 않고"* 를 걷고, 축 3 판별 원칙(*"특정 현장·고객의
것인가"*)을 본문 정의로 올린다. **축 1(격리·권한·과금 집행 없음)은 그대로다** — 뜻만
좁히고 집행은 여전히 안 한다.

### D2 — 제조사를 **로봇 · 설비 · SW 계열** 셋에 두고, **조직에서 고른다** ✅

> *"제조사 문자열이 조직 이름에서 참조되게 하자는 소리. 제조사도 == 조직이니까."* (Master)

`organizations` 는 **회사 명부**이고, **역할은 칸 이름이 든다**:

| 칸 | 뜻 | 붙는 곳 |
|---|---|---|
| `organization_id` | **소유자** — 누가 갖고 있나 | 개체 층 9종 (기존) |
| `manufacturer_id` | **제조사** — 누가 만들었나 | `robot_models` · `equipments` · `sw_packages` |

- **참조는 UUID, 문자열은 이름** (Master) — FK 는 `organizations(id)` 를 가리키므로
  **이름을 바꿔도 참조가 안 끊긴다.** 화면 표시도, VDA5050 헤더의 `manufacturer` 도
  `organizations.name` 을 읽으므로 개명이 그대로 따라간다.
  (토픽은 `probe/v3/{fleet_id}/{serial_number}/…` 라 제조사를 안 쓴다 — 라우팅은 무관.)
- ⚠ **그래서 필요한 것은 이름 중복 검사 하나다** (Master). 실측 — `organizations.name` 은
  `VARCHAR(200) NOT NULL` 이고 **UNIQUE 가 없다**(0016; UNIQUE 는 nullable 인 `code` 에만).
  같은 이름 조직이 둘이면 *"제조사 = 「B로보틱스」"* 가 **어느 행인지 화면에서 못 가른다.**
  → **`organizations.name` 에 UNIQUE 를 건다**(0033 동반). 기존 데이터에 중복이 있으면
  이관 전에 먼저 정리한다.
- **제조사도 조직처럼 라벨·필터로 쓴다** (Master) — 목록 필터 축이 하나 더 생기는 것이고
  관문이 아니다.
- **같은 회사가 두 역할을 겸할 수 있다** — 벤더가 자기 시설 로봇을 소유하면 양쪽에 선다.
  그래서 표가 하나인 것이 맞고, 소유자 콤보에서 제조사를 **거르지 않는다.**
- 붙는 층은 도메인 모양 그대로 — 로봇은 **모델**(같은 모델 = 같은 제조사), 설비는
  **개체**(설비는 표가 하나), SW 는 **계열**(같은 계열 = 같은 공급사).
- ⚠ **`robot_models.manufacturer` 는 자유 문자열로 이미 있다** — 신설이 아니라 **FK 이관**
  이고, 기존 값을 조직 행으로 올리는 데이터 이관이 따라온다.

### D3 — 설치본의 조직은 **그 호스트의 `probe-agent` 에서 상속** ✅ (#145 되돌림)

> *"probe-agent 의 조직이 A고객사였다면, 설치되는 다른 SW 릴리즈 인스턴스도 조직을
> agent 랑 동일하게 했었잖아, 그걸 살리고."* (Master)

#145 가 이 상속을 걷어냈지만, 그 근거(*"조직이 셋 섞인다"*)는 **제조사를 조직 칸에 넣어
읽은 결과**였다. D2 로 제조사가 자기 칸을 갖는 순간 그 논거는 사라진다 — B로보틱스 로봇
위의 주행 SW 도 **소유자는 A고객사**이고, B로보틱스는 **제조사 칸**에 선다.

**조직이 붙는 자리는 호스트 하나** = 그 호스트의 agent 행. 나머지 설치본은 읽기 전용.

⚠ **필요한 것이 하나 있다 — 설치본이 「자기 호스트의 agent」를 가리키는 줄.**
지금 `sw_instances` 가 호스트를 가리키는 것은 **`host_name` 문자열뿐**이고(0029),
0032 가 **이름을 사람이 고칠 수 있게** 열었으므로 이름으로 묶으면 상속이 조용히 끊긴다.
`agent_id` 는 **partial UNIQUE 라 agent 행에만** 있다(0032). → 자기참조 FK
`agent_instance_id → sw_instances(id)` 가 필요하다. #145 의 「이 호스트에 설치된
소프트웨어」 패널도 같은 줄을 쓴다.

〔이월 **B45** 와의 관계〕 B45(호스트 1급화)는 이 상속의 **정식판**이다. 지금은 agent 행이
호스트 대표 행 역할을 하고(0032 가 `agent_id` 를 열쇠로 세웠다), B45 가 오면 그 역할이
`hosts` 표로 옮겨간다. **지금 상속을 넣는 것이 B45 를 막지 않는다.**

---

## 6. 파급

| 자리 | 무엇 |
|---|---|
| **ADR-030** | Amendment — 뜻을 소유자로 확정(D1) · 조직 표 = 회사 명부 · 역할은 칸 이름(D2) |
| **마이그레이션 0033** | `organizations.name` **UNIQUE** + `manufacturer_id` 3곳(`robot_models`·`equipments`·`sw_packages`) + `robot_models.manufacturer` 문자열 → FK 이관 + `sw_instances.agent_instance_id` 자기참조 FK |
| **상속 구현** | 설치본 조직 = agent 행에서 읽는다(뷰). 쓰기는 agent 행에만 |
| **시안** | **A-8 이 풀린다**(조직 두 번 → 한 번) · 인스턴스 조직 칸이 **읽기 전용** · 로봇·설비·패키지 폼에 **제조사 콤보** 신설 |
| **VDA5050** | 헤더 `manufacturer` 를 `organizations.name` 에서 읽도록 `fleet_client.rs` 조인 변경 |
| **이월** | **B45** 가 D3 의 정식판으로 직결 · **#145 ⓓ**(SW 계열 공급사 칸) 이 D2 로 해소 |
| **데이터** | `robot_models.manufacturer` 기존 값 → 조직 행으로 승격·매핑 (개발 DB 실측 필요) |
