# REQ-128 Forge — 알람 등급 속도 출처 계약 · 충전기 배정 리뷰 고침(F2 – F4) · 시드 적재 공유 행(F1) · 「지금 싣고 있음」 프레임 칸

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #493 |
| 범위 | Forge 커밋 넷 — `c1306305` · `45268887` · `219c0f7a` · `bc86812e`(아래 표) · 경로 `ports/probe-fleet-interface/src/drive_report.rs` · `plugins/adapters/interfaces/probe-fleet-interface-conduit/{proto/conduit.proto,src/drive_report.rs}` · `servers/fleet/src/{fleet_core,runtime,serve,wire,drive_shadow}.rs` · `servers/fleet/openapi.json` · `client/src/api/generatedFleet.ts`(생성물) · `deploy/seed_reference.py` · `deploy/tests/test_seed_reference.py`. 코드와 대조할 기준 = ADR-099 Am.6 · ADR-085(K1 · K2) · ADR-035 · ADR-100 · 리뷰 `review_2026-11-24_002.md` 처리 절 |
| 렌즈 | 안전(충전이 필요한 로봇이 고장 충전기 하나 때문에 다른 충전기를 못 받는 길) · 기아 · 결정론(같은 입력에 같은 배정) · 오더 유실(늦은 사건을 버리는 판정이 살아 있는 미션의 사건까지 버리는가) · 무언정지 · 공유 행 덮어쓰기 · 화면이 「짐 없음」을 말하는 경우가 실제와 맞는가 |
| 배경 | `45268887` · `219c0f7a` 은 리뷰 2026-11-24 002(REQ-125)의 F1 – F4 고침이다. `bc86812e` 은 Master 가 100 대 스택 화면에서 「짐을 싣고 나왔는데 짐 없음」을 본 결함의 관제 몫이다 — 콘솔이 주문 사이 기억(`payload_aboard`)을 읽었고, 관제가 충전 · 배정에 쓰는 판정을 프레임에 새 칸(`carrying`)으로 싣는다. `c1306305` 은 #491 B161 계약으로 아직 독립 리뷰를 받지 않았다. 같은 때 REQ-129(Pulse) · REQ-130(Lux)과 기준점이 같다 · 보고서는 요청마다 따로 |
| 기준점 | `40538399` — develop · 메인 #491 (REQ-129 Pulse · REQ-130 Lux 와 같은 기준점 · 셋을 합쳐 빈틈 없음) |

## 커밋

| 커밋 | 무엇 | 결정 |
| --- | --- | --- |
| `c1306305` | 새 주행 한도 출처 `alarm_grade`(포트 `LimitSource::AlarmGrade` · proto 10 · 관제 문자열) · 관제는 이 출처를 길 내내 가는 속도로 받음(`read_trip_tops`) | ADR-099 Am.6 |
| `45268887` | F2: 예약을 거부한 충전기는 그 틱 동안 `refused` 로 건너뜀(대기 · 15 % 이하 긴급 두 경로) · F3: 도착 점수 = 경로 시간 × `trip_pace` − 기다린 시간 · 동률 = 로봇 id · F4: 관제가 끝냈고 더는 들고 있지 않은 태스크의 늦은 사건은 미션 사건으로 내지 않음(`left_as_late` · 늦은 완료는 길만 정리) | ADR-085 K1 · K2 |
| `219c0f7a` | F1: 시드 적재가 공유 모델 · 운반물을 고칠 때 서버 행 위에 번들을 덮어 보냄(`over`) · 운반물 차이 판정도 `differing` | ADR-100 |
| `bc86812e` | `payload_judgements()` = 로봇마다 「지금 싣고 있음」(보류 · 남은 짐 = present · 진행 중 미션 = `payload_hold::judge`) · `carrying_robots` 가 이것을 읽음 · 프레임 `RobotLive.carrying` = present · unknown · absent · `payload_aboard` 는 그대로 | ADR-035 |

## 의심

- **① `45268887` F2 종료 · 비용**: 거부한 충전기를 넣고 다시 고르는 루프가 언제나 끝나는가 · 거부가 여러 번일 때 한 틱의 경로 탐색 수 · `refused` 가 틱을 넘어 남지 않는가 · 긴급 경로에서 모두 거부되면 `hand_over_charger` 로 가는 흐름이 옛 동작과 같은가.
- **② `45268887` F3**: `trip_pace` 를 곱한 뒤 무한(경로 없음) · NaN 이 생기는 길 · 충전기 선택(어느 충전기) 자체는 그대로인가 · 정렬 동률 기준이 `swap_remove` 뒤에도 결정적인가.
- **③ `45268887` F4 범위**: `ended_tasks` 에 있고 `find_task` 가 없는 태스크만 버린다 — 살아 있는 미션의 태스크 · 되살아난 태스크(재시작 · 다시 보냄)가 이 조건에 걸리는 길 · 늦은 완료의 `end_route` 가 다른 태스크의 길을 지우는가.
- **④ `219c0f7a`**: GET 행을 PUT 에 되돌릴 때 서버가 받지 않는 칸 · 타입이 다른 칸(열거형 문자열 · 시각) · 중첩 맵에서 지운 키가 되살아나는 경우(번들이 키를 빼고 싶을 때 뺄 수 없음).
- **⑤ `bc86812e`**: 한 로봇이 진행 중 미션 둘에 걸릴 때 판정 합치기(present > unknown > absent) · 프레임마다 `payload_judgements()` 를 다시 계산하는 비용(5,000 미션) · 충전 판단이 옛 `carrying_robots` 와 같은 집합인가 · 집기 · 놓기 단계가 없는 운반에서 다음 구간 출발 전 `unknown` 이 화면에서 「없음」으로 읽히지 않는가(콘솔은 REQ-130 밖 · 다음 조각).
- **⑥ `c1306305`**: `AlarmGrade` 를 길 내내 가는 속도로 받아 도착 예측이 비관적으로 기우는 정도 · 옛 로봇(새 출처 모름)과의 왕복.

## 알려진 한계

- 원장 DB 시험 · WSL 게이트는 이 요청의 커밋 뒤 아직 돌지 않았다(Windows 관제 시험 = 라이브러리 1,125 · 통합 · OpenAPI 일치 통과 · `wait_bench` 는 부하 회차에서 한 번 실패 · 단독 세 번 통과 · 변경 전 코드도 부하에서 실패).
- 콘솔의 `carrying` 소비는 다음 Lux 조각이다.
</content>
</invoke>
