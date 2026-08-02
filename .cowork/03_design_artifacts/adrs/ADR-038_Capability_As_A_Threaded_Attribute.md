# ADR-038 — 능력은 상수가 아니라 관통하는 속성이다

## ADR ID
`ADR-038`

## 제목
능력 어휘는 **한 카탈로그**에 살고(벤더 확장은 `x-` 로 표시), **설비도 로봇과 같은 모양으로** 선언하며, 기준정보의 선언은 **`InitFleet` 을 통해 배정에 도달**한다.

## 상태
Accepted

## 날짜
2026-08-02

---

## ADR 필요성 판단

- [x] **계약**: 어휘가 master data · Fleet 배정 · 어댑터 보고 **세 곳**에 동시에 서고, `InitFleet` 은 semver 안정 표면이다.
- [x] **제약**: 능력을 요구하는 미션 플래너(ADR-037)는 선언이 배정에 도달하지 않으면 성립하지 않는다.
- [x] **번복 방지**: 고정 어휘 / 자유 문자열, 설비 축 신설 / `properties` 편입, 소비 경로 3안 — 전부 동작한다.
- [x] **경계**: Solution → Fleet 방향이 처음으로 실경로를 얻는다.

---

## Context (맥락)

**① Master 지시 (#126).**
> *"로봇이든 설비든 capability 가 완전히 정의되어 있지 않다고 가정하고, 없으면 추가하면서 만들어야 해. (…) 로봇이나 설비라는 코어 도메인은 갖춰져 있고 capability 가 늘어나는 건 속성이 늘어나는 거니까, 처음부터 끝까지 관통하는 뼈대만 갖추어져 있다면 속성을 늘리면서 작업하는 방향으로."*
> *"로봇은 운반물 감지 신호를 보낼 수 있는가? 설비는? 없다면 추가하고, UI에도, DTO나 JSON에도, 데이터베이스에도 추가하고, 전체를 관통하게 만들고 mission planner 를 짜야지."*

**② 실사 — 끊긴 곳이 둘이었다.**

| 축 | DB | DTO | UI | 어휘 | Fleet 소비 |
|---|---|---|---|---|---|
| 로봇 능력 | ✅ `robot_models.capabilities` · `robot_instances.capabilities_override` | ✅ | ✅ | ❌ 자유 문자열 | ❌ **없음** |
| 설비 능력 | ❌ | ❌ | ❌ | ❌ | ❌ |

Fleet 이 배정에 쓰는 `Capabilities` 는 **전부 러너·테스트 하드코딩**이었다. 그리고 검증을 붙이자마자 **이미 갈라져 있었음이 드러났다** — 픽스처는 `NAVIGATION`, Fleet 상수는 `navigation`. 아무도 소비하지 않아 아무도 몰랐다.

**③ 계약은 이미 이 일을 예상하고 적혀 있었다.**
`InitFleetRequest.RobotConfig { robot_id, serial_number, manufacturer, capabilities, capability_params }` — 누군가 정확히 이 경로를 적어 두고 구현을 미뤄 뒀다. 설계할 것이 아니라 **이어갈지 판단할 것**이었다(KB 함정 #32, 패턴 #9).

---

## Decision Drivers (결정 요인)

- 같은 어휘가 세 곳에 살면 **철자로만 만난다**(B23 JWT 3중복과 같은 클래스).
- 오타와 벤더 확장은 **표식 없이는 구분할 수 없다** — 검증이 둘 다 받거나 둘 다 막게 된다.
- 판정 단위가 (로봇 × 설비) 쌍이면(ADR-035) 두 쪽이 **비교 가능한 모양**이어야 한다.
- 능력이 배정에 도달하지 않으면 `NoCapableRobot`(ADR-034)은 **판정할 것이 없다**.

---

## Decision (결정)

**① 카탈로그 하나.** `ports/probe-fleet-interface::capability` — `Capabilities` 타입이 사는 곳. Solution 이 그 포트를 의존해 **같은 목록으로 검증**한다. `ports → core` 의존은 이 리포에 선례가 없어(ADR-016) 만들지 않았다.

**② 벤더 확장은 `x-` 접두사.** 표식이 있어야 `navigatoin`(오타)은 막히고 `x-acme-tilt-tray`(의도)는 통과한다.

**③ 카탈로그는 적용 대상을 말한다** — `Subject::{Robot, Equipment}`. 컨베이어가 `navigation` 을 선언하는 것은 배정이 쓸 수 없는 사실이므로 막는다.

**④ 설비도 로봇과 같은 모양.** `equipments.capabilities JSONB NOT NULL DEFAULT '[]'`(0027). `properties` 안에 넣지 않은 이유 = 자유 JSON 안이면 검증·조회·UI 가 전부 특수 취급이 되고 두 쪽 모양이 갈라진다.

**⑤ 신규 능력 2종** — `load_handling`(ADR-037 의 pick/drop) · `payload_presence_detection`(**로봇·설비 양쪽**, ADR-035 증거 사다리가 묻는 그 질문).

**⑥ `InitFleet` 이 선언을 배정에 나른다.** `RobotConfig.capabilities` → `RobotDeclaration` → `FleetRuntime.declared_capabilities`(serial 키) → `RobotActorHandle.capabilities` → `RobotInput` → 스케줄러. **선언이 어댑터 보고를 이긴다** — 커미셔닝된 사실이 권위이고, 팩트시트를 덜 보고하는 차량이 조용히 배정 범위를 좁히면 안 된다.

**⑦ 커미셔닝과 접속은 순서가 없다.** 선언은 등록 전에 와도 기억되고, 등록 후에 와도 소급 적용된다. 조인 키는 `serial_number`(B3).

---

## Consequences (결과)

### 긍정

- 운영자가 기준정보에 적은 것이 **처음으로 배정에 도달**한다.
- 오타가 **쓰는 순간** 막힌다(422) — 지금까지는 아무 데서도 실패하지 않고 `NoCapableRobot` 으로만 나타났다.
- 설비가 *"나는 운반물을 감지한다"* 를 말할 수 있게 되어 ADR-035 의 (로봇 × 설비) 판정이 표현 가능해진다.
- `InitFleet` 이 `unimplemented` 를 벗는다 — 복수 라이브·작업양식 id 참조가 같은 문 뒤에 있다(B12).

### 부정 / 비용

- **기존 데이터가 카탈로그 밖일 수 있다.** 대문자 표기가 실제로 있었고 픽스처를 고쳤다. 운영 DB 가 있다면 갱신 시 422 를 만난다 — 마이그레이션이 아니라 **데이터 정리** 대상이다.
- Solution 이 `probe-fleet-interface` 를 의존한다(서버 → 포트). 어휘와 타입을 갈라 두는 것보다 낫다는 판단이지만, 이름상 어색함은 남는다.
- 선언이 어댑터 보고를 이기므로, **잘못 커미셔닝된 로봇은 못 하는 일을 받는다.** 실드라이버 도입 시 팩트시트 대조가 필요해진다(후속).

### 범위 밖 (후속)

- **Solution 쪽 호출자** — 누가 언제 `InitFleet` 을 부르는가(솔루션 승격 시점 · gRPC 클라이언트 신설). 지금은 Fleet 이 받을 준비만 됐다.
- **설비 능력 UI** — 계약은 섰고 화면은 미착수.
- `capability_params` — 계약에 있고 아직 소비하지 않는다(그 자리에 남겨 두고 필요할 때 판단).
- 실드라이버 팩트시트 ↔ 선언 대조(B2).

---

## 관련 문서

- ADR-037 — 가변 길이 작업 시퀀스(`load_handling` 을 요구하는 쪽)
- ADR-035 — 운반물 소재 판정(감지 능력을 요구하는 쪽)
- ADR-034 — `NoCapableRobot` 거부 사유
- ADR-016 — 크레이트 의존 방향 룰북
- 이월 **B12**(Solution↔Fleet 라이프사이클) · **B23**(같은 계약이 세 곳에 복제되는 클래스)
