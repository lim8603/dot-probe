# TASK-179 — 관제 실시간 `enabled` 오버라이드 (ADR-068)

| 항목 | 값 |
|---|---|
| 상태 | **Planned (#194)** — ADR-068 Accepted. 착수 = TASK-178 S0(설계값 `enabled` · 개체 포트) 뒤 · 시안(관제 맵 팝업 「사용」 · 꺼진 것 목록) 회신 뒤 |
| 담당 | Forge + Lux |
| Milestone | MS-005 (Fleet) · MS-007 (Solution Client) |
| Intent | INT-004 · INT-005 |
| 선행 | ADR-068 · ADR-066 Amendment 2 · TASK-178 S0 ① · TASK-170(재시작 복구 축) · `seed_pose` 선례(#113) |
| 유래 | Master #194: 「현장에서 설비 수리 때문에 특정 링크를 끊어 로봇이 근처로 못 가게 하는 일이 종종 있다 — 지금은 레이아웃 편집 + 승격이 필요하다」 |

---

## 목표

라이브 솔루션에서 **`enabled` 하나만** 관제 맵에서 실시간으로 바꾼다. 라이브 오버레이는 불변 그대로 두고, 변경은 **운영 오버라이드 목록**에 쓴다.
대상 여섯 = 존 · 노드 · 링크 · 포트 · 설비 · **로봇**(오버라이드만). Fleet 이 즉시 적용하고, 재시작 · 재승격을 넘어 유지된다.

## 현장 규칙 (Master #194 · ADR-068 결정 5)

- 재승격 뒤 오버라이드 **유지**(계열 승계).
- 끄고 켜는 역할 = **매니저 이상**.
- **발행된 오더는 못 막는다** — 새 할당 · 새 경로부터. 진행 중 오더 즉시 재계획 = B58(후속).
- 로봇 `enabled = false` = **비가용 = KPI 분모 제외**(정비는 가용 안). Fault · Maintenance 와 독립.

## 슬라이스

| # | 내용 | 상태 |
|---|---|---|
| S0 | 서버 — 오버라이드 저장(`solution_overrides` 테이블: solution_id · kind · object_id · enabled · reason · changed_by · changed_at · 계열 승계 키) · `GET /solutions/{id}/overrides` · `PUT /solutions/{id}/overrides/{kind}/{object_id}` · `DELETE …`(설계값 복귀) · 매니저 이상 · 라이브만 · 감사 · openapi | Planned |
| S1 | Fleet — 오버라이드 수신(InitFleet 동봉 + 변경 통지) · 실효값 = 오버라이드 ?? 설계값 · 켜진 부분 그래프 · 포트 맵 재구성 · 꺼진 설비의 포트 제외 · 비가용 로봇 할당 제외 + **KPI 분모 제외** · 재시작 복원 · 스냅샷/WS 에 실효 `enabled` 실어 보내기 | Planned |
| S2 | 관제 — 맵 꺼짐 표시(글자 + 도형) · 객체 팝업 「사용」 토글(로봇 팝업 포함) · 「지금 꺼진 것 n」 목록 · KPI 분모 · e2e | Planned |

## 시안

- 요청 = `design/design-context.md` §🎨 #194(관제 맵 팝업 「사용」 · 꺼진 객체 표시 · 꺼진 것 목록 · 로봇 팝업).

## 메모

- 설계값 `enabled`(오버레이 · IR)는 TASK-178 S0 몫. 이 TASK 는 오버라이드 층부터.
- 후속 후보: 꺼짐 사유 텍스트 · 예약 종료 시각(자동 복구) · 진행 중 오더 즉시 재계획(B58).
