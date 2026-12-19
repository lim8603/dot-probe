# 계약 변경 분류 — 공개 전 최소선 자료 (읽기 전용 조사 · 2026-12-19)

기준 = 지시문 `brief_contract_scan.md` · 대상 = `public_scope_578.md` 93 행. 코드는 읽기만 했고 빌드 · 시험은 돌리지 않았다. 경로는 모두 `D:/GitHub/lim8603/dot-probe/.cowork/` 아래(아래에서 `tasks/` = `04_implementation/tasks/` · `registry` = `04_implementation/task_registry.md`).

## 0. 분포와 결론

| 분류 | 수 | Task |
|---|---|---|
| 깨는 변경 | 3 | TASK-233 · TASK-219 · TASK-262(F14 한정) |
| 확장(더하기만) | 28 | 아래 §2 |
| 무관 | 26 | 아래 §3 |
| 판단 불가 · 설계 없음 | 36 | 아래 §4 |
| 합계 | 93 | |

깨는 변경 목록
1. **TASK-233** — 관제 ↔ Solution 로스터의 조인 열쇠를 시리얼에서 로봇 id 로 바꾸고, 시리얼에 묶인 저장 행(운영 오버라이드)을 마이그레이션으로 옮긴다. 확실도 높음(설계 있음).
2. **TASK-219** — 짐 기억 `ledger.robot_payload` 를 슬롯 단위로 바꾸고 주문 · 완료 보고 · 예외 대기를 짐마다로 바꾼다. 확실도 중간(설계 전이지만 문서가 저장 형식 변경을 명시).
3. **TASK-262** — 남은 F14(계약 판 사다리 정리 · Pulse 몫)가 `ACCEPTED_CONTRACTS` 하한을 올리면 옛 판 로봇이 거절된다. 의도된 공개 전 정리(깨는 변경을 일부러 지금 하는 것). 아직 적용 안 됨(`handover.rs:53` 는 여전히 `2..=SPEED_CAP_CONTRACT`).

확장이지만 공개 전에 판 정책을 정해 둘 것(깨는 변경으로 바뀔 수 있음)
- **TASK-134 T7**(거리 기준 release · 링크 중간 정지) · **TASK-144**(Pose.z / map_id) — 옛 쪽이 새 칸을 모르고 지나치면 위험하므로 계약 판 협상이 붙어야 확장이 된다(§1 규칙 13).
- **TASK-223 S0** — 필수 칸인 충전기 `connector_type` · `supported_voltage_v` 의 거취(삭제 · 표시용)가 미정. 지우면 깨는 변경.
- **TASK-229 S3** — 모델별 길 · 구역 · 포트의 꼴을 정하면 이미 나간 `wait_models`(ADR-104)를 다시 본다고 적혀 있다. 바뀌면 깨는 변경.
- **TASK-242 S3** — 「300 대가 모자라면 변경분 프레임(계약 변경 · 관제 쪽 포함)」. 필요할 때만.
- **TASK-150**(보류) — B · C 안은 ADR-047 의 내장 서명 키를 바꾼다 = 옛 패키지 검증이 깨짐. 설계 없음.

## 1. 깨는 변경 상세

| Task | 분류 | 닿는 계약 | 근거(문서:줄) | 이유 |
|---|---|---|---|---|
| TASK-233 | 깨는 변경 | 관제 로스터 조인(`servers/fleet/src/serve.rs` · `fleet_core.rs` 고정 임무 · `session.rs`) · Solution 운영 오버라이드 `robot` 행(마이그레이션) · `proto/fleet_signal.proto` `robot_serial` 옆 `robot_id` | tasks/TASK-233.md:14-15 · :22-26(S1 열쇠 = id · S2 마이그레이션 · S3 「섞인 버전 한 판」) | 열쇠의 뜻이 시리얼 → id 로 바뀌고 저장 행이 이행된다. proto 칸 추가만 보면 확장이지만 조인 키 · 저장 키 변경 + 섞인 버전 짝이 걸려 있어 깨는 쪽으로 센다. 공개 뒤에는 시리얼 키 옛 판을 읽는 경로가 필요해진다. |
| TASK-219 | 깨는 변경(설계 전) | 짐 기억 원장 `ledger.robot_payload` · 상위 주문 모양(한 주문 여러 짐) · 완료 보고 · 예외 대기 · conduit 슬롯 지정 · 슬롯별 적재 보고 | tasks/TASK-219.md:14(「할당 · 완료 보고 · 예외 대기도 로봇에 짐 하나를 가정」) · :18 · :21(「`ledger.robot_payload` 를 슬롯 단위로」) | 로봇 단위 「있음 / 없음」 저장 · 보고가 슬롯 단위로 바뀐다. 옛 관제가 짐 둘 이상 로봇을 하나로 읽으면 조용한 오류(짐 위치 오판). S0 설계가 끝나야 확정. |
| TASK-262 (남은 F14) | 깨는 변경(의도적) | `ports/probe-fleet-interface/src/handover.rs:14-53` 계약 판 2 – 7 · `ACCEPTED_CONTRACTS` · 관제 `readiness.rs` · `traffic.rs` · `speed_cap.rs` | tasks/TASK-262.md:33 · :58(「좌석 몫 결정(C-D2 · F14 계약 판 사다리)은 Pulse 와」) · members/lim8603/workspace/diet_s0_fleet.md:30 | 판 사다리를 접으면 옛 판 로봇이 거절된다. 운영 로봇이 판 7 만 알린다는 확인이 있어(같은 줄) 출시 전 정리로 정당하다. 나머지 S3 · S4 항목(A11 등록 파일 · C23 · C24 · C27 등)은 이미 들어갔거나 S1 에서 끝났다. |

