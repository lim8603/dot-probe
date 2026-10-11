# TASK-212 — 주문 시뮬레이터: 피크 · 수요 변화 · 상위 오동작 주입 (ADR-093 A · G)

| 항목 | 값 |
|---|---|
| 상태 | **Planned (#290)** — 이월 B111 승격 + ADR-093 기준 G |
| 담당 | Forge + Sage |
| Milestone | MS-006 · MS-008(order-sim = TASK-066 · 158 의 자리) |
| Intent | INT-002 · INT-007 |
| 의존 | 없음(지금 `servers/order-sim` 위) · 쓰는 곳 = TASK-210 S3 · TASK-211 S1 · S4 · TASK-055 |
| 근거 | 컨셉 OSIM-001 – 005(지금 001 · 002 · 005 됨 · 003 피크 · 004 물동량 변화 없음) · [ADR-093](../../03_design_artifacts/adrs/ADR-093_Site_Simulation_Stands_In_For_A_Field_Pilot.md) D3 A · G · ADR-034(큐에 넣음 = 수용) · ADR-043 |

## 1. 목표

- 지금 `servers/order-sim` 은 고정 주기 + 주기 주변 흩뿌림만 있다 — 주문이 몰릴 때 교통 · 배정 · 충전이 버티는지 볼 수 없다.
- 주문 시뮬레이터는 상위 시스템과 같은 입구(`OrderService.SubmitOrder` · `CancelOrder`)로 주문을 넣는다. 그 입구에서 상위의
  오동작도 재현해, 파일럿의 「실 MES 와 붙여 보니」를 대신한다(ADR-093 G).

## 2. 계획 초안 (조각)

- **S1 피크** — 주문 규칙에 시간대별 비율(OSIM-003).
- **S2 수요 변화** — 실행 중 수요 배율 변경(OSIM-004).
- **S3 상위 오동작 주입** — 재전송 · 없는 id 취소(이월 B32 재현) · 순서 뒤바뀜 · 늦은 취소. 판정 = 계약대로 거절 · 수용 · 중복 주문 0.
- **S4 표시** — 설비 사유 표시(이월 B107 ④).
- S1 · S2 는 TASK-210 S3(100 대 측정) 착수 전에 끝낸다.
