# ADR-060 — 작업 스텝 target 은 구조화 바인딩이다 (문자열 → Node/Port)

## ADR ID
`ADR-060`

## 제목
작업양식 스텝의 target 과 그 자리(placeholder)를 불투명 문자열에서 **타입드 구조화
바인딩**으로 옮긴다: `TaskBinding = Node{node_id} | Port{equipment_id, port}`. 자리(오더가
채우는 칸)는 이 바인딩의 어느 칸을 채우는지로 **종류(노드/포트)를 데이터로** 가진다.
tracer 범위 = Node·Port 두 변형뿐 — payload·zone·다중로봇 슬롯은 실 소비자가 올 때 얹는다.

## 상태
**#253 개정 → [ADR-085](ADR-085_Equipment_Protocol_Execution.md) D5** — `TaskBinding::Port` 를 관제 `OrderStep` · 디스패치까지 들인다(관제 입구에서 포트 id 를 한 번 푼다) · Solution 작업양식 스키마 · 편집기(S3 · S4)는 그 밖. **#260 정정** — 푸는 때 = 디스패치(그때의 월드) · `TaskBinding` 정본 = `probe-world` · 설비 없는 포트는 `equipment_id` 없음(포트 소유 D2).

**Accepted (#179)** — Master 결정("동의 그 방향으로"). 구조화 방향 = Accepted. 포트 **소유
개념의 폭**(설비 / 더 넓은 상호작용 대상)과 **필수 여부**는 Slice 2 에서 확정하는 하위 결정.

**Slice 2 확정 (#182 · #183)** — 미뤄 둔 두 하위 결정이 정해졌다. 2026-11-15(#438)에 근거 노트에서
이 문서로 옮겨 적었다.

- **소유의 폭 = 설비 한정.** `Port.equip_id: Option<String>` 은 같은 오버레이의 설비 **배치** id 를
  가리킨다([ADR-062](ADR-062_Equipment_Is_Type_Instance_Placement.md) 결정 3). 랙 · 컨베이어는 설비 타입으로 등재한다.
- **필수 여부 = 선택 + 검증.** `None` 은 물리만 있는 포트다. 서버는 매달린 소유(없는 배치 id)만
  거부한다. 「직접통신을 켠 설비의 포트는 소속 필수」 검증은 직접통신 구현 쪽의 몫이다.

근거 = [design_decisions_port_ownership.md](../design_notes/design_decisions_port_ownership.md).

## 날짜
2026-08-30

## 맥락

스텝 target 은 지금 문자열이고 자리는 그 안 `{name}` 토큰이다(#178 tracer). 문자열은 "노드로
가서 대기"와 "3번 설비 2번 포트에서 받기"를 한 덩어리로 뭉개, **종류를 소비자마다 다시
추론**하게 만든다 — 콘솔은 피커 종류를, Fleet 은 포트 여부를, 실행은 어느 단/셀인지를 각자
짐작한다. "자리의 타입을 어디에 담나"에서 계속 막힌 것이 그 증거다: 담을 곳이 없던 게 아니라
**문자열이 종류를 묻어버려** 담을 데가 없었다. Master 의 10×5 격자 예(설비 A·셀 (3,2))와 합성
target `{dock}-in` 함정이 이를 못 박는다.

물리 해석은 이미 서 있다: Fleet `PortMap`([order_manager.rs](../../../servers/fleet/src/order_manager.rs))이
"포트 id → 접점 노드"로 풀고, 같은 노드 연속 포트는 드라이브 1회로 합친다. 그래서 구조화의
파급은 **로봇이 어떻게 가느냐(물리)가 아니라 target 을 어떻게 표현·저작·검증하느냐**에 몰린다.

작업 명령 도메인 설계([task_command_domain_model.md](../design_notes/task_command_domain_model.md) §E1)가 이미
이 방향을 적어 뒀다: `TaskBinding{node?,zone?,equipment_id?,payload?,slot?}`·`JobTemplate.ParamSlot`.
이 ADR 은 그중 **실 소비자가 있는 최소분(Node·Port)** 을 정본으로 착수한다.

> **판단 원칙(재확인)**: "이미 오버레이가 포트를 평평한 컬렉션으로 둔다" 같은 **현재 구조는
> 결정의 근거가 아니다** — 근거는 도메인 진실이고, 현재 구조는 "바꾸는 비용" 항목일 뿐이다
> (Master #179 교정).

## 결정

1. **스텝 target = `TaskBinding`**(tracer 두 변형): `Node{node_id}`(이동·대기) · `Port{equipment_id,
   port}`(설비 상호작용). payload·zone·다중로봇은 범위 밖(소비자 도래 시).
2. **자리(placeholder) = ParamSlot** = 이 바인딩의 어느 칸을 오더가 채우는가. 자리는 종류
   (Node/Port)를 데이터로 가진다 → 콘솔이 종류별 피커를 세운다(추론 제거).
3. **기준정보 층**: 포트는 **소유**(상호작용 대상 = 설비)와 **방향**(`In`/`Out`/`Both`)을 갖는다 —
   Port 바인딩이 가리킬 대상을 채워 준다. (소유의 폭·필수 여부 = Slice 2 하위 결정.)
4. **#178 문자열은 다리**: 리터럴 target → `Node`, `{자리}` → 타입드 슬롯으로 흡수. 지금 도는
   것을 깨지 않고 이관한다.
5. **범위 규율**: 소비자 없는 필드를 미리 만들지 않는다(memory `standards-from-building-not-declaring`
   · `abstraction-needs-a-second-consumer`).

## 결과

- **완결 슬라이스 순서**(기준정보 → 바깥): **Slice 1** 포트 방향(In/Out/Both) · **Slice 2** 포트
  소유(설비) · **Slice 3** target = 바인딩(작업양식 편집기·검증·expand) · **Slice 4** 오더 폼
  종류별 피커 + Fleet 펼치기. 각 슬라이스는 한 번에 닫는 완결 단위다.
- 파급은 표현·저작·검증·expand 에 몰리고 물리 해석(PortMap)은 그대로다.
- 오버레이는 불투명 JSON 문서라, 포트 방향·소유 저작(Slice 1·2)은 **Fleet·openapi 를 안
  건드리고 저작 층에 갇혀** 완결된다.
- 위험: 문자열 tracer 와 구조화가 한동안 공존한다 — 다리(4)로 관리하고 Slice 3 에서 정본화.
- 배치: **TASK-146**(스텝 모델 상세화·바인딩 스키마) 아래.
