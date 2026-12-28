# REQ-141 Forge — REQ-140 정정: 인계 기한 알람은 이미 있다

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #502 |
| 범위 | REQ-140 의 배경 ② 와 「알려진 한계」 첫 줄만 바로잡는다. 범위 · 렌즈 · 기준점은 REQ-140 그대로(`05b80554`) |
| 렌즈 | REQ-140 과 같음 |
| 배경 | REQ-140 은 「관제가 인계를 받지 못하는 세 길이 모두 경고 로그 한 번 또는 조용한 풀려남뿐」이라 적었다. 틀렸다 — `servers/fleet/src/runtime.rs` `watch_boot` 이 기한을 넘긴 인계 대기에 `fleet_handover_overdue` 를 이미 세운다(Lux #506 이 짚음 · 메인이 `handover.rs` 만 읽고 정함). |
| 기준점 | `05b80554` |

## 바로잡은 사실

- **설치 여럿(`Ambiguous`) · Solution 에 닿지 않음** — 관제가 계속 다시 묻는 동안 기한을 넘기면 `fleet_handover_overdue` 가 선다. 빈 것은 **이유**다(알람 문구에 어느 길인지 없음).
- **모르는 설치 id** — Solution `fleet_handover.rs` `choose` 가 맞는 솔루션 없음 → `HandoverNone` → 관제 `no_handover` 가 기다림을 끝내 「풀려남」으로 선다 → 기한 알람도 서지 않는다. **조용한 것은 이 길 하나**다.
- 고치는 방향(진행 중) = Solution 이 모르는 설치를 「원장에 없는 설치」(`NotFound`)로 거절 → 관제는 기다림을 이어 가고, 기한을 넘기면 마지막 거절 이유의 코드 하나(`fleet_handover_unknown_install` · `_ambiguous` · `_unreachable` · 이유 모름 = `_overdue`)를 세운다.

## 리뷰어에게

- REQ-140 의 걱정 ① 을 훑을 때 「알람이 없다」로 보기 전에 이미 있는 감시(부팅 단계 `run_state` · 기한 · `stand_fleet_alarm` · `judge_history_sink` · `note_fleet_event`)를 먼저 찾아 달라. 찾은 자리마다 「이유가 사람에게 닿는가」도 함께 본다.
