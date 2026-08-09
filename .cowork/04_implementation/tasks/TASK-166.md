# TASK-166 — 로봇 상태 축 분리 (운영 모드 / 실행 상태 / 이상)

> **문서 역할:** Instance (상세 Task 문서). registry 본문은 요약 + 이 문서 포인터.
> **#148 착수 — 계획(승인 대기).** 이것은 신규 설계가 아니라 **결함 수정**이다.
> ADR-048 ⑥ 이 이미 실측 표로 진단해 두었고, 이 문서는 그 진단을 슬라이스로 쪼갠다.
> **#148 Master 교정 3건 반영** — ① 「키」가 아니라 **운영 모드**다 · ② 운영 모드가 로스터
> **최상위**이고 화면은 **색**으로 말한다 · ③ **판정은 정상만 인식한다**(예외 열거 금지).
> **어휘 교정** — 「배차」가 아니라 **작업 할당**이다(Master #148).

| 항목 | 내용 |
|------|------|
| Task ID | TASK-166 |
| 관련 Milestone | MS-008 (TASK-064 ④ 의 명시적 선행) |
| 관련 Intent | INT-003 · INT-005 |
| 담당 | Forge (①②③) + Lux (④) |
| 상태 | **In Progress — 슬라이스 ①② Done (#148) · ③④ 남음** |
| 의존 | 없음. **이 Task 가 TASK-064 ④ 의 선행이다** |
| 근거 문서 | **ISO 3691-4** · **IEC 60204-1 §9.2.3.5** · ADR-048 §⑥ · `domain_model` §3.5 · ADR-015 §2 |

---

## 1. 표준이 어휘를 이미 정해 놓았다 (Master #148 지시로 조사)

> *"ISO 에 이동로봇의 운영에 관한 항목이 있을 것 같은데 먼저 검색해 보고 단어든,
> 운영 방안이든 다시 생각해 볼까?"*

**있었다. 우리가 지어낼 것이 아니었다.**

### ISO 3691-4 — 무인 산업 트럭 안전 규격 (AGV·AMR 이 명시적 대상)

이 규격이 **세 가지 운영 모드를 이름으로** 든다:

| ISO 3691-4 | 뜻 | 우리 어휘 |
|---|---|---|
| **automatic mode** | 자동 운전. 개시·허가에 사람의 조작이 필요할 수 있다 | `Automatic` |
| **manual mode** | *"모든 조작이 운영자의 통제 아래 있는 운영 상태"* | `Manual` |
| **maintenance mode** | *"정비를 위해 트럭 기능을 수동 조작하게 하는 모드"* | `Maintenance` |

그리고 2023 판은 **hybrid(수동+자동) 트럭**을 명시적으로 다룬다 — VDA5050 의
`SEMIAUTOMATIC` 이 서는 자리가 여기다.

⚠ **`Maintenance` 는 고장이 아니라는 것이 규격 문장에 있다** — *"정비 목적의 수동 조작"*.
결함 ⓑ(`Service` → `Fault`)는 취향 문제가 아니라 **규격 어휘를 어긴 것**이다.

### 왜 전원·자동·수동을 다 열쇠로 만드는가 — 규격이 요구한다 (Master #148)

> *"보통 이동로봇 제조사들이 전원키, 자동, 수동을 모두 키버튼으로 만드는 건 다 이유가
> 있을 거야."*

**IEC 60204-1 §9.2.3.5**(기계류 전기장비 안전)가 모드 선택기에 요구하는 것 셋:

1. **각 위치에서 잠글 수 있어야 한다**(lockable in each position)
2. **각 위치는 식별 가능해야 하고 정확히 하나의 모드에 대응**해야 한다
3. **모드 선택만으로 기계가 기동해선 안 된다**

전원 열쇠는 다른 이유다 — 전원 차단기는 **잠금 가능**해야 한다(격리·LOTO, 예기치 않은
기동 방지). 즉 열쇠 세 개는 취향이 아니라 **세 가지 안전 기능의 물리적 구현**이다.

### 이 조사가 우리 설계에 주는 것 4건

| | 규격이 말하는 것 | 우리 계약에 미치는 결론 |
|---|---|---|
| **가** | 모드 선택기는 **잠긴다** | **모드는 소프트웨어가 바꿀 수 없다.** 계약에서 **읽기 전용**이고, 「자동으로 되돌리기」 기능은 **만들 수 없다**(사람이 열쇠를 돌려야 한다). ADR-048 카나리 서술의 *"끝나면 자동으로 되돌려"* 의 주체는 **사람**이다 |
| **나** | 각 위치 = **정확히 하나의** 모드 | enum 이 배타적이어야 한다. 그래서 *"작업을 가진 상태의 수동"* 은 **모드 조합이 아니라 모드 × 실행 상태** 조합이다 — **축 분리의 규격 근거** |
| **다** | manual·maintenance 에서는 **인체 감지 무효화가 허용**된다 (자동 모드의 muting 은 0.3 m/s 이하만) | **수동 모드 로봇 주변에는 보호장치 없이 사람이 있을 수 있다.** 결함 ⓒ(수동 로봇에 작업 할당)의 무게가 여기서 나온다 — 운영 편의 문제가 아니라 **사람이 있는 자리로 로봇을 보내는 일**이다 |
| **라** | 모드 선택만으로 **기동 금지** | 〔관찰, 결정 아님〕 모드가 `Manual → Automatic` 으로 돌아온 것이 **곧 작업 재개는 아니다**. 기계 층 요구이지만 관제 층에도 같은 질문이 선다 — TASK-064 ④ 에서 함께 본다 |

### 고정 로봇도 같은 구조다 — 값만 다르다 (Master #148)

> *"그럼 고정 로봇들(산업용 매니퓰레이터, 협동로봇 등)도 배차라고 할 거야?"*

**아니다. 그래서 「배차」는 계약 어휘가 될 수 없다** — 차량 형상을 전제하는 낱말이다.
그리고 확인해 보니 **모드 축 자체는 형상을 넘어 같은 모양**이다:

| 규격 | 대상 | 모드 값 | 선택 수단 |
|---|---|---|---|
| **ISO 3691-4** | 이동 로봇(AGV·AMR) | automatic · manual · maintenance | 열쇠 선택기 |
| **ISO 10218-1** | 산업용 매니퓰레이터 | automatic · **manual reduced speed(T1, 250 mm/s 이하)** · **manual high speed(T2)** | **티치펜던트의 열쇠 스위치** |

즉 *"자동이 아닌 모드는 사람이 열쇠로 잠가 고른다"* 는 **로봇 형상과 무관한 규칙**이고,
Master 님 관찰이 이동 로봇에만 있는 관행이 아니었다.

**우리 설계에 주는 결론 2건**

- **어휘는 형상 중립이어야 한다** — 「작업 할당」이 맞고, 할당 대상은 「차량」이 아니라
  **작업을 수행할 수 있는 개체**다. 판정에 드는 것은 형상이 아니라 **능력**이다.
- **§3 의 허용 한 줄이 형상 확장까지 견딘다** — 나중에 `T1`·`T2` 가 이 enum 에 붙어도
  *"`Automatic` 만 참"* 이라 **자동으로 안전한 쪽**에 선다. 거부 목록이었다면 그때 두 줄을
  빠뜨렸을 것이다. 지금 값은 이동 로봇 어휘로 세우고 `#[non_exhaustive]` 로 자리를 남긴다.

---

## 2. 이름 — 「키」가 아니라 운영 모드다 (Master #148)

> *"Maintenance 와 키, 이런 단어 때문에 그런데 **이거 사실상 로봇의 운영 모드**야."*

초안은 이 축을 `RobotKeyMode` 라 불렀다. **틀렸다.** 열쇠는 모드를 *바꾸는 수단*이고,
계약이 부를 이름은 **운영 모드**다 — ISO 3691-4 도 VDA5050(`operatingMode`)도 그 말을 쓴다.
어긋난 것은 우리 이름뿐이었다.

| 옛것 | 실제로 무엇이었나 | 나눈 뒤 (최종 이름 = §13 D7) |
|---|---|---|
| 옛 `RobotOperatingMode` 8값 | 값 대부분이 **실행 상태**였다 | → **`RobotRunState`** |
| — (없었다) | **운영 모드** — 사람이 열쇠로 정하고 SW 는 읽는다 | → **`RobotModeState`** 신설 |
| `Fault`·`EmergencyStop` (같은 칸에) | **이상** — 로봇이 보고한다 | → **`RobotFaultState`** 분리 |
| `ManualControl` | **모드**가 실행 칸에 섞여 있었다 | → `RobotModeState::Manual` |

```mermaid
graph LR
  subgraph now["옛것 — 한 칸 8값"]
    M["RobotOperatingMode<br/>Initializing · Idle · Navigating<br/>Working · Avoiding · ManualControl<br/>EmergencyStop · Fault"]
  end
  subgraph after["나눈 뒤 — 세 축 + 한 불"]
    K["RobotModeState<br/>Unknown · Automatic · SemiAutomatic<br/>Manual · Maintenance<br/>(열쇠로 잠긴다 · SW 는 읽기만)"]
    A["RobotRunState<br/>Initializing · Idle<br/>Navigating · Working<br/>(전부 진행형)"]
    P["paused: bool<br/>(과거분사는 활동이 아니다)"]
    F["RobotFaultState<br/>None · Fault · EmergencyStop"]
  end
  M -->|"ManualControl 이 여기였다"| K
  M -->|"값 대부분이 여기였다"| A
  M -->|"Paused 는 활동이 아니었다"| P
  M -->|"이상 축 분리"| F
```

⚠ **`Avoiding` 은 어디로도 안 갔다 — 사라졌다.** 근거 = §13 D10.

**값을 고른 근거 2건**

- **`Unknown`** — 보고 전에는 모드를 모른다(`RobotSnapshot::initial`). `localized: false` 와
  같은 논지: **「모른다」를 말할 수 있어야** 「자동이다」를 사칭하지 않는다.
- **`SemiAutomatic`** — VDA5050 이 말할 수 있고 ISO 3691-4:2023 이 hybrid 로 인정한다.
  자동으로 접으면 *"사람 확인을 기다리는 로봇"* 이 완전 자동과 같아진다 — 이 Task 가 고치는
  **접힘** 그 자체다. 💬 **판정에는 영향이 없으므로**(§3) 줄이자면 이 값이 유일한 후보다.

---

## 3. 판정은 정상만 인식한다 — 예외를 열거하지 않는다 (Master #148)

> *"작업 할당은 **자동이고 오류가 없는 친구들만** 하면 되, 예외 상황을 모두 고려할 게
> 아니라 **정상인 상황만을 인식**해야지 어떻게 모든 예외 상황을 다 고려해서 제외하려고 해."*

초안은 `grade_for` 가 `ManualControl`·`Maintenance`·`Unknown` 을 **하나씩 걸러 내게** 했다.
그것은 **거부 목록**이고, 새 모드가 생길 때마다 빠뜨릴 자리가 늘어난다. 그리고 더 나쁜 것 —
모드를 `HealthGrade` 에 밀어 넣으면 **방금 나눈 축을 다시 섞는다.**

**바뀐 형태 — 허용 한 줄:**

```rust
/// 작업을 할당해도 되는 로봇: **자동이고, 이상이 없고, 손이 비어 있다.**
/// 그 밖의 모든 상태는 판정 대상이 아니다 — 열거하지 않는다 (Master #148).
pub fn is_available(&self) -> bool {
    self.mode.is_automatic() && self.fault.is_clear() && self.current_task.is_none()
}
```

**이 한 줄이 결함 3건을 함께 없앤다** — 수동(ⓒ) · 정비(ⓑ) · 모드 미보고는 *"자동이 아니다"*
한 가지 이유로 빠지고, `#[non_exhaustive]` 에 새 값이 붙어도 **자동으로 안전한 쪽**에 선다.

⚠ **`HealthGrade` 는 손대지 않는다.** 건강은 건강이고 모드는 모드다 — `grade_for` 가
모드를 보게 만드는 것이 초안의 실수였다. 저전력(`Degraded`)이 지금 할당 가능한 채로
남는 규칙도 그대로 둔다(범위 밖).

---

## 4. 실측 결함 4건

ADR-048 §⑥ 의 표를 #148 에서 코드로 재확인했다. **4건이고, 3건은 오답을 낸다.**

| | 자리 | 무엇이 틀렸나 | 결과 |
|---|---|---|---|
| **ⓐ** | [mapper.rs:215](../../../plugins/adapters/interfaces/probe-fleet-interface-vda5050/src/mapper.rs#L215) `if paused { return Idle }` | **모드를 보지 않고** 반환 | 수동으로 세운 로봇이 원장에 `Idle` 로 선다 |
| **ⓑ** | [mapper.rs:227](../../../plugins/adapters/interfaces/probe-fleet-interface-vda5050/src/mapper.rs#L227) `Service \| TeachIn => Fault` | 정비 모드를 고장으로 | 로스터가 「오류」라 말한다 — **ISO 어휘 위반** |
| **ⓒ** | [snapshot.rs:78](../../../servers/fleet/src/snapshot.rs#L78) `grade_for` | `ManualControl` → `Nominal` | **수동 로봇에 작업이 할당된다** — §1 「다」가 이 무게를 설명한다 |
| **ⓓ** | [mapper.rs:162](../../../plugins/adapters/interfaces/probe-fleet-interface-vda5050/src/mapper.rs#L162) `EmergencyStop => (Automatic, false)` | 나가는 방향도 접힘 | **비상정지가 「자동·정상」으로 나간다** |

들어오는 쪽에서 `Automatic` 은 **활동으로 접혀 모드가 소실**된다(`driving` 여부만 남는다).
즉 *"이 로봇은 자동인가"* 를 물을 필드가 원장에 **아예 없다.**

```mermaid
sequenceDiagram
  participant H as 사람
  participant R as 로봇
  participant A as VDA5050 어댑터
  participant F as Fleet
  H->>R: 열쇠를 수동으로 돌린다
  R->>A: state{operatingMode: MANUAL}
  A->>F: RobotStateUpdated{mode: ManualControl}
  Note over F: grade_for → Nominal<br/>current_task = None
  F->>F: is_available() = true
  F--)R: 새 작업 할당 ❌
  Note over R: 인체 감지가 꺼져 있을 수 있는<br/>로봇에 관제가 명령을 보냈다
```

---

## 5. 로스터 우선순위 — 운영 모드가 최상위 (Master #148)

> *"**가장 우선순위가 높은 운영 모드**이며, 화면에 **모드 색상**을 표현하는 방법을 고려해야 되."*

지금 [`roster_status`](../../../servers/fleet/src/wire.rs#L139) 의 서열은 **이상 → 충전 →
활동**이고 모드는 **아예 등장하지 않는다**. 새 서열:

| 순위 | 무엇 | 왜 이 자리인가 |
|---|---|---|
| 1 | **통신 없음** | 모드도 활동도 **마지막으로 들은 값**이라 낡았다. `wire.rs` 가 이미 그 이유를 적어 뒀다 |
| 2 | **운영 모드**(`Manual`·`Maintenance`·`SemiAutomatic`) | **Master 결정.** 운영자가 먼저 알아야 할 것은 *"이 로봇은 사람 손에 있다"* 다. 규격도 그쪽을 본다(§1 「다」) |
| 3 | **이상**(`EmergencyStop`·`Fault`) | 자동 모드에서 난 이상만 여기까지 온다 |
| 4 | **실행 상태**(충전 · 작업 · 준비) | 지금과 같다 |

### 화면 — 색은 시안이 정한다

모드가 최상위 축이 되면 *같은 「작업중」이 자동인지 수동인지* 를 구별해야 한다. **새 시각
규칙**이라 §13 JIT 에 따라 **시안 선행**이고, 창구는 `design-context.md`(정본 = 캔버스).
서버 슬라이스(①②③)는 이 결정을 기다리지 않는다.

---

## 6. 슬라이스

계약 변경이 **매퍼 · 관제 · 되감기**까지 번지므로 한 번에 하지 않는다.

| | 무엇 | 건드리는 곳 | 끝나는 지점 |
|---|---|---|---|
| **①** | **이름 되찾기 + 계약 분리** — 옛 enum → `RobotRunState` 개명 · `RobotModeState`/`RobotFaultState` 신설 · 매퍼 양방향(ⓐⓑⓓ) | `ports/probe-fleet-interface` · 매퍼 · stub 2 | 워크스페이스 그린. **판정은 아직 그대로** |
| **②** | **판정 한 줄** — `is_available` 이 세 축을 직접 본다 (ⓒ) | `servers/fleet/snapshot.rs` · `runtime.rs` | **수동·정비에 작업이 안 간다**(양성·음성 대조) |
| **③** | **표면** — 로스터 서열 + 안전 판정 근거 | `wire.rs` · `serve.rs` · openapi 재생성 | 관제가 「수동」·「정비」를 구분해 말한다 |
| **④** | **화면** — 모드 색 규칙 · 로케일 3개국어 · CSV | `OperationsPanel` · `fleetTypes` · `ko/en/ja` | ⚠ **시안 선행** — 브라우저 실측 |

**⚠ 개명이 폭발 반경을 키운다 — 그런데 그게 이 Task 다.** `RobotModeState` 라는 이름을
8값 enum 이 들고 있는 것 자체가 발원이었다(이름이 한 축을 약속하고 세 축을 담았다).
컴파일러가 전건을 안내하므로 위험이 아니라 **분량**이다 — Rust 14파일.

**⚠ 되감기 호환** — `RobotLive` 는 MCAP 세그먼트에 그대로 적힌다(`recorder.rs`). 옛
세그먼트에는 새 필드가 **없다** → 신규 필드는 `serde(default)`, 클라는 `null` 을 「모름」으로
그린다. 옛 `mode` 문자열 칸은 **①~③ 유지**하고 ④ 에서 걷는다(한 릴리즈 겹침) — 안 그러면
24시간 보존 창의 옛 세그먼트가 재생 중에 깨진다.

---

## 7. 폭발 반경 (실측)

| 축 | 파일 | 성격 |
|---|---|---|
| Rust `RobotModeState` | **14파일** — ports 2 · 매퍼 1 · stub 2 · fleet 6 · 테스트 3 | 컴파일러가 전건 안내 |
| 클라 `mode` | `fleetSlice` · `OperationsPanel:768`(표시) · `:234`(CSV) · `FleetView:192` | **문자열 그대로 표시**라 얇다 |
| 되감기 | `recorder.rs` · `replay.rs` · MCAP 세그먼트 | **옛 세그먼트 호환이 진짜 제약** |
| 계약 산출물 | `servers/fleet/openapi.json` → `npm run gen:api:fleet` | 재생성 필수 |
| 문서 | `domain_model` §3.5 · `interface_contract` · ADR-048 ⑥ | 슬라이스 종료 시 |

---

## 8. 판정 (Definition of Done)

- **음성 대조** — 수동 · 정비 로봇에 작업이 **안 간다**(각각 테스트 1건)
- **양성 대조** — 자동 + 이상 없음 + 손 빔 = 여전히 할당된다(회귀 방지)
- **ⓐ 재현** — `paused=true` + `MANUAL` 이 `Idle` 로 접히지 않는다
- **ⓑ 재현** — `SERVICE` 가 이상으로 보고되지 않는다
- **ⓓ 재현** — `EmergencyStop` 이 `(Automatic, false)` 로 나가지 않는다
- **미보고 대조** — `Unknown` 은 할당 대상이 아니다
- **되감기** — ①~③ 동안 옛 세그먼트가 그대로 재생된다
- 전 스위트 그린 + `clippy`/`fmt`/`tsc -b`/`eslint` 0

---

## 9. Master 결정 기록 (#148)

| | 결정 | 근거 |
|---|---|---|
| D1 | **「키」가 아니라 운영 모드다** — 계약 이름을 `RobotModeState` 로 되찾고 옛 8값 enum 은 `RobotRunState` 로 개명 | ISO 3691-4 · VDA5050 `operatingMode` 가 같은 말을 쓴다 |
| D2 | **운영 모드가 로스터 최상위**이고 화면은 **색**으로 말한다(시안 선행) | 운영자가 먼저 알아야 하는 것 · 규격도 그쪽을 본다 |
| D3 | **판정은 정상만 인식한다** — `Automatic && 이상 없음 && 손 빔` 한 줄, 예외 열거 금지 | 거부 목록은 새 값마다 빠뜨릴 자리가 늘고, 모드를 건강에 섞는다 |
| D4 | **어휘 = 「작업 할당」** (「배차」 아님) | 「배차」는 **차량 형상을 전제**한다 — 고정 로봇(매니퓰레이터·협동로봇)에는 쓸 수 없는 말이고, 그쪽도 같은 모드 축을 든다(ISO 10218-1) |
| D5 | **실행 축 이름 = `RobotRunState`** (「활동」 아님) | Master: *"RunState 가 가장 무난하다."* 리포의 상태 축은 `*State` 가 관례이고(`MissionState`·`ChargeState`·`LocState` …) `RobotActivity` 만 예외였다. **`ActionState` 는 쓸 수 없다** — VDA5050 액션 실행 상태로 이미 잡혀 있다(16곳). **`ControlState` 도 접었다** — 이 리포의 `Control*` 은 *"누가 조종하는가"* 이고(`probe-attachment::ControlMode`), ISO 3691-4 의 manual 정의도 *"운영자의 통제(control) 아래"* 라 **control = 권한 축 = 모드**다 |
| D6 | **`RobotFaultState` 는 「인터럽트 상태」로 부르지 않는다** | Master 가 이전 설계서의 그 이름을 떠올렸고 확인해 보니 **다른 축**이었다 — §11 참조 |

### 어휘 실측 (D4)

리포의 「배차」는 **한 곳뿐**이다 — `client/src/locales/ko/simulation.json:86`
*"배차 전 취소"*(`CancelKind::InFlight` 의 화면 문구). 나머지는 `.cowork` 기록 서사이고
코드는 영문 `allocate`/`dispatch` 를 쓴다. 〔후속〕 그 로케일 한 줄을 ④ 에서 함께 본다 —
B26 이 *"`InFlight` 는 「배차됨」의 뜻이지 「운반 중」이 아니다"* 라 적어 둔 자리와 같다.

---

## 10. 실행 기록 — 슬라이스 ①② (#148)

**전부 그린** — 워크스페이스 **2221 통과 · 0 실패** · clippy 0 · fmt 0.

| | 무엇을 했나 |
|---|---|
| **계약** | `RobotModeState` 를 **5값으로 새로 세우고**(`Unknown`·`Automatic`·`SemiAutomatic`·`Manual`·`Maintenance`) 옛 8값을 **`RobotRunState`** 로 개명, **`RobotFaultState`** 신설. `RobotStateUpdated` / `RobotSnapshot` 이 세 칸을 든다 |
| **매퍼 ⓐ** | `operating_mode_from_vda5050(mode)` — **플래그를 더 이상 받지 않는다.** `paused` 조기 반환이 사라졌고 `run_state_from_vda5050(driving, paused)` 가 따로 답한다 |
| **매퍼 ⓑ** | `Service \| TeachIn => Maintenance` — 고장이 아니다 |
| **매퍼 ⓓ** | 나가는 쪽이 `(OperatingMode, bool)` → **`OperatingMode` 하나**. 이상은 `errors[]` 로 가므로 **비상정지가 「자동」으로 나갈 서명 자체가 없다** |
| **이상 축** | `fault_from_vda5050(&errors)` — `errorLevel: FATAL` 하나라도 있으면 `Fault`, 경고는 아니다 |
| **판정 ⓒ** | `is_available()` = `mode.is_automatic() && fault.is_clear() && current_task.is_none()` — **허용 한 줄** |
| **건강 분리** | `grade_for(fault, battery)` — 모드가 입력에서 빠졌다. 건강은 건강이다 |
| **Fast Path** | `RobotActor.last_mode` → **`last_fault`**. 비상정지 상승 엣지는 이상 축이 본다 |
| **스텁** | `StubRobot.activity`/`fault` 두 칸. `Interrupt::Pause` 가 **`Paused`** 를 만든다(전엔 `Idle` 로 접혔다) · `mode()` 접근자 제거(시뮬 로봇은 열쇠가 없어 늘 자동) |

**붙은 테스트 (전부 신설)** — ⓐ `paused_does_not_erase_the_mode` · ⓑ
`service_key_is_maintenance_not_a_fault` · `maintenance_is_not_a_fault` · ⓒ
`a_robot_under_human_control_gets_no_work`(4모드 전수) · **양성 대조**
`an_automatic_idle_robot_still_gets_work` · ⓓ `a_fault_cannot_be_reported_as_automatic` ·
`only_automatic_is_automatic` · `unreported_mode_defaults_to_unknown` ·
`mode_and_run_state_are_independent` · 왕복 2건(`operating_mode`/`run_state`).

**되감기 호환** — 이번 슬라이스는 `RobotLive`(MCAP 에 적히는 것)의 **모양을 바꾸지 않았다.**
다만 `mode` 문자열의 **뜻이 바뀐다**(`"Idle"` → `"Automatic"`) — 실행 상태는 로스터 칩이
이미 말하므로 정보 손실은 없고, 화면이 두 축을 함께 말하는 것은 ③④ 다.

⚠ **내 도구 사고 1건** — `\bactivity\b` 일괄 치환이 **무관한 산문 한 줄**을 덮었다
(`wire.rs` 의 *"payload stays proportional to activity"*). `git grep HEAD` 로 전수 대조해
되돌렸다. 교훈은 #146 의 perl 사고와 같은 것 — **일괄 치환 뒤에는 원본 기준으로 대조한다.**

---

## 11. 이 혼합은 우리 문서에서 왔다 — 같은 것에 이름이 셋 (Master #148 지시)

> *"개념설계서에서도 한번 찾아봐 줄래? 오래돼서 기억이 잘 안 나네."*

**찾았다. 우리 문서 세 곳이 같은 목록을 다른 이름으로 들고 있었다.**

| 출처 | 이름 | 값 |
|---|---|---|
| **Probe 개념설계서** `RobotData.mode` | **`RobotMode`** | `Idle` \| `Executing` \| **`Paused`** \| `Error` \| `EmergencyStop` |
| **`domain_model` §3.5** | **`RobotInternalState`** | Initializing / Idle / Navigating / Working / Avoiding / ManualControl / EmergencyStop / Fault |
| **포트** | 옛 **`RobotOperatingMode`** | (위와 같은 8값) |

**개념설계서가 출생지다** — 이름이 `RobotMode` 인데 값이 이미 세 축이었다(`Idle`·`Executing`
= 실행 · `Paused` = 보류 · `Error`·`EmergencyStop` = 이상). 포트의 8값은 그것의 후손이고
`domain_model` 은 같은 것을 또 다른 이름으로 들고 있었다. **#148 이 셋을 정리했다.**

### 「인터럽트 상태」는 이 축이 아니다 — 네 번째 축이다

> Master: *"`RobotFault` 이것도 사실상 …… 인터럽트 상태라고."*

**현장 관행에서 인터럽트는 자기 축을 갖는다**(Master) — 정지·일시정지·재개·취소·리셋 각각이
*요청 → 진행 → 완료* 3단을 가지므로 *"어떤 인터럽트가 걸렸고 어디까지 갔나"* 가 별도 상태다.
그 축에 **이상은 들어가지 않는다** — 비상정지·오류는 인터럽트의 진행 단계가 아니라 로봇이
보고하는 사실이다.

**결론 3건**

1. **`RobotFaultState` 자리가 맞다.** 「인터럽트 상태」라는 이름을 이상 축에 쓰면 **네 번째
   축이 쓸 이름을 미리 소진**한다. 게다가 `Interrupt`(Pause/Resume/EmergencyStop/CancelTask)는
   이미 우리 **명령** 타입이라 같은 낱말이 두 뜻을 갖는다.
2. **모드를 3값 한 축으로 접은 것은 규격이 지지한다** — 자동/수동 두 값과 자동/정비 두 값을
   따로 두는 방식도 가능하지만, **IEC 60204-1 §9.2.3.5 의 「각 위치 = 정확히 하나의 모드」**
   때문에 `Manual` + `Maintenance` 동시는 표현되면 안 된다. 물리 열쇠는 한 위치에만 있다.
3. **`paused` 불은 인터럽트 축이 서면 그리로 흡수된다** — 지금은 그 축이 없으므로 실행 상태
   옆의 불로 둔다. 그 사실을 `domain_model` §3.5 에 적어 두었다.

### 딸려 나온 문서 결함 1건 — 개념설계서의 오독

> 개념설계서 §8.4.3: *"로봇 Adapter가 Fault State 보고 (VDA5050 `operatingMode: ERROR`)"*

**VDA5050 에 `ERROR` 운영 모드는 없다** — `AUTOMATIC`·`SEMIAUTOMATIC`·`MANUAL`·`SERVICE`·
`TEACHIN` 다섯이고 오류는 **`errors[]`** 로 간다. 그 한 줄이 *「이상을 모드 칸에 담는다」* 를
문서에 심었고, 매퍼의 `Service | TeachIn => Fault` 가 정확히 그 후손이었다.
`interface_contract.md` §VDA5050 state 표에 **정정을 적었다**(원문 `imported_context` 는
당시 기록이므로 손대지 않는다).

---

## 12. 다음 — 슬라이스 ③④

- **③ 표면** — `roster_status` 서열 재정의(모드 최상위) · `RobotLive` 에 실행 상태·이상 칸
  추가(`serde(default)`) · openapi 재생성. **되감기 옛 세그먼트 호환이 이 슬라이스의 제약이다.**
- **④ 화면** — 모드 색 규칙(**시안 대기** — `design-context.md` §🎨 로 질의했다) · 로케일
  3개국어 · CSV · 옛 `mode` 문자열 칸 걷기.
- **그 다음 = TASK-064 ④**(오더 축 결선). 이 Task 가 그 선행이었다.

---

## 13. #148 후반 — 이름 세트 · 시제 · 이전 상태 (Master 교정 4건)

| | 결정 | 근거 |
|---|---|---|
| **D7** | **이름 세트 = `RobotModeState` · `RobotRunState` · `RobotFaultState`** | Master 제안(`RobotOperatingState`)에서 한 글자만 바꿨다 — **`Mode` 를 남긴다**(ISO 3691-4·VDA5050 이 이 축을 `operatingMode` 라 부르고 우리 필드가 그것과 1:1). 그리고 **`<범위><축>State` 는 현장 관행**이다(Master). 필드는 짧게 `mode`·`run_state`·`fault` — 구조체 이름(`RobotSnapshot`·`RobotStateUpdated`)이 이미 `State` 를 말하므로 필드에서 반복하면 늘어진다 |
| **D8** | **`paused` 를 실행 축에서 빼 불로** | **시제**(Master) — 실행 상태는 전부 진행형인데 `Paused` 는 과거분사, 붙잡혀 있는 **결과**다. `Pausing` 이면 축에 맞지만 그건 전이 단계다. 얻은 것 = `Navigating`+`paused` ≠ `Working`+`paused`, 그리고 **`Resume` 의 `task_type` 재조회가 사라졌다** |
| **D9** | **세 축 전부 `prev_*` — 원장이 든다** | Master: *"이전값은 당연히 기억하고 있어야 되… 그 조합을 사용하는 일은 매우 흔해."* ⚠ **내 「앞 상태 소실」 논거는 기각됐고 그게 맞다** — 소실은 축의 문제가 아니라 설계 게으름이었다. 보고가 아니라 **스냅샷**에 둔다(어댑터는 현재 사실만, 이력은 받는 쪽의 기억). `runtime.rs::last_fault` 가 이미 그 패턴의 반쪽이었다 |
| **D10** | **`Avoiding` 을 Fleet 축에서 제거** | **생산자 0**(전 쓰기가 `probe-robot::RobotInternalState`) + **Fleet 이 그걸로 결정하는 것 없음** + 장애물은 **등급 있는 조건**이지 활동이 아니다(현장 관행 · Master) — 그 등급 체계는 `probe-robot::AlarmGrade` 로 **이미 로봇 층에 있다**. Fleet 이 알아야 하는 것은 *"회피 중"* 이 아니라 *"진척이 없다"* → 알람 축(B20) |

### ⚠ VDA5050 을 논거로 앞세운 것에 대한 Master 교정

> *"내 경력상 아무리 봐도 VDA5050 은 많이 부족한 프로토콜인데, AI 인 너도 VDA5050 을
> 앞세워서 거기선 이렇게 한다고 이야기하는구나."*

**D10 에서 실제로 논거를 잘못 세웠다** — *"VDA5050 이 표현 못 한다"* 를 이유로 두 번째에 놨는데,
그건 거꾸로다. **관제는 프로토콜보다 많이 안다**(자기 태스크 원장·트래픽·예약). 전선이 못
나른다는 것은 *축을 갖지 말아야 할 이유*가 아니라 **어댑터에서 그 값을 채울 수 없다는 사실**이다.

**층을 갈라 쓴다** — 안전·모드 어휘 = **ISO 3691-4 · IEC 60204-1**(규제·인증이 걸린 실제 권위) ·
전선 하한선 = **VDA5050**(*"벤더가 실제로 무엇을 보내는가"* 라는 사실에만) · **도메인 축의 존재
여부 = 우리 + 현장 경험**. 전문 =
[design_decisions_robot_state_axes.md](../../03_design_artifacts/design_decisions_robot_state_axes.md) §6.

### 검증 (#148 후반)

워크스페이스 **2222 통과 · 0 실패** · clippy 0 · fmt 0 · `openapi.json` + `generatedFleet.ts`
재생성 · 클라 **`tsc -b` 0** · eslint 0 error.

### 신규 테스트

`a_held_robot_keeps_what_it_was_doing`(주행 중 보류가 `Navigating` 을 유지) ·
`only_navigating_is_driving` · 왕복에서 **전선이 뭉개는 것을 명시**(`Initializing`·`Working`
→ `Idle` 로 돌아온다는 것을 테스트가 적는다).

---

## 14. 다음 — 슬라이스 ③④ 와 신설 ⑤

- **③ 표면** — ⓐ **`safetyState` 수용**(§결정거리 ① — 실AGV E-Stop 이 도달 못 하는 결함) ·
  ⓑ 로스터 서열(모드 최상위) · ⓒ `RobotLive` 확장(`serde(default)`, 되감기 옛 세그먼트 호환) ·
  ⓓ `HealthGrade` 은퇴 여부 판단
- **④ 화면** — 모드 색 규칙(**시안 대기**) · 로케일 3개국어 · CSV
- **⑤ 신설 (로봇 층)** — `probe-robot::RobotInternalState` 가 **같은 8값 혼합**을 그대로 들고,
  `can_transition_to(ManualControl)` 이 **false 를 낼 수 있다**(사람이 돌린 열쇠를 SW 가 거부할
  수 있다는 뜻이라 틀렸다) · `can_dispatch()` 가 `is_available()` 과 **두 번째 판정자**다.
  Fleet 축과 폭발 반경이 다르므로 별도 슬라이스
