# REQ-198 관제가 Solution 이 가져갈 때까지 모든 카운터 사슬 행을 든다 (TASK-207 S25)

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #568 |
| 범위 | 브랜치 `forge/task207-s25`(아직 develop 에 merge 전) 의 Forge 커밋 넷 — `0551230e`(관제 빨간 시험) · `8ea8fec5`(proto 계약 `ListRobotCountersRequest.taken` · `ListRobotCountersResponse.more`) · `29368328`(관제: 마이그레이션 0022 · 원장 · 보관 작업 · 목록 · 상한 · 알람 `fleet_counters_untaken`) · `102793e6`(Solution: 확인 · 쪽 읽기 · 빈칸 너머 값 · 빈칸 질의 대상 · `unverified_reason` · 생성물 `openapi.json` · `generated.ts`). 보는 법 = `git diff a45cfbc5..102793e6 -- proto servers client`(`a45cfbc5` = develop merge). |
| 렌즈 | ① **유실** — Solution 이 확실히 든 행만 관제가 지우는가(확인 목록에 들어가는 행 · 롤백 · `restores::take` 경로 · 쪽 읽기 중간 실패) ② 동시성 — 관제 보관 작업과 gRPC 삭제 · Solution 둘 · 예비 관제 ③ 쪽 읽기의 끝남 · 기아 ④ 상한 삭제 쿼리 · 마이그레이션 0022 를 기존 원장에 적용할 때 ⑤ 알람 올림 · 해제(값 갱신 · DB 가 안 닿을 때 낡은 값) ⑥ Solution `gap_of` 의 `missing_below_restored` 산술(복구 행 번호 · 1 에서 시작하지 않는 사슬) · `other_controller` 조건 · `unfillable` 과 `robots_to_fill` 의 관계(매 분 헛돌기가 남는가) ⑦ 고치지 않아도 통과하는 시험 ⑧ 설계 정합 = ADR-091 Amendment 5 · TASK-207 §13.12 「계약 확정 (Forge #568)」 F1 – F5 · S1 – S4. |
| 배경 | 드릴(TASK-207 S24)이 드러낸 결함: 관제 원장이 로봇마다 최신 한 행만 덮어써 들어서, Solution 의 1 분 수집 사이에 생긴 행은 로봇 PC 에만 있었고 그 PC 가 교체되면 영영 사라졌다(근거 = `members/lim8603/workspace/report_2026-12-18_unfillable_gap.md`). 이제 관제는 Solution 이 다음 요청에 「가져간 행」으로 이름을 댈 때까지 모든 행을 든다. 상한 · 알람 값(5,000 · 1,000) · 옛 표 삭제 · 빈칸 너머에서 부품을 비교하지 않음은 Forge 가 정한 것이라 근거가 틀렸으면 지적해 달라. 지적마다 분류(현장 빈도 · 드러남 · 바로잡을 수 있음)를 함께 적는다. 보고서는 요청 하나에 하나. |