## 2. 확장(28)

| Task | 닿는 계약 | 근거 | 확장인 이유 |
|---|---|---|---|
| TASK-261 | conduit `RobotState` 에 남은 허가 노드 목록 추가 · 계약 번호 유지 / 올림은 착수 때 | tasks/TASK-261.md:25-26 | 옛 로봇이 안 싣거나 옛 관제가 모르면 지금 동작(S7)을 유지한다고 명시. 안전 쪽으로 떨어짐. 판을 올리면 ACCEPTED 범위만 넓어진다. |
| TASK-201(S4 – S7) | `job_templates.payload_id`(선택 · 마이그레이션) · `JobTemplateConfig` 전달 · 승격 게이트 `payload_handling_covered` · 시드 · 화면 | tasks/TASK-201.md:32-42 | S1 – S3 계약은 이미 들어갔고 남은 것은 선택 칸 + 검사 + 화면. |
| TASK-217 | 상위 보고 `HostPayloadLocation::OnRobot` 에 노드 덧붙임 · 완료 · 실패 보고에 근거 등급 · 정정 보고 · 현장 옵션 「확인 버퍼 자동 방문」(기본 끔) | tasks/TASK-217.md:45 · :47 · :29 | 덧붙이는 칸 · 새 보고. 판정 사다리가 L3 → L1 · L2 를 쓰는 것은 동작 변화이지 계약 변화가 아님. |
| TASK-218 | `proto/order.proto` · `ports/probe-host-interface` 에 개체 id · conduit 스캔 결과 | tasks/TASK-218.md:18 · :24 | 개체 id 가 없으면 「미추적 현장」으로 읽는다고 명시(:14). |
| TASK-198 | 에이전트 rpc 추가(ADR-083 얼림 규칙 = ADR 필요) · 서명 매니페스트의 자리(slot) 선언 | tasks/TASK-198.md:24 · :42 | 새 rpc · 새 선언 칸. 임의 파일 놓기는 두지 않는다고 명시. |
| TASK-142 | `FleetInterfacePort` 뒤 VDA5050 3.0 실어댑터 · 3.0 어휘 보강(`pick` / `drop` + `stationName`) · 링크 `speed_limit` → edge 속도 | registry:140 · tasks/TASK-216.md:22 | 새 어댑터. 토픽 구조는 이미 우리 것으로 정해짐(tasks/TASK-200.md:105). |
| TASK-143 | 스케줄러가 기존 `Capabilities.parameters` 를 읽음 | registry:141 | 칸은 이미 있다. 단 지금까지 무시되던 값이 효력을 갖게 되는 의미 활성화(배정에서 빠지는 로봇이 생길 수 있음). 출시 전 데이터는 현장 없음. |
| TASK-144 | `ResourceLease{Elevator}` · `Pose.z` / `map_id` | registry:142 | 새 선택 칸. 옛 쪽이 `map_id` 를 모르면 다른 맵 좌표를 오해할 수 있어 판 협상 필요(위험 표시). |
| TASK-192 | 오류 본문 `code` · `params` · 게이트 `detail_code` · `detail_params` · 시드 라벨 영문 · 알람 이름 코드화 | tasks/TASK-192.md:27-30 · ADR-076:38-41 · :56(「새 칸은 모두 선택 칸 · 옛 서버 · 옛 행과 함께 돈다」) | 선택 칸. 단 `error` 문장이 한국어 → 영문으로 바뀌고 시드 라벨이 영문이 된다(표시값 변경 · 시드 재적재 필요). |
| TASK-216 | 월드팩에 규약 다이제스트 · 충전기 관제 중계 계약(conduit 신호 왕복 · `ChargerPort` 재정의) · 설비 실시간 상태 서버 계약 신설 | tasks/TASK-216.md:20-24 | 새 선택 칸 · 새 계약. 단 `ChargerPort` 재정의는 Rust 포트 시그니처 변경(저장소 안 구현만 영향). |
| TASK-223 | `robot_models` · 충전기 타입 충전 규격 칸(마이그레이션) · world 충전기 · `RobotConfig` 선택 칸(proto 추가 필드) | tasks/TASK-223.md:28-29 · :20 | 양쪽 선택 칸 + 「한쪽이라도 비면 묻지 않음」. 단 기존 필수 칸 거취(S0)에 따라 달라진다 — §0 참조. |
| TASK-228 | 구역 속성(VDA 3.0 구역 종류 바탕) · 포트 점유 · `Zone.rules_ref` 를 쓸지 걷을지 | tasks/TASK-228.md:23 | 새 속성은 추가. `rules_ref` 는 IR · 관제가 읽지 않는 칸이라 걷어도 동작은 불변(월드팩이 모르는 칸을 거절하는지는 미확인). |
| TASK-251 (C1b · C2 · D) | C1b 약전계 알람 · 링크 설정 / C2 `link_drops` 분석 · 보존 정리 · 관제 REST / D 콘솔 레이어 | tasks/TASK-251.md:32-33 · ADR-110:29 · :53 | conduit `LinkReport` · 계약 판 6 은 이미 들어갔다(`handover.rs:41`). 남은 것은 새 알람 · 새 REST · 화면. |
| TASK-134 (남은 T) | T7 링크 진행률 · 거리 기준 release · T9 로봇 제안 경로 허가 · T10 · T11 링크 회피 속성 · 능력 `obstacle_avoidance` · T6 노드 그룹 · T5 게이트 | design_notes/TASK-134_design.md:141 · milestones/MS-015_Traffic_Policy.md:21-22 · :29-32 · tasks/TASK-134.md:9 | 새 conduit 칸 · 새 판 · 월드 IR 계산값. 능력 없는 로봇은 정지라 안전 쪽 기본값. T7 은 「링크 중간 정지 = 계약 확장 · VDA5050 매핑 확인」(ADR-103:359) — 판 올림이 붙어야 확장. |
| TASK-135 | 이동 중 재계획 · route progress · `RouteReplanned` 이벤트 | registry:118 | 새 이벤트 · 내부 정책. |
| TASK-258 | `GET / PUT /config/retention` 새 칸 `rewind_source` · `rewind_memory_hours` · Redis 조각 키 · 알람 `rewind_memory_short` | ADR-111:97 · :99 · :135 · tasks/TASK-258.md:26-31 | 옛 두 칸 PUT 은 새 칸을 바꾸지 않고 기본 `file`(ADR-111:135 E6). |
| TASK-259 | 로봇 쪽 dot-logger 어댑터(`probe-recording` 포트 뒤) · MCAP 링 · 로봇 데이터 디렉터리 | tasks/TASK-259.md:30-37 | 새 어댑터 · 새 파일. 관제는 읽는 쪽만(S6). `probe-recording-influxdb` 접기는 262 A3 가 이미 했다. |
| TASK-207 (S25 남음) | `ListRobotCounters` 요청 `taken` · 관제 원장 마이그레이션 0023 · Solution 수집 | tasks/TASK-207.md:659 · :679-680 | 계약 · 관제 · Solution 은 이미 들어갔고(12-18) 남은 것은 D9 Solution 결함 고침(드릴 2 차)과 드릴. 옛 Solution 이 `taken` 을 안 보내면 행이 쌓이고 F4 알람이 알린다(조용하지 않음). |
| TASK-215 | 할당이 주문 `priority` 를 읽음 · 변경 입구(MES gRPC · REST) · aging · 충전 조기 종료 옵션 | tasks/TASK-215.md:17 · :28-32 | 칸은 이미 있다(`fleet_core.rs:3138` 실어 나르기만). 의미 활성화 — 상위가 임의 값을 보내던 현장은 순서가 바뀐다. 옵션 기본 꺼짐 여부는 S0 설계. |
| TASK-210 | 주행 시뮬 서버 · Solution `sim_robot_sw_instance_id` · 접속 주소 계약(B64 = TASK-061 로 미룸) | tasks/TASK-210.md:24 · :82 | 새 서버 · 새 칸. |
| TASK-213 | 시뮬레이터 조작 포트(원인 어휘 · 고침 · 리셋) · 시나리오 연결 | tasks/TASK-213.md:30 · :35 | S0 계약은 이미 Done. 남은 것은 연결. |
| TASK-238 | `AllocationContext` 새 칸 · `PlanRequest` 로봇 종류 · 실측 보정 저장 | ADR-109:33 · :64 · :71 | 칸이 비면 지금 거동. 모델 주행 수치를 알림 계약에 싣지 않기로 했다(:71). |
| TASK-212 | order-sim 피크 · 수요 변화 · 오동작 주입 · `reservation_id` 선택 칸 | tasks/TASK-212.md:20-24 | 선택 칸 · 새 규칙. |
| TASK-061 | 로봇 서버 바깥 WebSocket 리스너 · 접속 주소 계약(B64) | tasks/TASK-210.md:82 | 신설. 지금 바깥에서 받는 리스너가 없다. |
| TASK-191 | 인증 없는 등록 API · `Inactive` 로그인 거절 · 활성화 API | tasks/TASK-191.md:25 | 새 엔드포인트. 새 인증 없는 입구라 보안 검토는 필요. |
| TASK-197 (보류) | `Install` 선택 칸 「안전해질 때까지 기다림」 · 새 rpc · `agent.proto` 얼림 규칙 | tasks/TASK-197.md:143 · :159 | 선택 칸. |
| TASK-053 | TimescaleDB 이벤트 인덱스(저장) | registry(TASK-053 행) | 새 저장소 · 기존 Redis 재생 불변. |
| TASK-054 | RunBundle 저장 · `GetRunBundle` / `ListRunBundles` | registry(TASK-054 행) | 새 rpc. 단 262 에서 RunBundle 은 「예정된 구현」으로 남기기로 했다(tasks/TASK-262.md:58 ④). |

