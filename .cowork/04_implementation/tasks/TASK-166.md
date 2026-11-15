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
| 상태 | **Done — 슬라이스 ①②③④ 전부 (#148·#150)** · 후속은 별도 Task(TASK-168 로봇 층 · TASK-169 운반물) |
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
[design_decisions_robot_state_axes.md](../../03_design_artifacts/design_notes/design_decisions_robot_state_axes.md) §6.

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

---

## 15. 슬라이스 ③ 착수 계획 (#150 — 승인 대기)

> **③ 은 표면 슬라이스다** — ①② 가 원장 안에서 축을 갈랐고, ③ 은 그 축이 **들어오는 자리
> (VDA5050)** 와 **나가는 자리(로스터·WS)** 에 닿게 한다. 새 판정은 없다.

### 15-1. 지금 무엇이 끊겨 있나 (실사)

```mermaid
graph LR
  subgraph agv["실 AGV — VDA5050 state"]
    SS["safetyState<br/>activeEmergencyStop: MANUAL·REMOTE·NONE<br/>fieldViolation: bool"]
    ER["errors[]<br/>errorLevel: FATAL·WARNING"]
  end
  subgraph ad["어댑터 — probe-fleet-interface-vda5050"]
    T["Vda5050State"]
    FM["fault_from_vda5050(errors)"]
  end
  subgraph fl["Fleet"]
    SN["RobotSnapshot<br/>mode · run_state · paused · fault"]
    RS["roster_status(health.grade, charging)"]
    WL["RobotLive → WS → 관제"]
  end
  ER --> T --> FM --> SN --> RS --> WL
  SS -. "❌ ⓐ 우리 타입에 필드가 없다<br/>(실측 0건)" .-> T
  SN -. "❌ ⓑ 모드가 서열에 등장하지 않는다" .-> RS
  SN -. "❌ ⓒ 실행 상태·보류·이상이<br/>와이어에 없다" .-> WL
  RS -. "⚠ ⓓ 통신 축이 HealthGrade 에 얹혀 있다" .-> RS
```

**ⓐ 가 만드는 오답 — 지금**

```mermaid
sequenceDiagram
  participant R as 실 AGV
  participant A as 어댑터
  participant F as Fleet 원장
  participant C as 관제
  Note over R: 사람이 비상정지 버튼을 눌렀다
  R->>A: state{ safetyState.activeEmergencyStop: MANUAL, errors: [] }
  A->>A: fault_from_vda5050(&[]) → None
  A->>F: RobotStateUpdated{ mode: Automatic, fault: None }
  F->>F: is_available() = true
  F--)R: 작업 할당 ❌
  C->>C: 로스터 「준비」 ❌
```

**③ 이후**

```mermaid
sequenceDiagram
  participant R as 실 AGV
  participant A as 어댑터
  participant F as Fleet 원장
  participant C as 관제
  R->>A: state{ safetyState{ MANUAL, false }, errors: [] }
  A->>A: fault_from_vda5050(&errors, safety) → EmergencyStop
  A->>F: RobotStateUpdated{ fault: EmergencyStop, estop_source: Manual }
  F->>F: is_available() = false ✅
  F->>C: RobotLive{ status: Fault, fault: "EmergencyStop", estop_source: "Manual" }
  Note over C: 「현장에서 해제해야 한다」를 말할 재료가<br/>화면에 이미 와 있다 (④ 가 쓴다)
```

### 15-2. 로스터 서열 — 모드가 최상위 (D2 이행)

```mermaid
graph TD
  A{"보고한 적 있나"} -->|아니오| O["Offline<br/>(통신 없음)"]
  A -->|예| M{"모드가 자동인가"}
  M -->|"Manual"| MM["Manual"]
  M -->|"Maintenance"| MT["Maintenance"]
  M -->|"SemiAutomatic"| MS["SemiAutomatic"]
  M -->|예| FA{"이상이 있나"}
  FA -->|예| FF["Fault"]
  FA -->|아니오| CH{"충전 중인가"}
  CH -->|예| CC["Charging"]
  CH -->|아니오| TK{"작업을 들었나"}
  TK -->|예| WK["Working"]
  TK -->|아니오| RD["Ready"]
```

**모드 세 값이 상태 칸에 직접 선다.** 화면이 `mode` 문자열을 따로 읽어 서열을 재구성하게
두면 *"판정 주체를 서버 하나로"*(`wire.rs` 머리말)를 어기고 클라마다 다시 구현된다.

### 15-3. 결정 (③ 에서 세우는 것 — 승인 대상)

| | 결정 | 근거 |
|---|---|---|
| ~~**D11**~~ | ⛔ **④ 에서 되돌렸다 (§17-1)** — ~~`RobotStatus` 5값 → 8값~~ | 시안이 두 축을 **함께** 세운다(칩=활동 · 태그=모드). 접으면 *「수동인데 작업 든 로봇」* 의 활동이 사라진다 — 이 Task 가 계약에서 되찾은 그 사실이다. **모드는 자리(띠·태그)가 서열을 진다** |
| **D12** | **`safetyState` 는 `Option`** — 없으면 「말하지 않았다」 | 규격은 필수라고 하지만 **우리는 벤더 프레임의 수신자**다. 필수로 두면 파싱 실패 → 프레임 폐기 → 원장이 **직전 「자동·정상」을 그대로 든다** = fail-open. 받아서 모르는 채로 두는 쪽이 안전하다 |
| **D13** | **E-Stop 이 `Fault` 를 이긴다** — `MANUAL\|REMOTE` → `EmergencyStop`(FATAL 에러보다 우선) | 해제 절차가 다른 사건이다. 둘 다 있으면 운영자가 먼저 알아야 할 것은 비상정지 |
| **D14** | **해제 주체는 판정 축에 안 넣는다** — `estop_source: Option<EmergencyStopSource{Manual,Remote}>` 관측 칸 | 판정 축의 답은 한 비트다(§4-B). 불변식 = `fault == EmergencyStop` ⟺ `estop_source.is_some()` — 테스트로 박는다 |
| **D15** | **`fieldViolation` 은 스냅샷까지만**, 와이어에 안 올린다 | 이상이 아니다(사람이 앞에 있어 선 것). **판정에 안 쓰고 소비할 화면이 아직 없다** — ④ 시안이 요구하면 그때 한 칸이다 |
| **D16** | **`HealthGrade` 은퇴 = 「로스터가 안 읽는다」까지** | 서열이 세 축 + 통신에서 **직접** 파생한다. 와이어의 `health` 문자열 칸은 **④ 에서 걷는다**(화면과 같이). `can_accept_work()` 는 **호출자 0** 이라 이번에 지운다 |
| **D17** | **통신 축을 이름으로 되찾는다** — `RobotSnapshot.reported: bool` | `HealthGrade::Offline` 이 유일하게 담고 있던 사실이 *"아직 보고한 적이 없다"* 였다. 건강 등급이 그걸 들고 있던 것이 ⓓ 가 말한 「얹힘」이다 |

### 15-4. ⚠ 실사가 잡은 것 — Circuit Breaker 는 서열에 넣지 않는다 (#150 정정)

`wire.rs:44` 는 `Offline` 을 *"보고 없음, **또는 회로 차단 작동**"* 이라 적는데 **그 사실은
로스터에 도달하지 않는다.** `tripped` 는 `runtime.rs:790` 에서 계산돼 **틱 입력으로만** 가고
(`fleet_core` 가 할당에서 조용히 제외한다), 화면은 그 로봇을 **`Ready` 로 계속 보여 준다.**

**무엇인지 먼저 — VDA5050 이 아니다.** ADR-015 §4 의 **소프트웨어 Circuit Breaker** 패턴이고,
입력은 **작업 연속 실패**다: `TaskFailed` 마다 `consecutive_failures += 1`(`session.rs:118`),
`TaskCompleted` 면 0 으로 리셋(`:114`), 임계 **3**(`supervisor.rs:8`). 전기 차단기도 통신
상태도 아니다.

⚠ **초안은 이것을 `Offline` 로 접으려 했다 — 그 자체가 이 Task 가 고치는 병이다.**
§3-2 저자 테스트를 대면 바로 갈린다:

| 축 | 저자 |
|---|---|
| 운영 모드 | **사람** (물리 열쇠) |
| 이상 · 실행 상태 | **로봇** (보고) |
| 통신 없음 | **사실** (보고가 오는가) |
| **연속 실패 제외** | **관제 자신** — 우리가 내린 판정 |

**네 번째 저자다.** `Offline` 에 접으면 *"연락이 안 된다"* 와 *"우리가 뺐다"* 가 한 칸이 되고,
운영자가 할 일이 정반대인데(전자는 로봇을 보러 가고, 후자는 실패 원인을 본다) 화면은 같은
말을 한다. **D11 로 상태 어휘를 5→8 로 넓히는 슬라이스에서 저자가 다른 값을 하나 더 섞는 것은
같은 병의 재발이다.**

**③ 에서 하는 것 = 주석을 코드에 맞게 되돌리는 것 하나**(`Offline` = 보고 없음). 축 신설은
**이월 등재**(제자리는 알람 축 B20 근처 — 「연속 실패로 제외됨」은 등급 있는 조건이지 상태
칸이 아니다).

〔덤〕 **통신 축의 재료도 지금은 `reported` 하나뿐이다.** VDA5050 의 connection(LWT,
`CONNECTIONBROKEN`)은 `types.rs:245` 에 타입이 있는데 **소비자 0건** — §3-4 「값은 있는데
아무도 안 만든다」의 또 한 건이고, 이것도 등재 대상이다.

### 15-7. ⚠ Master 현장 지식 (#150) — 허용 한 줄에 네 번째 항이 빠져 있다

> *"운반물을 기준으로 …… 진행 중인 작업에 운반물이 있다면 작업의 목적지나 작업 자체를
> 변경 가능하겠지만, **작업을 없애지는 못하는데**, 소프트웨어적으로 강제로 없앤다고 했을 때는
> **운반물이 로봇 위에 존재하는 상태임을 알 수 있을 때와 아닐 때로 갈리고**, 그 운반물을 사람이
> 치우든, 관제가 다시 어딘가로 가져다 놓든 하기 전까지는 **새로운 작업은 할당받을 수 없어.**"*

세 규칙이다 — **R1** 짐을 든 작업은 변경만 되고 삭제는 안 된다(취소 의미론) · **R2** 강제
삭제 시 소재를 **알 수 있는 경우 / 없는 경우**로 갈린다(판정) · **R3** 짐이 치워지기 전까지
**새 작업을 못 받는다**(할당 게이트).

**R3 가 지금 그대로 뚫려 있다 (실측)** — `cancel_mission`(`fleet_core.rs:988`)이 결속을 풀고
`CancelTask` 를 보내면 로봇이 `TaskFailed` 로 답하고 `session.rs:117` 이 `current_task = None`
으로 만든다. 그 순간 `is_available()` 이 **참**이 된다 — **짐을 든 채로 할당 풀에 돌아온다.**

⚠ **§3 의 「허용 한 줄」이 완결됐다고 적은 것이 틀렸다.** 세 번째 항 `current_task.is_none()`
을 「손이 비었다」로 읽었는데, **작업이 없는 것과 손이 빈 것은 다르다.**

**재료도 없다** — `Vda5050State` 에 **`loads` 필드가 없다.** ⓐ 의 `safetyState` 부재와 **같은
클래스**이고, 능력 상수 `payload_presence_detection`(`ports/…/types.rs:67`)은 이미 있는데 그
능력이 보고할 **상태의 통로**가 없다.

**이미 결정돼 있다 — 미착수다.** [ADR-035](../../03_design_artifacts/adrs/ADR-035_Payload_Presence_Determination.md)
가 Accepted 이고 R2 를 3값(`Present`/`Absent`/**`Unknown`**) + 증거 사다리 L1→L2→L3 로 세워
놨다. 승인 3번의 **`CancelKind` 에 `Unknown` 추가**도 아직이다(`order.rs:143` 은 2값이고,
`order-sim/src/lib.rs:414` 는 `InFlight` 를 *"운반 중"* 이라 적는다 — ADR-035 가 오독이라
지목한 문장 그대로다).

**오늘 말씀이 ADR-035 에 더한 것은 R3 다.** ADR 은 짐을 *"재배정 규칙"* 으로만 언급하고
*"짐 실은 로봇을 스케줄러가 뺏지 않는 것은 **결속의 부수 효과**일 뿐"* 이라 적어 뒀는데,
**결속이 끊긴 뒤**(= 강제 취소)의 규칙이 없었다. 네 번째 항도 **허용문**이라 §3 원칙 그대로다:

```rust
self.mode.is_automatic() && self.fault.is_clear()
    && self.current_task.is_none() && self.payload.is_absent()
//                                    ^ Present 도 Unknown 도 아닌, Absent 만 참
```

**③ 에서 하는 것 = `is_available()` 문서에 「이 판정은 아직 짐을 보지 않는다」를 계약 조각으로
박는 것 하나.** 구현은 판정 축이고 ADR-035 구현 분해 1(L3 판정기 + `CancelKind::Unknown`)이
선행이라 **TASK 신설**로 등재한다(B26 승격 형태).

### 15-8. 해소 경로는 화면이다 — Master 답 (#150)

> *"응, 예외 발생은 **관제 화면에서 소프트웨어적으로 정리하여 풀던가**, 해야 해. 로봇이
> 고장나서 작업이 취소되나, **작업자가 지나가는 로봇을 멈춰 세우고 운반물을 가져가나**
> 그런 일들이 흔하거든."*

**R3 의 잠금은 사람이 화면에서 푼다.** 그리고 그것이 예외 처리가 아니라 **정상 경로**다 —
두 예시가 그 이유다:

| 흔한 일 | 기계 관측이 답할 수 있나 |
|---|---|
| 로봇이 고장 나 작업이 취소된다 | 짐이 로봇 위에 남는다. 관측층이 있으면 `Present`, 없으면 **`Unknown`** |
| **작업자가 지나가는 로봇을 세우고 운반물을 가져간다** | ❌ **아무도 못 본다** — 인계 시퀀스가 없었으니 L1·L2·L3 어느 층도 이 이벤트를 만들지 않는다. 원장은 계속 `Present` 라 말하고, **그 오차는 기계가 영원히 못 고친다** |

즉 **화면의 정리 조작은 사다리의 마지막 칸이 아니라 사다리 밖의 필수 경로**다. ADR-035 는
사람 확인을 **L2h**(관측이되 등급이 다름 · 익명 수단과 로그인 수단의 차이)와 **⑦ 관제 확인
큐 + 감사 기록**으로 이미 세워 놨다 — *"누가 확정했는가"* 가 남아야 하는 이유가 두 번째
예시에서 그대로 나온다(짐을 가져간 사람과 정리를 누른 사람이 다를 수 있다).

**해소 두 경로** — ⓐ **화면에서 정리 선언**(짐이 로봇에 없음을 사람이 확정 · 감사 기록) ·
ⓑ **회수·반환 작업 발행**(관제가 짐을 어딘가에 갖다 놓는다). 잠금이 막는 것은 **일반 할당
풀**이고, ⓑ 는 그 잠금을 푸는 작업이므로 붙을 수 있어야 한다 — 아니면 관제가 스스로 치울
방법이 없다.

⚠ **이 셋이 신설 TASK 의 최소 범위다** — 잠금(할당 게이트) · 화면 정리 조작 · 회수 작업 예외.
판정기(L3)만 만들고 푸는 자리를 안 만들면 **로봇이 영구히 잠긴다.**

### 15-5. 만질 것

| 층 | 파일 | 무엇 |
|---|---|---|
| VDA5050 타입 | `types.rs` | `SafetyState` + `ActiveEmergencyStop` 신설 · `Vda5050State.safety_state` |
| 매퍼 | `mapper.rs` | `fault_from_vda5050(errors, safety)` · `estop_source` · 나가는 쪽 `safetyState` 채우기 |
| 포트 | `ports/probe-fleet-interface/src/state.rs` | `EmergencyStopSource` · `RobotStateUpdated.estop_source`/`field_violation`(`serde(default)`) |
| 원장 | `snapshot.rs` | `reported` · `estop_source` · `field_violation` · `prev_*` 유지 |
| 표면 | `wire.rs` · `serve.rs` | `RobotStatus` +3값 · `roster_status` 재작성 · `RobotLive` +4칸 · `Offline` 주석 정정 |
| 계약 | `openapi.json` → `npm run gen:api:fleet` | 재생성 · `tsc -b` |

### 15-6. 판정 (③ DoD)

- **ⓐ 재현** — `safetyState{MANUAL}` + `errors: []` 가 `EmergencyStop` 이 된다(양성) ·
  `NONE` + 빈 에러는 `None` 이다(음성)
- **D13** — FATAL 에러와 E-Stop 이 함께 오면 `EmergencyStop`
- **D14 불변식** — `fault == EmergencyStop` ⟺ `estop_source.is_some()`
- **§4-C 불변식** — `status == Fault` ⟺ `fault` 가 있다
- **ⓑ** — 수동·정비·반자동 로봇이 로스터에서 각자 이름으로 선다(3건) · 자동+무이상은
  여전히 `Ready`(양성 대조)
- **ⓓ** — 보고 전 로봇만 `Offline` 이다(`reported`) · `HealthGrade` 는 서열에서 빠졌다
- **되감기** — 새 칸이 없는 **옛 세그먼트가 그대로 재생된다**(클라 가드는 필수 5칸만 본다)
- 워크스페이스 그린 + clippy/fmt 0 + `tsc -b`/eslint 0

---

## 16. 실행 기록 — 슬라이스 ③ (#150)

**전부 그린** — Rust 기본 **2241 통과 · 0 실패** + **`serve` 피처 209 통과** · clippy(기본·serve) 0 ·
fmt 0 · `tsc -b` 0 · eslint 0 error · vitest **198**.

| | 무엇을 했나 |
|---|---|
| **ⓐ 계약** | `ActiveEmergencyStop`(MANUAL/REMOTE/NONE) + `SafetyState` 신설, `Vda5050State.safety_state: Option<..>`(**D12** — 우리는 수신자다) |
| **ⓐ 매퍼** | `fault_from_vda5050(errors, safety)` — **E-Stop 이 FATAL 을 이긴다**(D13) · `estop_release_from_vda5050` · 나가는 쪽 `safety_state_to_vda5050`(같은 문으로 나간다) |
| **ⓐ 포트** | `EmergencyStopRelease{Manual,Remote}` + `RobotStateUpdated.estop_release`/`field_violation`(둘 다 `serde(default)`) |
| **ⓑ 서열** | `RobotStatus` **5→9값**(`Manual`·`Maintenance`·`SemiAutomatic`·**`Unknown`**) · `roster_status` 가 **축을 직접 읽는다** — 선언 순서가 곧 서열 |
| **ⓒ 와이어** | `RobotLive` +4칸(`run_state`·`paused`·`fault`·`estop_release`) **전부 `Option`** → 생성 타입이 `?: T \| null` 이라 **옛 세그먼트가 타입 정직하게 재생된다** · openapi + `generatedFleet.ts` 재생성 |
| **ⓓ 은퇴** | `roster_status` 가 `HealthGrade` 를 **더는 안 읽는다** · 통신 축은 `RobotSnapshot.reported` 로 이름을 되찾았다(D17) · **`can_accept_work()` 삭제**(호출자 0) |
| **화면 최소** | 로케일 **ko/en/zh** 4라벨 · `STATUS_TONE` **두 벌 → 한 벌**(`robotStatus.ts`) · `LayoutCanvas` 색표 |
| **계약 조각** | `is_available()` 문서에 **「이 판정은 아직 짐을 보지 않는다」**(§15-7·15-8, Master #150) |

**붙은 테스트 (전부 신설)** — ⓐ `a_real_emergency_stop_reaches_the_ledger`(2 해제 주체) ·
`no_emergency_stop_is_no_fault`(음성) · `a_silent_vehicle_reports_no_emergency_stop`(D12) ·
`an_emergency_stop_outranks_a_fatal_error`(D13) · `a_field_violation_is_carried_but_is_not_a_fault` ·
`safety_state_round_trips` · `an_emergency_stop_without_a_release_authority_asks_for_a_person` ·
**`emergency_stop_survives_the_json_hop`**(probe-tests — **결함이 숨어 있던 바로 그 홉**) ·
ⓑ `each_operating_mode_gets_its_own_roster_word`(4값) · `an_automatic_robot_still_reads_ready`(양성) ·
`the_mode_outranks_a_fault` · `not_communicating_outranks_the_mode` · §4-C `fault_status_means_exactly_a_fault` ·
ⓒ `the_split_axes_ride_the_frame` · `the_release_authority_reaches_the_wire` ·
ⓓ `reporting_is_its_own_fact` + serde/부재 파싱 2건.

### ⚠ 실행이 잡은 것 — `serve` 피처가 #148 이후로 컴파일되지 않았다

`serve.rs:669` 가 **`RobotRunState::Avoiding`** 을 쓰고 있었다. ① 이 그 값을 지웠는데
**`serve` 는 기본 피처가 아니라서** `cargo test --workspace` 도 `cargo clippy --workspace` 도
그 파일을 **한 번도 안 봤다** — #148 의 *"2222 통과"* 는 참이지만 **gRPC·WS 표면 전체가
그 숫자 밖**이었다.

`ci.yml:125·137` 이 정확히 이 피처를 따로 돌리게 되어 있다. **CI 가 8월 5일부터 죽어
있어서 못 잡았다** — 계정 소진으로 잡이 시작조차 안 된다.

〔재발 방지〕 이 리포의 검증 명령은 **두 줄이다**:

```
cargo test --workspace
cargo test -p probe-fleet-server --features serve   # + order-sim · agent
```

⚠ **9/1 리셋 후 최우선 목록에 이 항목이 들어간다** — 기본 빌드 밖에 있는 피처가
**셋**(fleet · order-sim · agent)이고, 지금은 로컬에서 손으로 챙기는 수밖에 없다.

### 잠정으로 남긴 것 (④ 가 걷는다)

- **모드 4종의 색·색조** — Master D2 는 *"화면은 **색**으로 말한다"* 이고 그 규칙은 시안이
  정한다. 지금 값은 **컴파일과 무사고**를 위한 최소값이며 `robotStatus.ts` 와
  `LayoutCanvas.statusColor` **두 곳이 같이 바뀐다**(주석에 상호 참조).
- **`RobotLive.health`** — 판정에서 은퇴했으나 한 릴리즈 더 탄다(옛 세그먼트).
- **`fieldViolation`** — 스냅샷까지만(D15).

---

## 17. 실행 기록 — 슬라이스 ④ 화면 (#150 후반)

**전부 그린** — Rust 기본 **2239** + `serve` **207** · clippy(양쪽) 0 · fmt 0 · `tsc -b` 0 ·
eslint 0 error · vitest **206**(신설 8) · **브라우저 실측 완료**.

### 17-1. ⚠ 시안이 ③ 의 설계 결함을 드러냈다 — 로스터를 되돌렸다

**③ 은 `RobotStatus` 에 모드를 접어 넣었다**(5→9값, 모드가 활동을 덮는다). 시안 회신을
받아 대 보니 **시안은 두 축을 함께 세운다** — `R-022 [수동] · 이동중` 처럼 **칩(활동) +
태그(모드)** 다. 회신 원문: *"서열(모드 > 이상 > 활동)은 **자리**가 진다 — 띠(행 전체) →
태그(ID 옆) → 칩(활동) 순으로 무게가 준다."*

**시안 쪽이 맞다.** 접으면 **수동인데 작업을 든 로봇의 활동이 사라진다** — 그것은 Master 가
#142 에 직접 짚은 상태(*"작업을 가진 상태의 수동"*)이고, 이 Task 가 계약에서 되찾은 바로 그
사실이다. 화면에서 다시 잃으면 축을 나눈 의미가 없다.

**되돌린 것** — `RobotStatus` 는 **5값**(Ready · Working · Charging · Fault · Offline)으로,
`roster_status` 는 *통신없음 → 이상 → 활동* 으로. **모드는 `RobotLive.mode` 로 이미 따로
가고 있었으므로** 서버가 잃는 것은 없다. D2(모드가 최상위)는 **자리**로 지켜진다.

〔딸려 나온 것〕 ③ 이 §4-C 불변식(`status == Fault` ⟺ `fault`)을 **깨 놨었다** — 수동 로봇의
이상이 `Manual` 로 나가 버렸다. 되돌리면서 불변식도 복구됐고 테스트가 그것을 지킨다.

### 17-2. 그린 것

| | 무엇 |
|---|---|
| **띠** | 행 왼쪽 3px `inset box-shadow`(배경이 아닌 이유 = 선택 하이라이트가 배경을 쓴다) |
| **태그** | **ID 바로 옆** — 모드는 *"무엇을 하나"* 가 아니라 *"누구 손에 있나"* 라 정체 쪽 사실 |
| **색** | 수동 `#8E24AA` · 정비 `#546E7A`(dark `#78909C`) · **자동은 무표식** · 알 수 없음은 색 없이 **점선** |
| **팝업** | 상태 칩 **왼쪽**에 같은 태그 + **비상정지 해제 주체 줄**(걸렸을 때만) |
| **둘째 줄** | 옛 `mode` 문자열 자리 → **실행 상태 + 보류**(`이동중 · 보류`) |
| **CSV** | 모드 옆에 실행 상태 · 보류 · 이상 세 칸 |
| **로케일** | ko/en/zh — `mode.*` 3 · `runState.*` 5 · `estop.*` 2 · `popup.estop` · `export.*` 3 |
| **`health` 칸 제거** | 소비자 0 이었다. 배터리는 `battery` 로 그대로 간다 |

### 17-3. 되감기 옛 세그먼트 가드 — 값이 아니라 **다른 축의 존재**로 가른다

`mode` 는 **뜻이 한 번 바뀐 칸**이다(분리 전에는 활동·이상이 섞인 8값). 24시간 보존 창의
세그먼트를 재생하면 그 값이 그대로 온다 — 태그에 실으면 화면이 *「이동중」을 운영 모드라고*
말한다.

**판별자는 `runState` 의 존재다**(`modeIsTrustworthy`). 그래서 클라 모델이 세 축을
`undefined` 로 **눕히지 않는다** — `null` 로 바꾸면 *"값이 없다"* 와 *"이 프레임은 옛것이다"*
가 같아진다.

### 17-4. 색은 취향이 아니었다 — `docs/hmi/` 신설 (Master #150 지시)

③ 의 잠정값은 수동·정비에 **`warning`(황색)** 을 줬는데, **IEC 60073 · IEC 60204-1 에서
황색은 「이상(abnormal)」이다.** 정비는 이상이 아니라는 것이 ISO 3691-4 의 문장이므로,
그 색은 **§4 ⓑ 가 계약에서 고친 오독을 화면에서 재발**시키는 값이었다.

시안이 고른 **보라·청회색은 규격이 예약한 의미를 비켜 간 축**이라 옳다. 「자동은 무표식」도
IEC 60073 의 원칙과 맞는다(표시는 주의를 끄는 것이고 정상은 표시하지 않는다).
전문 = **[docs/hmi/indicator_colour_requirements.md](../../../docs/hmi/indicator_colour_requirements.md)**.

### 17-5. 브라우저 실측 — 시뮬이 못 만드는 값을 잠깐 만들어 봤다

⚠ **`probe-fleet-interface-vda5050` 은 `core/probe-tests` 만 쓴다** — 어느 서버도 안 문다.
즉 **지금 도는 시스템에서 모드는 늘 `Automatic`** 이고 태그가 뜰 경로가 없다(첫 실어댑터 =
이월 B2).

그래서 스텁이 비자동 모드를 보고하도록 **한 번 손보고 → 확인 → 되돌렸다**(diff 0 확인):

| 확인한 것 | 결과 |
|---|---|
| 자동 로봇 | 태그·띠 **없음** · 둘째 줄 「이동중」 · 칩 「작업중」 ✅ |
| 수동(SIM-01) | **보라 태그 + 보라 띠** · 칩은 **「준비」 그대로** ✅ |
| 정비(SIM-02) | **청회색 태그 + 청회색 띠** · 칩 「준비」 ✅ |
| 통계 행 | **준비 2** — 모드가 상태 칸을 덮지 않는다 ✅ |
| 가동률 | **0%** — 비자동 로봇에 작업이 안 간다(② 의 실증) ✅ |
| 콘솔 에러 | 0 |

〔실측 환경〕 docker compose(postgres·redis·influx) + `solution-serve-test` +
`fleet-serve` + vite, 라이브 솔루션은 **E2E seed 프로젝트**로 세웠다(`--project=seed`).
⚠ **관제 WS 는 라이브 솔루션이 있어야 붙는다**(의도된 게이트, `FleetView` #112) — 없으면
「끊김 · 수신된 로봇이 없습니다」이고, 이것이 화면이 안 뜨는 것처럼 보이는 첫 함정이다.
