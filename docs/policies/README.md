# 주행 · 교통 정책 설명 페이지

코드를 열지 않아도 「어떤 문제가 있고, 어떻게 풀려고 하며, 어디까지만 풀리는지」를 그림으로 이해하기 위한 페이지 모음이다.

## 규칙

- 정책 하나 = 아티팩트 페이지 하나 + 목차 페이지 하나.
- 페이지의 절은 셋만: **문제 상황**(실제 사례 그림) · **해결 방법** · **한계**(안 풀리는 경우 · 비용과 위험). 페이지에 「아직 검증하지 않은 것」 · 「아직 확인하지 못한 것」 절도, 「실물에서 확인 안 함」류 문장도 두지 않는다(Master). 게시 전에 `h3` 제목까지 검색해 확인한다. 검증 근거는 이 문서에 적는다(TP-01 = 시험 TC-12 · 시뮬레이터 드릴 #531). 「지금 규칙 vs 바뀐 규칙」 절은 두지 않는다.
- 코드 · 설계 문서 · 시드를 직접 확인하고 쓴다. 좌표 · ID 는 실제 값이며, 시험 장면과 시드 중 어느 것인지 적는다. 확인 못 한 것은 「미확인」, 계획은 「계획」.
- 낱말은 사람들이 실제로 쓰는 말을 고른다. 낯선 번역어 · 내부 용어는 피하고, 꼭 필요한 용어는 처음에 풀어 적는다.
- 문장은 짧게. 그림으로 보이는 것은 글로 반복하지 않는다. 시간에 따라 바뀌는 정책은 단계 넘김 버튼.
- 수정은 기존 아티팩트를 갱신한다(새로 만들지 않는다).
- 모든 페이지는 한국어 · 영어 두 벌이며 처음에는 영어로 보이고 언어 버튼으로 바꾼다(`kit/figure.js` 가 버튼을 만든다). 글을 고치면 두 벌을 함께 고친다.
- 아티팩트 이름(HTML `<title>`)은 `TP-NN_이름`, 목차는 `TP-00_…` 로 시작해 목록에서 순서대로 보이게 한다.
- 분류 코드 `TP-NN`: 순번 · 재사용 없음. 소스 주석에는 코드만 두고 URL 은 이 파일의 표에만 둔다. 태그는 그 정책 페이지를 만들 때 핵심 판정 자리에 단다.
- 색 · 기호 = [style.md](style.md).
- 아티팩트 폴더: https://claude.ai/artifacts?folder=eaee3be6-8875-407e-b13d-77cfe2a11827 (게시한 페이지는 사람이 폴더로 옮긴다)
- 그림 방식 참고: https://claude.ai/artifact/1pmZWJsRDQCWGdHejrdUME

## 게시 목록

| 코드 | 정책 | 상태 | URL | HTML 원본 |
|---|---|---|---|---|
| (목차) | Probe 주행 정책 목차 | | https://claude.ai/artifact/Eix8n7wmdA7UGDf4MX1QMF | [index.html](index.html) |
| TP-01 | 마주 선 두 대는 한 대가 물러난다(후보 10) | 검증 | https://claude.ai/artifact/8tH79YWd93W4pq9ZDF9xrm | [TP-01.html](TP-01.html) |
| TP-02 | 갈 만큼만 길을 내준다(후보 01) | 검증 | https://claude.ai/artifact/NQHQHx9JDmNBSL6dKFwu7f | [TP-02.html](TP-02.html) |
| TP-03 | 한 자리에 한 대(후보 02) | 검증 | https://claude.ai/artifact/CEWmvN3R3Ef6CwUjM275Gc | [TP-03.html](TP-03.html) |
| TP-04 | 양방향 통로는 한 번에 한 방향(후보 03) | 검증 | https://claude.ai/artifact/Nq17Hwbxoe2ZduQk1etLDg | [TP-04.html](TP-04.html) |
| TP-05 | 교차로는 나갈 수 있을 때만 들어간다(후보 04) | 검증 | https://claude.ai/artifact/UV193Y3feqt9i9RA94gVHG | [TP-05.html](TP-05.html) |
| TP-06 | 길이 막히면 돌아간다(후보 08) | 검증 | https://claude.ai/artifact/CwFLtR33TwpujUEpa1hdoK | [TP-06.html](TP-06.html) |
| TP-07 | 일 없는 로봇은 비켜 세운다(후보 09) | 검증 | https://claude.ai/artifact/BmWDDQdzE2MswhwEfLi3KG | [TP-07.html](TP-07.html) |
| TP-08 | 로봇의 안전 감지 영역(후보 15) | 검증 | https://claude.ai/artifact/1vQJkCWjd28vJVK8pymXvc | [TP-08.html](TP-08.html) |
| TP-09 | 마주치기 전에 세운다(후보 06) | 검증 | https://claude.ai/artifact/HvGVPEWLunhjDHN1WcYxkc | [TP-09.html](TP-09.html) |
| TP-10 | 서로 물고 기다리는 것을 찾아낸다(후보 11) | 검증 | https://claude.ai/artifact/1WB61ECx8Lf9S9yAdVR9ML | [TP-10.html](TP-10.html) |
| TP-11 | 일이 끝나면 대기 자리로(후보 12) | 검증 | https://claude.ai/artifact/QLAio7jkmMZ2u728Z3e1sj | [TP-11.html](TP-11.html) |
| TP-12 | 충전기를 누구에게 줄까(후보 13) | 구현 | https://claude.ai/artifact/TJDLcr9m8xArsMymWWJrnP | [TP-12.html](TP-12.html) |
| TP-13 | 가장 빨리 끝낼 로봇 고르기(후보 14) | 검증 | https://claude.ai/artifact/3Qg4HaWxqNf8dcj5fWFtVw | [TP-13.html](TP-13.html) |
| TP-14 | 도크에서 나올 자리 잡아 두기(후보 05) | 검증 | https://claude.ai/artifact/3gpPWuzhXtEzyAcp611zJ8 | [TP-14.html](TP-14.html) |
| TP-15 | 세우지 말고 늦춘다(후보 07) | 구현 | https://claude.ai/artifact/KfbLvaF8GA71Sk1KedPQhR | [TP-15.html](TP-15.html) |
| TP-16 | 짐과 배터리에 맞춰 달리기(후보 16) | 검증 | https://claude.ai/artifact/5ctY6h7RqAGzFFVEZALJtZ | [TP-16.html](TP-16.html) |
| TP-17 | 방향은 지점에서만 바꾼다(후보 17) | 검증 | https://claude.ai/artifact/71bbGFEHcCqsFDXLzGYgEg | [TP-17.html](TP-17.html) |
| TP-18 | 길에서 벗어난 로봇을 다시 올린다(후보 18) | 검증 | https://claude.ai/artifact/MGdf49wsfem2ionBbFcdhL | [TP-18.html](TP-18.html) |
| TP-19 | 도킹(후보 19) | 구현 | https://claude.ai/artifact/PdDj2tWMzx9gUtfB2LWSXv | [TP-19.html](TP-19.html) |
| TP-20 | 문을 열고 지나가기(후보 20) | 검증 | https://claude.ai/artifact/AUj2HLe1eLZD1G7aR4PjdA | [TP-20.html](TP-20.html) |
| TP-21 | 곡선으로 돌기(후보 21) | 검증 | https://claude.ai/artifact/EpijuzYfw4kXwJ2SGmWW4b | [TP-21.html](TP-21.html) |
| TP-22 | 장애물을 피해 돌아간다(후보 22) | 계획 | https://claude.ai/artifact/3tU3ugT1354g82WWR4HCKx | [TP-22.html](TP-22.html) |

목차 페이지의 표는 `index.html` 이 원본이다. 새 페이지를 만들면 그 행에 링크를 넣고 이 표에도 적는다. 공통 파일은 `kit/` 이며 게시할 때 `kit/page.css` · `kit/figure.js` 를 함께 올린다(TP-01 은 `figure.js` 만). 미리보기는 `python -m http.server -d docs/policies`.

## 교통 케이스 카드 (게시하지 않음)

[TC.html](TC.html) = TASK-236 의 케이스 33 개. 22 개는 카드, 11 개는 위 정책 페이지로 잇는다. 카드의 원본 = `kit/cases.js`. 카드 하나 = 그림 둘(막히던 모양 · 지금)이고, 「지금」은 그 카드에 적은 시험이 단언하는 것만 그린다. 새 정책 페이지가 케이스를 그대로 보이게 되면 카드를 지우고 `DRAWN` 으로 옮긴다.

## 후보 (조사 2026-12-25 · develop bd34ad4b3 · 코드 읽기만)

상태의 「검증」 = 시험 코드가 있고 시뮬레이터 드릴의 합격 기록을 문서에서 읽었다. 이번 조사에서 시험 · 드릴은 돌리지 않았고 실물 로봇 검증은 없다.
`FC/` = `servers/fleet/src/fleet_core/`

| 후보 | 정책 | 상태 | 먼저 | 핵심 코드 | 근거 |
|---|---|---|---|---|---|
| 01 | 갈 만큼만 길을 내준다(허가 창) | 검증 | A | FC/node_holds.rs:368 | ADR-103 D2 |
| 02 | 한 자리에 한 대, 가까운 자리는 함께 잡는다 | 검증 | A | FC/traffic.rs:734 | ADR-103 D1 · ADR-105 |
| 03 | 양방향 통로는 한 번에 한 방향 | 검증 | A | FC/node_holds.rs:935 | ADR-103 D8 |
| 04 | 교차로 · 구역은 나갈 수 있을 때만 들인다 | 검증 | A | FC/traffic.rs:604 | ADR-103 D3 |
| 08 | 길이 막히면 돌아간다 | 검증 | A | FC/interrupts.rs:693 | ADR-103 D9 |
| 09 | 쉬는 로봇은 비켜 세운다 | 검증(일부 구현) | A | FC/give_way.rs:79 | ADR-097 |
| 10 | 마주 선 두 대는 한 대가 물러난다 **(시범 권장)** | 검증 | A | FC/give_way.rs:429 | ADR-103 D5 |
| 15 | 로봇의 안전 필드(마지막 방어선) | 검증(가상 스캐너) | A | core/probe-robot/src/field_set.rs:437 | ADR-079 · ADR-101 |
| 06 | 주행 그림자 | 검증 | B | FC/shadow.rs:151 | ADR-103 D4 |
| 11 | 서로 기다리는 고리를 찾고, 못 풀면 사람을 부른다 | 검증 | B | FC/stalls.rs:121 | ADR-103 D10 |
| 12 | 일이 끝나면 대기 자리로 | 검증(일부 구현) | B | FC/parking.rs:567 | ADR-104 |
| 13 | 충전기를 누구에게 줄까 | 구현 | B | FC/charging.rs:369 | ADR-085 · ADR-109 |
| 14 | 가장 빨리 끝낼 로봇 · 시간으로 고른 경로 | 검증 | B | FC/allocation.rs:162 | ADR-109 |
| 05 | 도크 입구를 쥐고, 충전 중에는 비워 둔다 | 검증 | C | FC/world.rs:948 | ADR-103 D8 |
| 07 | 세우지 말고 늦춘다(속도 상한 · 기본 꺼짐) | 구현 | C | FC/speed_cap.rs:367 | ADR-103 D12 |
| 16 | 짐과 배터리에 맞춰 달린다 | 검증 | C | core/probe-motion/src/drive_limits.rs:365 | ADR-099 |
| 17 | 방향은 노드에서, 한 번만 바꾼다 | 검증 | C | FC/interrupts.rs:141 | ADR-106 |
| 18 | 길에서 벗어난 로봇을 다시 올린다 | 검증 | C | FC/rejoin.rs:211 | ADR-107 |
| 19 | 도킹 | 구현 | C | FC/world.rs:948 | ADR-094 |
| 20 | 길 위의 문을 열고 지난다 | 검증 | C | FC/doors.rs:119 | ADR-102 |
| 21 | 곡선으로 돈다 | 검증 | C | core/probe-robot/src/curve.rs | ADR-096 |
| 22 | 장애물을 피해 돌아 나간다 | 계획 | C | 없음 | ADR-103 D6 · D7 |

### 문서와 코드가 다른 곳 (페이지는 코드를 따른다)

- ADR-103 D3 는 교차로를 「경로가 부딪칠 때만 한 대씩」이라 적었다. 실제 관제는 **구역마다 한 대**다(`servers/fleet/src/bin/serve.rs:2519` `BasicTrafficManager`). 뒤 조각으로 예정된 것인지는 미확인.
- ADR-103 D2 의 창 크기 현장 옵션은 없다. 상수 3 이다(`FC/node_holds.rs:17`).
- ADR · TASK-236 의 드릴 노드 ID 는 옛 시드 좌표다. 지금 지도 좌표로 쓰지 않는다.
- 지금 50 대 시드에는 문이 없다.

### 시범(후보 10)의 그림 재료

시험 장면 `entry_pair`(`FC/traffic_bench.rs:1469`)와 `facing_no_way_round`(같은 파일 1552). 노드 ID 와 좌표가 코드에 있다.

## 소스 태그 위치

각 함수의 문서 주석 끝에 `/// Policy TP-NN.` 한 줄이 있다.

| 코드 | 위치 |
|---|---|
| TP-01 | `FC/give_way.rs` `give_way` |
| TP-02 | `FC/node_holds.rs` `release_window` |
| TP-03 | `FC/traffic.rs` `node_holds` |
| TP-04 | `FC/node_holds.rs` `take_around` |
| TP-05 | `FC/traffic.rs` `way_out` |
| TP-06 | `FC/interrupts.rs` `reroute_blocked` |
| TP-07 | `FC/give_way.rs` `push_idle_blockers` |
| TP-08 | `core/probe-robot/src/field_set.rs` `set_at` |
| TP-09 | `FC/traffic.rs` `shadowed_out` |
| TP-10 | `FC/stalls.rs` `find_wait_rings` |
| TP-11 | `FC/parking.rs` `send_idle_to_wait` |
| TP-12 | `FC/charging.rs` `start_charge_cycles` |
| TP-13 | `FC/allocation.rs` `allocate` |
| TP-14 | `FC/node_holds.rs` `take_charging` |
| TP-15 | `FC/speed_cap.rs` `cap_speeds` |
| TP-16 | `core/probe-motion/src/drive_limits.rs` `drive_limits` |
| TP-17 | `FC/interrupts.rs` `may_change_course` |
| TP-18 | `FC/rejoin.rs` `judge_rejoins` |
| TP-19 | `FC/world.rs` `dock_entry` |
| TP-20 | `servers/robot/src/door_work.rs` `cycle` |
| TP-21 | `FC/world.rs` `closed_for` |
| TP-22 | 아직 없는 기능이라 태그 없음 |
