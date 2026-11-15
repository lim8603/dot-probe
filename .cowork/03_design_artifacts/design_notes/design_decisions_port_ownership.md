# 설계 노트 — 포트 소유 (ADR-060 Slice 2)

> **근거 노트(번호 없는 문서)** — 현재 결정의 정본 = ADR-060 「Slice 2 확정 (#182 · #183)」 절 · ADR-062 결정 3. 이 문서는 그 결정에 이른 논의 기록이며, 정본과 다르면 정본이 맞다.

> **역할**: Instance (설계 결정 노트) · **상태**: **Slice 2 Done (#183)** — `Port.equip_id`(probe-world) · 오버레이 검증(같은 오버레이의 설비 배치 id, 매달린 소유 422) · 편집기 포트 패널 「소유 설비」 select(배치 목록 + 포트 개수 · 「없음(물리만)」 · 미지정 안내문) · 노드 포트 배지 **붉은 링**(미소유 포트 있음) · 로케일 3 · probe-world 57 · solution 114 · vitest 248 · e2e 11. 후속 조각 = 「맵에서 집기」 · 선택 시 소속 점선 프레임(시안 §2·§3). 〔이전〕 선행 해소 (#182) — TASK-173 S2 뒤 착수. D1·D2 승인 완료
> (D1 = 설비 한정 · D2 = 선택 + 검증 규칙). `equip_id` 가 가리킬 신원 = **같은 오버레이의 설비 배치 id**(ADR-062 결정 3 ·
> 개체는 배치의 `equipment_id` 를 통해 도달). 선행 = [ADR-062](../adrs/ADR-062_Equipment_Is_Type_Instance_Placement.md).
> **상위**: [ADR-060](../adrs/ADR-060_Task_Target_Is_A_Structured_Binding.md) Slice 2 ·
> [ADR-061](../adrs/ADR-061_Direct_Communication_Profile_Model.md) 의 전제

---

## 한 줄 요약

포트가 **누구에게 속하는가**를 데이터로 세운다. ADR-060 이 Slice 2 의 하위 결정으로 미뤄 둔 두 가지 —
**소유의 폭**(설비 한정인가, 더 넓은 상호작용 대상인가)과 **필수 여부** — 가 이번 결정 대상이다.

## 왜 지금인가

ADR-061 이 직접 통신을 **설비에 걸었다**(직접통신 on/off·프로파일 참조 = 설비 · 통신 ID = 포트).
그러면 "이 포트의 통신 ID" 를 읽으려면 **그 포트가 어느 설비의 것인지**를 시스템이 알아야 한다.
지금은 모른다 — 그것이 이 슬라이스다.

## 현재 구조 (실사, #181)

```mermaid
graph TD
    subgraph EL["EquipmentLayer (probe-world/src/layer.rs)"]
        E["equipments: Vec&lt;Equipment&gt;<br/>id · label · equipment_type · pose · properties"]
        P["ports: Vec&lt;Port&gt;<br/>id · label · node_id · level · pose<br/>· direction(#179 Slice 1) · workspace"]
    end
    N["RouteNode<br/>(접점 노드)"]
    PM["Fleet PortMap<br/>(order_manager.rs)"]

    P -->|node_id| N
    PM -->|포트 id → 접점 노드| N
    E -.->|"소속 링크 없음 ← 이번 슬라이스"| P

    style E fill:#e8f0fe,stroke:#4a6fa5
    style P fill:#e8f0fe,stroke:#4a6fa5
```

두 컬렉션은 **평평한 형제**다. 포트는 자기가 설 노드(`node_id`)만 가리키고, 어느 설비의 포트인지는
어디에도 없다. `Equipment` 역시 자기 포트 목록을 들지 않는다.

**참고로 확인한 것 두 가지**

- `Port` 의 정의는 이미 설비보다 넓다: *"a rack level, a conveyor end, a station's load port"* —
  **랙 층**도 포트다. 반면 `equipment_type` 상수는 `charger` · `door` · `elevator` · `workstation` **4종**뿐이고
  랙·컨베이어는 없다(다만 타입은 자유 문자열이라 담을 수는 있다).
- **물리 해석은 이 결정에 영향받지 않는다** — Fleet `PortMap` 은 `포트 id → 접점 노드`만 풀고, 소유가
  붙어도 그 경로는 그대로다. 파급은 **저작·검증·표현**에 몰린다(ADR-060 이 예측한 대로다).

---

## 결정 축 D1 — 소유의 폭: 포트는 무엇에 속하는가

| | (가) **설비 한정** | (나) **넓은 상호작용 대상** |
|---|---|---|
| 모양 | `Port.equip_id` 가 `Equipment.id` 만 가리킨다 | `Port.owner` 가 태그드 참조(`Equipment{id}` / `Storage{id}` / …) |
| 랙·컨베이어 | **설비로 등재**한다(`equipment_type` 에 `rack`·`conveyor` 추가 — 이미 자유 문자열) | 별도 종류로 둔다 |
| 비용 | 낮다. 참조 한 칸 | 새 엔티티 종류 + 종류마다 피커·검증 |
| 위험 | "설비" 라는 말이 현장 어휘보다 넓어진다 | 소비자가 **통신 하나뿐**인데 유니온을 먼저 세운다 |

**권고 = (가) 설비 한정.** `equipment_type` 이 이미 자유 문자열이라 랙·컨베이어를 담을 자리가 있고
(escape hatch 가 이미 있다), 지금 이 참조를 읽는 소비자는 **직접 통신 하나뿐**이다. 태그드 유니온은
두 번째 소비자가 올 때 얹는 편이 싸다.
⚠ 이 권고가 성립하려면 **"랙·수동 선반을 설비로 등재해도 현장 어휘와 어긋나지 않는가"** 가 참이어야 한다 —
Master 확인이 필요한 지점이다.

## 결정 축 D2 — 필수 여부: 소속 없는 포트를 허용하는가

| | (가) **선택 (`Option`)** | (나) **필수** |
|---|---|---|
| 기존 오버레이 | 무손실 라운드트립(Slice 1 `direction` 선례와 같은 모양) | 마이그레이션 필요 |
| 무설비 지점 | 표현된다 — 바닥 적치 자리·임시 하역 지점 | 표현 못 한다(가짜 설비를 세워야 한다) |
| 저작 강제 | 약하다 → **검증 규칙으로 보완**: 직접통신을 켠 설비의 포트는 소속 필수 | 강하다 |

**권고 = (가) 선택 + 검증 규칙.** 소속 없는 포트는 **물리만 있는 포트**이고, 이는 ADR-061 과 정확히
맞물린다(직접통신 off = 물리만). 즉 `None` 은 누락이 아니라 **"이 포트는 직접 통신 대상이 아니다"** 라는
뜻을 갖는 값이다.

---

## 결정이 열어 주는 것 (ADR-061 로 이어지는 사슬)

```mermaid
graph LR
    P["Port<br/>+ equip_id(신설)<br/>+ 통신 ID"] -->|소속| E["Equipment<br/>+ 직접통신 on/off<br/>+ 매체 오버라이드<br/>+ 프로파일 참조"]
    E -->|참조| DP["DirectCommProfile<br/>(솔루션 소유)<br/>신호맵 · 단계 시퀀스 · 타임아웃"]
    G["전역 매체 기본"] -.->|상속| E
    P --> B["TaskBinding::Port<br/>{equipment_id, port}<br/>(ADR-060 Slice 3)"]

    style P fill:#e8f0fe,stroke:#4a6fa5
    style DP fill:#fdf0e8,stroke:#a5764a
```

`TaskBinding::Port{equipment_id, port}` 가 이미 **설비 id 를 든 모양**이다(ADR-060 결정 1) — 소유를
데이터로 세우는 것은 그 바인딩이 검증 가능해진다는 뜻이기도 하다.

## 범위 (이번 슬라이스 경계)

- **든다**: `Port.equip_id` 신설 · 저작 층(레이아웃 편집기 포트 속성 패널) 노출 · 라운드트립 · 검증.
- **안 든다**: 통신 ID·매체·프로파일 자체(ADR-061 후속) · `TaskBinding` 정본화(Slice 3) ·
  오더 폼 피커(Slice 4) · Fleet·openapi(오버레이는 불투명 JSON — ADR-060 결과 3).

## 결정

- **D1** = (가) 설비 한정 — `Port.equip_id: Option<String>` = 같은 오버레이의 설비 **배치** id(ADR-062 결정 3). 랙·컨베이어는 설비 타입으로 등재(Master 확인 #182).
- **D2** = (가) 선택 + 검증 규칙 — `None` = 물리만 있는 포트. 서버는 매달린 소유(없는 배치 id)만 거부한다. "직접통신을 켠 설비의 포트는 소속 필수" 검증은 ADR-063 구현 때 붙인다.

## 구현 (#183, Slice 2)

- probe-world `Port.equip_id`(`skip_serializing_if = None` — 옛 오버레이 무손실) · solution `validate_ports(obj, node_ids, equipment_ids)`(설비 검증이 먼저 돌아 id 목록을 돌려준다) · 프론트 `OverlayPort.equip_id` 파싱 · 편집기 select · 캔버스 배지 붉은 링(`unownedPorts`).
- e2e 교훈: 설비 배치 맵 클릭 뒤 250ms 안의 다음 맵 클릭은 OL `singleclick` 에뮬레이션이 더블클릭으로 접는다 — 테스트가 사람보다 빨라서 나는 현상, 제품 결함 아님. 배치 걷어낼 때 소유 포트도 함께 풀어야 저장이 통과한다.
