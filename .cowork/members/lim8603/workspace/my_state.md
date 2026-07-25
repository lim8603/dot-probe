# My State — lim8603

> 개인 작업 상태 인덱스 — 내 세션의 AI가 가장 먼저 읽는 개인 문서. **현재 + 포인터만 유지**한다. 과거 세션 누적분은 [state_archive.md](../../../06_evolution/state_archive.md) `## my_state.md 이관분` 참조.

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 이름 | lim8603 |
| 역할 (Role ID) | Master (프로젝트 오너) |
| 활성 Milestone | **MS-007 Solution Client — In Progress** — #107 **TASK-059B 스트림 B 배경 파이프라인 tracer Done**(ADR-028 · migration 0023 `map_versions` · DXF 파싱+희소 타일 피라미드 · 임포트 위저드 4단계 · extent 서버 유래 전환 · 편집기 실배경). 실행이 적발한 결함 2건 수정(해시 유일성 범위·clone 오버레이 미복사). 기준정보 9/9 유지. 다음(#108) = 미정 2택(솔루션 그룹 / 관제 상세) + 스트림 B 심화 |
| 마지막 갱신일 | 2026-07-25 (#107) |
| 참조 세션 로그 | session_2026-07-25_001.md (#107) |

---

## 현재 담당 작업

> 활성/근시일 Task만. 완료 Task 상세는 `04_implementation/task_registry.md` + [state_archive.md](../../../06_evolution/state_archive.md).

| Task ID | 제목 | 관련 Milestone | 상태 | 블로커 |
|---------|------|----------------|------|--------|
| **TASK-059** | **레이아웃 편집기 (배경 핀 + 오버레이 편집)** | MS-007 | **In Progress — 059A·059B-A·059B-B tracer Done (#099·#100·#107)** · 잔여=비동기 발행·래스터 임포트·Layout Integrity route graph 실검사 · 상세=[tasks/TASK-059.md](../../../04_implementation/tasks/TASK-059.md) | 없음 |
| TASK-129 | SimulatorControlPort (Solution↔Simulator 관리 평면) | MS-006 | Planned | TASK-052/087/016 |
| TASK-130 | probe-adapter-sim → 테스트 stub de-sim | MS-006 | In Progress (rename Done #061, struct명 de-sim 잔여) | TASK-129 |
| TASK-156 | 로봇↔CAD 프레임 정합 (N-점 SE(2) 강체변환) | MS-012 | Planned (#106 신설, ADR-027) | MS-012 착수 |

- **직전 완료(요약):** MS-005(TASK-044~051+104) · MS-003(TASK-014~019) · MS-010(TASK-081~089+107~110) · MS-004 Infra(TASK-123A~H). 각 상세는 task_registry / state_archive.

---

## 오늘의 세션 Intent

> 최근 세션만. #001~#067 전체 이력은 [state_archive.md](../../../06_evolution/state_archive.md) `오늘의 세션 Intent`.

| 세션 | 날짜 | 세션 Intent | 대상 | 결과 |
|------|------|------------|------|------|
| #107 | 2026-07-25 | **TASK-059B 스트림 B 배경 파이프라인 tracer + ADR-028** — Master "TASK-059B 시작" → 브리핑에서 문서 상충 우려 1회(OQ-UI-001 Open 인데 tech_stack=클라 WASM vs ui_spec·시안=서버) → 결정 3건 권장안 승인(서버 전량 / 파일시스템+DB 메타 / tracer 종단 관통) → ADR-028 신설 + OQ-UI-001 Close + tech_stack·ui_spec 정정 → 서버(0023 `map_versions`·dxf 파싱·tiny-skia 희소 피라미드·스테이징→재파싱 발행→타일 서빙) → 클라(위저드 4단계·계보·extent 서버 유래·캔버스 타일) → **E2E 가 결함 2건 적발**(해시 유일성 전역→계보 스코프 · clone 오버레이 미복사=ADR-020 축2 위반) 수정 | MS-007 / ADR+마이그레이션+코드+E2E | 완료 (fmt·clippy -D · solution 실DB 전 스위트 0 failed · 클라 tsc/lint/vitest 89 · **E2E 23/23**. 커밋 완료 `aadd347`~`438eaab`) |
| #106 | 2026-07-23 | **이월 백로그 A1~A4 청산 + Docker 방침 교정 + 프레임 정합 ADR** — Master "트리거 대기 말고 A1~A4" → 결정 3건(하이브리드/얇은 슬라이스/전체 문구 정리) → A1 fusion 랭킹 하이브리드(동결 소스 격파 해소, 신규 3테스트) · A2 plugins 인벤토리 fail-closed 트립와이어 · A3 Layout Integrity 오버레이 재검증(신규 2테스트) · A4 기록 문구 정리(추적 33건→0, imported_context 보존). 이어 Docker 방침 교정(AI 직접)·DB 직접 실행(seed 형식 버그 적발·수정)·로그/state 문구 정리·ADR-027+TASK-156 프레임 정합 신설(MS-012) | 워크스페이스 / 코드+ADR+TASK+문서 | 완료 (reflector 64·probe-tests 57·**solution DB 전체 그린 0 failed**·클라 tsc/eslint. 커밋 완료 `d86d045`~`17abba1`) |
| #105 | 2026-07-21 | **소규모 이월 2건 + 4앵글 리뷰** — Master 지시(#103·#104 확인→소규모 2건→변경분 리뷰) → ① RBAC 읽기전용 E2E(읽기전용 UI 완비 실측, Operator 시드→로그인→잠금+403 단언) ② ports pub struct 감사(~92 전수: 무의미 51·생성자 동반 ~15 이월·무료 9 적용) ③ 4앵글 병렬 파인더→상위 교차 검증: HIGH 0·반영 7(traffic fail-closed floor — 종전 폴백은 침묵 진입 · reflector 에러 불변 · determinism 6-run · 스모크 타임아웃 · RobotTaskEvent 트립와이어 · E2E 시드 창 · should_panic 2)·기각 1(has_goal 오탐). fusion 랭킹 설계 1건 = Master 대기 | 워크스페이스 전반 / 코드+E2E+리뷰 | 완료 (실DB 1810/0 · E2E 22/22 · fmt·clippy -D·클라 lint·tsc 클린. Docker=Master 직접 기동) |
| — | — | 이전 세션(#104~#097) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#107 이관분` (R1 하베스트) | — | — |

---

## 다음 시작점

> **⭐ 다음 시작점(#108) = 미정, 브리핑.** ① **솔루션 그룹**(비교/배포 — JIT 시안 판단) ② **관제 상세**(선행 전부 해소 — 남은 선행성 이월 = 런타임 robot_id↔serial 매핑, 관제 세션 안에서 처리 가능) ③ **스트림 B 심화**(D1 비동기 발행+진행 조회 · D2 PDF/PNG 래스터 · D3 Layout Integrity route graph 실검사 · D4 자산 위생). 이월 전체 = project_state §이월 백로그 표(상시 휴대) 단일 SSOT: 즉시 착수 D1~D4 · 트리거 대기 B1~B7 · 저심각 C1~C3. **미커밋 없음**(#107 = `aadd347`~`438eaab` 8커밋 반영 완료). 브리핑에 표를 포함하고 Master 가 그때그때 지시.
> 
> **환경 메모(#107 추가)**: 배경 임포트 개발 시 `MAP_STORAGE_ROOT`(기본 `./map-storage`) — 발행 자산은 파일시스템, DB 는 포인터만. **마이그레이션을 같은 세션에 고칠 때**는 sqlx 체크섬 때문에 dev DB 에서 해당 행+테이블을 먼저 지운다(`DROP TABLE …; DELETE FROM _sqlx_migrations WHERE version = N;`) — 미배포 마이그레이션 한정. E2E 임포트 픽스처 = `client/e2e/fixtures/site-plan.dxf`(손으로 쓴 ASCII DXF, 서버 테스트가 상시 파싱 검증). MUI `DialogTitle`(h2)이 제목 Typography(h6)를 감싸면 같은 접근성 이름 2개 → `exact: true`; 헤더 X 아이콘과 하단 버튼이 둘 다 "닫기"면 `.last()`.
> 
> **환경 메모(#106 교정)**: **Docker/DB는 AI가 직접 실행**(VSCode 확장=대화형). 직접 실행 회피는 **샌드박스 셸일 때만**(그 경우 afunix 소켓이 오류 1920 좀비→기동 연쇄 차단, 재부팅만 해소 → Master에게 부탁). #104의 "Docker 금지"는 과잉 일반화였음. E2E=Docker postgres→serve(env DATABASE_URL·JWT_SECRET·OTA fixture·BOOTSTRAP admin/admin)→playwright(vite 자동). openapi 재생성=`cargo run -p probe-solution-server --bin openapi > servers/solution/openapi.json`+`npm run gen:api` — **DTO/스키마 추가 시 재생성 필수**(드리프트 가드 테스트가 잡는다, #099에서도 실제로 잡힘). 마이그레이션 추가 시 lib `MIGRATION_COUNT` bump. **신규**: ① `cargo test` 전에 백그라운드 `serve.exe` 를 반드시 종료(파일 잠금으로 링크 실패) ② E2E 에서 OL 폴리곤 그리기는 **클릭 사이 간격 필수**(연속 클릭을 브라우저가 더블클릭으로 병합) ③ **도구 전환 후 힌트 문구를 기다린 뒤 클릭**(첫 클릭이 Draw 부착 전에 떨어져 정점 유실) ④ 캔버스 클릭 좌표는 boundingBox **비율**로(고정 px 는 폭 좁은 실행에서 바깥) ⑤ MUI `Tooltip` 은 접근성 이름을 주지 않는다 — 아이콘 버튼엔 `aria-label` 필수. **React 교훈**: setState 업데이터 안에서 다른 setState 를 호출하지 말 것(업데이터 재실행 시 이중 적용) — 맞물린 상태는 `useReducer` 로.
> 
> **이전 완료 서사(#102~#081)·#097 리뷰 백로그·구 넘버드 항목** = [state_archive.md](../../../06_evolution/state_archive.md) `#103 이관분`·`#104 이관분` + project_state·세션 로그.

---

## 최근 결정/작업 메모

> 최근만. #061~#031 상세는 [state_archive.md](../../../06_evolution/state_archive.md) `최근 결정/작업 메모`.

- **#107 (2026-07-25)**: **TASK-059B 스트림 B 배경 파이프라인 tracer 세션.** ADR-028(서버 전량 파싱·렌더·해시 / 파일시스템 자산 / `MapVersion` 실체화) → 0023 마이그레이션 · `cad/{parse,tiles}.rs` · 임포트 위저드 · extent 서버 유래 · 편집기 실배경 타일. **교훈 4건**: ① **열린 OQ 위에 캐노니컬 두 문서가 다른 답을 쓰고 있으면 착수 전에 못 박는다** — OQ-UI-001 이 Open 인 채 tech_stack(클라 WASM)과 ui_spec §5.2(서버)가 갈려 있었고, 그대로 갔으면 배경 해시 산출 주체가 흔들려 ADR-020 콘텐츠 주소화가 무너졌다. ② **게이트·불변식을 바꾼 세션은 E2E 를 반드시 돌린다** — #106 A3 가 Layout Integrity 를 오버레이 인지로 바꾸면서 `clone` 이 오버레이를 복사하지 않는 기존 결함(ADR-020 축2 위반)이 "복사본 영구 승격불가"로 승격됐는데, #106 이 E2E 를 안 돌려 두 세션 묻혀 있었다. 함께 잡힌 ⓑ 콘텐츠 해시 전역 유일 인덱스도 단위·통합은 전부 통과했다. ③ **비용이 규모를 따라가게** — 타일 깊이 고정 z9 는 소형 픽스처 테스트 1건을 108초로 만들었다(→ "1 cm/px 까지" 물리 목표로 1.6초). 희소 피라미드는 bbox 근사가 아니라 **격자 순회**가 전제(z9 대각선 하나가 전 격자를 채운다). ④ 인증 뒤 타일은 `<img src>` 로 못 받는다 → OL `tileLoadFunction` + objectURL(로드 후 회수). 검증 = solution 실DB 전 스위트 0 failed · E2E 23/23.
- **#106 (2026-07-23)**: **이월 백로그 A1~A4 청산 + Docker 방침 교정 + 프레임 정합 ADR 세션.** A1 fusion 하이브리드·A2 인벤토리 트립와이어·A3 오버레이 재검증·A4 기록 문구 정리·ADR-027/TASK-156. **교훈 4건**: ① **Docker/DB는 VSCode 확장에선 AI 직접 실행** — #104 "금지"는 샌드박스 한정이었음(Master 교정, [[docker-desktop-no-ai-shell]] 갱신). ② **실DB 실행이 컴파일 못 잡는 형식 결함 적발**(overlay PUT `{"data":{...}}` 봉투 누락→422) — 계약 있는 엔드포인트는 봉투 형식까지 실행 검증. ③ **A1(소스 랭킹)과 프레임 정합(ADR-027)은 직교 층** — 정합이 선행(정합 틀리면 랭킹 옳아도 pose 틀림). ④ fusion 동결 소스 격파 = 랭킹 강등+폴백 유지 하이브리드(`lost_timeout_cycles=0`에서도 안전). ⑤ A4 imported_context는 gitignored 라 대상 아님(미배포). 검증 = reflector 64·probe-tests 57·**solution DB 전체 그린 0 failed**.
- **#105 (2026-07-21)**: **소규모 이월 2건 + 4앵글 리뷰 세션.** **리뷰 교훈 3건**: ① 파인더의 "보수적 폴백" 판정은 **정지 메커니즘까지 추적**해야 — 로봇은 Pause 를 받아야 멈추므로 traffic 미지 verdict "무시"는 keep-waiting 이 아니라 침묵 진입이었다(4앵글 중 2앵글이 "일치" 오판·1앵글만 발견 → 교차 검증의 가치, 반대로 has_goal 건은 파인더 오탐을 상위 검증이 기각). ② in-process 2-run 결정론 비교는 검출력 확률적(2-엔트리 맵 ~50% — 회귀가 통과 후 무관 PR 간헐 적색) → **N-run 전일치 관용구**. ③ non_exhaustive struct 는 생성자 완비가 전제 — 무료 9곳만 즉시, 생성자 동반 ~15곳은 실드라이버 전 묶음으로. **트리거 구조화 논의**: "새 크레이트 추가"류 트리거는 문서가 자동으로 안 열리는 클래스 → plugins 인벤토리 fail-closed 테스트 제안(계류, 미지시). E2E 셀렉터: 같은 i18n 캡션이 2곳 렌더되면 strict 위반 — `.first()`. 검증 = 실DB 1810/0·E2E 22/22.
- **#104 (2026-07-21)**: **지속 이월 일괄 청산 스위프 세션.** Master 질의("한번에 끝낼 수 있겠어?")에 AI가 **게이트 미도래 3건 제외 + 5묶음 + 컷라인** 판정 제시 → "판단한대로" 승인. 결정 2건 = 152-⑤ 분리 이월 / **sans-IO 규율 채택(ADR-026)** — 결정론을 검증 속성→구조적 자명 속성으로. **TASK-139 게이트가 구축 중 실비결정 발견**(energy_tick HashMap 순회 — 다중 충전 시 이벤트 순서 흔들림 → 정렬): 게이트의 존재 가치를 구축 당일 실증. **UUID 첫등장 정규화 diff** 관용구 = event_id/미션/태스크 id 의 신규성 은 흡수하되 **참조 구조**(같은 id 재등장 패턴)는 보존 — 로봇/태스크 뒤바뀜은 잡힌다. **non_exhaustive 낙진 규율** = wildcard 는 항상 보수적 폴백(미지 Interrupt=정지·미지 TrafficDecision=비허가·미지 AttachmentState=Error). **클라 공통화 실측 교훈**: 이월 항목(usePagedList)이 이미 해소된 상태일 수 있다 — 착수 전 실측이 공수를 지웠다. **환경**: Docker Desktop 을 AI 셸에서 실행하면 afunix 좀비 소켓(1920) 연쇄 — Human 직접 실행([[docker-desktop-no-ai-shell]]). openapi 드리프트 가드 1회 실작동(doc 주석 누수 적발). 검증 = 실DB 1807/0·E2E 21/21.
- **#098 (2026-07-18)**: **맵 엔진 결정 세션.** 브리핑 3택 중 TASK-138 착수. **Master 질문이 결정 이력의 반전을 드러냄**: 개념설계 SDD §7.6.2(OpenLayers 선정)를 tech_stack(2026-03-31)이 **ADR 없이 MapLibre로 뒤집음** — 그 날짜가 공개 문서화된 Claude Code 품질저하 구간 중앙, git 2026-05 중단과 정합. **비교형 스파이크(격리 dev 하네스, Playwright 실측)**: 정합(OL 비지리 m CRS·z0~z9·편집 내장 우세) + 성능(실규모 40k/30k AOI = OL 컬링 47·Canvas2D 40·MapLibre 61, render-all만 OL 저조=비현실). **핵심 통찰**(Master의 C# 기억): 정적 콘텐츠=래스터 타일 피라미드(두 엔진 동등, ui_spec §5.2)라 "7만 live 벡터" 시나리오 자체가 비현실. **결정=OpenLayers 단일**(편집기+모니터링; 분리는 유지보수 이중화로 기각). **정정 3건**: 대형 사례=다른 엔진(웹엔진 아님)·prior-art=패턴 실증만 / 커밋문서 고객사명 금지→익명화([[no-customer-names-in-records]]) / 결정범위=실내 비지리 CAD(실외 GPS면 MapLibre 유리, 재평가 트리거). 산출=ADR-023·tech_stack·registry·task_registry·maplibre-gl 제거·스파이크 폐기(tsc·lint·build 0). 2커밋(6bfebce·7491323). **교훈**: 스택 결정을 뒤집을 땐 실측으로. 품질저하 구간(2026-03~04) 결정 코호트는 재검토 후보([[map-engine-decision-suspect]]).
- **#096 (2026-07-18)**: **기준정보 잔여 2종 Done → 9/9 완결 세션.** 브리핑→"기준정보 잔여 시작"→병렬 Explore 2(서버/설계)로 배경=서버 완비·작업양식=서버 부재 판별→**우려 1회(RSK-014: 배경 핵심이 MapLibre 스파이크 게이트)**→스코프 4택(Master=옵션1)→Plan 승인→구현. **배경 얇은 카탈로그 관용구**: 서버 완비(layouts+world_packs) 위 순수 클라, world_pack 계보=`useWorldPacks` 재사용 읽기전용, 이연 배너로 스코프 명시. **작업양식 풀스택**: 조직(TASK-155)과 동형 + JSONB mission_skeleton, tracer 스텝 에디터(#095 `InstructionStepEditor` 위·아래 이동 재사용), PackRef=Approved 팩 셀렉트(존재성 서버 검증은 이월). **교훈 반복**: 마이그레이션 추가 시 lib `MIGRATION_COUNT` bump(clippy `doc_markdown`=`job_templates`/`PackRef` 백틱). 통합 Sage 자체 8앵글이 배경 created_by 소실(058D 보존 규칙 위반) 발견·수정. 다음(#097)=미정 3택.
- **#095 (2026-07-18)**: **TASK-137 작업지시서 클라 Done 세션.** 브리핑→승인→W1 시안 프롬프트→재제작·리뷰 클린→구현. 마스터-디테일(수직 스택 관용구)+승인 워크플로우(BR-SOL-08 확인)+리치 스텝(위·아래 이동 재정렬)+생성 다이얼로그. **임피던스 정합 관용구**: 리스트만 useCrudResource, 생성/상세/액션/삭제는 apiClient 직접(서버 create/get이 PackDetail 중첩이라 CRUD 프레임의 평면 T와 어긋남). **통합 Sage(자체 8앵글)가 #094 서버 결함 발견**: `delete`가 팩→스텝 순서라 FK 위반(스텝 있으면 삭제 불가) — 스텝 먼저 삭제로 수정, crud.rs cleanup에 204 단언 추가(원 테스트가 상태 미단언으로 놓쳤음). MEDIUM: 생성/clone 자동선택이 재정렬 시 페이지 밖→편집기 미개방 → setSort 최신순 스냅. **교훈**: 실서버 E2E가 단위/통합 테스트가 못 본 FK 순서 결함을 잡았다(스텝 없는 팩만 삭제 커버됐던 갭). 다음(#096)=미정 4택.
- **(#091 이전 메모는 [state_archive.md](../../../06_evolution/state_archive.md) `#106 이관분` 등 참조.)**

---

## 이월 항목

- **단일 SSOT = project_state §이월 백로그 표(상시 휴대, #105 신설).** 본 문서의 구 저심각 목록(TASK-134·TASK-104 실드라이버 후속·e2e 헬퍼 추출·TASK-049 리뷰 노트 3건·TASK-130 de-sim)은 표의 C2 행으로 이관.

---

## 참조 세션 로그

> 최근만. #001~#043 전체 표는 [state_archive.md](../../../06_evolution/state_archive.md) `참조 세션 로그`.

| 세션 | 날짜 | 주요 내용 |
|------|------|----------|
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
