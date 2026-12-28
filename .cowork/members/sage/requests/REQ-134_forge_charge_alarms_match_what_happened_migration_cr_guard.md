# REQ-134 Forge — 충전 경보가 실제와 맞게(일하는 로봇의 충전 대기 · 여정 도착 잔량 예측 · 해제 문턱) · 마이그레이션 CR 빌드 차단

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #499 |
| 범위 | Forge 커밋 둘 — `34e1fa8a` · `430608e5`(아래 표) · 경로 `servers/fleet/src/fleet_core.rs`(`charge_waiting_alarm` · `arrival_soc` · `watch_charge_trip` · `TRIP_ARRIVE_CLEAR_SOC` · 시험 셋) · `servers/fleet/build.rs` · `servers/solution/build.rs`. 대조 기준 = ADR-085(충전 · 여정 감시) · TASK-220 §안정 기준 100d 문단(⑤ 가짜 경보) · 도메인 원칙 무언정지 금지(의도되지 않은 멈춤 = 알람 · 가짜 경보도 결함) |
| 렌즈 | 가짜 경보와 놓친 경보의 균형(빼는 조건이 진짜 문제를 가리지 않는가) · 배터리 소진 쪽 안전(예측을 덜 비관적으로 바꾼 만큼 늦게 알리는 경우) · 히스테리시스 경계 · 시험이 장치를 지키는가(변이) · 빌드 스크립트가 다른 OS · 경로에서 거짓 실패를 내지 않는가 |
| 배경 | 100 대 기준선 판 100d(#493)를 판 전체 사건 기록으로 판정 → ⑤ 불통과: `robot_charge_waiting` `no_free_charger` 46 건 중 43 건이 일하던 로봇 · 38 건은 빈 충전기가 있었다 · `robot_charge_trip_late` 「도착 잔량 부족」 34 건 중 실제로 12 % 아래 도착 0(예측 소모 ≈ 실제의 2 배) · 경계에서 5 초마다 켜졌다 꺼짐. CR 차단 = 메인 checkout 의 `0020` 만 CRLF 로 남아 좌석 빌드와 체크섬이 갈렸다(#496 두 좌석이 같은 함정) |
| 기준점 | `1d6aeeef` — develop · 메인 #496 마감 |

## 커밋

| 커밋 | 무엇 | 결정 |
| --- | --- | --- |
| `34e1fa8a` | ① `charge_waiting_alarm` 이 임무에 묶인 로봇(`mission_robot`)을 뺌 — 낮은 로봇은 새 일을 안 받으므로(`needs_charging`) 일을 마치면 충전, 대기 시계는 일이 끝날 때부터 ② `arrival_soc(soc, drive, stand, eta, pace)` = 경로 시간 × 주행 방전율 + (경로 시간 × (속도 배수 × 1.5 − 1)) × 대기 방전율 · 대기 방전율을 못 읽었으면 주행 방전율(옛 식과 같은 값) ③ 짧은 여정 경보는 `TRIP_ARRIVE_CLEAR_SOC`(0.14) 이상이어야 풀림 | ADR-085 · TASK-220 100d |
| `430608e5` | 두 서버 `build.rs` 가 `migrations/*.sql` 에 CR 바이트가 있으면 파일 이름과 함께 빌드를 멈춤(저장소는 `* text=auto eol=lf`) · 개발 원장 `probe_fleet` · `probe_fleet_test` 의 0020 체크섬을 LF 판으로 맞춤(git 밖) | 세션 로그 #499 ③ |

## 의심

- **① 빼는 조건**: 임무에 묶였지만 실제로는 일을 진행하지 못하는 로봇(보류 · 사람 확인 대기 · 끝나지 않는 임무)이 낮은 잔량으로 오래 머무는 경우 — 이 경보가 빠진 뒤 그 로봇을 무엇이 알리는가(보류 경보 · 로봇 배터리 경보 · 정체 경보). `mission_robot` 이 끝난 임무에서 늦게 지워지는 길이 있는가.
- **② 예측식**: 대기 방전율 학습(`stand_drains` · 이동 비율이 낮을 때 섞음)이 실제 정지 소모를 과소평가하는 경우(예: 짧게 선 표본만) · 속도 배수가 클 때(배터리 반속) 늘어난 시간 전체를 대기 방전율로 보는 것이 실제 로봇(기본 부하 + 속도 비례)에서도 안전한가 · `(pace × TRIP_SLACK − 1).max(0)` 의 경계.
- **③ 히스테리시스**: 「진척 없음」(`Stalled`)에서 「잔량 부족」(`Short`)으로 바뀌는 판정 사이에서 해제 문턱이 맞게 고르는가 · 경보가 풀린 뒤 곧바로 다시 서는 경우.
- **④ `build.rs`**: `read_dir` 실패 · 비 UTF-8 경로 · `.sql` 이 아닌 파일 · 하위 폴더가 생기면 · Linux · macOS 빌드에서 거짓 실패가 없는가 · `rerun-if-changed=migrations` 가 파일 내용 변경에도 다시 도는가.

## 알려진 한계

- 고친 경보가 실제 판에서 맞게 서는지는 100e(같은 조건 · 이 코드)로 다시 판정한다 — 이 요청 시점 미실행.
- 게이트 = Windows fmt · clippy 관제 `--features serve` `-D warnings` · 두 서버 clippy · 관제 serve 1,332 / 0 · 원장 시험 7(`probe_fleet_test`). WSL 게이트 · macOS 미실행.
