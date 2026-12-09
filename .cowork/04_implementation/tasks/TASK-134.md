# TASK-134 — 교통 정책 구현 — 창 갱신 · 노드 · 링크 자원 · 교차로 · 주행 그림자 · 양보 · 링크 회피 (ADR-103)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-134 |
| 관련 Milestone | MS-015 |
| 관련 Intent | INT-004 |
| 담당 | Forge + Sage · 로봇 쪽 Pulse |
| 상태 | **In Progress (#420)** — T1a 창 갱신 · T1b-1 노드 배타 · Am.1 방향 잠금 · P1 – P3 판정 모음 · T0 고리 탐지 · TC-15 – TC-24 고침(#371 – #384) · **T3 양보 `715e0201`(#401 · 옵션 `traffic.laden`)** · **T1c 주행 그림자 S1 – S4 merge `f3b3a5b0`(#418) · 리뷰 R1 · R2 `22a2ae2b` · 노드 앞 몸체 `06e03022` · ⑱-57 · ⑱-58 · ⑱-60 합격(#420)** · #528 대조: 양보 자리 `traffic.give_way_to` `d47c4f58`(#470) · 고리 안 충전 · 대기 이동의 양보 `c804e6c7`(#512) · 콘솔 옵션 칸(`traffic.laden` · `reroute_after_s` · `give_way_to`) merge `890fc821`(#477) · 남음 = T8 관제 속도 상한(ADR-103 D12 · S0 계약 · S1 관제 · S1b 시험대 속도 모드 · 콘솔 상한 칸 계약 · M1 기준선 `7d880cbe` · 콘솔 지도 상한 표시 `36d12648` 끝 · 300f 그림자 초과 = debug 빌드 값(S0 끝) · S2 로봇 `47b913f2`(계약 7 · 출발 경고 고침) · S3 상한 불이행 알람 `376dba81` · S4 알람 문구 Lux `e9370c28` · S3 실제 스택 드릴 `b1e11411` · S5 측정 #531(정지 · 재출발 −0.4 – −4.9 % · 처리량 늘지 않음 → 기본값 꺼짐 유지 · 설계 §7.4) · S6 ② holder 모퉁이 · 제자리 회전 보정 `ec08973e`(#534 · 교통 정지 켬 ↔ 끔 −13 – −15 %(S5 −7 – −10 %) · 처리량 그대로 · 기본값 꺼짐 유지 · 설계 §7.5) · **T8 닫음 #535** = S6 ① 예측 감속은 하지 않음(Master · 처리량 이득 없음 · 기본값 꺼짐 · 계약 7 실물 미확인 · 다시 여는 조건 = 이월 B169 · 설계 §7.6)) · T7 링크 진행률 · T10 · T11 회피 · T9 경로 허가 · T5 승격 게이트 · T6 노드 그룹(로봇 쪽 몫 = T8 · T7 · T10 · T11 · T9 · 막힘 = 메인 계약) · T1c S5 300 대 예산(300b · 300c 판은 돎 · 그 판의 `core.shadow` 측정은 미확인) · ~~T3 양보 실주행 확인~~ 됨(#531 Pulse 재드릴 · 맞선 두 대 중 C2 → 대기 노드 W1 · 두 주문 175 s 완료 · session_2026-12-04_002) · ~~R1 · R2 일시정지 경로 드릴~~ 됨(#535 Pulse #536 `handover_drill.py --run 4` PASS · merge `20e4a769`) · T3 · R6 나머지 · T1a 남은 정리 |
| 의존 | TASK-048 · TASK-049 |


> **#545 번호 다시 매김(Master 「S5a, S5b 등 만들지 말고 S5, S6 처럼」)** — 옛 T3b(링크 회피 설정) = **T10** · 옛 T3c(로봇의 실제 회피 배선) = **T11**. 끝난 조각(T1a · T1b-1 · T1c)과 커밋 · 세션 로그 · 리뷰는 옛 이름 그대로다.

## 1. 무엇을 하는가

교통 정책(ADR-103)의 구현이다. 관제가 로봇에게 길을 내주는 방식을 창 갱신 · 노드와 링크 자원의 배타 · 교차로 · 주행 그림자 ·
양보 · 링크 회피로 세운다. 마일스톤 = [MS-015](../milestones/MS-015_Traffic_Policy.md) ·
결정 = [ADR-103](../../03_design_artifacts/adrs/ADR-103_Traffic_Holds_Nodes_And_Links_Released_In_A_Window.md).

## 2. 설계 문서

- 전체 설계 = [TASK-134_design.md](../../03_design_artifacts/design_notes/TASK-134_design.md)
- T1a 창 갱신 = [TASK-134_T1a_route_window.md](../../03_design_artifacts/design_notes/TASK-134_T1a_route_window.md)
- T1c 주행 그림자 = [TASK-134_T1c_drive_shadow.md](../../03_design_artifacts/design_notes/TASK-134_T1c_drive_shadow.md)
- 교통 케이스 = [TASK-236.md](TASK-236.md) · 시험대 = [TASK-237.md](TASK-237.md)

## 3. 스텝

끝난 것과 남은 것의 정본은 위 「상태」 줄(원장과 같은 문장)이다. 세션별 경위는 세션 로그 #365 – #420 에 있다.
