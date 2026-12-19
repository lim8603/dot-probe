# B104 — 로봇 ↔ 운반물 참조 설계안 (#261)

> 이월 B104 · B103 흡수. Master 답(#260 ⑪): 자리 = **모델** · 대상 = **운반물 종류 목록** · 사실 = **슬롯** · `load_handling` 과 함께 · 비는 경우 = **작업양식 주문**(작업양식이 운반물 종류를 선언). Master #261: 운반물 기준정보(무게 · 크기 · 유형 등)도 관제로 보낸다 · 권고(선언한 종류만 · 무게 판정)대로. ADR = [ADR-086](../adrs/ADR-086_Robot_Slots_Name_The_Payloads_They_Take.md)(**Accepted #261** · Master 「승인」) · 구현 = [TASK-201](../../04_implementation/tasks/TASK-201.md).

## 1. 지금 있는 것 (조사 #261 · 분석 에이전트 + 메인 확인)

| 축 | 있는 것 | 비는 것 |
| --- | --- | --- |
| 로봇 모델 | `payload_slots`(`CellArray` · ADR-066) · `max_payload_kg`(합계) · `robot_kind` · 능력 `load_handling` · `multi_load` | 슬롯이 무엇을 받는지 |
| `Cell` | 로봇 슬롯과 설비 타입 포트가 **같은 타입**(id · 행 · 열 · 단 · 라벨 · 켬 · 방향 · 오프셋) | 운반물 칸 |
| 운반물 종류 | `payloads`(무게 · 부피 · 치수 · `handling` 닫힌 어휘 ADR-074 · 라벨 규칙 · 최대 노출 시간) · **전역**(조직 칸 없음) · 솔루션 선언 = `solutions.payload_ids` | `name` UNIQUE 없음(개발 · 시험 DB 에 겹침 0) |
| 주문 → 관제 | 운반 주문 `payload_type` = **이름 문자열** · 관제는 미션 이름 · 최대 노출 시간에만 씀 | 할당 · 검증에 안 씀 |
| Solution → 관제 (운반물) | `InitFleet.payloads = 9` · `SyncFleet` `PayloadDeadlineSet` = **이름 + 최대 노출 시간**, 그 값이 있는 종류만(전역 · 선언 무관) | 무게 · 치수 · 유형 · 시간 없는 종류 · **기한 목록은 TASK-262 S1(#570)에서 걷음 — 노출 시간은 카탈로그로** |
| Solution → 관제 (로봇) | `RobotConfig` = 능력 문자열 · `capability_params`(늘 빈 맵) · 외곽 폭 · 깊이 | 슬롯 · 하중 · 받는 종류 |
| 관제 할당 | Pick/Drop → `load_handling`(태스크 단위) · `mission_pio`(미션 단위 덧붙임 선례 · ADR-085) | 운반 주문의 첫 이동이 `load_handling` 을 안 봄(B103) |
| 작업양식 | 스켈레톤 = 단계(`Primitive{action,target}` · `PackRef`) | 운반물 칸(시안에만 `payload` 자리 종류) |
| 승격 게이트 | `payload_handling_covered` = 로스터 **전체** 기준 | 종류별 판정 |
| 정량 채널 | ADR-002 Amendment(#083): 매칭 = 능력 부분집합 ∧ 정량 제약 | 정량 제약 미사용 |

## 2. 구조 그림

```mermaid
flowchart LR
  subgraph Solution[Solution 기준정보]
    PT[운반물 종류<br/>name 전역 유일 · 무게 · 치수 · handling · 최대 노출 시간]
    SD[솔루션 선언<br/>payload_ids]
    RM[로봇 모델<br/>max_payload_kg]
    SL[슬롯 Cell<br/>payload_ids · 비면 제한 없음]
    JT[작업양식<br/>payload_id 선택]
    RM -->|payload_slots| SL
    SL -.->|uuid| PT
    JT -.->|uuid| PT
    SD -.->|uuid| PT
  end
  subgraph Wire[InitFleet / SyncFleet]
    PC[PayloadConfig 목록<br/>선언한 종류 전체 기록]
    RC[RobotConfig<br/>max_payload_kg · 슬롯별 받는 종류 이름]
  end
  subgraph Fleet[관제]
    OR[주문 payload_type 이름]
    IN[접수 판정<br/>UnknownPayloadType · NoCapableRobot]
    AL[할당 판정 · 미션 단위<br/>load_handling ∧ 받는 종류 ∧ 무게 ≤ 최대 하중]
  end
  SD --> PC
  SL --> RC
  RM --> RC
  PC --> IN
  RC --> IN
  OR --> IN --> AL
  PC --> AL
  RC --> AL
  JT -->|작업양식 주문에 payload_type| OR
```

## 3. 결정점 (Master #261 「권고대로」 — 굵게 = 채택)

| # | 묻는 것 | 채택 | 다른 길 · 비용 |
| --- | --- | --- | --- |
| P1 | 슬롯의 「받는 종류」가 비었을 때 | **제한 없음**(지금 동작 · 범용 모델 시드 무변경) · 화면 「모든 운반물」 | 「못 실음」 = 기존 모델 전부 손봐야 운반이 돈다 |
| P2 | 설비 포트에도 둘지(같은 `Cell`) | **로봇 슬롯만** — 타입 포트에 값이 있으면 저장 거절. 포트 ↔ 운반물 판정 소비자가 생길 때 연다 | 함께 열면 타입 → 개체 포트 복사 규칙까지 |
| P3 | 운반물이 관제로 가는 길 | **같은 인계에 새 필드**: `PayloadConfig`(이름 · 무게 · 부피 · 치수 · `handling` · 최대 노출 시간 선택) 목록을 `InitFleet` · `SyncFleet` payloads 범위에. 기존 기한 목록 필드는 의미 그대로 함께 보낸다(옛 관제가 0 을 기한으로 읽는다 · #261 확인) | 기존 필드의 의미를 넓히면 섞인 버전에서 접수 즉시 기한 초과 |
| P4 | 보내는 범위 | **솔루션이 선언한 종류만**(ADR-065 Am.2 「런타임은 선언을 따른다」와 같은 규칙) — 선언 없는 종류의 운반 주문은 접수 거절 `UnknownPayloadType`(새 사유 · `UnknownJobTemplate` 선례) | 전역 전부 = 솔루션 경계가 흐려짐 |
| P5 | 로봇이 관제로 가는 길 | **`RobotConfig` 에 타입 있는 칸**: `max_payload_kg` · 슬롯별 받는 종류 이름(모델 값 · 개체 덮어쓰기 없음). `capability_params` 에 JSON 문자열로 넣는 안은 거둠(숫자 비교 값이 함께 간다) | 문자열 맵 = 타입 · 검증 없음 |
| P6 | 관제의 열쇠 | **운반물 이름**(주문이 이미 싣는다) → **이름 전역 유일**(마이그레이션 · 겹침이 있으면 이관 전 검사로 멈춤) | 주문에 uuid = 상위 계약 변경 |
| P7 | 할당 판정 | 운반 주문의 미션은 묶이기 전 **모든 태스크**에 `load_handling` ∧ 「그 종류를 받는 슬롯」 ∧ **운반물 무게 ≤ 모델 `max_payload_kg`**(값이 없으면 판정 안 함)(`mission_pio` 자리 · **B103 흡수**). 접수도 같은 규칙 — 맞는 로봇이 없으면 `NoCapableRobot`. 치수는 슬롯에 크기가 없어 판정하지 않는다 | 태스크 단위만 = B103 그대로 |
| P8 | 작업양식 | **선택 칸 `payload_id` 하나**(고정) — 작업양식 주문이 그 이름을 `payload_type` 으로 싣고 P4 · P7 판정을 받는다. 주문 때 채우는 자리는 뒤로 | 자리(`{payload}`) = 바인딩 계약부터 |
| P9 | 승격 게이트 | `payload_handling_covered` 를 **선언 운반물마다**: 그 종류를 받고 · 무게를 견디는 슬롯을 가진 모델이 로스터에 있고 `handling` 규칙도 맞음 | 로스터 전체 판정 유지 |

범위 밖: 슬롯별 하중 · 치수 판정 · 「어느 슬롯에 무엇이 실렸나」(적재 현황 · ADR-069 미집행) · 개체 슬롯 덮어쓰기 · VDA5050 factsheet 자동 수집(ADR-002 결정 1).

## 4. 영향 (구현 때 함께 맞출 것)

- **선언 없는 솔루션의 운반 주문이 거절된다**(P4). 개발 DB = `demo-1층-운영` 선언 1 · `dev-protocol-port` 선언 0 → `deploy/seed-protocol-port.ps1` 이 운반물을 선언하게 · 주문 예시의 `payload_type` 을 그 이름으로.
- 주문 문자열이 기준정보 이름과 맞아야 한다 — order-sim 예약(`simulation_jobs.payload_type` 자유 문자열) · 데모 시드 · e2e · 관제 시험의 `payload_type` 값을 대조한다.
- 최대 노출 시간은 이제 선언한 종류에서만 걸린다(지금은 선언 무관 전역).
- 상위 계약: 거절 사유 `UnknownPayloadType` 하나(Rust · proto `RejectionReason`).

## 5. 조각 → [TASK-201](../../04_implementation/tasks/TASK-201.md)

1. Solution: 운반물 이름 유일 마이그레이션 · `Cell.payload_ids` · 모델 검증(있는 운반물 · 타입 포트엔 거절) · OpenAPI.
2. 전달: `PayloadConfig`(선언한 종류) · `RobotConfig` 적재 칸 · `SyncFleet` 범위.
3. 관제: 접수(`UnknownPayloadType` · `NoCapableRobot`) · 미션 단위 할당 판정(종류 · 무게 · `load_handling` = B103) · 시험.
4. 작업양식 `payload_id` · 작업양식 주문의 `payload_type`.
5. 게이트 P9.
6. 영향 정리(§4) · 화면(로봇 모델 슬롯의 종류 고르기 + 「모든 슬롯 같게」 · 작업양식 칸) — 디자인 요청은 계약이 선 뒤.
