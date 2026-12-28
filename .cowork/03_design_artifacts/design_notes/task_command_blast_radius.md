# 작업 명령 도메인 — 폭발반경 맵 (Blast-Radius & Alignment Map)

> **근거 노트(번호 없는 문서)** — 현재 결정의 정본 = ADR-021. 이 문서는 그 결정에 이른 논의 기록이며, 정본과 다르면 정본이 맞다.

> **역할:** Log / 정합 감사 산출물. 작업 명령 도메인 모델을 확정하기 전, **이미 구현된 것 ↔ 새 모델**의 영향 범위를 측정한 결과.
> **목적:** "진행 중인 프로젝트에 도메인 재정의가 잘 반영될지"를 감이 아니라 **목록**으로 답한다. 정합 백로그의 원천.
> **방식:** 병렬 Explore 3전선(Fleet 명령 · Capability/VDA5050 · Solution/Client) 읽기 전용 스캔. 2026-07-08 (#083).
> **연관:** `task_command_use_cases.md`(회귀 체크리스트) · `design_decisions_task_command.md`(확정 결정) · ADR-002 · ADR-020.

---

## 헤드라인

> **재작업(rewrite)은 거의 없다.** 새 도메인의 L0/L1/L4는 이미 구조 또는 씨앗(seam)으로 존재하고, 진짜 신규(ⓓ)는 **L2(다중로봇 조율)·L3(작업정의/워크플로우)** 에 집중 — 둘 다 아직 코드가 없고 근시일 로드맵에도 없는 빈 공간이다. 즉 모델은 **있는 것을 형식화하고, 비어 있는 곳을 채운다.**

놀라운 정합(이미 존재):
- **ADR-002 `Capabilities`(entries+parameters)** 가 정확히 우리 L0 능력 모델 형태 — `ports/probe-fleet-interface/src/types.rs:71`.
- **Task DAG(`depends_on` 의존 그래프)** = 우리 "스텝 그래프(C5)" 척추가 이미 존재 — `servers/fleet/src/task.rs:263`.
- **payloads(타입) + payload_instances(런타임, 계보 필드)** 둘 다 구현됨 — `servers/solution` migrations 0007/0008.
- **work_instruction_packs + instruction_steps 스키마** 이미 존재(미배선) — migrations 0009/0010.
- **VDA5050 크레이트가 이미 "3.0" 스탬프** — `plugins/adapters/interfaces/probe-fleet-interface-vda5050`.
- **크로스맵 씨앗**: `Reservation`(elevator/charger/dock/passage) `core/probe-world/src/layer.rs:82`, `ELEVATOR` const, `Pose.z`/`map_id` — 존재하나 휴면.

---

## 4분류 맵 (ⓐ그대로 호환 / ⓑ리네임 / ⓒ확장 심 / ⓓ신규)

### ⓐ 그대로 호환 — 새 모델과 이미 정합
| 항목 | 위치 | 비고 |
|------|------|------|
| Capabilities(entries HashSet + parameters HashMap) | `probe-fleet-interface/types.rs:71`, consts `:41-62`(10종) | ADR-002 그대로 = L0 능력층 |
| Capability 부분집합 매칭 | `probe-orchestration/scheduler.rs:32` `can_perform` | 이산 술어 매칭 ✅ |
| Task DAG(의존 그래프) + 상태머신 | `servers/fleet/task.rs:263`, `mission.rs`, `order.rs` | 스텝 그래프(C5) 척추 |
| Task.required_capabilities | `task.rs:71` | 스텝↔능력 링크 이미 존재 |
| payloads(타입)+payload_instances(계보) | solution 0007/0008 + entities | UC-I 대부분 구현됨 |
| VDA5050 3.0 Order/Node/Edge/Action 타입 | vda5050 `types.rs`, `probe/v3` | L0 경계 구조 존재 |
| 충전 상태머신(TASK-104) | `fleet_core.rs:191` `ChargeStage` | 조율 서브머신 선례 |
| Client apiClient/buildPageQuery/CrudTable/RBAC/i18n/FleetView | `client/src` | L4 저작 기반 |

### ⓑ 리네임/정합만
| 항목 | 현재 | 조치 |
|------|------|------|
| Order 이름 | fleet `Order`(상위계 수신, 단일 origin→dest) vs VDA5050 `Vda5050Order`(이미 분리됨 ✅) | 우리 "작업오더(JobOrder)"를 fleet `Order`와 정합/확장(별개 아님 판단 필요) |
| 작업지시서 | 스키마 `work_instruction_packs`+`instruction_steps` | 명명 이미 정합(A1) — 배선만(ⓒ) |

### ⓒ 확장 심 — 구조는 있고 로직/배선만 추가
| 항목 | 현재 상태 | 필요 작업 |
|------|-----------|-----------|
| Capacity/속성 매칭(B3) | `Capabilities.parameters` 저장되나 매칭에서 **안 읽음**(`can_perform`은 `.has()`만) | 정량 제약 매칭 로직 추가 |
| factsheet→능력 수집(B1) | factsheet 타입 **부재**, 능력은 코드서 수기 선언 | factsheet 메시지 + 정규화 수집 경로 |
| 스텝 모델 확장(C5/D4) | Task DAG=의존만, 분기·동기·보상 없음 | 그래프에 제어흐름/동기 프리미티브 |
| Order→Mission 분해 | "Order Adapter 책임, 미모델링"(`order.rs:101` 주석) | 분해 계층 구현 |
| 크로스맵/자원(D1) | `Reservation`·`Pose.z`·`map_id` 휴면 | 디스패치/라우팅에 결선 |
| work_instruction Pack | 스키마만, entity/handler/route/client 부재 | TASK-137로 배선 |
| payload_instance 자동 갱신 | 테이블+CRUD 존재, 이벤트 갱신 없음(수동만) | task-completion 이벤트 프로듀서 |
| VDA5050 3.0 실제 기능 | "3.0" 스탬프뿐 — zones/factsheet/supportedZones/loads/path-sharing 전부 **미구현**, battery는 2.x 최소형 | 3.0 실기능 채우기(⚠️ 아래 리스크) |

### ⓓ 신규 — 빈 공간(L2/L3 집중)
| 항목 | 해당 UC | 층 |
|------|---------|-----|
| 다중로봇 조율/결합/합성로봇(composite) | D2·D3·D5 | L2 |
| 임무 간 동기(핸드오프·랑데부) | D3·D4 | L2 |
| 작업정의(Job 템플릿, 재사용) | B4·C3 | L3 |
| 워크플로우/분기 엔진(DAG 넘어) | E그룹 | L3 |
| 수동 주문 저작 UI + `useCrudResource` + 기준정보 뷰 | H1·058A | L4 |
| 에너지 인지 임무 계획(충전 삽입) | F5 | 가로지름 |

---

## L0~L4 커버리지 요약

| 층 | ⓐ 호환 | ⓒ 확장 심 | ⓓ 신규 |
|----|--------|-----------|---------|
| **L0 VDA5050 경계** | Order/Node/Edge/Action 타입·Capabilities | factsheet·3.0 실기능·action 레지스트리 | — |
| **L1 Mission** | Mission·TaskDag·Task·상태머신·매칭·충전 | capacity 매칭·스텝 확장 | — |
| **L2 조율** | (충전 서브머신 선례) | 크로스맵/Reservation 결선 | **다중로봇 결합·composite·동기** |
| **L3 작업정의/워크플로우** | work_instruction 스키마 | Order→Mission 분해·Pack 배선 | **템플릿·워크플로우 엔진** |
| **L4 원천/클라이언트** | apiClient·CrudTable·RBAC·i18n·FleetView | CrudTable 배선 | **수동 저작·useCrudResource·기준정보 뷰** |

---

## ⚠️ 정합 리스크 1건 (정직한 플래그)

**VDA5050 크레이트는 "3.0" 라벨만 있고 3.0 실기능이 없다.** 버전 스탬프 `3.0.0`·토픽 `probe/v3`이지만: factsheet 부재, 5개 중 4개 메시지만, zones/supportedZones/path-sharing/loads 전부 미구현, battery는 2.x 최소형(`{soc, charging}`). → 우리 설계(factsheet=능력 원천, supportedZones, 에너지)를 뒷받침하려면 **크레이트에 3.0 실기능을 채우는 작업**이 필요. 정합 백로그 최상위.

---

## 정합 백로그 (후속 Task 후보 — 강제 재작업 아님, 추적용)

| # | 항목 | 유형 | 우선 |
|---|------|------|------|
| AB-1 | VDA5050 크레이트 3.0 실기능(factsheet·zones·supportedZones·loads·battery-rich) | ⓒ | High(설계 근거) |
| AB-2 | Capacity/속성 매칭 로직(`parameters` 소비) | ⓒ | Med |
| AB-3 | 크로스맵/Reservation 디스패치 결선(D1) | ⓒ | Med(모델 후) |
| AB-4 | work_instruction Pack entity/handler/route/client(TASK-137 흡수) | ⓒ | Med |
| AB-5 | payload_instance task-completion 이벤트 갱신 | ⓒ | Low |
| AB-6 | 스텝 모델 그래프 확장(분기·동기) | ⓒ/ⓓ | 모델 후 |
| AB-7 | JobOrder ↔ fleet `Order` 정합(확장 vs 별개) 결정 | ⓑ | 모델 시 |

> ✅ **등재 완료 (#083):** `task_registry.md`에 정식 Task로 등록. AB-1→TASK-142 · AB-2→TASK-143 · AB-3→TASK-144 · AB-5→TASK-145 · AB-6→TASK-146. **AB-4 → 기존 TASK-137 흡수**(중복 회피). AB-7은 이미 해소(기존 3-tier 채택)라 Task 없음.
