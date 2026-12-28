# REQ-120 세 좌석 묶음 — 충전기 입구 비워 두기 · 쉬는 로봇 뒤 주행 거두기 · 충전 여정 감시(Forge) · robot-sim 배터리 원인 · SoC 앞섬(Pulse) · 지도 팝업 · 충전 문구 · 편집기 창(Lux)

| 항목 | 내용 |
| --- | --- |
| 요청자 | Master(메인 #467 마감 지시 「pulse, forge, lux에게 리뷰요청 받아서 forge가 리뷰요청 하나 쓰자」 · 요청 파일 = 메인 #467) — 좌석을 가로지르는 Master 요청이라 보고서는 **하나**이고, 지적마다 몫 칸(Forge · Pulse · Lux)을 메인이 정해 넘긴다 |
| 범위 | 기준점 `01adc6b7`(REQ-117 – 119) 뒤 코드 커밋 18 개 + Pulse 브랜치 1 개. 아래 §좌석별 범위. 문서만 바뀐 커밋(13 개)은 빼되, 결정 문서 ADR-103 D8 #467 보강 · ADR-104 #467 개정 · ADR-085 #464 보강 · 보강 2 는 코드와 대조할 기준으로 읽는다 |
| 렌즈 | 안전(두 로봇이 한 노드 · 도크 입구) · 오더 유실(묶음 해제 · 지명 주문) · 무언정지(알람 없이 서는 경로) · 결정 문서와 코드의 일치 · 시험이 주장을 실제로 잡는지 · 화면 문구와 서버 계약의 일치 |
| 배경 | 200x(4 시간 배터리 판)의 처리량 하락을 사슬 머리로 따라가 충전 중인 로봇이 충전기 입구 통로 노드를 충전 내내 쥐던 것을 찾았고(ADR-103 D8), 충전기만 좁혀 200y(2 시간)에서 작업 +18.9 % · 마지막 시간 움직임 97 – 99 % 를 얻었다. 같은 날 E 드릴(작은 곡선 시드) 실패에서 ADR-104 #408 ⓑ 의 빈틈을 거두기로 메웠는데, 재실행에서 거두기는 한 번도 일어나지 않았고 다른 고리(아래 알려진 한계)가 드러났다. 세 좌석의 #464 – #468 변경이 아직 독립 리뷰를 받지 않았다. 보고서는 요청 하나에 하나 — 이 요청은 Master 요청이라 보고서 하나에 세 좌석 지적을 몫 칸으로 나눈다 |
| 기준점 | `5a3f2f79` — develop · 메인 #467 마감(이 앞의 코드 커밋은 REQ-117 – 120 이 모두 덮는다 · Pulse 브랜치 `b467777c` 은 develop 밖) |

## 좌석별 범위 · 렌즈

### Forge (메인 · `servers/fleet`) — 커밋 5

| 커밋 | 무엇 | 결정 |
| --- | --- | --- |
| `1b92b399` | #464 충전하러 가는 로봇 감시 — 늦으면 더 빨리 닿는 충전기로 · 알람 `robot_charge_trip_late` · 잔량이 더 낮은 로봇에게 충전기 넘기기(`read_drain` · `watch_charge_trip` · `give_up_trip` · `hand_over_charger` · `pick_free_charger`) | ADR-085 #464 보강 |
| `4cfbea94` | #464 리뷰 R1 — 대기 노드로 가는 로봇은 불러올 수 있을 때만 일 후보 · 충전 중 로봇을 일하러 푸는 문턱 0.8 | review_2026-11-19_001 R1 · TASK-215 S4a |
| `68150893` | #464 넘겨받기 결함 넷 — 근소한 차이엔 넘겨받지 않음(J6) · 넘겨받은 충전기는 우선이지 유일이 아님 · 60 s 잡아 두기(J7) · 대기 이동에서 충전하러 불러들임(J8) · 알람 `robot_charge_waiting`(J9) | ADR-085 #464 보강 2 |
| `fb2e2750` | #467 충전기 도크는 충전 중 입구 노드를 쥐지 않고 「설 수 없는 노드」로 둔다 · 충전 끝은 입구를 아무도 쥐지 않을 때만(`NodeHolds::take_charging` · `kept_clear` · `off_kept_clear` · `where_to_stand` · `may_back_out` · `energy_tick` 끝 분기 합침) | ADR-103 D8 #467 보강 |
| `ba924b28` | #467 비킬 칸 없는 쉬는 로봇 뒤에 선 주행 거두기(`take_back_behind_idle` · `unstarted_needs` · `take_back_answer` · `stood_in_the_way` · `named_missions`) | ADR-104 #467 개정 · 설계 메모 `design_notes/ADR-104_behind_idle_take_back.md` |

- **의심 ① (`fb2e2750` · 안전)**: 충전을 끝내는 **모든** 길이 `may_back_out` 을 거치는가 — 확인한 것은 `energy_tick` 의 목표 도달 · 오르지 않음과 `release_charging_for_work` 뿐이다. 정지 · 비상정지 · 수동 · 넘겨주기 · 세계 교체 · 차단기(`tripped`) · 재시작 복구에서 충전 작업이 끝날 때 로봇이 규약의 언도킹으로 입구에 나오는데 그 순간 입구를 다른 로봇이 쥐고 있을 수 있는가. 로봇이 스스로 끝내는 경우의 「한 틱 틈」 외에 더 긴 틈이 있는가.
- **의심 ② (`fb2e2750`)**: release 끝을 정하는 길이 `first_release`(`short_of_others`) · `grow_release`(`where_to_stand`) 둘 말고 더 있는가(재전송 `resend_releases` · 복구 `recover_releases` · 끊긴 로봇의 길 `unheard_ways` · 구역 진입 `way_out`) — 거기서 로봇이 「설 수 없는 노드」에 설 수 있는가. 충전기로 가는 다음 로봇이 입구에 서서 교착을 만드는 길이 남았는가.
- **의심 ③ (`fb2e2750`)**: `charging_at` 은 배정의 `stage == Charging` 과 `dock_node` 일치만 본다 — `Docking` → `Charging` 사이, 같은 접점에서 다시 충전(ADR-094 D12-a 예외)할 때 쥠이 비는 순간이 있는가. `may_back_out` 이 `holds_of_others` 를 다시 계산하는 비용(200y 틱 단계별 = `core.energy` · `core.after` 는 줄고 `core.allocate` 꼬리만 늘었다 — 원인 미확인).
- **의심 ④ (`ba924b28` · 오더 유실)**: 취소 답에서 `mission_robot` 결속을 푸는 조건이 「끝난 태스크 없음 · 짐 없음 · 지명 아님」뿐이다 — 미션의 앞 태스크가 받기 직전(포트 작업 시작 직전)일 때, 재시작 뒤(`named_missions` 는 저장되지 않는다 · 재시작 뒤 지명 주문을 거둘 수 있다), 취소가 닿지 않았을 때(`interrupt_undelivered`) 결속 · 태스크 상태가 어긋나지 않는가. `stood_in_the_way` 가 지워지는 조건(자리를 떠남 · 일을 받음)이 「쉬는 로봇이 영영 비킬 칸 없음」으로 남는 경우가 있는가.
- **의심 ⑤ (`ba924b28`)**: 시험 `a_drive_held_behind_an_idle_robot_with_nowhere_to_go_is_taken_back` 은 거두기를 끄면 실패하지만 `stood_in_the_way` 를 끄면 **통과한다**(이 지도에서는 쉬는 로봇이 목적지에 더 가까워 배정이 어차피 그 로봇을 고름) — 이 장치가 필요한 장면 · 시험을 제안해 달라. E 드릴 재실행에서 거두기는 한 번도 일어나지 않았다(아래 한계).
- **의심 ⑥ (`1b92b399` · `68150893`)**: 넘겨받기 문턱(남은 시간 75 % · 60 s) · `HANDED_HOLD_MS` 60 s · `robot_charge_waiting` 이 빼는 경우 목록이 ADR-085 #464 보강 2 와 일치하는가. 대기 이동에서 불러들이기(J8)와 일하러 불러오기(ADR-095)가 같은 로봇을 한 틱에 두 번 부르지 않는가.

### Pulse (로봇 · 장치 · 드릴) — 커밋 4 (+ 브랜치 1)

| 커밋 | 무엇 | 경로 |
| --- | --- | --- |
| `f2ab470c` | #466 robot-sim 배터리 원인 `soc_jump` · `charger_no_current` | `plugins/devices/bms/probe-device-bms-virtual` · `servers/robot/src/causes.rs` |
| `930772dd` | #466 충전 드릴 run 3 · 개발 충전 모델 분당 8.4 % · 점검 대기 600 s | `deploy/drills/charge_end_drill.py` · `robot_sim_orders.py` · `deploy/robot-sim/dev-amr-charge*.toml` · `run-local-stack.ps1` |
| `7e8e8de9` | #466 E 드릴 — 4 s 이상 끊김 ↔ 관제 원장 대조(C1c) · 무언정지 기준을 그 로봇의 마지막 알람부터 | `deploy/drills/link_loss_drill.py` |
| `71c343a2` | #466 `CHARGE_SOC_AHEAD` 가 충전을 끝내지 않음 · 앞섬 창을 직전 표본에서 굴림(리뷰 R3) | `core/probe-robot/src/{alarm,charge_progress}.rs` |
| `b467777c` | (브랜치 `pulse/e-drill-seed` · develop 밖 · merge 예정) 시드 랙 도크 N8 (14, 31.5) → (14, 32.5) | `deploy/seed-protocol-port.ps1` |

- **의심 ① (`71c343a2` · 안전)**: `stops_charge` 예외에 SoC 앞섬을 넣은 것이 진짜 과충전(BMS 가 맞고 적분이 틀린 경우)을 놓치지 않는가 · 예외가 다른 Power 알람의 충전 끝냄으로 번지지 않는가 · 창을 직전 표본에서 굴린 것이 한 번의 튐을 두 창에서 두 번 세지 않는가.
- **의심 ② (`f2ab470c`)**: 원인이 BMS 읽기만 바꾸고 팩 모델로 새지 않는가 · 원인을 걷으면 원상 복귀하는가 · 가상 장치 밖(실장치 빌드)에 원인 코드가 들어가지 않는가.
- **의심 ③ (`7e8e8de9`)**: 끊김 ↔ 원장 일대일 짝이 끊김이 겹치거나 4 s 경계일 때 오탐 · 누락이 없는가 · 로봇별 무언정지 기준이 새 누락을 만들지 않는가.
- **의심 ④ (`930772dd`)**: 충전 속도 변경 · 점검 대기 600 s 가 다른 드릴 · 시험의 시간 기대를 깨지 않는가.
- **의심 ⑤ (`b467777c`)**: 거리 근거(실은 외곽 N1 회전 필드 1.02 m + N8 몸체 0.6 m = 1.62 m < 2.0 m)가 관문 계산(`gate_node_pairs` · `gate_geometry::loaded`)과 맞는가 · 다른 시드 짝(K1 · 문 · 코너)도 실은 외곽에서 통과하는가.

### Lux (`client/`) — 커밋 9

| 커밋 | 무엇 |
| --- | --- |
| `28333eb4` · `2ab43b3c` | #465 지도 팝업이 지도보다 길지 않음(머리 · 조작 줄 고정 · 가운데 스크롤) · 지도 크기가 바뀐 뒤 팝업 다시 맞춤 |
| `6f250122` · `1f72f908` · `71ec8d14` | #465 `robot_charge_trip_late` 사유별 문장 · 넘겨받은 로봇 이름 · UUID 꼴 값 → 로봇 이름 · 타임라인 행 줄임 · 문 시험 단언 = 이름 |
| `19712467` | #465 가까운 노드 안내 — 후진 링크 · 전역 방향 링크의 끝 자세(관제 식 `endFacing`) |
| `8858115a` | #465 알람 띠 — 같은 알람이 두 번 들면 두 줄 · 키 번호 |
| `777f16fd` | #468 `robot_charge_waiting` 사유별 문구 세 언어 |
| `ef4dc966` | #468 레이아웃 · 배경 편집기 창 전체 · 지도 이름 겹침 정리 · 레이어 = 상태 줄 낱말 |

- **의심 ① (`28333eb4` · `2ab43b3c`)**: `LayoutCanvas` 의 `once('moveend')` · `once('postrender')` 대기가 효과 정리 뒤에도 남는다 — `pannedForRef` 로 거르지만 지도가 새로 만들어진 뒤 옛 map 으로 `panIntoView` 가 한 번 불릴 수 있는가 · `RobotPopup` 펼침 스크롤이 `row.offsetTop` = 스크롤 칸 기준이라는 가정 · 아주 작은 지도(높이 < 머리 + 조작 줄)에서는 그대로 넘친다.
- **의심 ② (`6f250122`)**: `robotNames` 가 모든 UUID 꼴 값을 로봇 이름으로 바꾼다 — 로봇 아닌 UUID(작업 · 임무 id)가 문장 값에 오면 앞 8 자로 줄어든다(지금 그런 문장은 없다) · `VARIANT_KEYS` 는 코드마다 손으로 적는 표 · 시간은 초 그대로(수백 초).
- **의심 ③ (`19712467`)**: `endFacing` 이 관제(서버) 판정과 같은 식인가 — 서버 코드와 대조해 달라.
- **의심 ④ (`8858115a`)**: 같은 알람이 두 번 들면 두 줄로 두는 것이 알람 동일성(도메인)에 맞는가.
- **의심 ⑤ (`ef4dc966`)**: 전면 화면 경로 정규식(`isFullScreenPath`) · 나가기 확인은 편집기 안 앵커 클릭만 잡는다(`navigate()` 호출은 못 잡음) · 겹침 정리로 관제 지도에서 이름이 빠지는 것(영역은 관제에서 정리 대상에서 뺌 = 점유 칩) · e2e 클릭 재시도 간격 [400, 600, 1000](OL 더블클릭 창 250 ms).
- **의심 ⑥ (`777f16fd`)**: 모르는 사유 값 = 기본 문장.

## 확인한 것 · 알려진 한계

- **Forge**: Windows 관제 fmt · clippy 기본 · `--all-features` · 시험 `--all-features` + 관제 DB 1,255 통과 · 실패 0 · 무시 6. 새 시험 셋 = 시험대 `a_robot_charging_in_a_dock_keeps_its_entry_node_clear` · `a_charge_at_its_target_ends_once_the_entry_node_is_free`(변경을 끄면 둘 다 실패) · `a_drive_held_behind_an_idle_robot_with_nowhere_to_go_is_taken_back`(거둠 1 + 거두지 않음 넷 · 거두기를 끄면 실패 · `stood_in_the_way` 를 끄면 통과). 200y = 충돌 0 · 충전 끝 미룸 경고 0 · 관제 틱 주기 초과 0.04 → 0.9 %(`core.allocate` 꼬리). **미확인 = WSL 전체 게이트 · 200x 의 168 분 뒤 구간(2 시간 판).**
- **E 드릴 재실행(Pulse 14:18 – 14:55 · 이 요청의 범위 밖 코드의 결함 — 맥락으로만)**: 장면 1 · 전체 대조 PASS · 장면 2 – 5 FAIL · 거두기 줄 0 회. ① 장면 2 — 끊긴 지 1.6 s(오프라인 문턱 10 s 전)인 CONDUIT-01 대신 CONDUIT-02 가 셀 1 을 받음 · 배정 까닭 로그 없음 ② 두 로봇이 자리를 맞바꾼 뒤 N3 양방향 통로에서 `traffic_ring`(서로 lane N3) · 관제 고리 풀기 뒤 0.2 s 만에 같은 고리 재형성 · 300 s 뒤 드릴 취소. 메인 다음 세션이 조사한다(ADR-103 D5 · D10). 리뷰가 이 고리를 만드는 코드 경로를 범위 커밋에서 보면 함께 적어 달라.
- **Pulse**: 충전 드릴 장면 A(점검 통과 뒤 대기 노드로 안 떠남) 원인 미확인 · E 드릴 장면 3 `FLEET_LINK_LOST` 를 관제가 한 번도 안 세움(다시 연결 직후 몰린 프레임에서 덮어 읽는다는 가설 미확정) · `capacity_ah` 모델의 SoC 앞섬 오탐은 run 3 한 판뿐 · 장면 1 – 5 가 모두 PASS 인 판은 아직 없음.
- **Lux**: #465 = tsc · eslint · vitest 647 · e2e 184 통과 · 1 건너뜀 · 실패 0 · React 키 경고 0 · 한계 = 오버레이 스크롤바 환경에서는 잘린 줄만이 더 있다는 표시 · `RobotPopup` · `SelfCheckSection` 은 이름 해석기를 넘기지 않음. #468 = vitest 648 · e2e 185 · axe 0 · 미확인 = 다크 화면(새 색은 모두 토큰). `lux/editor-polish` 는 실행 검사 전이라 다음 요청.
