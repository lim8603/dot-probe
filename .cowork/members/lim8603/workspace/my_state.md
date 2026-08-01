# My State — lim8603

> 개인 작업 상태 인덱스 — 내 세션의 AI가 가장 먼저 읽는 개인 문서. **현재 + 포인터만 유지**한다. 과거 세션 누적분은 [state_archive.md](../../../06_evolution/state_archive.md) `## my_state.md 이관분` 참조.

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 이름 | lim8603 |
| 역할 (Role ID) | Master (프로젝트 오너) |
| 활성 Milestone | **MS-008 TASK-066 오더 축 — In Progress** (MS-007 병행) — **슬라이스 ②-a 완료(#124)**: IA **4섹션**(운영/솔루션/**시뮬레이션**/기준정보, `simulation:read` = Developer/Administrator, 권한 없으면 섹션 부재) · **order-sim `GET /state`**(직접 HTTP + 공유 HS256, `JWT_SECRET` 없으면 기동 거부, 한 스냅샷) · 오더 시뮬 뷰 골격(예약·최근 발행·대조, 거부/취소만 `*`). 결함 2건 자체 적발 = **재조정 굶주림**(실환경) · **밀려난 오더 계수 누락**(자체 리뷰) · **E2E 잠복 공허**(존재하지 않는 클래스 스코프). 이월 **B23**(JWT 검증 3중복) · **B24**(작업 템플릿↔작업양식) · **IA-Q8/Q9**. 검증 = order-sim 30 · clippy 0 · vitest **176** · **E2E 64/64**. **다음(#125) = 슬라이스 ②-b**(계약 확장). 〔#123〕 **슬라이스 ① 완료(ADR-033)**: `ports/probe-host-interface`(폴링 — 도착 시각의 권위는 Fleet 틱) · `order_manager`(모드 A = 2구간 이송, `Order → Vec<Mission>`) · **미션-로봇 결속**(계획 밖 갭, 양성 대조로 검증) · 실패 태스크 → 미션 실패(잠복 결함 해소) · `FleetUpdate.orders` · **관제 `*` 제거** · `servers/order-sim`(별도 프로세스, 단위 = **예약**) · `OrderSimulator` 개명. **시안 확정** — 이월 **B21**(거부 5종은 세계·로봇 조작으로) · **B22**(관제 재생 배속 라벨) 등재. 검증 = fleet 87+14 · vitest **166** · **E2E 57** · 실환경 관통. **다음(#124) = 슬라이스 ②**(IA 4섹션 + 오더 시뮬 뷰, 시안 확정 완료). 〔#122〕 **MS-007 관제 헤더 KPI/알람 스트립 완료**: KPI 4칸(가동률·최저 배터리·정지 중·미션 진척) + 알람 점유·순환 · 운영현황 접기 · "실시간" 제거 · 휴지통→⋯ 메뉴(되는 것만). 이월 **B20**(알람 발행자 부재) 등재. 검증 = vitest **163** · **E2E 56/56** · 실환경. **세션 후반 = 시뮬레이터 축 재논의 완료** → host-sim 먼저 · IA 4섹션 · 4슬라이스 확정. **다음(#123) = host-sim 슬라이스 ① 착수.** 〔#121〕 관제 화면 시안 정합 라운드 종료: 마커(원판 + navArrow 화살촉, 시안 원문 치수) · 미니맵(현장 전체 고정 + 빈 곳 클릭 이동 + ol.css 기본 테두리 제거) · 운영현황 stats(오더 배정됨/미배정 2칸 + A8 별표) · 헤더 중복 제거. 이월 **B18**(관제 설정 다이얼로그) · **B19**(헤더 자리 KPI/알람 전광판) 등재. 검증 = vitest **133** · **E2E 52/52**. 〔#119〕 B11 슬라이스 2(Live Rewind) 구현 완료. 남은 이월 = **트리거 대기 B1~B19** + B15 도래 신호 |
| 마지막 갱신일 | 2026-08-01 (#124 진행 중) |
| 참조 세션 로그 | session_2026-08-01_004.md (#124) |

---

## 현재 담당 작업

> 활성/근시일 Task만. 완료 Task 상세는 `04_implementation/task_registry.md` + [state_archive.md](../../../06_evolution/state_archive.md).

| Task ID | 제목 | 관련 Milestone | 상태 | 블로커 |
|---------|------|----------------|------|--------|
| **TASK-059** | **레이아웃 편집기 (배경 핀 + 오버레이 편집)** | MS-007 | **In Progress — 059A·059B-A·059B-B + 스트림 B 심화 D1~D4 Done (#099·#100·#107·#108)** · 잔여=PDF 임포트(배포 형상 결정 선행)·벽 통과 링크 검출·오브젝트 스토리지 — 전부 트리거 대기 · 상세=[tasks/TASK-059.md](../../../04_implementation/tasks/TASK-059.md) | 없음 |
| **TASK-060** | **관제 뷰 (실시간 맵 · 운영현황 · Live Rewind)** | MS-007 | **In Progress — 상세 tracer Done (#109) + 시안 정합·맵 렌더 복원 (#110)** · Live Rewind Done (#119) · **KPI/알람 스트립 Done (#122)** · 잔여 = 오더/미션 다이얼로그(계약 부재) · 복수 라이브(= Solution↔Fleet 라이프사이클, #122 실사) · WebRTC = project_state §이월 B11 | 없음 |
| **TASK-058** | **기준정보 9종 (공통 CRUD 프레임 + 2단 마스터-디테일)** | MS-007 | **Done (#111)** — 058A~058E 이후 **9뷰 전건 2단 정합** 완료. 우측 본문은 전부 기존 계약 파생(서버 변경 0). 잔여는 계약 부재분 = project_state §이월 **A7**(org 도메인) · **A8**(계약 갭 묶음) · **B5**(작업 템플릿 DAG) · **B13**(장비 유닛 · SW 배포 2-tier) | 없음 |
| TASK-129 | SimulatorControlPort (Solution↔Simulator 관리 평면) | MS-006 | Planned | TASK-052/087/016 |
| TASK-130 | probe-adapter-sim → 테스트 stub de-sim | MS-006 | In Progress (rename Done #061, struct명 de-sim 잔여) | TASK-129 |
| TASK-156 | 로봇↔CAD 프레임 정합 (N-점 SE(2) 강체변환) | MS-012 | Planned (#106 신설, ADR-027 · 저장 키는 ADR-031 로 정정) | **이월 B14 트리거** — sim 측위 오차 모델 또는 첫 실어댑터 |

- **직전 완료(요약):** MS-005(TASK-044~051+104) · MS-003(TASK-014~019) · MS-010(TASK-081~089+107~110) · MS-004 Infra(TASK-123A~H). 각 상세는 task_registry / state_archive.

---

## 오늘의 세션 Intent

> 최근 세션만. #001~#067 전체 이력은 [state_archive.md](../../../06_evolution/state_archive.md) `오늘의 세션 Intent`.

| 세션 | 날짜 | 세션 Intent | 대상 | 결과 |
|------|------|------------|------|------|
| #124 | 2026-08-01 | **TASK-066 슬라이스 ②-a — 시뮬레이션이 IA 의 네 번째 섹션이 됐다** — 브리핑 → Master 승인 3건(범위 ②-a · 셸 시안 선행 · order-sim 직접 HTTP) → 실사에서 **뷰에 데이터 원천이 없음** 발견(헤드리스 CLI) → 셸 브리프 작성·전달 → **시안이 이미 앞서 있었다**(4섹션·role 프롭) → order-sim `GET /state`(sans-IO 도메인 + 토큰 검증 + CORS) → 셸 구현(권한·라우트·sticky·i18n·ia_map) → **E2E 가 잠복 공허 적발**(존재하지 않는 클래스 스코프) → 뷰 골격(시안 원문) → **실환경이 굶주림 결함 적발**(회전 커서) → 자체 리뷰가 **밀려난 오더 계수 누락** 적발(pending 집합 분리) | 서버(order-sim 4파일 + 신규 http.rs) + 클라(신규 5 + 수정 9 + locales 6) + e2e + .cowork(브리프 신규 · ia_map 개정) | **진행 중** — order-sim 30 · clippy 0 · tsc 0 · eslint 0 error · vitest **176** · **E2E 64/64** · 실환경 브라우저 |
| #123 | 2026-08-01 | **TASK-066 슬라이스 ① 착수 — 오더가 흐른다(서버 관통)** — 브리핑 → 코드 실사(`HostInterfacePort` **trait 미생성** · `Order::new` 호출자 테스트뿐 · 발행자만 없는 이벤트 3종) → **계획 밖 갭 발견**(first-fit 이 하역을 다른 로봇에) → Master 2택(어휘 = **오더 시뮬레이션** · 이송 = **2구간 + 로봇 핀**) → 포트·Order Manager·코어 결속·wire·gRPC `OrderService`·`servers/order-sim` → **양성 대조**(핀 끄면 실패 확인) → 게이트·E2E·실환경 관통 → **ADR-033** → 〔세션 후반〕 **시안 라운드 4회**: 예약 목록 부재 → 배치(대조 상단/좌우 2표) → **실패 주입 소속 근본 정정**(Master: *"왜 주문 시뮬레이터에 있을까"*) → 전역 하나 + 문구 정리 + 배속 → **확정** | 서버(ports 신규 1 · fleet 8파일 · order-sim 신규 · proto 소비) + 클라(fleet 4 + 테스트) + deploy + .cowork(ADR-033 · 브리프 · KB 4건) | **Done** — clippy 0 · fleet 87+14 · order-sim 12 · vitest **166** · **E2E 57** · 실환경 관통 · 커밋 9건 |
| #122 | 2026-08-01 | **B11 잔여(ⓒ) 착수 → 관제 헤더 KPI/알람 스트립** — 브리핑 → Master "a·b·c 중 뭐가 먼저 끝나나" → 코드 실측 답변 → **"시뮬레이터는 재논의 한번 하고, C부터"** → ⓒ 세 항목 실측(**복수 라이브 = 계약 블로커**, 화면 작업 아님) → KPI 스트립 선정 + B19 = KPI/알람 겸용 → 알람 축 실사(**발행자 부재 → B20**) → `health` 는 mode+battery 파생 판명, 후보 자체 기각 → 1단계 순수 함수 선행 → 시안 도착·임포트·대조(Master 지시 3건 반영 확인) → **메뉴 15항목 계약 대조 → 되는 것만**(Master 결정) → 구현·게이트·E2E·실환경 → Master "접기 버튼 괜히 넣었나" 문답 후 유지 | 클라(fleet 신규 3 + 수정 3 · ui/store · locales 3) + e2e + .cowork(브리프·B20) | **Done** — tsc 0 · eslint 0 error · vitest **163** · **E2E 56/56**(회귀 2건 적발·수정) · 실환경 확인 |
| #121 | 2026-08-01 | **Master "고쳐야 할 것" 목록 접수·처리(관제 실사형)** — 브리핑 → ① 마커 방향 식별 불가 → 화살촉 단독으로 과교정 → **시안 임포트로 원판+`navArrow` 원문 복원** → ② 미니맵 "어정쩡한 돋보기" → 해상도 단일 제약 + 클릭 이동 → 테두리 지적 **3왕복** 끝에 `ol.css` 기본 border 적발 → ③ stats 시안 대조 → **오더 축 서버 부재** 확인, Master "시뮬레이터 뒤로" + "화면은 만들어 놓자" → 2칸 + A8 별표 → ④ 헤더 중복 제거 → ⑤ 주석 정책 지시 → 세션 주석 축약 + 메모리 등재 → Master "세세한 건 전체 기능 후에" 로 마감 | 클라(fleet 4파일·layout·locales 3) + e2e + .cowork(이월 B18·B19) | **Done** — tsc 0 · eslint 0 error · vitest **133** · **E2E 52/52**(마감 전 일괄이 화면 변경분 2건 적발) · 커밋 2건 |
| — | — | 이전 세션(#120) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#123 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#119 · #118) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#122 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#117) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#120 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#116) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#119 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#112-B~#106) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#117 이관분` (R1 하베스트) | — | — |
| — | — | 이전 세션(#105~#095) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#108 이관분`·`#107 이관분` (R1 하베스트) | — | — |
| — | — | 이전 세션(#104~#097) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#107 이관분` (R1 하베스트) | — | — |

---

## 다음 시작점

> 단일 SSOT = `project_state.md` §다음 시작점(#125). 아래는 요약.

**#125 = TASK-066 슬라이스 ②-b (계약 확장).** ②-a 완료(#124). 남은 것 = `OrderState{Rejected, Cancelled}` + **ADR**(`RejectionReason` enum 이 `Copy` 를 깬다 — 사유를 `Order` 필드로 나를지 이벤트로 나를지 **선결**) · 거부 7종·취소 2종 + 대조 거부/취소 행 + 사유별 분포 · **발행 모드 B/C**(`JobTemplate` 실행계 배선, 이월 B24 어휘가 여기서 걸린다) · `StreamOrderStatus`(폴링 회전 커서를 대체) · **제어 API**(생기는 순간 **IA-Q9** = order-sim 이 역할을 안 본다, 즉시 도래).

**〔완료됨 — 아래는 #124 착수 시점의 계획〕 ~~TASK-066 슬라이스 ② (시뮬레이션 IA 4섹션 + 오더 시뮬레이션 뷰)~~** 슬라이스 ① 완료(#123, ADR-033) · **시안 확정 완료** — `OrderSimulation.dc.html` 최종본이 브리프 요구를 전건 반영했고 **구현은 시안 원문 기준**(브리프 `design_brief_066_order_simulation.md` 는 *왜*의 기록).

범위 = IA 4섹션(운영 / 솔루션 / **시뮬레이션** / 기준정보) · 발행 모드 B/C(**`JobTemplate` 실행계 배선 신설** — 기준정보엔 있고 실행계가 소비하지 않는다) · `OrderState{Rejected, Cancelled}`(**ADR 동반** — enum 을 넣으면 `Copy` 가 깨진다, 사유를 `Order` 필드로 나를지 이벤트로 나를지 **선결**) · 거부 7종·취소 2종 · 대조 모니터링(`StreamOrderStatus`) · **예약 목록 / 최근 발행** 두 표면. **한 세션에 안 들어간다 — 쪼개서 착수.**

이월 신규 = **B21**(거부 5종은 확률이 아니라 **세계·로봇 조작**으로 — 관제 아님, 시뮬레이션 › 환경/로봇) · **B22**(관제 되감기 배속 화면 라벨). 데모 기동 = `deploy/README.md` §Demo world + **§Order Simulation server**. 환경 점검 = `deploy/doctor.ps1`.

**환경(#114 갱신 — 바이너리 이름이 전부 바뀌었다)**: `<서버>-<동사>`. E2E 는 `--bin solution-serve-test --features test-support` · 출하는 `--bin solution-serve` · `--bin solution-migrate` / `--bin solution-openapi` · `fleet-serve` 는 `--features serve` · robot 은 `robot-serve`. 구 이름은 없고 `target/debug/` 잔여 산출물도 지웠다. 서버 통합 테스트는 `TEST_DATABASE_URL` + `PROBE_REQUIRE_DB=1` · 관제 시드 실측에는 `SIM-01`/`SIM-02` 로봇 개체 필요(등록 완료). **함정**: `npm run dev` 는 5173 이 물려 있으면 말없이 5174·5175 로 올라가고 Playwright 는 5173 만 본다 — 기동 전 `netstat -ano | grep :517` 로 이전 세션 vite 를 확인해 죽인다(#114 실측).

## 최근 결정/작업 메모

> 최근만. #061~#031 상세는 [state_archive.md](../../../06_evolution/state_archive.md) `최근 결정/작업 메모`.

- **#123 (2026-08-01)**: **오더 축 관통(슬라이스 ①) + 오더 시뮬레이션 시안 확정(커밋 9건).** **교훈 5건**: ① **"타입은 있는데 만드는 사람이 없다"에 만드는 사람을 붙였다** — #121·#122 가 두 번 본 그 패턴의 첫 해소. 새 화면을 붙이기 전에 **그 축의 발행자를 먼저 센다**는 규칙이 이번엔 착수 순서를 정했다 ② **상위가 하위의 답을 정하면 대역이 거짓이 된다**(KB #47, Master 질의) — 오더 시뮬의 "거부 8 %" 다이얼은 거부 7종이 전부 **Fleet 판정**이라 성립하지 않았고, **브리프가 v1 에서 의심 없이 물려받은** 것이었다. 판별 질문 = *이 스위치가 만드는 것은 내가 저지르는 일인가, 상대가 나에게 하는 일인가* ③ **경계 있는 스트림을 앞에서 자르면 "없다"가 아니라 "아직 아니다"를 본다**(KB #48) — `/rewind?limit=400` 이 오더 발행 **이전** 구간만 읽어 인테이크 실패로 판정할 뻔했다. limit 을 키우는 것은 해답이 아니다 ④ **AI 가 설정 축을 늘리는 쪽으로 기운다**(KB 함정 #28) — 한 세션에 제안이 **세 번** 접혔고(스코프 셀렉터 · 예약별 오버라이드 · 화면 설명 문구) 셋 다 같은 방향이었다. KB #46 이 이미 판별을 준다 ⑤ **시안에 "여기 없는 것"을 그리면 없는 것이 화면의 일부가 된다**(KB 함정 #29, Master 지적) — 구현이 걸러 주길 기대하면 안 된다. #121 이 보여 줬듯 **구현은 시안을 근거로 삼는다**. **부수 발견**: 관제의 배속(되감기 재생)과 시뮬의 배속(sim clock)이 **한 단어로 불리고 있었다** — ADR-017 이 경계한 함정의 세 번째 사례(→ 이월 B22).
- **#122 (2026-08-01)**: **KPI/알람 스트립 + 시뮬레이터 축 재논의(커밋 3건 푸시).** **교훈 4건**: ① **"타입은 있는데 만드는 사람이 없다"가 이 프로젝트의 반복 패턴이다** — #121 오더 축에 이어 알람(`AlarmRaised`/`Cleared`/`EmergencyTriggered`, 실발행은 `TaskFailed` 하나 → B20) · `SimulationFidelity`/`DeterminismLevel`(소비처 0) · `HostInterfacePort`(trait 미생성). **새 화면을 붙이기 전에 그 축의 발행자를 먼저 센다** ② **미소비처럼 보이는 신호가 파생일 수 있다** — `velocity`·`health` 둘 다 소비처가 없었지만 `health` 는 `grade_for` 가 mode+battery 로 계산한 것이라 KPI 로 놓으면 재포장이었다(내가 쓴 브리프의 중복 금지에 내가 걸렸다). **진짜 미소비는 `velocity` 하나** ③ **위치로 고르는 선택자는 표면이 하나만 늘어도 다른 것을 잰다**(KB 함정 #27) — 접기 버튼 추가로 `button.first()` 가 어긋났고, 같은 세션에서 알람 문구가 피드·스트립 양쪽에 뜨며 전역 선택자도 깨졌다 ④ **재현 가능한 실행 ≠ 재현 가능한 생성기**(KB #45, Master 정정) — 결정론을 이유로 host-sim 을 끌어안으려 했으나, 시간이 내 시스템 경계에서 정의되면 재현의 근거는 **기록된 로그**다. 이 정정이 오히려 **분리 유지**의 강한 근거가 됐다(외부다움이 곧 기능). **Master 원칙 등재**: 애매한 것은 옵션화하되 **현장 변이만**, 내부 미결은 결정한다(KB #46).
- **#121 (2026-08-01)**: **Master "고쳐야 할 것" 목록 접수·처리 세션(커밋 2건).** **교훈 5건**: ① **시안이 답을 갖고 있으면 논쟁하지 말고 원문을 연다** — 마커를 "화살촉 단독"으로 과교정했다가 `AppShell.dc.html` 임포트로 되돌렸다. 시안은 처음부터 원판+화살촉이었고 결함은 **화살촉 형태 하나**(시안 `navArrow` 를 `RegularShape points:3` 로 근사)였다. Master 의 최초 지적이 글자 그대로 정확했는데 내가 넓게 읽었다 ② **서드파티 컨트롤을 CSS 로 덮을 때 같은 선택자의 나머지 선언은 살아 있다** — 미니맵 "검은 테두리" 지적을 세 번 왕복한 끝에 정체가 `ol.css` 의 `.ol-overviewmap-map { border: 1px }` 였다. 우리는 그 선택자의 width/height 만 덮고 있었고, 사각 요소라 라운드 컨테이너의 `overflow:hidden` 에 **네 모서리만 잘려** "코너에만 테두리가 없는" 모양이 됐다. 두 번째·세 번째 지적을 내가 각각 다른 대상으로 오독한 것이 왕복의 원인 — **지적이 반복되면 대상부터 다시 확정한다** ③ **화면에서 무언가를 걷어내면 그 값을 읽던 spec 이 함께 옮겨야 한다** — 헤더의 로봇 수를 제거하자 `fleet-monitor.spec.ts` 가 정확히 그 자리에서 실패했다(상태바로 이전). 마감 전 일괄 E2E 가 이것과 오더 stat 칸 수 2건을 잡았다 ④ **UI 결함처럼 보이는 것이 축 부재일 수 있다** — "오더 아래 상태 표기가 하나뿐"은 클라 문제가 아니라 **Fleet 이 `Order` 를 런타임에서 만들지 않고 `FleetUpdate` 에 `orders` 가 없는** 것이었다. 화면만 선행하되 `*`(이월 A8 관용구)로 계약 부재를 화면이 말하게 했다 ⑤ **뷰 상태의 주인은 제약이다**(#119 재사용) — OL `OverviewMap` 의 줌 추종을 사설 메서드 override 대신 **허용 해상도 단일 제약**으로 눌렀다. **Master 지시 등재**: 주석은 핵심만(장황한 서사형 금지, 다른 작업 중 발견해도 정리) — 메모리 `comment-brevity-discipline`. 검증 = tsc 0 · eslint 0 error · vitest 133 · **E2E 52/52**.
- **(#120 · #119 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#123 마무리 하베스트 이관분` — R1 최근 3세션 = #123·#122·#121)**
- **(#118 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#121 마무리 하베스트 이관분` — R1 최근 3세션 = #121·#120·#119)**
- **(#117 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#120 마무리 하베스트 이관분` — R1 최근 3세션 = #120·#119·#118)**
- **(#116 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#119 마무리 하베스트 이관분`)**
- **(#114 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#118 마무리 하베스트 이관분` — R1 최근 3세션 = #118·#117·#116)**
- **(#113 · #112-B · #112-A · #111 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#117 이관분` — R1 최근 3세션 유지)**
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
| #123 | 2026-08-01 | **TASK-066 슬라이스 ① — 오더가 흐른다(서버 관통, ADR-033)** — ports/probe-host-interface(폴링 계약) · order_manager(모드 A = 2구간 이송) · **미션-로봇 결속**(양성 대조 검증) · 실패 태스크→미션 실패(잠복 결함) · FleetUpdate.orders · **관제 별표 제거** · servers/order-sim(별도 프로세스, 단위=예약) · gRPC OrderService. **오더 시뮬 시안 4라운드 → 확정**(실패 주입 소속 근본 정정 포함). clippy 0 · fleet 87+14 · order-sim 12 · vitest **166** · **E2E 57** · 실환경 관통 · 커밋 9건 |
| #122 | 2026-08-01 | **관제 헤더 KPI/알람 스트립(B19 + B11 KPI)** — KPI 4칸 + 알람 점유·순환 · 운영현황 접기 · "실시간" 제거 · 휴지통→⋯ 메뉴(되는 것만) · 이월 B20(알람 발행자 부재). vitest **163** · **E2E 56/56** |
| #121 | 2026-08-01 | **Master "고쳐야 할 것" 목록 접수·처리(관제 실사형)** — 마커 시안 원문 복원(원판+navArrow) · 미니맵 조망 복귀 + 클릭 이동 + ol.css 기본 테두리 제거 · 오더 stats 2칸 선행(+A8 별표, 축은 시뮬레이터 뒤) · 헤더 중복 제거 · B18·B19 등재 · 주석 정책 메모리. vitest 133 · **E2E 52/52** · 커밋 2건 |
| #120 | 2026-07-31 | **논의·정비** — AppShell 210건 종결(시안 사본 잔재 2곳 추가 삭제 + 소스 결백) · 루트 가짜 node_modules 청소 · **도커 필수 정책**(compose 유일 경로 + redis 7.4.10/influxdb 2.7.12 고정, deploy/README §Dev-infra policy) · **재현 체계**(dev_environment_guide.md · extensions.json · rust-toolchain 1.96.0 · engines · doctor.ps1 14/14). 커밋 3건 |
| #119 | 2026-07-29 | **B11 슬라이스 2(Live Rewind) 구현 + 실사 연동** — Frame 적재·/rewind(CORS)·창 길이 env·벽시계·이벤트 보강(미션 이름+담당 로봇)·Redis ConnectionManager · RewindBar+과거 모드+표시 원천 전환+마커 토글+2줄 타임라인+로컬시간 · 셸 100vh·OL 제약 해소 · compose noeviction · #118 소급 마감. fleet 84 · vitest 133 · **E2E 52/52** · 실Redis 재시작 관통 · 커밋 14건 |
| #118 | 2026-07-28 | **B11 슬라이스 1(맵 표현 심화) 구현 완료** — 예제 DXF 발행(`demo-1층-레이아웃` v1 @4709d97c) · 밀크런 링 16노드·16링크 승격 live+start · `demo-world.ir.json` 단일 SSOT+핀 테스트 2건 · WS `route`/`zones`/`chargers` + 스텁 웨이포인트 주행 + `DEMO_PATROL` · 클라 레이어 4종+네비형 마커+범례 7종 · 잠복 결함 1건(존 핸들 위치 인덱스) 수정. fleet 80 · vitest **124** · **E2E 51/51** · 브라우저 실확인 · 커밋 4건 |
| #117 | 2026-07-28 | **저심각 C1~C3 전량 청산 + B11 슬라이스 1 준비** — 큰 작업 3건 트리거 이동(B15·B16·B17+B2 병합) · 해소 12건(트립 스윕·send_timeout·틱 배치·action_id 유일화·다이얼로그 잔상·RBAC Manager+Modify 프로브·CrudTable 제네릭(캐스트 12→0)·EditStep 분리·chip 공용화·CrudResource 유니온·`Sim*`→`Stub*`·fleet e2e 헬퍼) + 서버 CRUD 스캐폴드 no-action 종결 · 시안 갱신 대조 클린(경로=노드 체인) · **예제 DXF**(자동차 조립/부품 60×40 m + 생성기 + 파서 고정 테스트). 워크스페이스 1878/0 · vitest 119 · **E2E 50/50** · 커밋 11건 |
| #116 | 2026-07-27 | **Storybook 은퇴(ADR-032)** — 스토리 5파일/13개(단언 0)·커버리지 56 중 5·`vitest 131`=118+13·CI 가 그 13개 때문에 Chromium 설치. 절단 = `.storybook/`+스토리 5+패키지 10종(**113 제거**)+vite/eslint/gitignore/CI 스텝. **ignore 를 걷으니 `storybook-static/` 9.8 MB 잔재 노출**(eslint 13 에러) · 죽은 코드 `probeTheme` 제거 · #114 설계 근거 소멸 명시. 문서 두 갈래(tech_stack 행 교체·MS-007 박스·**EV-004 Superseded + EV-007 신설**). tsc 0 · eslint 0 err · **vitest 118** · **E2E 48/48**. 커밋 `6f502da` |
| #114 | 2026-07-26 | **A6 · A11 · A4-a 해소** — 미니맵 접기 토글 + 접힌 상태 기억(OL 이 접힘 이벤트를 안 줘 버튼 클릭 직접 청취) · 바이너리 `<서버>-<동사>` 통일(구 이름 산출물 제거 + 컨벤션 등재) · **`localized` 5홉 관통으로 A4 전건 종결**(원점은 실재하는 자리 → 측위 전 좌표를 위치로 승격하지 않는다, 팝업 접근 회귀 동반 차단, `interface_contract` §6.3.1 예시 실계약으로 정정). 워크스페이스 전 스위트 그린 · vitest 131 · **E2E 47** · 실서버 브라우저 실측 |
| #113 | 2026-07-26 | **A3 · A8 · A4-b 해소 + ADR-031** — 테스트 전용 강제 삭제 API(`test-support` feature, `serve`/`serve-test` 바이너리 분리) + E2E `cleanup` 픽스처(잔재 delta 0) + 잔재 255행·자산 96디렉터리 청소 + 계약 부재 필드 `*` 표기(ui_spec 규칙화) + 초기 위치 지정 지도 제스처·영속화 + **ADR-031 측위 프로파일**(ADR-027 §5 저장 키 정정). 서버 139/146 · vitest 114 · **E2E 45** · 커밋 9건 푸시 |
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
