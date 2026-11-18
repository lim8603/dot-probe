# TASK-247 — 콘솔 화면 정리 (모아 둔 화면 결함 B147 · 리뷰 2026-11-11 2부 · 3부)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#439)** — §0 Done(Lux #441) · §A A2 · A4 · A5 · A6 · A8 · A9 Done · A1 · A3 · A7 = 고침 뒤 큰 맵 화면 확인만 · §B B1 · B3 · B4 · B5 Done · B2 = 공통 셸 재설계 때 · §C C1 · C2 · C4 · C6 Done · C3 일부 · C5 남음(OrderDialog 단계 나누기 = Master 결정 대기) · §D D1 · D2 · D4 Done · D3 거절 사유 Done(나머지 필드 = 그 화면을 손질할 때) · 남은 일 = C3 · C5 · 큰 맵 확인 · 전후 사진첩을 Master 에게 한 번(Master #441 「너무 많으니 적당히 고친 후에 내가 보자」) · 대조 = Lux #461 |
| 담당 | Lux(프런트엔드 좌석 · worktree `dot-probe-lux`) · 서버 계약 조각 = 메인 · 검증 = Sage |
| Milestone | MS-007 Solution Client |
| Intent | INT-005 |
| 연결 | 이월 B147(🔼 이 Task 로 승격 #439) · TASK-246 S1 · TASK-214(콘솔 구현 몫 — 이 Task 와 따로 둔다) · 이월 B20(로봇 알람 번역) · 리뷰 [`review_2026-11-11_001.md`](../../members/sage/reviews/review_2026-11-11_001.md) |
| 근거 | Master #384 · #418 · #424 · #426 「GUI 는 나중에 따로」 → #436 「프론트엔드만 담당하는 담당자」 → #439 「리뷰 내용도 프런트엔드 전담 좌석의 업무로 가져갈 수 있게 정리하자」 |

## 1. 왜

- 기능 개발 동안 화면 결함은 고치지 않고 B147 에 모았다(Master #384). 프런트엔드 좌석이 생기면서 그 목록이 일감이 된다.
- 리뷰 2026-11-11(Gemini · 기준점 `ad4ee8d6`)은 화면이 어수선한 원인을 코드로 짚었다. 그 뒤 `client/` 의 변경은 wasm 산출물 둘뿐이라 지적은 지금 코드에도 맞다(#439 확인). **판정의 정본은 보고서의 「처리」 절(메인 #430)이다** — 보고서 본문에는 틀린 판정(U2 영향 서술 · U4)과 틀린 경로(`components/MasterDetailShell.tsx` → 실제 `components/CrudTable/MasterDetailShell.tsx`)가 있으므로 줄 번호 · 경로는 착수 때 현재 코드로 다시 찾는다.
- 화면은 운영자가 관제를 보는 창이다. 알람과 멈춤이 사람에게 보이는 것까지가 「무언정지 금지」다(`domain_principles.md`).

## 2. 지켜야 할 것

- 규칙 = `frontend_ux_conventions.md`(한 줄 규칙 39) · `design/design-protocol.md` · 아이콘 = `design/icon-map.md`. 시안은 참고이고 계약 · 기존 관용구가 먼저다(Master #198 — 통일성 판단은 AI 몫).
- `client/` · `design/` 만 고친다. 서버 API · 생성물(`openapi.json` · `generated*.ts` · wasm)이 필요하면 메인에 요청한다(TASK-246 · `dev_environment_guide.md` §2-5).
- 조각마다 tsc · eslint · vitest 에 더해 **화면을 브라우저(Playwright)로 연다** — 훅 순서 오류는 세 게이트가 모두 초록이어도 화면을 통째로 죽인다(`dev_environment_guide.md` §4).
- 토큰(`client/src/theme/tokens.ts`)을 바꾸는 조각은 화면 전체에 번지므로 조각 하나로 묶고, 바꾸기 전 · 뒤 스크린샷을 남긴다.

## 3. 조각

### §0 현황 사진첩 (기준선 · Lux 제안 #441 → 메인 #439)

- e2e 서버 + 시드로 모든 화면(목록 · 상세 · 편집 · 다이얼로그 · 관제 · 라이트/다크)을 Playwright 로 찍어 한 페이지로 묶어 Master 에게 — 「전체가 엉망 · 어디서부터 막막」(Master #441)에 대한 답은 전체를 한 번에 보이는 것이 먼저다.
- 같은 실행에서 리뷰 3-A 의 셈(테두리 · 회색 배경 · 하드코딩 글자 크기 · 색)을 같은 방법으로 세어 기준선으로 남긴다 — §5 의 「줄어든 수」와 조각마다 전후 사진의 바탕.
- 서버 · 계약 변경 없음 · 판 스택 불필요(측정 창 밖에서 실행).

### §A 화면 결함 (B147 ① – ⑦ · Master 가 판 · 드릴 중에 본 것)

재현 조건 = 세션 로그 #424 §콘솔 · #426. 서버가 그 뒤로 바뀌었으므로 먼저 재현부터 한다.

| # | 결함 | 출처 |
|---|---|---|
| A1 | 솔루션 콤보박스에서 다른 솔루션을 골라도 전환되지 않고 앞 솔루션 위에 겹쳐 그린다(Master: 예전부터) — **고침 `586696f2`(Lux #450 · merge `b1c0dfa5` · 원인 = 콘솔 `FleetMap` `renderKey` 고정 · e2e 「overlay after map still draws zones」) · 남음 = 큰 맵 화면 확인** | B147 ① |
| A2 | 로봇 방향 화살표가 안 보인다 — **이미 고쳐짐 `e745f5b5`(#424 · 11/09 · `LayoutCanvas.tsx` 원반 위에 화살표)** · 재현 때 확인만(Lux #441 지적) | B147 ② |
| A3 | 영역이 안 보이고, 표시 옵션 체크가 지도에 영향이 없다(노드를 꺼도 점이 남는다) — **고침 `586696f2`(A1 과 같은 원인 · Lux #450) · 남음 = 큰 맵 화면 확인** | B147 ③ |
| A4 | 휠 확대 · 축소가 안 된다 — **고침 `145c2a7c`(Lux #452 · 표시 옵션 · 검색 패널이 모달이라 보이지 않는 바탕이 휠을 가로챔)** | B147 ④ |
| A5 | 되감기 바 — 시작 · 종료 시각 · 사건 표시 자리 · 시간이 지나면 막대가 버퍼 길이(600 s)와 상관없이 한쪽으로 몰린다 — **고침 `3b0c63be`(Lux #452 · 막대가 녹화가 실제로 든 범위를 잼)** | B147 ⑤ · #426 |
| A6 | e2e 가 개발 DB 에 남긴 솔루션(`demo-1층-운영` · Running)이 첫 화면으로 골라진다 — e2e 를 따로 띄우는 것(TASK-246 S0)으로 원인은 막히고, 남은 데이터 정리 + 첫 화면 고르는 규칙을 본다 · **데이터 정리 Done #442(메인 · Master 「퇴역 · 50 대 맵으로 교체」)** — `demo-1층-운영` 퇴역(SQL · 라이브 삭제는 API 가 막음) · 지난 판이 남긴 `secondary_battery_200` 의 Running 은 시드 도구가 API 로 정지 · 개발 데모 = `secondary_battery_050`(띄우는 법 = `run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -Roster storages/seeds/secondary_battery_050/roster.toml -SwInstanceId f0d98058-…` → `deploy/seed_reference.py storages/seeds/secondary_battery_050 --fleet http://127.0.0.1:21061 --start`) · **첫 화면 규칙 Done `cfe006c5`(Lux #448)** = 이 브라우저가 기억한 층 → 관제 주소를 아는 첫 층(실운영 먼저 · 이름순) → 첫 층 · 관제 응답을 기다려 고르지 않음(응답 뒤 화면이 건너뜀) | B147 ⑥ |
| A7 | 지도에 노드 번호 · 교차로 구역이 보이지 않아 운영자가 위치를 짚을 수단이 없다 — **고침 `586696f2` 뒤 노드 · 교차로 이름표가 그려짐 + 배율별 밀도 `f5484ce0`(Lux #450) · 남음 = 큰 맵 화면 확인** | B147 ⑦ |
| A8 | 관제가 콘솔 토큰을 믿지 않을 때(서명 키가 다름) REST 가 401 → 토큰 새로 받기 → 새 토큰도 401 을 주기마다 되풀이 · 화면엔 말이 없음 — **재현 = Lux #461 e2e 기록(28 초에 새로 받기 4 번) · 고침 `f94d1220`**: `fetchWithSession` 이 서버별로 「새로 받은 뒤에도 거절된 토큰」을 기억해 같은 토큰이면 다시 받지 않음(다른 이유로 토큰이 바뀌면 한 번 더) | 메인 #458 관제 로그 「invalid token」 · Lux #457 ⑫ |
| A9 | 관제가 핸드셰이크를 401 로 거절하면 브라우저는 1006 만 받아, 같은 토큰으로 2 초마다 끝없이 다시 연결 · 칩은 「연결 중 ↔ 끊김」 — **재현 = 같은 기록의 `HTTP Authentication failed` · 고침 `f94d1220`**: 열리지 않고 닫힌 소켓은 같은 토큰으로 관제 `/status` 를 물어 401 이면 한 번 새로 받아 곧바로 다시 엶 · 새 토큰도 거절되면 칩 「관제 서버 인증 거절」(warn) + 30 초 간격 · 다시 받지 않음 | 같음 |

### §B 공통 셸과 토큰 (리뷰 3부 Step 1 · 2 — 적은 고침으로 모든 화면에 번지는 것)

| # | 무엇을 | 근거 |
|---|---|---|
| B1 | `MasterDetailShell` 상세 영역의 회색 박스(`bgSubtle` · 테두리) 제거 → `Divider` + 여백 — 관리 화면 10 여 개의 「카드 속 회색 상자」 · **Done `fecccfbf`(Lux #441)** | 3부 원인 1 · 규칙 8 |
| B2 | `MasterDetailLayout` 열 너비 — 목록 452 px 고정 + 오른쪽 440 px 가 함께 열리면 가운데 상세가 약 300 px 로 눌린다 → 목록 축소 · 오른쪽 패널이 열리면 목록 접기 또는 Drawer · 설비 화면은 가운데가 최소 너비 밑이면 셋째 열을 Drawer 로 이미 옮김 · **판정 #450(Lux) = 규칙 9(목록 452 px) 유지 · 개정 제안 없음** — 1440 사진첩에서 목록 열 서넛이 알맞고 상세 675 px · 셋째 패널은 설비가 이미 서랍(근거 = Lux 세션 로그 #450 ⑩) · 남았던 몫 = 목록 452 px 고정 → 공통 셸 재설계에서 사진첩과 함께(#448) | 3부 원인 3 |
| B3 | 글자 크기 15 단계(10 – 16.5 px · 0.5 px 간격) → 다섯 단계 · 하드코딩 글자 크기(텍스트 15) 제거 · **다섯 단계 Done `4fef2ac0`(Lux #441)** · 남은 하드코딩 글자 크기는 대부분 관제 화면 파일이라 §C 관제 조각에서(#448) · **관제 화면 글자 크기 토큰화 `0bf1c6dd`(Lux #450)** · 남은 둘 = 로그인 브랜드 큰 글자 38 · 26 px(의도 · Lux #452) | 3부 원인 2 · 3-A |
| B4 | 섹션 여백 토큰 추가(24 · 32 px) — 지금 `spacing` 이 20 px 에서 멈춘다 · **Done `4fef2ac0`(Lux #441)** | 3부 원인 2 |
| B5 | 토큰 밖 색(UI 31 곳 — `robotStatus.ts` 보라 · `KpiStrip` 주황 · `LoginPage` 다크 색 등)을 토큰으로 · #448 실측 = 토큰 밖 색 68 곳 · 14 파일 · 대부분 관제 화면 파일 → §C 관제 조각에서 · 로봇 모드 색(수동 보라 · 정비 청회색)은 규칙 39 의 네 뜻 밖이라 그 조각에서 판정 · **진행 #450(Lux) = 68 → 46 `0bf1c6dd` · 로봇 모드 색 = IEC 60073 근거로 유지 + 토큰 `mode-manual` · `mode-maintenance` · `zone-wait`(정본 `tokens.json`) · 46 → 3 `e53678bb`(Lux #452 · 지도 캔버스 · 그리기 편집기 · 로그인) · 남은 셋 = 꺼진 칸 빗금(두 테마 공용 중간 회색) · 개발자 프레임 시간 표시줄 2(의도) = Done** | 3-A · 규칙 39 |

다섯 단계의 값(리뷰 안 = 18 · 14 · 13 · 12 · 11 px)은 제안일 뿐이다 — 좌석이 지금 화면에 대 보고 정한다.

### §C 화면별 구조 (리뷰 3부 Step 3 · 4 · 원인 1 · 4 · 5)

| # | 무엇을 | 근거 |
|---|---|---|
| C1 | 카드 안 이중 테두리 걷기 — `SettingsView` · `PromotionGatePanel` · `ProtocolBodyEditor` · `EquipmentPortsField` · `AgentDiscoveryPanel` · `RobotPopup` · `SoftwareView` 탭 안의 탭 · **일부 #450 = `RobotPopup` `99774a58`(`lux/cards` · merge = 다음 메인 세션) · **나머지 화면 Done `dd95bdfd`(Lux #452 · 설정 안쪽 상자는 #444 `1a19de01`)** | 원인 1 · 규칙 8 |
| C2 | 상세 화면의 점진적 공개 — `RobotsView`(속성 16 개 평면 나열) · `SolutionDetailView` · `RobotPopup`(폭 214 px · 섹션 9 개)은 핵심 상태 몇 개 + 접는 「고급」 · 운영자 화면의 내부 키(`batch_prefix.*`) · **일부 #450 = `RobotPopup` `99774a58`(C1 과 같은 커밋) · 나머지 Done `0d157084`(Lux #452 · 로봇 타입 · 솔루션 구성)** | 원인 5 |
| C3 | `Chip` 줄이기 — 한 행에 색 있는 상태 하나 · 중립 메타데이터는 보조 텍스트 — **일부 `b897ff58` · `3b3ae30a`(Lux #452 · 칩 141 → 127) · 개수 칩 열둘 = 공통 `CountChip` 회색 한 꼴 `b767462d` · `efb77821`(Lux #461 · primary 외곽선은 「선택됨」 바탕을 받아 고른 것처럼 보였음 · 규칙 1 · 39) · 관제 설정 축 칩 다섯 걷음 · 127 → 115** · 남은 칩 = 상태 · 선택 · 필터 · 지울 수 있는 값 · 고정 목록 낱개(솔루션 구성 탭 = 속성 값의 낱개라 그대로 · 판정 Lux #461) · 화면 확인 = 측정 창 뒤 사진첩 | 3-A · 3-C Step 3 |
| C4 | 관제 화면 위의 띠 · 부유 레이어 아홉(솔루션 바 · `KpiStrip` · `WorldSwapBand` · 시드 배너 · 맵 툴바 · 미니맵 · 로봇 팝업 · 되감기 바 둘 · `OperationsPanel`) — 위쪽 띠 하나로 · 부유 컨트롤의 모서리 · 배경 통일 · **Done `5fbda45a`(Lux #450 · merge `3ad45cc1`) · 미확인 = 큰 맵 화면(시드 안내 · 세계 교체 띠 · 되감기 표지 — 데모 스택 때)** | 원인 3 · Step 4 |
| C5 | 다이얼로그 스크롤 — `OrderDialog`(1,142 줄 · 스크롤 영역 셋)를 단계로 나누거나 JSON 편집기를 분리 · `FormDialogFrame` 의 `dividers` · `ReservationDialog` · `BackgroundAddDialog` · `FleetSettings` — **`FleetSettings` Done `95487ba1`(Lux #461 · 칸마다 테두리 카드 → 속성 행 · 두 묶음 · 설명 · 범위는 툴팁 · 장식 색 아이콘 · 칩 걷음 · 사진첩 사진 `fleet-settings` `eb1c16a1`)** · 판정(Lux #461): `dividers` = 제목 · 본문 · 버튼 줄 구분선이라 그대로(규칙 11 이 막는 것은 본문 길이) · `ReservationDialog` 본문 약 280 px · `BackgroundAddDialog` 약 350 px = 이미 두 칸씩 묶여 넘치지 않음 · 남음 = `OrderDialog`(Master 결정 대기) · 화면 확인 = 측정 창 뒤 | 원인 4 · 규칙 11 |
| C6 | 버튼 규칙 — `LoginPage` 보조 버튼 · `OrderSimulationView` 「+ 예약 추가」 · `PromotionGatePanel` 행 안 색 버튼 · `OrderDialog` · `RewindBar` 의 손수 만든 탭 · 버튼 — **Done `70cf200c`(Lux #452)** | 원인 5 · 규칙 38 · 39 |

C4 · C5 는 화면 동작이 바뀌는 조각이라 시작 전에 디자인 창구(`design/design-context.md`)에 안을 올릴지 좌석이 판단한다.

### §D 계약이 있는데 화면이 안 쓰는 칸 (리뷰 2부 · 처리 절 판정 그대로)

| # | 무엇을 | 판정 · 몫 |
|---|---|---|
| D1 | 로그아웃이 `POST /auth/logout` 을 부르지 않는다 — best-effort 로 부르고 실패해도 로컬 정리(서버는 무상태 응답 · 토큰 폐기 없음) — **Done `b4f4828a`(Lux #452)** | U2 · #430 에 메인 몫이던 것을 이 좌석으로 옮김(#439) |
| D2 | 관제 `POST /orders` 의 손으로 쓴 타입(`orderApi.ts`) → 생성 타입 | U5 ② · 메인 몫(경로 등록 · `generatedFleet.ts` 재생성) **Done `0831a8b2`(#439)** → Lux 가 손 타입을 걷는다(생성 타입 = `SubmitOrderBody` · `SubmitOrderReceipt` · `ConsoleOrderKind`) · **Done `4e594098`(Lux #452)** |
| D3 | 화면에 안 보이는 DTO 필드 — `DriveLimitsLive.load_mass` · `Payload.max_exposure_secs` · `WorkInstructionPack.zone_binding` · `OrderLive.rejection_reason` · `type_swapped_from` · 감사 필드 · 시뮬레이션 잡 수정 · 삭제 · 비활성화 — **거절 사유 Done `195e5bec`(Lux #452)** | U6 · 어떤 필드를 보일지는 그 화면을 손질할 때 정한다(`rejection_reason` 은 운영자가 거절을 알아야 하므로 먼저) |
| D4 | 로봇 알람 코드의 콘솔 번역 — 로봇 알람 카탈로그 169 종(#439 셈 · `core/probe-robot/src/alarm.rs` · Emergency 38 · Danger 23 · Critical 11 · Warning 90 · Caution 7) 중 번역 1 종(`RT_TICKS_LATE`) · 나머지는 영문 원문 · 등급이 높은 것부터 — **Done 169/169 `8d069266` – `90279e33`(Lux #452 · 카탈로그에 코드가 늘면 문장이 생길 때까지 시험이 실패)** | 2-B · 이월 B20 의 남은 몫 · 낱말은 메모리 `korean-wording` 과 기존 `fleet.json` 관례를 따른다 |

이미 다른 Task 가 가진 것은 여기 넣지 않는다: 관제 걸쇠 비상정지 표시 · 해제 = TASK-203 S5(U1) · 정지 배너의 `*` 칸 = PROP-003 ② 디자인 요청(U3) · TASK-214 의 A1 · A2 · B0 – B5 · TASK-191 · TASK-201 · 202 · 234 의 콘솔 몫(2-B 표 = 착수 때의 코드 현황 지도로 쓴다).

## 4. 순서

§0(사진첩 · 기준선 · Done) → **§B 바탕**(글자 단계 · 여백 토큰 · 공통 셸 둘 — 뒤 조각의 바탕) → **사진첩 진단 상위 꼴**(§C · 관제 먼저) → §A 동작 결함은 사이사이에 → §D. Master 검수는 조각마다가 아니라 **어느 정도 되었을 때 전후 사진첩 한 번**(요약 몇 줄 + 사진은 근거 · Master #441 「너무 많으니 적당히 고친 후에 내가 보자」). merge 는 조각마다 `lux/*` 그대로. 그 앞에 TASK-203 S5 의 「걸린 비상정지 표시 · 해제」(리뷰 U1 · 무언정지 금지)가 먼저 온다(#439). D2 는 메인의 서버 조각이 들어온 뒤. 조각 하나가 끝날 때마다 `lux/*` 브랜치로 메인에 merge 를 요청한다(TASK-246 §4 의 첫 왕복).

## 5. 확인 (끝났다고 말할 조건)

- §A 일곱이 재현되지 않거나, 재현되지 않는 이유가 기록됐다.
- §B · §C 는 바꾸기 전 · 뒤 스크린샷이 조각마다 있다.
- 리뷰 3-A 의 셈(테두리 · 회색 배경 · 하드코딩 글자 크기 · 색)을 같은 방법으로 다시 세어 줄어든 수를 남긴다.
- 클라이언트 게이트(tsc · eslint · vitest) + e2e(따로 띄운 서버 · `dev_environment_guide.md` §2-5) 초록.