(28 = 위 표 28행: 261 · 201 · 217 · 218 · 198 · 142 · 143 · 144 · 192 · 216 · 223 · 228 · 251 · 134 · 135 · 258 · 259 · 207 · 215 · 210 · 213 · 238 · 212 · 061 · 191 · 197 · 053 · 054)

## 3. 무관(26) — 한 줄 묶음

- 주의 하나: TASK-248 은 `insecure-plaintext` · `test-support` 같은 피처 이름을 바꾸면 `CLAUDE.md` 의 로컬 검증 요령(`solution-serve-test` 빌드 피처)과 `deploy/` 스크립트가 같이 고쳐져야 한다(런타임 계약은 아님).

## 4. 판단 불가 · 설계 없음(36)

- **MS-009 전부(068 – 080 · 13)** — 운동학 · 보행 · 조작. 문서에 계약 변경 예고 없음. 069 는 `WheelVelocities` 열거에 변형 추가(코어 타입 확장 성격).
- **MS-011(090 – 098 · 111 · 112 · 10)** — 새 포트 정의 · 참조 구현. 신설이라 확장 성격이지만 설계가 없다. **TASK-090**: `ports/probe-fleet-interface` 에는 이미 `adapter` · `counters` · `link_report` · `handover` 등이 들어와 있어(`ports/probe-fleet-interface/src/`) 「양방향 전체」 우산 Task 로 남은 범위가 불분명하다. §A 만 Done(registry:196). 포트 trait 변경은 저장소 안 구현에만 영향.
- **MS-012(042 · 043 · 113 – 116 · 156 · 7)** — 위치 추정. 115(맵 전환)가 conduit 에 닿을지 불명. 156 은 정합 잔차 저장(추가).
- **그 밖(6)** — 146(스텝 모델 확장: 새 `StepKind` 를 모르는 옛 쪽이 조용히 오동작할 위험 · 「모델 상세화 후」) · 229(S1 · S2 · S4 는 확장 · S3 만 `wait_models` 재정의 가능) · 163(가상 로봇 화면: 저장 위치 — 기준정보 갱신 vs 솔루션 오버레이 — 가 미정) · 122(반사판 맵핑 도구) · 150(배포 개방성 · 보류 — §0) · 090(위).
- 문서에 계약 변경을 예고하는 문장이 있는 것은 §0 의 「확장이지만 판 정책」 목록에 따로 적었다.

## 5. 확인하지 못한 것

- 코드에서 실제 proto 필드 존재 여부(예 `Capabilities.parameters` · `priority` 의 와이어 칸)는 문서 문장을 믿었고 proto 를 열어 대조하지 않았다.
- 월드팩이 모르는 칸(`Zone.rules_ref` 삭제 시)을 거절하는지 · `connector_type` 의 저장 스키마상 필수 여부는 미확인.
- TASK-219 · TASK-233 의 깨는 변경 여부는 문서의 계획 문장 기준이다. 착수 때 설계가 가산식(옛 칸 유지)으로 잡히면 확장으로 내려갈 수 있다.
- TASK-142 · 143 · 144 · 145 · 146 · 090 은 Task 문서가 없어 registry 한 줄만 근거로 했다.
- 262 의 F14 가 Pulse 와 협의로 「남김」이 될 가능성은 열려 있다(`tasks/TASK-262.md:58` 마지막 문장).
