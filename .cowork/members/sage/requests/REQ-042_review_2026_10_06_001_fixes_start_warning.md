# REQ-042 리뷰 2026-10-06 001 수정(메인 · Pulse) + 출발 경고 · 표시등(Pulse)

| 항목 | 내용 |
| --- | --- |
| 요청자 | 주 세션 #253. REQ-041 범위(`969e71ea..8521bc97`)의 뒤 |
| 범위 | **① 메인 리뷰 수정** `5f4add31`(R5 — `audit::for_target` 을 기록 id 순으로) · `e1205820`(R1 — `CrudEditFormDialog` `busy` · 복제 중 잠금 / R3 — `useFleetOrigin` 이 `id@version` 키로 / R4 — 선택기 칩을 행 이름 · 닫힌 칸 `aria-describedby` 로 / R5 — `fleetOriginOf` 가장 큰 id) · 처리 절 `73a26253` **② Pulse 리뷰 수정** `d53b5160`(R2 — 가상 접촉기 프레임을 생성자에서 · `probe-tests` 할당 감시 시험 넷 · merge `2bb496fd`) **③ Pulse 출발 경고 · 표시등**(`pulse/start-warning` merge `ff7bca88`) `3f11f66a`(`IndicatorMode::StartWarning` · 표시등 `set_mode(&mut self)` 를 장치 스레드로) · `2794221a`(`probe-robot::start_warning` · 런타임 관문 · 표시등 장치 스레드 · `INDICATOR_COMM_LOSS` · 모델 설정 `[start_warning]` · 가상 표시등) · `02e20bfb`(ADR-079 Am.6) |
| 렌즈 | **리뷰 수정**: ① `busy` 잠금이 다른 저장 경로(`edit.submit`)와 겹칠 때 · 복제 실패(409 · 그 밖) 뒤 잠금이 풀리는가 ② 출처 키 `id@version` — 같은 솔루션의 새 승격으로 버전이 오르는 사이 · 늦은 옛 응답 ③ 선택기 행의 접근성 이름에 알람 수 라벨이 함께 읽히는 순서 ④ `ORDER BY id DESC` 로 바꾼 이력이 다른 화면(실행 이력 탭)의 「시간 순」 기대와 어긋나지 않는가 · 같은 대상의 동시 기록. **Pulse 출발 경고(#254 로그 `session_2026-10-06_002.md`)**: (51) 출발 경고 관문이 「주행 가지」 안에만 있다 — 자동이 아니면 그 가지를 타지 않는다는 전제 (52) 기동 직후 = 오래 선 상태 (53) 경고 중 브레이크 요청 없음과 Am.4 브레이크 관문의 순서 (54) 재개 대기(3 s)와 정지 시간의 합산 (55) 표시등 모드 원자값 인코딩(알 수 없는 값 = Emergency) (56) 공용 시험 설정에서 경고를 끈 것이 다른 시험의 단언을 가리지 않는가 |
| 배경 | 리뷰 `review_2026-10-06_001.md` §처리 · ADR-079 Am.6 · 콘솔 번역 `INDICATOR_COMM_LOSS` 는 이월 B20(로봇 카탈로그 알람이 아직 관제로 올라가지 않는다) · 출발 경고 시간 화면 변경 = B100 · 구역별 자동 재개 금지 = B101 |
| 기준점 | `8521bc97` |
| 알려진 한계 | 리뷰 수정의 새 시험은 모두 고치기 전 실패 확인(e2e 셋 · 서버 하나 · 단위 하나) · e2e 는 빈 DB 에서 150 통과 · R2 의 Linux RT 위 실행 없음 · 출발 경고의 실물 표시등 없음 · CI 미실행(정기 10/16 · 로컬 게이트만) |
| 재현 테스트 | 순서 · 경합이 얽힌 지적은 재현 테스트 초안을 보고서에 함께 적어 주세요(PROP-006 D5). 도우미 = `client/e2e/solutions.spec.ts`(복제 응답 보류 · 라이브 둘) · `core/probe-tests/src/virtual_devices_rt.rs`(할당 감시) |
