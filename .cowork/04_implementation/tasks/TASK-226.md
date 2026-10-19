# TASK-226 — 곡선 링크: 꺾임을 호로 그리고 로봇이 멈추지 않고 돈다

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#321)** — S0 Done(ADR-096 Accepted) · S1a 핵 `751de1da` · S1b 계약 `90365336` · **S3 Done**(Pulse `96e1c745` · `afcb3798` · merge #321) · **S1c-1 Done #322**(콘솔 wasm 경로 · 곡선 그리기 · 노드 따라 옮기기 · 링크 카드 길이 · 반경 — §4) · 다음 = S1c-2 도구 → S1c-3 제어점 → S2 |
| 담당 | Forge + Lux + Sage · 로봇 추종 = Pulse |
| Milestone | MS-005 · MS-007 |
| Intent | INT-002 · INT-004 |
| 유래 | Master 10-16(볼트 증언 M19 – M21) 「꺾임은 호로 그려 로봇이 멈추지 않게(택타임) · 공간이 있으면 교행 · 교행 통로 사이에 곡선 턴 길」 · 「표현할 수 없다면 표현 가능하게 만들고 올게. 기본 기능이거든」 → #317 사전조사 확인에서 저장소에 Task 가 없음을 확인 · 계획 「모두 제안대로」 |
| 관련 | ADR-094 D3(링크 속성 = 자세 · 회전 허용 · 정밀) · ADR-072(링크 = 한 방향) · ADR-075 기하 검사 · ADR-087(레이아웃 꾸러미) · 이월 B88 · [TASK-220_gaps.md](TASK-220_gaps.md) P1 · TASK-220 S1(호 모드) |

## 1. 목표

경로망의 꺾임을 호 링크로 그릴 수 있고, 승격 검사가 호를 호로 판정하며, 로봇이 호 위에서 멈추지 않고 달린다.

## 2. 지금 (#317 확인)

- `RouteLink` 에 형상 칸이 없다 — 링크 = 직선 선분(`core/probe-world/src/entity.rs` · 게이트 `Seg`).
- 생성기가 확장 칸 `x_arc` 로 호를 내면 서버 저장은 남기지만 편집기 저장 · World IR 조립에서 버려진다(B88 · `world_ir.rs`). 승격 검사는 호를 현으로 읽어 `links_not_crossing` 이 50 대 시드에서 227 쌍 실패한다.
- 차동 로봇은 각도 오차가 `depart_rad` 를 넘으면 제자리에서 돈 뒤 출발한다(`path_follower.rs` `compute_nonholonomic_velocity` · `25a7a657`) — 지금은 호를 그려도 택타임 이득이 없다.

## 3. 조각

| # | 내용 | 몫 | 확인 |
|---|---|---|---|
| S0 | ADR — 호의 표현(링크의 형상 칸: 중심 · 반경 · 방향 또는 접선 각 · VDA5050 엣지 `trajectory` 와의 관계) · 끝점 접선 연속 규칙 · 판정(길이 · 교차 · 회전 반경 · 교행 · 벽) · 추종(호 위 속도 · 횡가속 한계) | 메인 | ADR |
| S1 | 계약 칸 · 저장 검증 · 편집기 그리기 · 항목 모르는 키 보존(B88) · World IR · 레이아웃 꾸러미 | 메인 | 왕복 시험 · 편집기 |
| S2 | 게이트 기하를 호로 — `links_not_crossing` · `turning_radius_fits` · `two_way_link_wide` · `parallel_links_spaced` · `links_avoid_walls` | 메인 | 망가뜨림 시험 |
| S3 | 로봇 추종 — 호 구간을 멈추지 않고 · 구동별(차동 · 조향 · 메카넘) · 이탈 감시의 기준선이 호 | Pulse | 추종기 시험 · 실기 전 시뮬 |
| S4 | 드릴 — 호가 있는 시드에서 이동 시간 비교(직각 대 호) | 메인 + Pulse | 개발 스택 |

## 4. S1c-1 구현 기록 (#322)

- **커널** — `Nurbs::with_ends`(곡선을 새 끝점으로 옮기는 닮음 변환 = 회전 · 균일 배율 · 이동 · 끝점 정확 · 가중치 · 매듭 그대로 · 끝이 한 점이면 `None`).
- **wasm** — `probe-world` `wasm` 기능에 `curvePolyline` · `curveFacts` · `curveWithEnds`(ADR-096 D5 「TS 로 다시 쓰지 않는다」). 생성물 = `client/src/wasm/probe-world/`(`npm run gen:wasm` = `wasm-pack` · 커밋 · 378 KB · gzip 149 KB) · **원본 해시 시험** = `client/scripts/wasmSource.test.ts`(`probe-world` · `probe-math` 의 `Cargo.toml` + `src/**/*.rs`, 시험 파일 제외 · CRLF → LF) · vitest 준비 파일이 같은 모듈을 디스크에서 올린다. 앱 = 첫 렌더 전에 로딩(실패하면 로그 · 곡선은 직선으로).
- **편집기** — 곡선 링크 = 커널 다각선(5 mm)으로 그림 · 짝 링크 비켜 그리기 · 화살촉도 곡선을 따름(`linkDrawing` 이 점 목록) · 히트 = 그린 선. **노드 이동 = 편집 기록 `run` 한 곳에서 `withFollowingCurves`**(캔버스 끌기 · 카드 좌표 · 정렬 모두 · 같은 묶음이라 되돌리기 함께). 링크 카드 = 곡선 길이 · 최소 반경 · 읽을 수 없으면 그 규칙.
- 검증 = vitest 474(새 5) · e2e 「a curved link draws along its curve…」(반경 200 m 사분원 · 곡선 위 클릭으로 고름 · 314.16 m / 200.00 m · 노드 좌표 입력 → 저장 통과 · 서버 곡선 끝 = 새 노드) · 편집기 · 관제 지도 e2e 56 통과 · 운영 빌드 wasm 자산.
- 남은 것 = S1c-2 그리기 도구(모서리 둥글리기 · S자 · 자유) · S1c-3 제어점 끌기 · S2 관제 · 승격 검사.

