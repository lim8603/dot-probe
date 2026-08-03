# My State — lim8603

> 개인 작업 상태 인덱스 — 내 세션의 AI가 가장 먼저 읽는 개인 문서. **현재 + 포인터만 유지**한다. 과거 세션 누적분은 [state_archive.md](../../../06_evolution/state_archive.md) `## my_state.md 이관분` 참조.

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 이름 | lim8603 |
| 역할 (Role ID) | Master (프로젝트 오너) |
| 활성 Milestone | **MS-008 — In Progress** (MS-007 병행) — **#131**: **②-b2 제어 API 슬라이스 1+2**. **IA-Q9 종결**(order-sim 이 처음으로 역할을 본다 — Developer/Administrator, **읽기도 같은 등급**, 401·403 분리) · **지목형 취소**(확률이 못 하던 절반 — 그 줄을 눌러 재현 가능하게) · **시작/정지/리셋**(정지가 성립하려면 **시계가 정지를 알아야** 했다 — 고정 원점 → 델타 누적). **착수 순서가 실사로 뒤집혔다**(`PackRef` 가 셋 중 가장 막혀 있다 — 로봇이 팩을 받을 경로가 제품에 없다 = MS-008). **내 가정 2건이 반증됐다**(`accepted` 상수 `true` → 참이 될 수 없는 가지 + 확인 안 한 사실 위의 주석) · **선재 결함 2건 동반 해소**(E2E 가 #126 이후, 감사 IP 가드가 #129 이후 각각 죽어 있었다). **Master 지시 2건 등재** = **B33**(시뮬 ⊥ 라이브 — 어휘는 이미 계약에 있고 읽는 쪽이 없다) · **B34**(권한 재정립은 개발 막바지 + **자기 자신보다 높은 권한으로의 변경 불가** 정책). 게이트 = clippy 0 · workspace **2022** · order-sim **45** · vitest 185 · **E2E 66/66**. **다음(#132) = 슬라이스 3 예약 편집**(저자 결정 선행). 〔직전 #130〕 지시 순서 **0 → 1 → 2** 완주. **0 = TLS 실환경 관통 검증**(#129 이월 종결 — 관통은 전건 성립했고 **검증 행위가 결함 4건**을 냈다: 인증서가 git 에 들어갈 뻔 · 배너가 `ws://` 안내 · 클라 TLS 절차 미문서 · **경고가 기본 기동에서 안 보임**) · **1 = B31 ⓐ 인증서 만료 경고**(ADR-041 Amendment — 30일 WARN · 만료 ERROR · **기동은 막지 않음**) · **2 = ②-b2 `StreamOrderStatus` + B25 해소**(오더 상태가 푸시로 · 회전 커서 은퇴 · 미션 id 가 포트→화면 관통 · **`OrderStatus.external_id` 딸려 나옴**) · **+ CI 예산 정책**(기본 스킵 6조건, `CLAUDE.md` §CI 실행 정책) + **`tick_timer` 공허한 단언 수정**. **오탐 1건 자체 정정**(빈 맵 = vite 콜드스타트) · **HC-2026-08-02-001 → Deferred**(Master, 트리거 = 출시). **다음(#131) = Master 지시 대기** — ②-b2 잔여 3(제어 API → IA-Q9 / `PackRef` / 작업양식 id 참조) · B31 ⓑⓒ · B28. 〔직전 #129〕 **B29 보안 축 슬라이스 1+2** — 취약점 처리 절차·SBOM(**ADR-040**, 비대칭 게이트) + 전송 보안(**ADR-041**, TLS 4표면 · 사이트 CA · **gRPC mTLS = B30 종결**). **CI 가 `serve` feature 를 안 보고 있던 것**을 함께 고쳤다. ⚠ TLS 실환경 관통 미검증 · **#128**: `SyncFleet` robots scope + CI 2주 red 복구 · **#127**: 플릿 정합 축이 라이프사이클에서 갈라졌다(**ADR-039** `SyncFleet` + Amendment = **소속 ≠ 제어 가능**, 층간 위임) · **#126 이월 실환경 검증 종결**(선언이 배정에 도달 `applied=2` · 연속 적재 `total_tasks=5`) · **결함 2건**(F1 수용 판정이 스텝 미참조 → 해소 · F2 커미셔닝 폭발 반경 → 절반 해소, 나머지는 `SyncFleet`). 〔직전〕 ②-b1 거부·취소(ADR-034) · ②-b2 항목 0 엑스트라 관통(ADR-036) · 능력 관통(ADR-038) + 가변 시퀀스(ADR-037). **설계 완료·구현 대기** = ADR-035 운반물 소재 판정(B26) · **ADR-039 `SyncFleet`(B12)**. **다음(#128) = Master 지시 대기** — 후보 = B12 구현 / ②-b2 잔여 / B28 동적 편입 |
| 마지막 갱신일 | 2026-08-02 (#131 마감) |
| 참조 세션 로그 | session_2026-08-02_006.md (#131) |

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
| **#131** | 2026-08-02 | **②-b2 제어 API 슬라이스 1+2 — IA-Q9 종결 + 지목형 취소 + 시작/정지/리셋** — order-sim 역할 검사(401·403 분리, 게이트 한 곳) · `OrderWithdrawer`/`RunControl` 트레이트 · **정지가 성립하도록 시계를 델타 누적으로** · `reset` 은 재시드(외부 id 는 제외 — 되감으면 `DuplicateOrder`). **선재 결함 2건**(`robots.spec.ts` #126 이후 · 감사 IP 가드 #129 이후) 해소. **B32·B33·B34 신설**. workspace **2022** · order-sim **45** · **E2E 66/66** · 커밋 7건. session_2026-08-02_006.md |
| **#130** | 2026-08-02 | **TLS 실환경 관통 검증 + B31 ⓐ + `StreamOrderStatus`/B25 + CI 예산 정책** — 검증이 결함 4건을 냈다(인증서 gitignore · 배너의 잘못된 스킴 · 문서에 없던 클라 절차 · **기본 기동에서 안 보이던 경고**). workspace 2020 · fleet(serve) 175. session_2026-08-02_005.md |
| **#129** | 2026-08-02 | **B29 제품 보안 축 슬라이스 1+2** — 브리핑 → Master 지시 *"2"*(보안). 〔1〕 취약점 절차 + SBOM(ADR-040): 첫 스캔이 권고 **10건**(감시가 없어서 안 보였을 뿐), **8건 해소 · 2건 판정**. 게이트를 **비대칭**으로(스케줄이 막고 PR 은 보고만). ⚠ 승인받은 GitHub 비공개 신고가 **비공개 리포엔 없는 기능** → HC-2026-08-02-001. 〔2〕 전송 보안(ADR-041): Master 결정 4건 전부 권장안, `core/probe-tls` 신설, **B30 종결**. **CI 가 `serve` 를 한 번도 빌드 안 하고 있었다**(미사용 import 1 + clippy 4). | MS-008 / 보안 축 | 완료 (clippy 0 · workspace **2014** · fleet(serve) **170** · order-sim(serve) **39** · 핸드셰이크 4종 · 커밋 9건 푸시) |
| **#132** | 2026-08-03 | **B 슬라이스 — 포트 도메인 + 실서버 검증** — 브리핑 → Master 지시(②-b2 잔여 3건 + 실서버 확인) → 착수 실사(세 항목의 벽) → **Master 정정 4건**(그중 3건은 리포를 열었으면 나왔다 — `work_instruction_execution` 이 카탈로그에 이미 있었다 · 포트를 "앵커"라 부름 · 질문 프레임) → **Master 설계 답 3건**(시뮬레이션 작업 도메인 · 포트는 접점 노드 필수 · 작업지시서는 Capability) → **승인**(B→A→C, 배지+속성 목록) → B 구현(world·solution·fleet·client) → **실서버 3프로세스가 결함 3건 적발**(배선 누락 · Snap 이 클릭 먹음 · E2E 가 렌더 전 클릭) → 브라우저 육안 확인 → **Master 실화면 지적 4건 접수**(되감기 351 MB · 시안 불일치 · 예약 편집 부재 · CI 브랜치) | probe-world 5 + solution 5 + fleet 5 + client 12 + locales 6 + e2e 3 + deploy 2 + .cowork(이월 B35·B36·B37) + `docs/security/` 이동 | **Done** — clippy 0 · **workspace 2032** · fleet(serve) **179** · vitest **189** · **E2E 66/66** · 실환경 관통 · 커밋 9건 |
| **#128** | 2026-08-02 | **B12 `SyncFleet` robots scope 구현 + CI 복구 + 보안 규제 조사** — 브리핑 → Master 지시 *"1"*(B12) → 착수 실사(나머지 3 scope 는 **소비자가 0**, QUIESCE seam 은 `begin_tick`) → **Master 승인 3건**(oneof=robots만 · QUIESCE=명시 거절 · 트리거=3축 자동+명시 재시도) → 구현 중 **전체 스냅샷 회수가 다중 소유자에서 남의 선언을 지우는 것** 발견(실환경에 `robot_assignments: []` 인 `Running(Live)` 가 **이미 있었다**) → **주인 키 + 주인별 로스터/해시**(ADR-039 **Amendment 2 ⑨⑩**) → 실환경 3프로세스 **재시작 0회** 관통 → **Master 질문(fmt 되돌린 사유)** → **정정: 기준은 저자성이 아니라 내용** → 확인해 보니 **CI 가 2026-07-18 이후 계속 빨간불**(fmt 관문이 막혀 clippy·test 가 CI 에서 한 번도 안 돎) → 전량 포맷(**가려져 있던 clippy 1건 노출**) → 관문 열리자 **플랫폼 의존 결함 적발**(`sanitize_filename` 이 *서버* OS 구분자를 따름 — Windows 에서만 2주간 통과) → **CI 5잡 전량 그린** → **Master 신규 요구(TLS)** → 유럽·미주·아시아 전수 조사 → `docs/research/security/` + **B29 재정의 · B30 신설** | proto + ports 1 + fleet 3 + solution 6 + 클라 1 + fmt 12파일 + `docs/research/security/` 2 + .cowork(ADR-039 Am.2 · registry · KB #53 · 이월 B29/B30) | **Done** — clippy **0** · **workspace 2001**(이전 1995) · fleet **143**(이전 133) · fmt 0 · vitest 182 · **CI 5잡 success(7/18 이후 처음)** · 커밋 7건 푸시 |
| #127 | 2026-08-02 | **ADR-039 플릿 정합 축 + #126 이월 실환경 검증 + 결함 2건** — 브리핑 → **Master 발의**(*"SyncFleet 이 되어야 하는 거 아닌가? 처음에만 밀어 넣으면 변경 적용은?"*) → 코드 실사로 **`InitFleet` 이 두 일을 얹고 있음** 특정(라이프사이클 1회 + 복제 N회 → 반영 경로가 stop→start 뿐) → **현장 질문 3건 → Master 답변**(실시간 교체 필요 · exe 는 외부 솔루션 몫 · **고장 로봇은 전원 꺼 둠 = 연결 안 됨이지 제거 아님** · **엘리베이터 층간 위임**) → 답변 3이 초안의 *"목록에 없으면 삭제"* 를 고침 → **ADR-039**(6결정) → Q1·Q2 승인 + **Master 정정**(*"Q2 는 옵션이야"* → `DRAIN`|`QUIESCE` 둘 다) → **실환경 3프로세스**(ⓐ `applied=2` · ⓒ `total_tasks=5` · **ⓑ 결함 발견**) → **F1 수정**(단일 출처 파생 + 한 로봇 전량 판정, **양성 대조** + 실환경 양방향) → **F2 판단·수정**(배정 개체만 커미셔닝, 부분 수용 기각) → **Master 현장 지식 5라운드**(제어 가능 ≠ 소유 · UI 구분 · SSDP/probe-agent 발견 · 엘리베이터 = 로봇 자치 구간 · **오더/미션 처리 미계획**) → **ADR-039 Amendment** + **B28 신설** → KB #33~#35 | fleet 3파일 + solution 1 + .cowork(ADR-039 신규+Amendment · registry · project_state · KB 3 · 이월 B28) | **Done** — clippy **0**(workspace) · **workspace 1995** · fleet **133**(이전 129) · 실환경 양방향 · 커밋 5건 푸시 |
| #126 | 2026-08-02 | **(후반) 능력이 관통하는 속성이 됐다(ADR-038) + 가변 길이 작업 시퀀스(ADR-037)** — Master 지시(*"capability 가 완전히 정의돼 있지 않다고 가정하고 없으면 추가하면서 (…) 전체를 관통하게 만들고 mission planner 를 짜야지"*) → 실사로 **끊긴 곳 2개 특정**(Fleet 이 기준정보 능력을 안 읽음 · 설비는 능력 개념 부재) → **검증 붙이자 드리프트 발각**(픽스처 대문자 ↔ Fleet 소문자) → 카탈로그(`x-` 벤더 확장) · 설비 컬럼 0027 · 신규 2종 · **InitFleet 양쪽 이행**(계약에 이미 있던 필드를 이어감, **선언이 어댑터 보고를 이김**) · Solution `start` 커미셔닝 · `GET /capabilities` 폼 제안 · 가변 시퀀스(연속 적재 이동 생략) · **proto 7번 회수** · **주석 스타일 교정**(Master 지적, 서사형 전량 축소) | ports 2 + fleet 6 + solution 8(신규 2) + 클라 5 + proto + .cowork(ADR 2 신규 + Amendment · registry · QA F-01/F-02 · KB 3) | **Done(실환경 제외)** — clippy 0 · workspace 전량 · fleet **129** · solution **80** · vitest 182 · tsc 0 · **⚠ 실환경 미검증** |
| #126 | 2026-08-02 | **(전반) TASK-066 ②-b2 항목 0 — 상위가 보낸 것이 버려지지 않는다(ADR-036)** — 브리핑 → Master 승인(권장대로) + **지시 1건**(필드명 `extra_json`/`extra_data` 재판단) → 착수 실사로 **경계 10개 중 떨어뜨리는 2곳** 특정(gRPC 핸들러 · VDA5050 매퍼) + **태스크 층 슬롯은 이미 있었음** 확인 → 리포 선례(`policy_json`)로 **`extra_json` 판단 + Plan 의 `extras` 자체 정정**(층 건너 이름 유지) → ADR-036(형태 = JSON 문서, `Struct` 는 수를 double 로 만들어 기각 · 거처 = `OrderSpec` · 문법 오류는 `invalid_argument`) → proto·port·도메인·플래너·매퍼·order-sim 배선 → **`HOST_EXTRA_KEY` 를 ports 로 이동**(어댑터는 서버 크레이트에 의존 불가) → 게이트 → **실환경 관통**(관측 함정 = 큐 발산이 대상 오더 배차를 가림 → 예약 1건으로 좁힘) | proto + ports 2 + fleet 5파일 + vda5050 매퍼 + probe-tests + order-sim 2 + deploy 2 + .cowork(ADR 신규 · registry · interface_contract · QA) | **Done** — clippy 0 · workspace 전량 그린 · fleet **125**+16 · order-sim 35 · host-interface 10 · probe-tests 59 · 실환경 관통 · 클라 변경 0 |
| #125 | 2026-08-01 | **TASK-066 슬라이스 ②-b1 — 발행한 오더가 조용히 사라지지 않는다** — 브리핑 → Master 지시 2건(미결 확인 **영구 종결** · ②-b 착수) → 착수 실사가 계획서 전제를 뒤집음(*"enum 이면 Copy 가 깨진다"* 는 부정확, 진짜 축은 **평탄화 경로 수**) → **범위 ②-b1 분할 + 사유는 Order 필드 + 전용 이벤트**(Master 승인) → ADR-034 → 도메인·포트·proto·wire·gRPC → **테스트가 CancelKind 판정 기준을 반증**(Received 무지속) → **Master 정정: 이송에서 운반물의 위치가 판단 기준** → mission_robot 기준 + 운반 로봇 지목 → order-sim 사유별 카운터·취소 주입 → 클라 대조표 계약부재 표기 제거·사유별 분포 → 게이트·실환경 2형태 → **후반: Master 현장 지식 6라운드 → ADR-035 신설·승인** → **문답 체계 신설**(field_knowledge_qa) + 첫 4문답 → B24 종결 | 계약(proto·event·port) + fleet 8파일 + order-sim 2 + 클라 7 + .cowork(ADR 2 · QA · KB · 이월 3) | **Done** — clippy 0 · fleet 117+16 · order-sim 37 · vitest **182** · **E2E 64/64** · 실환경 2형태 · 커밋 7건 푸시 |
| #124 | 2026-08-01 | **TASK-066 슬라이스 ②-a — 시뮬레이션이 IA 의 네 번째 섹션이 됐다** — 브리핑 → Master 승인 3건(범위 ②-a · 셸 시안 선행 · order-sim 직접 HTTP) → 실사에서 **뷰에 데이터 원천이 없음** 발견(헤드리스 CLI) → 셸 브리프 작성·전달 → **시안이 이미 앞서 있었다**(4섹션·role 프롭) → order-sim `GET /state`(sans-IO 도메인 + 토큰 검증 + CORS) → 셸 구현(권한·라우트·sticky·i18n·ia_map) → **E2E 가 잠복 공허 적발**(존재하지 않는 클래스 스코프) → 뷰 골격(시안 원문) → **실환경이 굶주림 결함 적발**(회전 커서) → 자체 리뷰가 **밀려난 오더 계수 누락** 적발(pending 집합 분리) | 서버(order-sim 4파일 + 신규 http.rs) + 클라(신규 5 + 수정 9 + locales 6) + e2e + .cowork(브리프 신규 · ia_map 개정) | **진행 중** — order-sim 30 · clippy 0 · tsc 0 · eslint 0 error · vitest **176** · **E2E 64/64** · 실환경 브라우저 |
| — | — | 이전 세션(#123) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#126 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#122) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#125 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#121) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#124 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#120) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#123 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#119 · #118) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#122 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#117) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#120 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#116) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#119 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#112-B~#106) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#117 이관분` (R1 하베스트) | — | — |
| — | — | 이전 세션(#105~#095) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#108 이관분`·`#107 이관분` (R1 하베스트) | — | — |
| — | — | 이전 세션(#104~#097) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#107 이관분` (R1 하베스트) | — | — |

---

## 다음 시작점

> 단일 SSOT = `project_state.md` §다음 시작점(#130). 아래는 요약.

**#130 = Master 지시 대기.**

**⚠ 먼저 할 것 1건 — TLS 실환경 관통 미검증(#129).** 기동 명령이 바뀌었다(`--features …,insecure-plaintext`). 문서는 전부 갱신했으나 **3프로세스 + 브라우저로 굴려 보지 않았다.** 둘 다 확인 — ⓐ `probe-cert-issue` 로 인증서를 내고 `https`/`wss` 로(클라 `VITE_FLEET_WS_URL`·`VITE_ORDER_SIM_URL` 스킴 · 브라우저에 `ca.crt` 신뢰 · Solution→Fleet mTLS 관통) ⓑ 평문 feature 로 기존처럼(회귀 없음).

**환경 메모(#129 신설)**: 로컬 서버 기동에 **`insecure-plaintext` feature 가 필요하다** — 없으면 *"PROBE_TLS_CERT and PROBE_TLS_KEY must be set"* 로 기동을 거부한다(의도된 fail-closed). 기동 명령 원문 = `deploy/README.md` §Transport security. 인증서는 `cargo run -p probe-tls --bin probe-cert-issue -- --out deploy/certs --host …`.

**〔완료됨 — #129〕 ~~B29 슬라이스 1(취약점 절차·SBOM)~~ · ~~슬라이스 2(TLS + B30)~~**

**〔#128 시점의 후보 목록 — 유효〕** 후보 넷 — ① **②-b2 잔여**(`StreamOrderStatus` 는 **설계 결정 1건 동반**: 푸시로 바꾸면 order-sim 의 회전 커서·재조정 패스가 남는지 없어지는지 · **B25 단독**은 그 결정과 무관하게 떼어낼 수 있는 작은 조각 · 제어 API 는 **IA-Q9 → 시안 선행**) ② **B28 동적 편입**(규모 최대, **Master 판단 1건 미계획**) ③ **B29/B30 보안**(조사 완료 — 가장 싸고 기한 가까운 것 = **취약점 처리 절차 + SBOM**, CRA 2026-09-11) ④ **B12 잔여 scope**(**트리거 미도래** — 지금 하면 ADR-039 Am.2 ⑪ 을 스스로 어긴다).

**Master 확인 대기 3건** — ⓐ `RobotConfig.capability_params` 를 이어갈지(양쪽 미소비, 패턴 #9) ⓑ 보안 조사 §6 미확인 5건 ⓒ **HC-2026-08-02-001 제품 보안 연락처**(#129 — GitHub 비공개 신고가 비공개 리포엔 없는 기능이라 지금 창구는 `[SECURITY]` 이슈. 출시 전에는 실물이 있어야 한다).

**환경 메모(#128 신설)**: **`cargo fmt --all` 은 정상 운영 절차다**(로컬 rustfmt = 핀된 1.96.0 = CI 가 요구하는 정본). 그리고 **푸시 후 `gh run list --branch develop` 로 결론까지 확인한다** — 로컬 게이트 그린은 CI 그린과 다른 문장이고, #128 이전 2주간 그 차이가 보이지 않았다.

**〔완료됨 — #127〕 ~~실환경 관통 검증(#126 미실시)~~** · **〔완료됨 — #128〕 ~~B12 `SyncFleet` robots scope~~**

**그다음 = TASK-066 ②-b2 잔여.** ~~⓪ 엑스트라~~ 완료 · ~~① 가변 길이 시퀀스~~ **완료(ADR-037)** — 남은 것은 **작업양식 id 참조**(`job_templates` 는 Solution DB, Fleet 의존 0 → **B12 라이프사이클 뒤**)와 `PackRef` 스텝 ② **StreamOrderStatus**(+ B25 `linked_mission_ids`) ③ **제어 API**(IA-Q9 도래, 취소 권한은 발원지별 하드코딩 금지). **대기** = B26(소재 판정) · B27(현장 발원 오더).

**#126 이 연 설계 안건 2건** — ⓐ **운반물 레퍼런스의 요구 능력 축**(Master F-01: 인스턴스→레퍼런스→요구→배정 필터. 지금 `Subject{Robot, Equipment}` 에 *요구하는 쪽*이 없다) ⓑ **`extra_json` 영속·조회**(capability 가 해석의 근거 — 전부 저장이 아니라 그 능력이 저장하라는 것만).

**〔완료됨 — 아래는 #124 착수 시점의 계획〕 ~~TASK-066 슬라이스 ② (시뮬레이션 IA 4섹션 + 오더 시뮬레이션 뷰)~~** 슬라이스 ① 완료(#123, ADR-033) · **시안 확정 완료** — `OrderSimulation.dc.html` 최종본이 브리프 요구를 전건 반영했고 **구현은 시안 원문 기준**(브리프 `design_brief_066_order_simulation.md` 는 *왜*의 기록).

범위 = IA 4섹션(운영 / 솔루션 / **시뮬레이션** / 기준정보) · 발행 모드 B/C(**`JobTemplate` 실행계 배선 신설** — 기준정보엔 있고 실행계가 소비하지 않는다) · `OrderState{Rejected, Cancelled}`(**ADR 동반** — enum 을 넣으면 `Copy` 가 깨진다, 사유를 `Order` 필드로 나를지 이벤트로 나를지 **선결**) · 거부 7종·취소 2종 · 대조 모니터링(`StreamOrderStatus`) · **예약 목록 / 최근 발행** 두 표면. **한 세션에 안 들어간다 — 쪼개서 착수.**

이월 신규 = **B21**(거부 5종은 확률이 아니라 **세계·로봇 조작**으로 — 관제 아님, 시뮬레이션 › 환경/로봇) · **B22**(관제 되감기 배속 화면 라벨). 데모 기동 = `deploy/README.md` §Demo world + **§Order Simulation server**. 환경 점검 = `deploy/doctor.ps1`.

**환경(#114 갱신 — 바이너리 이름이 전부 바뀌었다)**: `<서버>-<동사>`. E2E 는 `--bin solution-serve-test --features test-support` · 출하는 `--bin solution-serve` · `--bin solution-migrate` / `--bin solution-openapi` · `fleet-serve` 는 `--features serve` · robot 은 `robot-serve`. 구 이름은 없고 `target/debug/` 잔여 산출물도 지웠다. 서버 통합 테스트는 `TEST_DATABASE_URL` + `PROBE_REQUIRE_DB=1` · 관제 시드 실측에는 `SIM-01`/`SIM-02` 로봇 개체 필요(등록 완료). **함정**: `npm run dev` 는 5173 이 물려 있으면 말없이 5174·5175 로 올라가고 Playwright 는 5173 만 본다 — 기동 전 `netstat -ano | grep :517` 로 이전 세션 vite 를 확인해 죽인다(#114 실측).

## 최근 결정/작업 메모

> 최근만. #061~#031 상세는 [state_archive.md](../../../06_evolution/state_archive.md) `최근 결정/작업 메모`.

- **#129 (2026-08-02)**: **B29 보안 축 — 슬라이스 1(ADR-040) + 슬라이스 2(ADR-041), 커밋 9건 푸시.** **교훈 6건**: ① **"권고 0건"과 "안 보고 있었다"는 다르다** — 도구를 처음 켜자 10건이 나왔다. 새 감시 축의 첫 실행은 성적표가 아니라 **기준선**이다. ② **자동 게이트는 "고쳐라"가 답이 아닌 경우 즉시 거짓말한다** — 수정본이 없는 것(`rsa`, 컴파일도 안 된다)과 하향뿐인 것(`react-router`, RSC 미사용)이 첫 실행에 이미 있었다. 게이트를 만들기 전에 **분류 단계**를 설계한다. ③ **면제는 스위치가 아니라 판정이고, 판정에는 무효화 조건이 붙는다** — *"우리는 MySQL 을 안 쓴다"* 는 영원한 사실이 아니다. ④ **내가 준 선택지의 전제가 틀릴 수 있다** — *"GitHub 비공개 신고 = 지금 동작하는 유일한 경로"* 로 승인을 받았는데 **비공개 리포엔 없는 기능**이었다(404). 확인에 1분이 든다면 그 1분은 **질문 앞**에 쓴다. ⑤ **닿지 못하는 게이트는 못 본 코드에 그린을 보고한다** — `serve` feature 가 CI 에서 한 번도 안 돌고 있었다(미사용 import 1 + clippy 4가 그 뒤에). #128 이 *첫 관문이 막힌 것*이라면 이번은 *게이트가 그 코드를 안 고른 것*. ⑥ **새 계층은 부수 정보를 조용히 떨어뜨린다** — `PeerAddr` 를 세우지 않았으면 TLS 를 켠 순간 감사 로그의 클라이언트 IP 가 사라졌고, 규제가 요구하는 것이 하필 그 기록이다. 부수: **`| tail` 을 붙이면 종료코드가 파이프의 것이 된다**(테스트 통과를 잘못 읽을 뻔).
- **#125 (2026-08-01)**: **거부·취소 계약 관통(ADR-034) + 운반물 소재 판정 설계(ADR-035) — 커밋 7건 푸시.** **교훈 5건**: ① **침묵이 계약이었다** — 인테이크가 실패를 warn 한 줄로 삼켜 발행한 오더가 조용히 사라졌다. 계약이 없다는 것은 곧 그 침묵이 계약이라는 뜻 ② **상태 이름이 그럴듯하다고 지속 시간이 있는 것은 아니다** — CancelKind 를 Received/Processing 으로 가르려 했으나 인테이크가 계획·링크를 한 호출에 끝내 Received 는 한 틱도 없다. 테스트가 즉시 반증 ③ **누적 집계를 경계 있는 창에 묶지 않는다**(KB #49 재적용) — 사유별 분포를 이벤트 링에서 세면 #124 함정 재발. 이 하나가 세 옵션의 판정을 갈랐다 ④ **현장 지식은 유도되지 않는다** — Master 정정 6회 전건 적중(PIO 종료 조건 · 설비 단위 변이 · 이기종 · ID 축 · 정격 대비 비율 · 슬로싱). 특히 첫 번째가 설계 방향을 반전시켰다(*추측을 잘하자* → *관측을 받아 오자*) ⑤ **엮인 선택을 옵션으로 만들면 결합을 사람에게 떠넘긴다**(KB #31 승격) — 새 사실마다 옵션을 만들려 한 반응이 6회 전부 틀렸고, 답은 매번 **선언 → 유도**였다. **Master 작업 방식 제안 채택**: 자유 진술 대신 **정리된 현장 질문 → 답변**(field_knowledge_qa.md), 질문은 **계약의 모양(일찍) / 동작의 상세(착수 시)** 로 가른다.
- **#124 (2026-08-01)**: **슬라이스 ②-a — 시뮬레이션이 IA 의 네 번째 섹션이 됐다(커밋 9건 푸시).** **교훈 5건**: ① **"만드는 사람은 있는데 읽을 길이 없다"** — #122·#123 이 두 번 본 패턴의 **거울상**. order-sim 은 헤드리스 CLI 라 예약·발행 기록·대조를 밖에서 읽을 방법이 없었고, 브리프가 *"슬라이스 ① 실데이터"* 라고 적은 것은 낙관이었다. 규칙 갱신 = 새 화면 전에 그 축의 **발행자와 소비 경로를 함께 센다** ② **표시 창은 표시만 한다**(KB #49) — 저널에 표시 링·대조 카운터·재조정 대상 셋이 살았는데 경계가 있어야 하는 건 첫 번째뿐이다. **한 세션에 두 번 걸렸다**: 카운터는 착수 시 분리했으면서 재조정 집합은 그대로 뒀고 **자체 리뷰가 반쪽을 잡았다**. 실환경 증명 = 링 초과 후 `완료 10건` 인데 링에 보이는 완료 행 **0건** ③ **"앞에서 N개"는 앞이 안 끝날 때 굶는다**(KB #50) — 그리고 **하필 그 상태가 화면이 가장 최신이어야 할 때**다(밀린 큐를 보려고 여는 화면인데 밀렸다는 이유로 갱신이 멈춘다) ④ **양성 대조 없는 부재 단언은 영원히 통과한다**(함정 #30) — 접기 E2E 가 존재하지 않는 클래스를 스코프로 잡고 `toHaveCount(0)` 을 단언해 왔다. 실패할 수 없는 테스트였고, 신규 테스트가 같은 스코프를 쓰다 실패하면서 드러났다. 함정 #27 과 같은 뿌리 — **로케이터가 무엇을 잡았는지 아무도 확인하지 않았다** ⑤ **비활성 버튼도 약속이다** — 제어 표면(시작/정지·예약 편집·주입)은 계약이 없어 자리조차 잡지 않았다. `*` 관용구는 **값**에 쓰는 것이지 **행동**에 쓰는 것이 아니다. **부수**: 시안이 요구보다 앞서 있었다(4섹션·role 프롭 이미 구현) — 브리프를 실측에 맞춰 좁히는 편이 새로 쓰는 것보다 정확했다.
- **#123 (2026-08-01)**: **오더 축 관통(슬라이스 ①) + 오더 시뮬레이션 시안 확정(커밋 9건).** **교훈 5건**: ① **"타입은 있는데 만드는 사람이 없다"에 만드는 사람을 붙였다** — #121·#122 가 두 번 본 그 패턴의 첫 해소. 새 화면을 붙이기 전에 **그 축의 발행자를 먼저 센다**는 규칙이 이번엔 착수 순서를 정했다 ② **상위가 하위의 답을 정하면 대역이 거짓이 된다**(KB #47, Master 질의) — 오더 시뮬의 "거부 8 %" 다이얼은 거부 7종이 전부 **Fleet 판정**이라 성립하지 않았고, **브리프가 v1 에서 의심 없이 물려받은** 것이었다. 판별 질문 = *이 스위치가 만드는 것은 내가 저지르는 일인가, 상대가 나에게 하는 일인가* ③ **경계 있는 스트림을 앞에서 자르면 "없다"가 아니라 "아직 아니다"를 본다**(KB #48) — `/rewind?limit=400` 이 오더 발행 **이전** 구간만 읽어 인테이크 실패로 판정할 뻔했다. limit 을 키우는 것은 해답이 아니다 ④ **AI 가 설정 축을 늘리는 쪽으로 기운다**(KB 함정 #28) — 한 세션에 제안이 **세 번** 접혔고(스코프 셀렉터 · 예약별 오버라이드 · 화면 설명 문구) 셋 다 같은 방향이었다. KB #46 이 이미 판별을 준다 ⑤ **시안에 "여기 없는 것"을 그리면 없는 것이 화면의 일부가 된다**(KB 함정 #29, Master 지적) — 구현이 걸러 주길 기대하면 안 된다. #121 이 보여 줬듯 **구현은 시안을 근거로 삼는다**. **부수 발견**: 관제의 배속(되감기 재생)과 시뮬의 배속(sim clock)이 **한 단어로 불리고 있었다** — ADR-017 이 경계한 함정의 세 번째 사례(→ 이월 B22).
- **(#122 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#125 마무리 하베스트 이관분` — R1 최근 3세션 유지)**
- **(#121 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#124 마무리 하베스트 이관분` — R1 최근 3세션 = #124·#123·#122)**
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

- **#130 신설 — CI 는 무료 분을 쓴다.** 비공개 리포라 실행마다 계정 쿼터를 소모하고(Free 월 2,000분 · macOS 10× · 결제수단 없으면 소진 시 **차단**), 8/1~8/2 이틀에 **69%** 를 썼다. 정책 SSOT = `CLAUDE.md` §CI 실행 정책(**기본 스킵**, 6조건일 때만 실행). **9월 이후 이 정책으로 무료 분을 쓴다**(Master).
- **#130 신설 — 공개 전환은 열린 판단.** 표준 러너가 무료가 되지만 **커밋 521개 전부**가 공개되고, `b9e0b3f`(#106 기록 문구 정리) **이전 327 커밋에 옛 문구가 남아 있다**. 실제 비밀키는 히스토리에 없다(확인 완료). **IP·고용 경계 판단이 선행하므로 AI 가 정하지 않는다.**
- **단일 SSOT = project_state §이월 백로그 표(상시 휴대, #105 신설).** 본 문서의 구 저심각 목록(TASK-134·TASK-104 실드라이버 후속·e2e 헬퍼 추출·TASK-049 리뷰 노트 3건·TASK-130 de-sim)은 표의 C2 행으로 이관.

---

## 참조 세션 로그

> 최근만. #001~#043 전체 표는 [state_archive.md](../../../06_evolution/state_archive.md) `참조 세션 로그`.

| 세션 | 날짜 | 주요 내용 |
|------|------|----------|
| **#129** | 2026-08-02 | **B29 슬라이스 1+2 — 취약점 절차·SBOM(ADR-040) + 전송 보안(ADR-041, B30 종결)** — `core/probe-tls` 신설(판정 한 곳 · `TlsListener` · `PeerAddr` · `probe-cert-issue`) · 판정 체계 2벌 · `SECURITY.md` · CI 서버 엣지 스텝 신설. session_2026-08-02_004.md |
| **#128** | 2026-08-02 | **`SyncFleet` robots scope(ADR-039 Am.2 — 주인 키·선언 회수) + CI 2주 red 복구 + 글로벌 보안 규제 조사(`docs/research/security/`)** — 저장이 재시작 없이 플릿에 닿는다 · `POST /sync-fleet` 재시도(F2 종결) · 플랫폼 의존 sanitizer 결함 · B29 재정의 + **B30 신설**(Fleet gRPC 무인증). workspace **2001** · fleet **143** · **CI 5잡 그린** |
| #127 | 2026-08-02 | **ADR-039 플릿 정합 축 신설(+Amendment) + #126 실환경 검증 종결 + F1 해소·F2 절반** — `SyncFleet` 계약 · 소속 ≠ 가용성 · 제어가능 ⊄ 소속 · `StepKind::action_capability()` 단일 출처. workspace **1995** · fleet **133** |
| #125 | 2026-08-01 | **거부 7종·취소 2종 계약 관통(ADR-034) + 운반물 소재 판정 설계(ADR-035 Accepted)** — Fleet 수용 판정 · 취소 폴링 · 대조표 계약부재 표기 제거 · 사유별 분포 · 증거 사다리(L1→L2h→L2→L3) · 현장 문답 체계 신설 · B24 종결. vitest **182** · **E2E 64/64** |
| #124 | 2026-08-01 | **슬라이스 ②-a — IA 4섹션 셸 + order-sim GET /state + 오더 시뮬 뷰 골격** — 링 밖 카운터 · 재조정 회전 커서 · 함정 #30(양성 대조 없는 부재 단언). vitest 176 · E2E 64/64 |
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
