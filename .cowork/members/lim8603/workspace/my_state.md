# My State — lim8603

> 개인 작업 상태 인덱스 — 내 세션의 AI가 가장 먼저 읽는 개인 문서. **현재 + 포인터만 유지**한다. 과거 세션 누적분은 [state_archive.md](../../../06_evolution/state_archive.md) `## my_state.md 이관분` 참조.

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 이름 | lim8603 |
| 역할 (Role ID) | Master (프로젝트 오너) |
| 활성 Milestone | **MS-007 Solution Client — In Progress** — #112 **이월 A2 + A7 해소**. 〔A7 = ADR-030〕 조직을 **순수 라벨**로 확정하고 현장 데이터 8종에 스레딩. 대상은 목록이 아니라 원칙(*현장·고객 것인가 벤더 카탈로그인가*)으로 갈랐고, 그래서 로봇·페이로드는 **개체에만** 붙는다. 전부 nullable + `RESTRICT`, 사용자만 **폼 필수**(되돌리기 쉬운 방향). 지울 수 없는 라벨엔 비활성이라는 갈 곳을 주고, 삭제 거부는 **무엇이 몇 건 막는지**를 화면에 적는다. 〔A2 = ADR-029〕: Fleet WS `/ws` 인증(ADR-029). 브라우저 WS 는 헤더를 못 실으니 토큰을 **서브프로토콜**에 태우고, Fleet 은 Solution 의 HS256 토큰을 **검증만** 하며, 검증할 수 없으면 **기동하지 않는다**. 만료(`exp`)에 서버가 close 4401 → 클라가 재발급·재연결(REST 401 과 단일 비행 공유). 콘솔 E2E 가 `/ws` 를 가로채므로 인증 경로는 **실 TCP + 실 WS 클라 테스트**로 별도 방어. 실서버 5경로·브라우저 만료 재연결까지 실측. 〔직전〕 #111 **A1 종결**(기준정보 9/9 2단 + 솔루션·편집기 세부 대조). |
| 마지막 갱신일 | 2026-07-26 (#112) |
| 참조 세션 로그 | session_2026-07-26_003.md (#112) |

---

## 현재 담당 작업

> 활성/근시일 Task만. 완료 Task 상세는 `04_implementation/task_registry.md` + [state_archive.md](../../../06_evolution/state_archive.md).

| Task ID | 제목 | 관련 Milestone | 상태 | 블로커 |
|---------|------|----------------|------|--------|
| **TASK-059** | **레이아웃 편집기 (배경 핀 + 오버레이 편집)** | MS-007 | **In Progress — 059A·059B-A·059B-B + 스트림 B 심화 D1~D4 Done (#099·#100·#107·#108)** · 잔여=PDF 임포트(배포 형상 결정 선행)·벽 통과 링크 검출·오브젝트 스토리지 — 전부 트리거 대기 · 상세=[tasks/TASK-059.md](../../../04_implementation/tasks/TASK-059.md) | 없음 |
| **TASK-060** | **관제 뷰 (실시간 맵 · 운영현황 · Live Rewind)** | MS-007 | **In Progress — 상세 tracer Done (#109) + 시안 정합·맵 렌더 복원 (#110)** · 잔여 = Live Rewind·오더/미션 다이얼로그·장비 오버레이·복수 라이브(IA-Q6)·KPI 스트립 = project_state §이월 B11 | 없음 |
| **TASK-058** | **기준정보 9종 (공통 CRUD 프레임 + 2단 마스터-디테일)** | MS-007 | **Done (#111)** — 058A~058E 이후 **9뷰 전건 2단 정합** 완료. 우측 본문은 전부 기존 계약 파생(서버 변경 0). 잔여는 계약 부재분 = project_state §이월 **A7**(org 도메인) · **A8**(계약 갭 묶음) · **B5**(작업 템플릿 DAG) · **B13**(장비 유닛 · SW 배포 2-tier) | 없음 |
| TASK-129 | SimulatorControlPort (Solution↔Simulator 관리 평면) | MS-006 | Planned | TASK-052/087/016 |
| TASK-130 | probe-adapter-sim → 테스트 stub de-sim | MS-006 | In Progress (rename Done #061, struct명 de-sim 잔여) | TASK-129 |
| TASK-156 | 로봇↔CAD 프레임 정합 (N-점 SE(2) 강체변환) | MS-012 | Planned (#106 신설, ADR-027) | MS-012 착수 |

- **직전 완료(요약):** MS-005(TASK-044~051+104) · MS-003(TASK-014~019) · MS-010(TASK-081~089+107~110) · MS-004 Infra(TASK-123A~H). 각 상세는 task_registry / state_archive.

---

## 오늘의 세션 Intent

> 최근 세션만. #001~#067 전체 이력은 [state_archive.md](../../../06_evolution/state_archive.md) `오늘의 세션 Intent`.

| 세션 | 날짜 | 세션 Intent | 대상 | 결과 |
|------|------|------------|------|------|
| #112-B | 2026-07-26 | **이월 A7 해소 — 조직 도메인 확정 + 라벨 스레딩** — Master "A7 시작" → 현황 조사 보고(결정 이력·구현·어긋난 곳) → 5축 질문 → Master 답변 + **AI 이견 2건 채택**(생성 티어 = 다른 기준정보와 동일 / 계층은 분리) + 조건부 1건(사용자 필수 = DB 아닌 **폼**) → ADR-030 → 서버(0026 마이그레이션·8엔티티·참조 통계·삭제 가드) → **Master 요청으로 시안 수정 프롬프트 3종 작성** → 시안 갱신 확인 → 클라 9뷰 배선 + 공용 표면 4종 | MS-007 / ADR + 마이그레이션 + 8엔티티 + 9뷰 + E2E + 캐노니컬 3문서 | **Done** — solution 실DB 전 스위트 그린(crud 9) · vitest 129 · **E2E 41/41**(+1) · 실서버 7경로 · 브라우저 육안. 커밋 3(미푸시) |
| #112-A | 2026-07-26 | **이월 A2 해소 — Fleet WS `/ws` 인증** — 브리핑 → Master "승인"(권장안 A2). 설계 3축을 착수 전 한 번에 올려 전부 권장안 확정(전달=서브프로토콜 / 검증=공유 HS256 / 만료=서버 close) | Fleet 서버 · 클라 소켓 · ADR-029 · interface_contract | **Done** — fleet 91 · vitest 129 · E2E 40/40 · 실서버 5경로 + 브라우저 만료 재연결 실측. 커밋 3(미푸시) |
| #111 | 2026-07-26 | **A1 종결 — 기준정보 9/9 2단 + 솔루션·편집기 세부 대조** — Master "미커밋 먼저 푸시하고, 기준정보 나머지 7뷰 2단, 솔루션 편집기 세부 대조, 상황 봐서 A2" → 푸시(`8020250..a1f2201`) → 실환경 기동 → **시안 7장 전수 임포트 + 계약 대조** → 결정 2건(**파생까지 구현** / **org 스레딩은 뒤로**) → 2-A 재배치 2뷰(배경·작업지시서) → 2-B 신규 5뷰(사용자 RBAC 격자·장비 제원·작업 템플릿 스텝 체인·SW 버전 계열·조직) → 솔루션·편집기 대조 → **오버레이 매니페스트 행 신설** → E2E 회귀 2건 수정 + **배치 기하 가드 신설** | MS-007 / 기준정보 9뷰 + 솔루션 상세 + 공용 셸 + E2E + 문서 | 완료 (tsc `--force` · eslint 0 err · **vitest 123** · **E2E 40/40**(+7) · 브라우저 확인. 3커밋 + 마감, 푸시 전) |
| #110 | 2026-07-26 | **A1 시안 ↔ 실화면 동기화 착수** — Master "A1부터 시작, 범위는 공통프레임 + 관제" → **실환경 기동**(docker→서버 2종→vite)+ Playwright 로 실화면 캡처·조작 → 갭 목록화(공통 6 · 관제 7) → 공통 프레임 구현(브랜드·접기·뒤로/앞으로·브레드크럼·StatusBar·알림) → **실결함 3건 적발·수정**(WS Close 미읽음 · 초기 뷰 fit · 맵 재생성 시 스타일/피처 유실) → 관제(툴바·팝업·미니맵 타일) → Master "남겨둔 화면들 진행" → 결정 1건(**기준정보는 Pattern B 2뷰 먼저**) → `MasterDetailLayout`/`MasterDetailShell` 개편 + 로봇·페이로드 적용 → 솔루션·편집기 육안 대조 | MS-007 / 셸+관제+기준정보+서버 WS+문서 | 완료 (fmt·clippy -D · **fleet 80/0** · tsc·lint 0 err · **vitest 123** · **E2E 33/33** · 브라우저 확인. 6커밋, 푸시 전) |
| #110 | 2026-07-26 | **A1 시안↔실화면 동기화** — 공통 프레임(브랜드·SideNav 접기·뒤로/앞으로·브레드크럼·StatusBar·알림 벨) · 관제(맵 툴바·로봇 팝업·미니맵 배경 타일) · 기준정보 Pattern B 2단 재구성(`MasterDetailLayout`/`MasterDetailShell`/`CrudTable.titleBadge`·`fillHeight`/`EmptyState` panel) · **실결함 3건**(Fleet WS 미종료 · 초기 뷰 fit · 맵 재생성 스타일·피처 유실). fleet 80 · vitest 123 · **E2E 33/33** · 6커밋 |
| #109 | 2026-07-25 | **TASK-060 관제 상세 tracer + 공통 빈 상태** — Master "② 관제 상세" → 브리핑에서 **우려 표명 1회**(`/ws` 무인증) → Master "이월 아님, #110 바로 착수" → 결정 3건 권장안(WS 계약 확장 단일 경로 / 맵 결선 포함 / 시안 기존 프레임 임포트 → **갭 없어 제작 불요**) → 세션 중 Master 추가 지시(**빈 상태 공통 표면**) → 서버 계약 확장(`RobotLive`·`FleetEvent`·`MissionLive`, 로스터 판정 서버 단일 권위 + Offline 신설) · B3 해소 · 맵을 편집기 `LayoutCanvas` 공용으로(구 2D 렌더러 폐지) · 운영현황 패널 · `EmptyState`/`BrandMark` + `CrudTable` 일괄 · **타입체크 게이트 증분 캐시 문제 적발·수정** → **후반부: Master 실화면 점검에서 결함 7건**(캔버스가 창 전체 덮음 · 컨트롤 바/통계 행이 칩 미추종 · 마커 미표시 · 유령 로봇 · 리사이즈 좌표 어긋남 · 401 미처리 · 라이브 없는데 연결됨) 전부 수정 + E2E 다국어 종속 해소 + 로케일 정합성 테스트 + DB 정리 | MS-007 / 계약+뷰+공통 컴포넌트+문서 | **부분 완료 + 재작업** — 전반부 "검증 그린" 보고가 사실이 아니었다(테스트가 내가 고른 경로만 덮음, 앱 미실행). Master 가 화면을 열자 결함 7건 노출 → 전부 수정·브라우저 확인. 최종 fleet 69 · vitest 117 · **E2E 29/29** · ui_spec v2.1 |
| #108 | 2026-07-25 | **갭 청산 + 프레임워크 v1.3.0 + 스트림 B 심화 D1~D4** — Master "갭 2건 먼저, 그다음 ③" → 결정 2건 권장안(B 슬라이스 = D1+D4 / 백포트 = v1.3.0 정식 릴리즈+흡수) → **Master 예외 승인**("미검증을 미리 공지하면 진행 가능") 에 대해 AI 방향 = 예외를 **미검증 명시**에 쓴다(소비자 목록 선언·컷라인 D4·즉시 공지) → A1 stale 표기 9곳 정리 · A2 **F-11/F-12 프레임워크 승격**(ko/en, PR #8, 태그 v1.3.0) + Probe MERGE 흡수 → D1 비동기 발행(202+`map_version_jobs`, 경계=판정가능/비싼것) · D4 자산 위생(janitor·회수·삭제가드) · D3 Layout Integrity 강한 연결성+사유 기록(0025) · D2 PNG 래스터 소스 | MS-007 + 프레임워크 / ADR Amendment 3 + 마이그레이션 2 + 코드 + E2E | 완료 (실DB 전 스위트 0 failed · **E2E 24/24** · 5커밋 푸시 · **예외 미사용** — 전 소비자 검증) |
| #107 | 2026-07-25 | **TASK-059B 스트림 B 배경 파이프라인 tracer + ADR-028** — Master "TASK-059B 시작" → 브리핑에서 문서 상충 우려 1회(OQ-UI-001 Open 인데 tech_stack=클라 WASM vs ui_spec·시안=서버) → 결정 3건 권장안 승인(서버 전량 / 파일시스템+DB 메타 / tracer 종단 관통) → ADR-028 신설 + OQ-UI-001 Close + tech_stack·ui_spec 정정 → 서버(0023 `map_versions`·dxf 파싱·tiny-skia 희소 피라미드·스테이징→재파싱 발행→타일 서빙) → 클라(위저드 4단계·계보·extent 서버 유래·캔버스 타일) → **E2E 가 결함 2건 적발**(해시 유일성 전역→계보 스코프 · clone 오버레이 미복사=ADR-020 축2 위반) 수정 | MS-007 / ADR+마이그레이션+코드+E2E | 완료 (fmt·clippy -D · solution 실DB 전 스위트 0 failed · 클라 tsc/lint/vitest 89 · **E2E 23/23**. 커밋 완료 `aadd347`~`438eaab`) |
| #106 | 2026-07-23 | **이월 백로그 A1~A4 청산 + Docker 방침 교정 + 프레임 정합 ADR** — Master "트리거 대기 말고 A1~A4" → 결정 3건(하이브리드/얇은 슬라이스/전체 문구 정리) → A1 fusion 랭킹 하이브리드(동결 소스 격파 해소, 신규 3테스트) · A2 plugins 인벤토리 fail-closed 트립와이어 · A3 Layout Integrity 오버레이 재검증(신규 2테스트) · A4 기록 문구 정리(추적 33건→0, imported_context 보존). 이어 Docker 방침 교정(AI 직접)·DB 직접 실행(seed 형식 버그 적발·수정)·로그/state 문구 정리·ADR-027+TASK-156 프레임 정합 신설(MS-012) | 워크스페이스 / 코드+ADR+TASK+문서 | 완료 (reflector 64·probe-tests 57·**solution DB 전체 그린 0 failed**·클라 tsc/eslint. 커밋 완료 `d86d045`~`17abba1`) |
| — | — | 이전 세션(#105~#095) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#108 이관분`·`#107 이관분` (R1 하베스트) | — | — |
| — | — | 이전 세션(#104~#097) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#107 이관분` (R1 하베스트) | — | — |

---

## 다음 시작점

> **⭐ 다음 시작점(#113) = Master 지시 대기 — 2택.** **A2·A7 은 #112 에서 해소**(ADR-029·ADR-030). 선택지 = ① **A3 테스트 DB 격리**(#112 가 근거를 두 번 더 얹었다 — E2E 반복 실행 + 조직 스레딩 테스트가 남긴 `e2e-thread-*` 조직 2건 정리 실패) ② **A8 기준정보 계약 갭 묶음**. **A2 후속** = 비대칭 키 전환 · 역할별 팬아웃 스코프(인가) · 로그아웃 즉시 소켓 폐기. **A7 후속** = 조직 계층(상위 조직 + 재귀 필터) · 인가 · 실제 멀티테넌시(별도 ADR).
>
> **환경 메모(#112 신설)**: `fleet-serve.exe` 는 이제 **`JWT_SECRET` 없이 뜨지 않는다** — Solution 과 **같은 값**이어야 한다(다르면 관제가 401 로 계속 재연결한다). `AUTH_ACCESS_TTL_SECS=30` 으로 Solution 을 띄우면 만료→재발급→재연결을 분 단위로 관측할 수 있다(#112 는 이 방법으로 소켓 #1 29.6초 종료 → #2 즉시 재연결을 확인했다). WS 핸드셰이크를 직접 찔러 볼 때는 `client/node_modules/ws` 를 쓰고, `ws` 는 `unexpected-response` 로 **HTTP 상태**를 준다(`error` 만 듣고 있으면 401 이 그냥 "에러"로 보인다). Playwright 로 소켓을 셀 때 `?token=` 이 붙은 `localhost:5173` 소켓은 **vite HMR** 이지 우리 것이 아니다.
>
> **환경 메모(#111)**: **vite 는 IPv6(`::1`)에 바인딩** — `curl 127.0.0.1:5173` 은 거부, **`localhost:5173`** 이라야 200(IPv4 로만 보면 "안 떴다"고 오판). **목록 API 페이지는 0-based** — `page=1` 은 `total` 만 맞고 `items` 는 비어 와 "데이터 없음"으로 읽힌다. 로그인 토큰 필드 = **`access_token`**. git bash 로 한글 JSON 을 `curl -d` 하면 인코딩이 깨져 400 → node `fetch` 사용. 로그인 셀렉터는 `e2e/helpers.ts` `loginAsAdmin` 과 같은 출처(`이메일 또는 사번`·`비밀번호`·`로그인`). 시드 스크립트는 scratchpad(`seed-sw.mjs` = E2E 픽스처 Ed25519 키로 서명, `seed-jt.mjs` = 스텝 든 골격).
>
> **(구) 다음 시작점(#111) = A1 이어가기 — 3택.** ① **기준정보 나머지 7뷰 2단 확산**(Pattern B 실물을 보고 판단하기로 한 지점 — 공용 셸이 이미 있어 뷰당 정할 것은 *목록에 남길 컬럼*과 *상세 속성 집합* 둘뿐) ② **솔루션·편집기 세부 대조**(`SolutionDetailFrame`·`LayoutEditorFrame` 임포트 — 육안으로는 이미 정합) ③ **이월 A2 `/ws` 인증**(#110 이 소켓 미종료는 고쳤으나 인증은 그대로. 착수 시: **WS 는 헤더를 못 싣는다** → 서브프로토콜 / 쿼리 토큰 / 단명 티켓 중 결정 · Fleet 은 JWT 발급 주체가 아니다(검증 키 공유 형상) · 재연결 시 만료 토큰 · E2E 는 `routeWebSocket` 으로 가로채므로 인증 경로를 별도로 지켜야 한다 · 라이브별 관제 서버 주소가 계약에 없다).
>
> **환경 메모(#110 추가)**: 시안 대조는 **실환경 기동이 첫 단계**다 — `docker compose -f deploy/docker-compose.yml up -d postgres` → `serve.exe`(8080; `DATABASE_URL`·`JWT_SECRET`·`OTA_PUBLIC_KEY`) → `fleet-serve.exe`(8081) → `npm run dev`(5173). 캡처·조작 스크립트는 **`client/node_modules/.probe-*.mjs`** 에 두면 `@playwright/test` 가 해석되고 gitignore 안에 남는다. git bash 는 `/fleet` 같은 인자를 Windows 경로로 바꾸므로 **`MSYS_NO_PATHCONV=1`** 필요. 기준정보 대조용 시드 = `scratchpad/seed.mjs`(API 직접 POST — 조직·로봇 모델/인스턴스·장비·페이로드/개체·작업양식). **`cargo test`·빌드 전 `fleet-serve.exe` 종료**(파일 잠금). OL 내부는 임시로 `window.__probeMap` 을 노출해 `getPixelFromCoordinate`·`forEachFeatureAtPixel` 로 읽으면 "안 보인다"를 *화면 밖 / 기본 스타일*로 갈라 판정할 수 있다(확인 후 제거).
>
> **(구) 다음 시작점(#110) = 시안↔실화면 전수 동기화 — #110 이 공통 프레임·관제·기준정보 Pattern B 까지 수행.** #109 가 *테스트는 통과하는데 화면은 깨진 상태*로 완료 보고된 것이 계기다. 화면별로 시안 프레임과 실제 렌더를 대조하고 **눌러서 동작까지** 확인한 뒤에야 다음 구현으로 간다. 즉시 확인된 미구현: SideNav 접기·뒤로/앞으로·브레드크럼, 관제 로봇 팝업·맵 툴바·미니맵 드래그. 〔그다음〕 **`/ws` 인증**. Fleet WS `/ws` 무인증 직결 vs Solution JWT. 착수 시 함께 볼 것: **WS 는 헤더를 못 싣는다**(서브프로토콜 / 쿼리 토큰 / 단명 티켓 중 결정) · Fleet 은 JWT 발급 주체가 아니다(검증 키 공유 형상) · 재연결 시 만료 토큰 처리 · E2E 는 `routeWebSocket` 으로 가로채므로 인증 경로를 별도로 지켜야 한다.
>
> **환경 메모(#109 추가)**: 클라 타입체크는 **`npx tsc -b --force`** 로 돌린다 — 증분 `tsc -b` 는 `.tsbuildinfo`(`node_modules/.tmp/`)를 믿고 건너뛰어 **사전 결함 2건이 여러 세션 통과**했다. 관제 E2E 는 Fleet 서버 없이 `page.routeWebSocket('ws://127.0.0.1:8081/ws')` 로 계약 프레임을 주입한다(프레임 모양이 서버와 어긋나면 런타임 가드가 버리므로 계약 정합까지 검사됨). MUI `Chip` 은 clickable 이면 `role=button`, 로스터는 `role=listbox/option`+`aria-selected` 로 선택을 노출한다. DataGrid 빈 상태는 `slots.noRowsOverlay` + `--DataGrid-overlayHeight`(autoHeight 는 0건일 때 오버레이를 접는다) + `NoRowsOverlayPropsOverrides` 모듈 보강.
>
> **(구) 다음 시작점(#109) = 미정 2택, 브리핑.** ① **솔루션 그룹**(비교/배포 — JIT 시안 판단) ② **관제 상세**(선행 전부 해소 — 남은 선행성 이월 = 런타임 robot_id↔serial 매핑, 관제 세션 안에서 처리 가능). **즉시 착수 D행은 #108 에서 전부 소진** — 이월 전체 = project_state §이월 백로그 표(단일 SSOT): 트리거 대기 B1~**B10**(신규 B8 PDF 임포트 · B9 벽 통과 링크 검출 · B10 오브젝트 스토리지) · 저심각 C1~C3. **미커밋 없음**(#108 = `fda126d`~`3cb8fcc` 5커밋 푸시 완료 · dot-cowork `v1.3.0` 태그 발행). 브리핑에 표를 포함하고 Master 가 그때그때 지시.
> 
> **환경 메모(#108 추가)**: 프레임워크 릴리즈 = `powershell.exe -File ./scripts/release.ps1 prepare|verify|publish -Version X.Y.Z`(pwsh 미설치 — Windows PowerShell 로 실행). `publish` 는 **main 브랜치 + clean tree** 를 요구하므로 `prepare`(release/vX.Y.Z 브랜치 자동 생성) → PR → squash 머지 → main pull → `publish`(태그 push) 순. 인스턴스 흡수는 파일 교체가 아니라 **동일 편집 MERGE**(인스턴스가 커스터마이즈했거나 개행이 다르면 교체가 그걸 지운다). E2E 픽스처 신규 = `client/e2e/fixtures/site-plan.png`(400×200, 서버 테스트가 같은 파일을 상시 디코드 검증). 배경 발행은 이제 **202 + 작업 폴링**이라 테스트는 `publish_and_wait` 헬퍼를 쓴다.
> 
> **환경 메모(#107 추가)**: 배경 임포트 개발 시 `MAP_STORAGE_ROOT`(기본 `./map-storage`) — 발행 자산은 파일시스템, DB 는 포인터만. **마이그레이션을 같은 세션에 고칠 때**는 sqlx 체크섬 때문에 dev DB 에서 해당 행+테이블을 먼저 지운다(`DROP TABLE …; DELETE FROM _sqlx_migrations WHERE version = N;`) — 미배포 마이그레이션 한정. E2E 임포트 픽스처 = `client/e2e/fixtures/site-plan.dxf`(손으로 쓴 ASCII DXF, 서버 테스트가 상시 파싱 검증). MUI `DialogTitle`(h2)이 제목 Typography(h6)를 감싸면 같은 접근성 이름 2개 → `exact: true`; 헤더 X 아이콘과 하단 버튼이 둘 다 "닫기"면 `.last()`.
> 
> **환경 메모(#106 교정)**: **Docker/DB는 AI가 직접 실행**(VSCode 확장=대화형). 직접 실행 회피는 **샌드박스 셸일 때만**(그 경우 afunix 소켓이 오류 1920 좀비→기동 연쇄 차단, 재부팅만 해소 → Master에게 부탁). #104의 "Docker 금지"는 과잉 일반화였음. E2E=Docker postgres→serve(env DATABASE_URL·JWT_SECRET·OTA fixture·BOOTSTRAP admin/admin)→playwright(vite 자동). openapi 재생성=`cargo run -p probe-solution-server --bin openapi > servers/solution/openapi.json`+`npm run gen:api` — **DTO/스키마 추가 시 재생성 필수**(드리프트 가드 테스트가 잡는다, #099에서도 실제로 잡힘). 마이그레이션 추가 시 lib `MIGRATION_COUNT` bump. **신규**: ① `cargo test` 전에 백그라운드 `serve.exe` 를 반드시 종료(파일 잠금으로 링크 실패) ② E2E 에서 OL 폴리곤 그리기는 **클릭 사이 간격 필수**(연속 클릭을 브라우저가 더블클릭으로 병합) ③ **도구 전환 후 힌트 문구를 기다린 뒤 클릭**(첫 클릭이 Draw 부착 전에 떨어져 정점 유실) ④ 캔버스 클릭 좌표는 boundingBox **비율**로(고정 px 는 폭 좁은 실행에서 바깥) ⑤ MUI `Tooltip` 은 접근성 이름을 주지 않는다 — 아이콘 버튼엔 `aria-label` 필수. **React 교훈**: setState 업데이터 안에서 다른 setState 를 호출하지 말 것(업데이터 재실행 시 이중 적용) — 맞물린 상태는 `useReducer` 로.
> 
> **이전 완료 서사(#102~#081)·#097 리뷰 백로그·구 넘버드 항목** = [state_archive.md](../../../06_evolution/state_archive.md) `#103 이관분`·`#104 이관분` + project_state·세션 로그.

---

## 최근 결정/작업 메모

> 최근만. #061~#031 상세는 [state_archive.md](../../../06_evolution/state_archive.md) `최근 결정/작업 메모`.

- **#112-B (2026-07-26)**: **이월 A7 해소 세션 — 조직 라벨 스레딩(ADR-030).** **교훈 9건**: ① **YAGNI 판단은 뒤집는 게 아니라 트리거를 기록하는 것** ② **대상 목록이 아니라 판별 원칙**(원칙이 "로봇은 개체에만"이라는 비직관적 결론까지 끌어냈다) ③ **되돌리기 쉬운 방향**(필수는 폼=운영정책, 스키마는 열어 둔다) ④ **제약 위반을 사용자 메시지로 쓰지 않는다**(FK 는 테이블 하나만 지목하고 멈춘다 → 미리 전부 세어 그 숫자를 문구로) ⑤ **지울 수 없게 만들면 은퇴시킬 자리를 함께**(RESTRICT ↔ 비활성은 한 쌍, 은퇴가 기존 참조를 다시 쓰면 안 된다) ⑥ **선택기에서 현재 값을 빼면 저장이 곧 삭제** ⑦ **PUT 전체 교체에서는 필드를 빼는 것이 지우는 것**(E2E 의 동시 수정 PUT 이 라벨을 지웠다 — 모든 API 소비자의 성질) ⑧ **게이트 환경변수 미확인 = 거짓 그린**(TEST_DATABASE_URL, #109 와 같은 클래스 재발) ⑨ **컬럼 하나가 그 줄의 기하를 바꾼다**(상태 칩이 행 액션을 패널 밖으로 밀었고 테스트는 전부 통과 — Playwright 는 스크롤해서 클릭한다).
- **#112-A (2026-07-26)**: **이월 A2 해소 세션 — Fleet WS `/ws` 인증(ADR-029).** **교훈 8건**: ① **매체가 인증 방식을 정한다**(브라우저 WS 는 커스텀 헤더 불가 → 남는 통로는 서브프로토콜) ② **에코는 장식이 아니라 계약**(서버가 서브프로토콜을 안 고르면 브라우저가 스스로 실패 — 서버는 멀쩡해 보인다) ③ **인증은 핸드셰이크에서 안 끝난다**(15분 자격 위 몇 시간짜리 소켓 → 만료·로그아웃·역할 강등이 영영 반영 안 됨) ④ **복구 경로는 하나**(refresh 회전을 REST·WS 가 나눠 가지면 늦은 쪽이 폐기 토큰으로 실패 → 멀쩡한 세션 로그아웃) ⑤ **자격은 값이 아니라 공급자**(연결 시점 값을 붙잡은 재연결 = 방금 만료된 토큰 재사용) ⑥ **가로채는 테스트는 가로채는 경로를 못 지킨다**(E2E `routeWebSocket` → 인증 경로 커버리지 0, 전부 초록이라 빠진 줄 모른다) ⑦ **인증 컴포넌트에 "설정 없으면 통과" 폴백 금지**(fail-closed 기동) ⑧ **계약 문서가 서로 다른 말을 하면 실행 가능한 쪽이 맞다**(§2.4 서브프로토콜 vs §6.1 `Authorization` 헤더 — 후자는 브라우저가 못 하는 일). 검증을 테스트에서 멈추지 않고 실서버 5경로 + TTL 30초 만료 재연결까지 굴렸다.
- **#111 (2026-07-26)**: **A1 종결 세션 — 기준정보 9/9 2단 + 솔루션·편집기 세부 대조.** **교훈 8건**: ① **분류어는 무엇을 가르는 축인지부터** — Pattern A/B 를 배치로 읽어 "A 는 2단 아님"으로 오판했는데 시안 한 장이 바로잡았다(→ [[knowledge_base]] #19). ② **시안↔계약 격차 = 결정 목록**, 뷰마다 묻지 말고 모아서 한 번에(→ KB #20). ③ **못 채우는 칸엔 사유를** — 빈 자리는 "없음"과 "고장"을 구분 못 한다. ④ **낙관적 잠금 카운터를 버전으로 띄우지 말 것**(`Map.version`, → KB 안티패턴 #10). ⑤ **셀 보조 텍스트가 접근성 이름을 오염**시킨다(→ 안티패턴 #8) — E2E 가 적발. ⑥ **크게 보이는 것 ≠ 제목**(스타일만 준 `<p>`). ⑦ **배치 회귀는 조용하다 → 기하로 고정**(→ 안티패턴 #9, `master-layout.spec.ts`). ⑧ **안내는 설명하는 동작 옆에**(→ 안티패턴 #11). **적발**: 실결함 6건 + **시안 오류 2건**(Live 배경 업데이트 = ADR-020 위반 · org 스레딩 = #094 위반). 검증 = vitest 123 · E2E 40/40 · eslint 0 err.
- **#110 (2026-07-26)**: **A1 착수 세션.** **교훈 7건**: ① **대조의 첫 단계는 실환경 기동** — 실행 없는 대조는 있는 것을 없다 하고(미니맵 드래그) 없는 것을 못 본다(실결함 3건). ② **쓰기 전용 스트림 루프는 종료를 못 배운다**(→ [[knowledge_base]] #17) — 증상이 서버가 아니라 클라 화면의 자기모순으로 나타난다. ③ **재생성되는 외부 객체에 건 설정은 재생성 트리거를 deps 에 물어야** — 이 클래스는 **조용하다**(지도는 그려지고 히트테스트도 통과). ④ **계단형 뷰에서 `fit` 은 자르는 쪽으로 스냅**(→ KB #18) + OL `View({ extent })` 는 해상도 상한을 짧은 변으로 자른다. ⑤ **판정은 픽셀에서** — `getPixelFromCoordinate`/`forEachFeatureAtPixel` 이 "안 보인다"를 두 갈래로 갈랐다. ⑥ **속성은 문장이 아니라 격자에**. ⑦ **공용 표면 한 곳** — `MasterDetailShell` 하나로 Pattern B 두 뷰가 동시에 맞았다. **운영**: 대조용 스크립트는 `client/node_modules/.probe-*.mjs`(모듈 해석 + gitignore), git bash 는 `MSYS_NO_PATHCONV=1`, 빌드 전 `fleet-serve.exe` 종료. 검증 = fleet 80 · vitest 123 · E2E 33/33.
- **#109 (2026-07-25)**: **TASK-060 관제 상세 tracer + 공통 빈 상태 세션.** **교훈 7건**: ① **캐시된 게이트는 그린이 아니다** — `tsc -b` 가 `.tsbuildinfo` 로 건너뛴 사이 사전 결함 2건이 통과해 있었다(`--force` 로 적발·수정). 검증 명령은 *무엇을 다시 보는지*까지 확인. ② **판정은 한 곳에** — 로봇 상태를 클라가 조합하면 맵 색과 로스터 칩이 어긋나는 순간이 생긴다(서버 `roster_status` 단일 권위). ③ **"없는 값"에도 이름을** — 보고 없는 로봇을 준비/오류 어디에 접어도 오보(→ Offline 5번째 상태). ④ **문구는 서버가 만들지 않는다** — ids+detail 만 보내고 라벨은 클라 i18n(언어 추가 ≠ 서버 릴리즈). ⑤ **추상화는 교체가 실제로 일어날 때만 값을 한다** — ADR-023 단일 엔진 이후 `MapRenderer` 는 유지비뿐, 편집기 캔버스 공용화로 대체하니 배경·오버레이가 따라왔다. ⑥ **빈 화면은 공통 슬롯 한 곳에서** — `CrudTable.noRowsOverlay` 하나로 11뷰 동시 해결. ⑦ **5 Hz 스트림은 상한·재사용이 기본** — 타임라인 링버퍼 200, 마커 피처 재사용. 검증 = fleet 69 · vitest 97 · E2E 27/27.
- **#108 (2026-07-25)**: **갭 청산 + 프레임워크 v1.3.0 + 스트림 B 심화 D1~D4 세션.** **교훈 6건**: ① **자기가 방금 만든 규칙을 그 세션에 먼저 적용해 본다** — F-11(게이트 변경 시 소비자 목록+종단 재검증)을 프레임워크에 올린 직후 D1·D3 계약 변경에 적용했다. 소비자를 착수 전에 적어 두니 "검증했나"가 판정 가능해졌고, Master 가 준 예외(미검증 공지 조건부 진행)를 **쓸 일이 없어졌다**. ② **비동기화의 경계 = 판정 가능한 것 / 비싼 것** — 요청 전체를 작업으로 넘기면 4xx 의미가 HTTP 밖으로 샌다([[knowledge_base]] #15). ③ **작업 상태 인메모리 금지** — 재시작이 클라를 무한 폴링에 가둔다. DB 행 + 기동 시 고아 마킹. ④ **깊은 게이트 판정에는 사유를 동봉**(KB #16) — 불린만으로는 멀쩡해 보이는 레이아웃을 고칠 수 없다. ⑤ **도달성은 유향으로** — 무향 연결성은 일방통행 함정을 놓치고, 그게 캔버스에서 가장 멀쩡해 보이는 결함이다. ⑥ **검사 시점 선택이 곧 기능 제약** — 도달성을 저장에 걸면 편집 자체가 불가능(그리는 중 그래프는 정의상 끊김) → 승격 시점 전용. **운영**: `release.ps1 publish` 는 main+clean 요구(PR 머지 후 실행), 인스턴스 흡수는 MERGE(교체 아님). 검증 = 실DB 0 failed · E2E 24/24.
- **#107 (2026-07-25)**: **TASK-059B 스트림 B 배경 파이프라인 tracer 세션.** ADR-028(서버 전량 파싱·렌더·해시 / 파일시스템 자산 / `MapVersion` 실체화) → 0023 마이그레이션 · `cad/{parse,tiles}.rs` · 임포트 위저드 · extent 서버 유래 · 편집기 실배경 타일. **교훈 4건**: ① **열린 OQ 위에 캐노니컬 두 문서가 다른 답을 쓰고 있으면 착수 전에 못 박는다** — OQ-UI-001 이 Open 인 채 tech_stack(클라 WASM)과 ui_spec §5.2(서버)가 갈려 있었고, 그대로 갔으면 배경 해시 산출 주체가 흔들려 ADR-020 콘텐츠 주소화가 무너졌다. ② **게이트·불변식을 바꾼 세션은 E2E 를 반드시 돌린다** — #106 A3 가 Layout Integrity 를 오버레이 인지로 바꾸면서 `clone` 이 오버레이를 복사하지 않는 기존 결함(ADR-020 축2 위반)이 "복사본 영구 승격불가"로 승격됐는데, #106 이 E2E 를 안 돌려 두 세션 묻혀 있었다. 함께 잡힌 ⓑ 콘텐츠 해시 전역 유일 인덱스도 단위·통합은 전부 통과했다. ③ **비용이 규모를 따라가게** — 타일 깊이 고정 z9 는 소형 픽스처 테스트 1건을 108초로 만들었다(→ "1 cm/px 까지" 물리 목표로 1.6초). 희소 피라미드는 bbox 근사가 아니라 **격자 순회**가 전제(z9 대각선 하나가 전 격자를 채운다). ④ 인증 뒤 타일은 `<img src>` 로 못 받는다 → OL `tileLoadFunction` + objectURL(로드 후 회수). 검증 = solution 실DB 전 스위트 0 failed · E2E 23/23.
- **(#106 이전 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#109 이관분` — R1 최근 3세션 유지)**
- **(#105~#095 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#108 이관분` — R1 최근 3세션 유지)**
- **(#091 이전 메모는 [state_archive.md](../../../06_evolution/state_archive.md) `#106 이관분` 등 참조.)**

---

## 이월 항목

- **단일 SSOT = project_state §이월 백로그 표(상시 휴대, #105 신설).** 본 문서의 구 저심각 목록(TASK-134·TASK-104 실드라이버 후속·e2e 헬퍼 추출·TASK-049 리뷰 노트 3건·TASK-130 de-sim)은 표의 C2 행으로 이관.

---

## 참조 세션 로그

> 최근만. #001~#043 전체 표는 [state_archive.md](../../../06_evolution/state_archive.md) `참조 세션 로그`.

| 세션 | 날짜 | 주요 내용 |
|------|------|----------|
| #112 | 2026-07-26 | **이월 A2 + A7 해소** — 〔A7 ADR-030〕 조직 = 순수 라벨 · 스레딩 8종/제외 3종(로봇·페이로드는 개체에만) · nullable + RESTRICT · 사용자만 폼 필수 · 상태 Active/Inactive · 삭제 사전 참조 검사 후 사유+비활성 대안 · 조직 상세 = 통계 카드 8종 · 계층은 후속. 시안 3장 수정. E2E 41/41 · 실서버 7경로. 〔A2 ADR-029〕 — 서브프로토콜 Bearer + 공유 HS256 검증 + `token_type=access` 만 통과 + 업그레이드 전 401 + `JWT_SECRET` 없으면 기동 거부 + `exp` 도달 시 close 4401(클라 단일 비행 재발급 재연결). E2E 가 `/ws` 를 가로채므로 실 TCP + 실 WS 클라 테스트 신설. fleet 91 · vitest 129 · E2E 40/40 · 실서버 5경로 + 브라우저 만료 재연결 실측 |
| #111 | 2026-07-26 | **A1 종결 — 기준정보 9/9 2단 + 솔루션·편집기 세부 대조** — 시안 7장 전수 임포트·계약 대조 → 파생으로 우측 본문 구현(RBAC 격자·버전 계열·스텝 체인·핀한 솔루션, 서버 변경 0) · 오버레이 매니페스트 행 신설 · 실결함 6건 + 시안 오류 2건 적발 · **`master-layout.spec.ts` 신설**(배치를 기하로 고정). vitest 123 · **E2E 40/40** · 3커밋 |
| #109 | 2026-07-25 | **TASK-060 관제 상세 tracer + 공통 빈 상태** — Fleet WS 계약 확장(`RobotLive`·`FleetEvent` 5레인·`MissionLive`, 로스터 판정 서버 단일 권위 + Offline 신설) · B3 해소(serial 조인 + 딥링크) · 관제 맵 = 편집기 `LayoutCanvas` 공용(구 `CanvasRenderer`/`MapRenderer` 폐지, ui_spec §5.4 개정) · 운영현황 통합 패널 · `EmptyState`/`BrandMark` + `CrudTable` 일괄 · **타입체크 증분 캐시 문제 적발**. fleet 69 · vitest 97 · **E2E 27/27** |
| #109 | 2026-07-25 | **TASK-060 관제 상세 tracer + 공통 빈 상태 + 실화면 재작업** — 서버 계약 확장(RobotLive·FleetEvent·MissionLive) · B3 해소 · 맵 편집기 공용화 · 운영현황 패널 · EmptyState 일괄 · **Master 실화면 점검 결함 7건 수정**(캔버스 가둠·칩 추종·마커·유령 로봇·리사이즈·401·WS 스코프) · E2E 다국어 가드 · DB 정리. fleet 69 · vitest 117 · **E2E 29/29** · 7커밋 |
| #108 | 2026-07-25 | **갭 청산 + 프레임워크 v1.3.0(F-11·F-12) + 스트림 B 심화 D1~D4 전건** — stale 표기 정리 · F-11/F-12 승격+태그 발행+Probe 흡수 · 비동기 발행(202+`map_version_jobs` 0024) · 자산 위생(janitor·회수·삭제 가드) · Layout Integrity 강한 연결성 실검사(+`layout_integrity_detail` 0025) · PNG 래스터 소스. 실DB 0 failed · **E2E 24/24** · 5커밋 푸시 |
| #107 | 2026-07-25 | **TASK-059B 스트림 B 배경 파이프라인 tracer + ADR-028** — 서버 전량 DXF 파싱·희소 타일 피라미드(0023 `map_versions`) · 임포트 위저드 4단계 · extent 서버 유래 전환 · 편집기 실배경 타일 · OQ-UI-001 Closed. E2E 가 결함 2건 적발(해시 유일성 범위·clone 오버레이 미복사). 실DB 전 스위트 0 failed · E2E 23/23. 커밋 `aadd347`~`438eaab` |
| #106 | 2026-07-23 | **이월 백로그 A1~A4 청산 + Docker 방침 교정 + 프레임 정합 ADR** — A1 fusion 랭킹 하이브리드(동결 소스 격파 해소·신규 3테스트) · A2 plugins 인벤토리 fail-closed 트립와이어 · A3 Layout Integrity 오버레이 재검증(신규 2테스트·seed 형식 버그 적발) · A4 기록 문구 정리(33건→0) · **ADR-027+TASK-156** 프레임 정합(로봇↔CAD SE(2), MS-012). Docker/DB AI 직접 실행 교정. reflector 64·probe-tests 57·**solution DB 전체 그린**. 커밋 `d86d045`~`17abba1` |
| #105 | 2026-07-21 | **소규모 이월 2건 + 4앵글 리뷰** — RBAC 읽기전용 E2E 신설 · ports pub struct non_exhaustive 무료 9 적용(생성자 동반 ~15 = 실드라이버 전 묶음 이월) · 리뷰 HIGH 0·반영 7(traffic fail-closed floor·reflector 에러 불변·determinism 6-run·스모크 타임아웃·트립와이어·시드 창·should_panic)·기각 1. 실DB 1810/0·E2E 22/22. fusion 랭킹 = Master 대기 |
| #104 | 2026-07-21 | **지속 이월 일괄 청산 스위프** — TASK-139 결정론 CI 게이트(+실비결정 수정)+ADR-026 sans-IO · TASK-152 ①~④ ports 경화(⑤ 분리 이월) · 클라 공통화 래퍼 3종·10곳 전환 · connect_info 실소켓 스모크 · deploy 소급 기록. 실DB 1807/0·E2E 21/21. RSK-014 ② 해소·OQ-DM-002 종결. 잔여 이월=트리거 미도래분만 |
| #099 | 2026-07-18 | **TASK-059A 편집기 tracer + ADR-024 명명 + layouts→maps** — 3층 명명 확정·전면 리네임(D1 해소) · 서버 `overlays`(0020, 단일문서·draft가드·422) · 클라 OL 편집기(m CRS·Draw/Modify/Snap·Command Pattern Undo/Redo·5패널·lazy) · ZoneTaxonomy 캐노니컬 개정 · 브라우저 구동이 실결함 3건 발견. 서버 72·클라 67·E2E 19/19. 5커밋 |
| #098 | 2026-07-18 | **맵 엔진 결정 → ADR-023 OpenLayers 단일 엔진** — 비교형 스파이크(정합·성능·통합 다축 실측): OL 비지리 m CRS·편집 내장 우세, 성능은 래스터타일+컬링으로 동등(AOI 40~47fps). MapLibre 반전(2026-03-31 ADR부재, 품질저하 구간) 정정. maplibre-gl 제거·스파이크 폐기·RSK-014 ① 해소. 2커밋 |
| #096 | 2026-07-18 | **기준정보 잔여 2종 Done → 9/9 완결** — 배경 얇은 카탈로그(순수 클라, world_pack 계보) + 작업양식 풀스택(migration 0018·`job_templates.rs`·`MissionSkeletonEditor` tracer). 통합 Sage created_by 소실 수정. 클라 vitest 67·서버 실DB 전체·E2E 15/15. 다음=미정 3택 |
| #095 | 2026-07-18 | **TASK-137 작업지시서 클라 Done** — 마스터-디테일+승인 워크플로우+리치 스텝 5종+i18n+E2E 라이프사이클. 통합 Sage: 서버 delete FK 순서 버그(#094 스코프 B) 수정+생성/clone 최신순 스냅. 클라 vitest 67·E2E 13/13·서버 실DB 전체 그린. 다음=미정 4택 |
| #091 | 2026-07-16 | **Fable 5 아키텍트 리뷰** — 계획 필터 판정 "계획-코드 정합" · TASK-152/153 등재(트리거 게이트) · 문서 정정 4건(domain_model v1.3 등) · KB #13 · TASK-138/139 트리거 알림. 다음 = TASK-151 → 058E |
| #090 | 2026-07-15 | **TASK-058D Done** — 로봇·페이로드 Pattern B 마스터-디테일 신설(순수 클라·서버 변경 0)·CrudTable 행선택 확장·InstanceRuntimeLink(§10.5)·E2E 2종 신설. JIT=스펙+토큰(캔버스 DesignSync 밖). Sage 9건 전건 반영. 클라 67·E2E 8/8. 다음 = TASK-058E |

- 더 이전(#001~#066)은 `session_logs/` 디렉토리 + [state_archive.md](../../../06_evolution/state_archive.md).
