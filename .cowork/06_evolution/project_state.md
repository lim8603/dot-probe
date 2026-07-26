# 프로젝트 상태 (Project State)

> 공유 상태 인덱스 — 다음 세션의 AI가 가장 먼저 읽는 프로젝트 현재 상태 요약

---

## 현재 상태 요약

### 핵심 필드

| 항목 | 내용 |
|------|------|
| 프로젝트 | Probe |
| 프로젝트 유형 | Greenfield(신규) |
| 팀 구성 | 확정팀 |
| 팀 규모 | 소규모(1인 + AI 3역할) |
| 협업 모드 | Active(Task 할당 완료) |
| 협업 실행 모드 | **solo** (Master 1인이 Forge/Lux/Sage 좌석 겸임 — 좌석 정의 유지, 역할별 부기 생략. F-06) |
| 현재 Phase | Build |
| 활성 Intent | INT-001 ~ INT-008 (Approved) |
| 활성 Milestone | **MS-007 Solution Client — In Progress (#076)** — React 웹 클라이언트. **Slice 0(Fleet WS 실시간 로봇 뷰 + 초기 위치 지정) + Foundation Sprint(P1~P4) 완료.** MS-005 Fleet Server MVP Done(9/9, #073)이 dep 충족. |
| 활성 Task | **#110 A1 시안↔실화면 동기화 — 공통 프레임 · 관제 · 기준정보 Pattern B 2뷰 Done.** ① **공통 프레임**(브랜드 = 마크+`Probe`+`Fleet Console` · SideNav 접기 240↔64 지속 · 뒤로/앞으로 = `history.state.idx` 판정 · 브레드크럼 = SideNav 와 같은 트리 · StatusBar 는 **연결 중일 때만** 로봇/시간 · 알림 벨) ② **관제**(맵 툴바 확대/축소/화면맞춤/표시옵션 · 로봇 팝업 = OL `Overlay` + 화면 위치로 방향 뒤집기 · 미니맵 배경 타일) ③ **기준정보 Pattern B**(`MasterDetailLayout` 좌 452 px 2단 + `MasterDetailShell` 3열 속성 격자 + `CrudTable.titleBadge`/`fillHeight` + `EmptyState` `panel` — 로봇·페이로드 적용) ④ **실행이 잡은 실결함 3건**: Fleet WS 쓰기 전용 루프로 소켓 미종료 · 초기 뷰가 현장을 못 담음(A5 해소) · **맵 재생성 시 스타일·피처 유실**(존·경로·로봇이 통째로 안 그려지고 있었다). 검증 전부 그린(fleet 80 · vitest 123 · E2E 33/33). **다음(#111) = 3택**(기준정보 7뷰 확산 / 솔루션·편집기 세부 대조 / A2 `/ws` 인증). 〔이전〕 **#109 TASK-060 관제 상세 tracer Done.** Fleet WS 계약 확장(`RobotLive`·`FleetEvent` 5레인·`MissionLive`, 로스터 판정 서버 단일 권위 + Offline 신설) · B3 해소(serial 조인) · 관제 맵 = 편집기 `LayoutCanvas` 공용(구 2D 렌더러 폐지, ui_spec §5.4 개정) · 운영현황 통합 패널 · 공통 빈 상태(`CrudTable.noRowsOverlay` 로 기준정보 11뷰 일괄) · 클라 타입체크가 증분 캐시로 통과 중이던 것 적발. 후반부 Master 실화면 점검에서 결함 7건 노출·수정. |
| 상태 | **Green** — #110 이 시안↔실화면 대조를 **실환경 기동 + 브라우저 조작**으로 수행했고, 고친 것은 전부 눌러서 확인했다. 대조가 **실결함 3건**을 잡았다(Fleet WS 쓰기 전용 루프로 소켓 미종료 · 초기 뷰가 현장을 못 담아 원점 로봇이 화면 밖 · **맵 재생성 시 스타일·피처 유실로 존·경로·로봇이 통째로 미렌더**). 셋 다 증상이 조용해 테스트로는 잡히지 않던 것들이다. 검증: fmt·clippy -D · **fleet 80/0** · 클라 `tsc -b --force`·eslint 0 err · **vitest 123**(+6) · **E2E 33/33**(+4, `app-shell.spec.ts` 신설) · 브라우저 육안·기능. **잔여**: 기준정보 나머지 7뷰 확산 판단 · 솔루션·편집기 세부 대조 · A2 `/ws` 인증(A1 이 소켓 미종료만 해소, 인증은 그대로). 〔이전〕 #109 검증 수치: fleet 69/0 · vitest 117 · **E2E 29/29**(관제 5종). 〔이전〕 #108 검증 전부 그린: solution 실DB 전 스위트 0 failed · 클라 vitest 89 · E2E 24/24. **커밋·푸시 완료**(`fda126d`~`3cb8fcc`, dot-cowork `v1.3.0` 태그 발행). **RSK-014 ③**(실드라이버 전 clippy unwrap 게이트)만 잔여. **과거 세션 누적 서사는 [state_archive.md](state_archive.md) 참조.** |
| 대화 언어 | 한국어 |
| 작업 문서 언어 | 한국어 |
| 공식 산출물 문서 언어 | 한국어 |
| 마지막 갱신일 | 2026-07-26 |
| 마지막 갱신자 | AI |
| 참조 세션 로그 | session_2026-07-26_001.md (#110) |
| 팀 구성 | Master(lim8603) + Forge(Backend) + Lux(Frontend) + Sage(Reviewer) |

- `프로젝트 유형`: `Greenfield(신규)` / `Brownfield(기존)`
- `팀 구성`: `1인` / `확정팀` / `사전배분`
- `팀 규모`: `1인` / `소규모(2~5)` / `중규모(6~15)` / `대규모(16+)`
- `협업 모드`: `Inactive(준비 중)` / `Active(Task 할당 완료)`
- `협업 실행 모드`: `solo`(좌석 정의 유지 + 역할별 부기 생략) / `team`(역할별 부기 전부 운영) — 상세는 `decision_authority_matrix.md` §협업 실행 모드 (F-06)
- `현재 Phase`: `Define` / `Design` / `Build` / `Verify` / `Evolve` / `Deliver`
- `상태`: `Green` / `Yellow` / `Red`
- `활성 Intent`, `활성 Milestone`, `활성 Task`는 현재 실제 ID를 적고, 없으면 `없음`으로 적는다.
- `마지막 갱신자`: `Human` / `AI`
- `참조 세션 로그`: 최신 `session_YYYY-MM-DD_NNN.md`

### 한 줄 상태
> 현재 프로젝트 상태를 한두 문장으로만 요약한다.

**Build Phase — MS-007 Solution Client (Green).** #110 = **A1 시안↔실화면 동기화**(공통 프레임 · 관제 · 기준정보 Pattern B 2뷰). 대조를 **문서가 아니라 실행**으로 했더니 #109 가 남긴 미구현 목록부터 틀렸고(미니맵 드래그는 이미 동작), 목록에 없던 **실결함 3건**이 드러났다 — Fleet WS 가 클라 Close 를 안 읽어 소켓이 안 닫히고, 초기 뷰가 현장을 못 담아 원점 로봇이 화면 밖이며, **맵 재생성 시 스타일·피처가 유실돼 존·경로·로봇이 통째로 안 그려지고 있었다**. 셋 다 지도는 멀쩡히 그려져 증상이 조용했다. 다음(#111) = **3택**(기준정보 7뷰 확산 / 솔루션·편집기 세부 대조 / A2 `/ws` 인증).

**(이전) #109** = **TASK-060 관제 상세 tracer**. Fleet WS 가 **위치만 나르던 계약을 상태·이벤트·미션까지** 싣도록 확장(로스터 판정은 서버 단일 권위) · **B3 해소**(serial 조인) · 관제 맵을 **편집기 캔버스 공용**으로 돌려 실배경·오버레이 위에 로봇을 얹음(구 2D 렌더러 폐지) · 운영현황 통합 패널 · **공통 빈 상태 표면**(Master 지시, 기준정보 11뷰 일괄). **클라 타입체크 게이트가 증분 캐시로 통과 중이던 것을 적발**해 사전 결함 2건 수정. 다음(#110) = **`/ws` 인증**(Master 확정 지시).

**(이전) #108** = **갭 청산 + 스트림 B 심화 전건(D1~D4)**. 프레임워크 **v1.3.0 발행**(F-11·F-12 — 이번 세션이 F-11 을 자기 자신에게 먼저 적용해 소비자 목록을 착수 전 선언하고 종단으로 확인) · 발행이 **202 + 작업 리소스**로(판정 가능한 것은 요청 안, 비싼 것만 작업) · **자산 위생**(janitor·회수·삭제 가드) · **Layout Integrity = 강한 연결성 실검사 + 실패 사유 기록** · **PNG 래스터 소스** 편입. 다음(#109) = **2택(솔루션 그룹 / 관제 상세)**.

**(이전) #107** = **TASK-059B 스트림 B 배경 파이프라인 tracer** — DXF 업로드→레이어 매핑→CRS→타일 발행→편집기 실배경까지 종단 관통. **ADR-028**(파싱·렌더·해시 전부 서버 / 파일시스템 자산 / `MapVersion` 실체화)로 **OQ-UI-001 Closed** + 문서 간 상충(tech_stack WASM vs ui_spec 서버) 종결. 클라 `DEFAULT_SITE_EXTENT` 800×600m 고정 해소(임포트 전 폴백으로만 잔존). **실행이 적발한 결함 2건**(해시 유일성 범위·clone 오버레이 미복사) 수정. **다음(#108) = 2택(솔루션 그룹 / 관제 상세) + 스트림 B 심화 중 지시.**

**(이전) #106** = **이월 백로그 A1~A4 전건 청산 + Docker 방침 교정 + 프레임 정합 설계 확정** — A1 fusion 랭킹 하이브리드(동결 소스 격파 해소) · A2 plugins 인벤토리 fail-closed 트립와이어 · A3 Layout Integrity 오버레이 재검증 · A4 기록 문구 정리(추적 33건→0) · **ADR-027+TASK-156** 로봇↔CAD 프레임 정합(SE(2) 강체변환, MS-012) 신설. Docker/DB는 이제 AI 직접 실행(VSCode 확장·#104 교정). **잔여 이월 = §이월 백로그 표(상시 휴대) 참조** — 트리거 대기 B1~B6 · 저심각 C1~C3 · 신규 TASK-156. **#107 = 스트림 B / 솔루션 그룹 / 관제 상세 3택 — 셋 다 게이트 없음**.

**(이력) #091 = Fable 5 아키텍트 종합 리뷰 세션**(Master 지시, 코드 변경 0). 평가 축 = SDK 확장성·알고리즘/로봇 모델 제작·진행 적절성, **기준 = "계획 등재분은 OK"**(Master). 판정: 미완성분 대부분이 등재된 마일스톤의 미도래분 — 계획과 코드가 정합. **계획 밖 갭 2건만 잔존 → 등재**: ① TASK-152 ports API 표면 경화(#[non_exhaustive] 부재·에러 6갈래·알고리즘 포트 무오류 설계·subscribe 계약 — ADR-019 "ports=semver 안정" 이행 장치, 트리거=첫 실어댑터 전) ② TASK-153 Fleet 실시간 계약화(`FleetUpdate` openapi 밖+WS 무검증 캐스트+proto 미소비+`/fleet?robot=` 죽은 딥링크, 트리거=관제 상세 전). **문서 정정 4건**: domain_model v1.3(§1 구 트리 잔재→ADR-016 실측) · ADR-019/가이드 Profile B·D stale · tech_stack MQTT 미도입 표기 · MS-002 범위 주기. KB #13(YAGNI 예외=API 형태 속성). **트리거 알림**: TASK-138·139 착수 시점 도래 중(신규 결정 불요). 직전 #090 = TASK-058D Done(Pattern B 2종, Sage 9건 반영, 클라 67·E2E 8/8). **다음 = TASK-151 → 058E**(변동 없음). 과거 서사는 [state_archive.md](state_archive.md).

### 현재 작업 스트림
> 핵심 작업 스트림만 3~5줄 이내로 유지한다.

- **현재:** MS-007 Solution Client — **A1 시안↔실화면 동기화 진행 중(#110)**: 공통 프레임 · 관제 · 기준정보 Pattern B 2뷰 Done, 잔여 = 기준정보 7뷰 확산 판단 + 솔루션·편집기 세부 대조. 〔직전〕 TASK-060 관제 상세 tracer Done(#109) · 스트림 B 심화 D1~D4 + 프레임워크 v1.3.0(#108) · TASK-059B 배경 파이프라인 tracer(#107). 기준정보 **9/9 완결**(#096) · 솔루션 라이프사이클 Done(#092) · 편집기 골격+오버레이 5종 Done(#099·#100) · Fleet 채널 계약화+거버넌스 스위프 Done(#101·#102) · 결정론 CI+ports 경화+클라 공통화 Done(#104) · RBAC E2E+리뷰 반영 Done(#105) · 이월 A1~A4 청산 Done(#106). **다음(#111) = 3택**(기준정보 7뷰 확산 / 솔루션·편집기 세부 대조 / A2 `/ws` 인증). 잔여 이월 전체 = **§이월 백로그 표(상시 휴대)** 단일 SSOT.
- **직전 완료 스트림:** MS-005(TASK-044~051+104, Fleet Server) · MS-003(TASK-014~019, Solution Server) · MS-010(TASK-081~089+107~110, Device/Attachment) · MS-004 Infra(TASK-123A~H clippy drift 종결).
- **상세 이력은** [state_archive.md](state_archive.md) + 각 세션 로그 / `04_implementation/task_registry.md` / `milestones/MS-*.md` **로 이관.**

---

## 활성 Task 요약
> 현재 바로 재개할 Task만 1~3개 남기고, 상세 배경은 목록 문서 / Task 문서 / 세션 로그에 둔다.

| Task ID | 제목 | 담당 | 상태 | 마지막 갱신일 | 다음 액션 |
|---------|------|------|------|---------------|-----------|
| **TASK-141** | **design_decisions §1~13 캐노니컬 반영 (ia_map/ui_spec/domain_model)** | Master + Lux | **Done (#087)** | 2026-07-14 | 완료 — ia_map v1.0 신설(3섹션 IA+RBAC+데이터소스+패턴 매핑) · ui_spec v2.0(§2 IA·§3.1 기준정보 패턴+배포 하이브리드·§3.1.5 비교 이동·§3.2 관제 개편·§3.5 규칙 신설·§4 편집기) · domain_model v1.2(Map/Overlay/RunBundle 핀 통일·Organization·JobTemplate·OrderPattern 소유 이관·StepKind·MissionGroup) · adr_registry 020/021/022 반영 표기. 데이터모델 상세 이월(OQ-DM-008/009) |
| **TASK-058A** | **공통 CRUD 프레임 + 기준정보 셸** | Lux | **Review — #087 구현 완료, Sage 리뷰 대기** | 2026-07-14 | 완료 범위 = ⓪ JIT 시안 2장 리뷰 클린 ① 서버 페이지네이션 계약(11종)+ETag/If-Match(412)+**스키마 우선 코드젠**(openapi.json→generated.ts) ② `useCrudResource` ③ `CrudFormDialog`+`ConfirmDeleteDialog`(+스토리) ④ CrudTable 서버 정렬/페이징 ⑤ 3섹션 셸+`/master/*` 확정(IA-Q4)+`solution` i18n+**장비 레퍼런스 뷰**. 검증 = 실DB 47 tests·클라 build/lint/vitest 50 그린. 이월 = 브라우저 E2E(058B에서)·계보 패널 구현·JSON 동적 폼(058C) |
| **TASK-058B** | **사용자 관리 뷰 + 실서버 E2E** | Lux | **Done (#088, Sage Review 반영)** | 2026-07-15 | UsersView + `users:manage`(IA-Q1 해소) + useCrudEditDialog 추출 + Playwright E2E 3종 신설 + 부트스트랩 admin/admin·예약 사용자명(Master 지시). 리뷰 10건 전건 반영. 서버 56·클라 52·E2E 3/3 그린 |
| **TASK-058C** | **장비 확장·SW 패키지 뷰** | Lux | **Done (#089, Sage Review 반영)** | 2026-07-15 | 시안 J3/J4 리뷰 클린 → 장비 동적 폼(schemaSpec+SchemaFields, 서버 스키마 유래) + SW 업로드(multipart+Ed25519 검증 표시) + patchFilter/그리드/디바운스 훅 추출 + E2E 3종 신설(픽스처 키 실서명 포함). Sage 10건 확정·8건 반영(스키마 레이스·타입 원문 유지·422 구분 등). 서버 58·클라 59·E2E 6/6 그린 |
| **TASK-058D** | **로봇·페이로드 뷰 (Pattern B)** | Lux | **Done (#090, Sage Review 반영)** | 2026-07-15 | Pattern B 마스터-디테일 2종 신설(순수 클라·서버 변경 0) — RobotsView/RobotInstancePanel · PayloadsView/PayloadInstancePanel · CrudTable 행선택 확장 · InstanceRuntimeLink. JIT=스펙+토큰. **Sage 9건 전건 반영**(능력 비문자열 보존·max_usage int32·stopPropagation·중복제거·추적off 경고 등). 클라 67·E2E 8/8 그린. 이월=seed_pose 서버필드(Forge)·override 동적폼·레이아웃 공통화 |
| TASK-058E | 솔루션 라이프사이클 | Lux | **Planned — 058E가 #091 후보** | 2026-07-15 | 솔루션 목록/상세(구성·로봇배정·정책·실행이력 탭)·Promotion Gate(Layout Integrity)·복사(clone). VersionLineagePanel=J2 시안 구현. ADR-020 핀 통일. 상세 = `task_registry.md` |
| **TASK-136** | **Solution 서버 users + auth (MS-003 갭 클로저)** | Forge | **Done (#077, Sage Review Pass)** | 2026-07-02 | users CRUD + JWT auth 구현 + 클라 실 로그인 교체. Sage /code-review high(9 findings) 반영. 실 DB 34 tests·클라 그린·스모크 통과. commit `0f751a6`/`76f16ae`/`98f6a01` pushed. WI packs=TASK-137 후속 |
| **TASK-051** | **Fleet Server E2E 테스트** | Sage | **Done (#073, Review Pass)** | 2026-06-30 | `servers/fleet/tests/e2e.rs` 10종(sync 5 + async 5) 양 런타임 검증 — 충전 사이클·미션·zone 경합·취소. **→ MS-005 MVP 9/9 종결.** |
| **TASK-104** | **ChargerPort + 충전 스케줄링 (Fleet 배정→충전→복귀)** | Forge | **Done (Part A/B/C/D, #072)** | 2026-06-30 | 종결 — Part D FleetCore 전용 에너지 정책(charger 레지스트리+ChargeAssignment 상태머신, sim charge, 커널 ChargingStarted/Completed). RSK-010·012 Closed. 실드라이버(FINETECH/In2Power)는 후속 |
| **TASK-128** | **Architecture Refactoring (Probe Variant Hexagonal 룰북 정합화)** | Master + Forge + Sage | **Done (#062, Review Pass)** | 2026-06-15 | 종결 — ADR-016 룰북 + robot 슬라이스 검증 + ADR-001/004/006/013 hard reset + 6 ports 이주 + plugins 3종 + fleet-interface rename + 보류 milestone 문서 정합화. 잔여 22 크레이트 이주는 E2 Strangler Fig per-MS |
| TASK-127A | 긴급 스프린트 — Deferred Decision Audit | Forge + Sage | Done (2026-04-25 #058) | 2026-04-25 | 산출물 보존 (`deferred_decisions_inventory.md`, 6 entries). TASK-128 룰북 결정 시 재참고 |
| TASK-127B | 긴급 스프린트 — Deferred Decision Resolution | Forge | **Cancelled (2026-04-25 #060)** — TASK-128 산하 흡수 | 2026-04-25 | B0/B1/B4 산출물 보존 (Rule 1+2, TASK-081D stale 정리, slot_common 메모리). B2/B3/B5 미실행. 룰북 확정 후 재흡수 |
| TASK-127C | 긴급 스프린트 — Device Crate Architecture Hard Reset | Forge + Sage | **Cancelled (2026-04-25 #060)** — TASK-128 산하 흡수 | 2026-04-25 | 4단 동치 예외 정책 (probe-device 12 port) 자체가 룰북 결정 항목 |
| TASK-127D | 긴급 스프린트 마무리 — TASK-086 DeviceFactory | Forge | **Cancelled (2026-04-25 #060)** — TASK-128 산하 흡수 | 2026-04-25 | 룰북 확정 후 MS-010 Phase 3 재계획 시 본 작업 재정의 |

- `상태` 값은 `Planned` / `In Progress` / `Review` / `Done`을 사용한다.
- `담당`, `상태`, `마지막 갱신일`, `다음 액션`은 `task_registry.md` / `tasks/TASK-*.md`와 같은 의미로 유지한다.

---

## 다음 시작점
> 다음 세션이 바로 시작할 수 있도록 1~3개 우선 행동만 남긴다.

**⭐ 다음 시작점(#111) — 시안 ↔ 실화면 동기화 이어가기 (3택, Master 지시 대기).**

#110 이 A1 을 **공통 프레임 + 관제 + 기준정보 Pattern B 2뷰**까지 진행했다. 남은 선택지:

| # | 항목 | 상태 |
|---|------|------|
| ① | **기준정보 나머지 7뷰 2단 확산** | Master 가 Pattern B 실물을 보고 판단하기로 한 지점. 공용 셸(`MasterDetailLayout` · `MasterDetailShell` · `CrudTable.titleBadge`/`fillHeight`)이 이미 있어 뷰당 비용은 낮다. 뷰마다 정할 것 = **목록에 남길 컬럼 + 상세 속성 집합** 두 가지뿐 |
| ② | **솔루션·편집기 세부 대조** | 육안으로는 정합(솔루션 상세 = 헤더+핀+탭 4종 / 편집기 = 도구·레이어·속성·상태바). `SolutionDetailFrame`·`LayoutEditorFrame` 임포트 후 갭 목록화가 남았다 |
| ③ | **이월 A2 `/ws` 인증** | A1 다음으로 예정돼 있던 항목. 착수 시 함께 볼 것 = 토큰 전달 경로(WS 는 헤더를 못 싣는다 — 서브프로토콜/쿼리·티켓 중 결정) · Fleet 이 JWT 발급 주체가 아님(검증 키 공유 형상) · 재연결 시 만료 토큰 · 라이브별 관제 서버 주소가 계약에 없음 |

**환경 메모(#110 신설)**: 시안 대조는 **실환경 기동이 첫 단계**다 — `docker compose -f deploy/docker-compose.yml up -d postgres` → `serve.exe`(8080, `DATABASE_URL`·`JWT_SECRET`·`OTA_PUBLIC_KEY`) → `fleet-serve.exe`(8081) → `npm run dev`(5173). 화면 캡처·조작 스크립트는 `client/node_modules/.probe-*.mjs` 에 두면 `@playwright/test` 해석이 되고 gitignore 안에 남는다(git bash 가 `/fleet` 인자를 Windows 경로로 바꾸므로 **`MSYS_NO_PATHCONV=1`** 필요). 기준정보 대조용 시드 = `scratchpad/seed.mjs`(API 직접 POST). **`cargo test`·빌드 전에 `fleet-serve.exe` 종료**(파일 잠금으로 링크 실패). OL 내부 상태는 임시로 `window.__probeMap` 을 노출해 `getPixelFromCoordinate`·`forEachFeatureAtPixel` 로 읽으면 "그려졌는가"를 픽셀 단위로 판정할 수 있다(확인 후 제거).

**미커밋 없음** — #110 = `ea1fda4`~`(마감 커밋)`, **푸시 전**.

### 이월 백로그 표 (상시 휴대 — #105 신설, Master 지시)

> **이월의 단일 SSOT.** 매 세션 브리핑에 포함하고, 항목 추가/해소 시(및 `마무리` 시) 이 표를 갱신한다. Master 가 보고 그때그때 착수를 지시한다. 상세 배경은 출처 세션 로그.

**지금 지시만 하면 착수 가능 (트리거 없음)**

| # | 항목 | 내용 | 출처 |
|---|------|------|------|
| **A1** | **시안 ↔ 실화면 동기화 — 잔여** | **#110 에서 공통 프레임 · 관제 · 기준정보 Pattern B 2뷰 완료.** 잔여 = ① **기준정보 나머지 7뷰** 2단 확산(Master 판단 대기 — 공용 셸은 이미 있고 뷰당 정할 것은 목록 컬럼 + 상세 속성 집합) ② **솔루션·편집기 세부 대조**(`SolutionDetailFrame`·`LayoutEditorFrame` 임포트). 컷 등재 = 라이브 셀렉터 검색(B11) · 오더 배정/미배정 통계(계약에 데이터 없음) · 로봇 팝업 "상세 보기"(착지 화면 미정) | #109 → #110 |
| **A2** | **Fleet WS `/ws` 인증** | 무인증 직결 — Solution 은 JWT 인데 관제 채널만 열려 있다. **#110 이 소켓 미종료(쓰기 전용 루프)는 고쳤지만 인증은 그대로**다 | #109 |
| **A3** | **테스트 DB 격리 or 라이브 회수 경로** | 승격된 라이브는 API 삭제 불가 → E2E 가 자기 뒷정리를 못 해 개발 DB 가 썩는다(#110 시점 솔루션 16건, 대부분 e2e 잔여). 임시 대응 = `deploy/purge-test-data.mjs` | #109 |
| **A4** | **측위 미수렴(`localized`) 표현** | 로봇 상태 계약에 "아직 측위 안 됨"이 없어 시드 pose 가 실측 (0,0) 에 항상 가려진다 → 초기 위치 지정 기능이 사실상 무의미. `interface_contract` 예시엔 필드가 있으나 미구현 | #109 |
| ~~A5~~ | ~~초기 뷰가 현장 범위를 다 담게~~ **해소(#110)** — `fitResolution`(담기는 계단 중 최대 확대) + `paddedExtent` + `showFullExtent`. 원인은 줌 상수뿐 아니라 OL `View({extent})` 가 해상도 상한을 짧은 변에 맞춰 자른 것 | | #109 → #110 |
| **A6** | **미니맵이 좌하단 대상과 겹친다** | 시안 위치(좌하단)를 유지했는데, 원점 부근 로봇/팝업과 정면으로 겹친다. 팝업은 z-index 로 위에 올렸으나 마커 자체는 여전히 가린다. 접기 가능한 미니맵 or 위치 이동 판단 필요 | #110 |

**트리거 대기 (도래 시 해당 세션이 흡수)**

| # | 항목 | 트리거 | 출처 |
|---|------|--------|------|
| B1 | TASK-152 ⑤ — `advance` 거취 + async-native 전환 ADR | TASK-142(첫 실어댑터) 전 | #104 |
| B2 | **실드라이버 전 묶음** — TASK-140 clippy unwrap 게이트(RSK-014 ③) · ports 생성자 동반 non_exhaustive ~15곳 · 센서 출력 struct 생성자 선제 제공 · IoSignalValue 등 enum 비대칭 | 첫 실드라이버/실어댑터 착수 전 — **A2 인벤토리 트립와이어(#106)가 새 plugin 크레이트 추가 시 자동 발화해 이 묶음으로 안내**(`core/probe-tests/src/plugin_inventory.rs`) | #104·#105 감사 |
| ~~B3~~ | ~~robot_id↔serial 런타임 매핑~~ **해소(#109)** — `FleetUpdate.robots[].serial_number` + 클라 `matchRobot`(id·serial 양쪽). 후속은 B12 | ~~관제 상세 세션 내~~ | #101 → #109 |
| B4 | ZoneTaxonomy 구 저장 태그(alias/변환/드롭 결정) | `load_world_model` 배선 시 | #102 |
| B5 | TASK-146 모델 상세화(시각 DAG 등) + PackRef Approved 서버 검증 | 모델 상세화 착수 시 | #096 |
| B6 | TASK-139 async 결정론 하네스 | MS-006 본격 착수 시 | #104 |
| B7 | **TASK-156 로봇↔CAD 프레임 정합**(ADR-027) + 후속(무효 정합 pose 품질 강등 A1 연결 · 동적 드리프트 보정 · 3D) | MS-012 착수 시 | #106 |
| B8 | **PDF 배경 임포트** — 도면을 PDF 로 받은 현장용(리포트 PDF export 와 무관). PNG 경로는 #108 완료 | Rust 네이티브 렌더러 부재 → **네이티브 라이브러리(pdfium 계열) 동봉 = 배포 형상 결정**이 선행 | #107 → #108 |
| B9 | **벽 통과 링크 검출**(Layout Integrity 잔여) — ADR-020 §6 이 함께 적은 항목. 배경 기하 × 오버레이 교차 판정이라 그래프 도달성과 별개 작업 | 배경 구조 기하를 서버가 소비하게 될 때(현재 타일은 렌더 산출물뿐) | #100 → #108 |
| B10 | **배경 자산 오브젝트 스토리지 이관**(S3/MinIO) — janitor·삭제 회수는 #108 완료 | 배포 형상 확정 시(ADR-028 B-3 기각·후속 여지) | #107 → #108 |
| **B11** | **관제 심화 묶음** — Live Rewind(Redis XRANGE 경로) · 오더/미션 추가 다이얼로그(버튼은 비활성으로 자리 유지) · 장비 오버레이·선택 로봇 경로/궤적·Zone 점유 색상 · 복수 라이브 동시 표시+검색('전체' 뷰 = **IA-Q6 여전히 열림**) · 실시간 KPI 스트립 · WebRTC(TASK-106) | 관제 심화 세션 착수 시 | #109 |
| **B12** | ~~robot_id↔serial 매핑(구 B3)~~ **해소(#109)** — 다만 실 플릿의 serial 공급원은 `InitFleet`(미구현) | Solution↔Fleet 라이프사이클(MS-003/008) 착수 시 | #109 |

**저심각·기록 (지시 시에만)**

| # | 항목 | 출처 |
|---|------|------|
| C1 | VDA5050 미지 인터럽트 고정 action_id 중복(미확증) · governance 테스트 사용자 누적 · 삭제 다이얼로그 닫힘 잔상 · RBAC E2E 캔버스 Modify/Manager 미검증 · determinism in-process 한계 기록 | #105 리뷰 |
| C2 | TASK-134 고급 traffic(priority/예약/head-on) · TASK-104 실드라이버 후속(FINETECH/In2Power·Releasing 타임아웃·opportunity charging) · fleet e2e 헬퍼 추출 · TASK-049 리뷰 노트 3건 · TASK-130 struct de-sim | my_state 장기 이월 |
| C3 | #097 리뷰 백로그 잔존(C1 서버 CRUD 스캐폴드·C2 MasterFormDialog·C3 CrudTable 제네릭·C4 경로 타입·D2/D3) · 2차 백로그 트리(34건·★14) | state_archive·#086 |

**✅ 완료(#110) — A1 시안 ↔ 실화면 동기화(공통 프레임 · 관제 · 기준정보 Pattern B).** Master 지시("A1부터 시작, 범위는 공통프레임 + 관제") → 이어서 "남겨둔 화면들 진행" → 결정 1건(AskUserQuestion): **기준정보는 Pattern B 2뷰 먼저**(실물을 보고 나머지 7뷰 확산 판단).
**① 방법이 결과를 갈랐다 — 대조의 첫 단계는 실환경 기동이었다.** Docker → 두 서버 → vite 를 띄우고 Playwright 로 실화면을 캡처·조작했다. 그 결과 **#109 가 남긴 "미구현" 목록부터 틀렸다**(미니맵 뷰포트 드래그는 이미 OL `OverviewMap` 으로 동작 중). 반대로 목록에 없던 **실결함 3건**이 즉시 드러났다.
**② 실결함 3건.** ⓐ **Fleet WS 가 클라 Close 를 안 읽었다** — fanout 이 쓰기 전용 루프라 브라우저가 CLOSING 에 갇혀 `onclose` 미발화. 관제를 떠나도 5 Hz 스트림이 흐르고, 재방문마다 소켓이 쌓이고, 다른 화면 하단이 "연결됨 · 로봇 2대"라 말했다(→ `split()` + `select!`, `futures-util` 직접 의존 추가). ⓑ **초기 뷰가 현장을 못 담았다**(이월 A5 의 실체) — 브라우저에서 `getPixelFromCoordinate([0,0])` = `[-145.5, 675]`. 줌 상수 + OL `View({extent})` 가 해상도 상한을 **짧은 변**에 맞춰 잘라 10 m 현장이 7.4 m 만 보였다(→ `fitResolution`·`paddedExtent`·`showFullExtent`). ⓒ **맵 재생성 시 스타일·피처 유실** — extent 가 바뀌면 OL 지도·레이어·소스가 새 객체인데 설정 effect 들이 `extent` 를 deps 에 안 물어, 존·경로·앵커가 통째로 사라지고 로봇은 OL 기본 점으로 퇴화해 있었다. **증상이 조용했다**: 지도는 그려지고 히트테스트도 통과한다. 고치자 관제 맵에 솔루션 레이아웃이 **처음으로** 나타났다.
**③ 공통 프레임**: 브랜드(마크 + `Probe` + `Fleet Console` — 구 `app.title`="Probe 관제"가 기준정보 화면에서도 "관제"라 SideNav 항목과 충돌) · SideNav 접기(240↔64, 지속) · 뒤로/앞으로(**세션 히스토리 위치** `history.state.idx` 로 판정 — 자체 스택은 브라우저 뒤로 제스처와 갈라진다) · 브레드크럼(라벨 출처 = SideNav 와 같은 트리) · StatusBar(연결·로봇 요약·sim_time·알림 — **연결 중일 때만** 로봇/시간 표시) · 알림 벨.
**④ 관제**: 맵 툴바(확대/축소/화면맞춤/표시옵션 — 검색은 컷) · 로봇 팝업(배터리·구역·연결, OL `Overlay` 라 5 Hz 이동에 React 리렌더 없음, **붙는 방향을 화면 위치로 뒤집는다**) · 미니맵에 배경 타일(소스 공유).
**⑤ 기준정보 Pattern B 2뷰**: 시안은 **좌우 2단**(좌 452 px 목록 / 우 상세)인데 실제는 상하 배치였다. `MasterDetailLayout` 신설 + `MasterDetailShell` 을 시안 우측 골격(헤더·**3열 속성 격자**·본문)으로 개편 + `CrudTable.titleBadge`/`fillHeight` + `EmptyState` `panel` variant. 목록 컬럼은 **고르기 위한 정보만**으로 줄이고 나머지는 속성 격자로 이관, 초기 위치는 칩(지정/미지정). 공용 셸 한 곳을 고쳐 두 뷰가 함께 정렬됐다.
**⑥ 솔루션·편집기**: 육안 대조까지 — 솔루션 상세(헤더+핀+탭 4종)·편집기(도구·레이어·속성·상태바) 모두 구조 정합, 이번 맵 수정에 회귀 없음. 세부 대조(시안 임포트)는 **A1 잔여**로 이월.
**검증**: fmt · clippy `-D warnings` · **fleet 80/0** · 클라 `tsc -b --force` · eslint 0 error · **vitest 123**(+6, `mapProjection.test.ts` 신설) · **E2E 33/33**(+4, `app-shell.spec.ts` 신설 — 접기·히스토리·브레드크럼이 조용히 되돌아가지 않게) · **브라우저 육안·기능 확인**(셸 전 항목 · 관제 툴바/팝업/레이어 토글 · WS 종료 · Pattern B 2뷰 선택 흐름). 문서 = `ui_spec` §2.2·§3.2.1 개정, KB 인사이트 2 + 안티패턴 2.


**✅ 완료(#109) — TASK-060 관제 상세 tracer + 공통 빈 상태 표면.** Master 지시("② 관제 상세 착수"). 결정 3건 전부 권장안(AskUserQuestion): **데이터 경로 = WS 계약 확장 단일 경로**(REST 신설 기각 — ADR-025 노선·드리프트 가드 재사용) / **맵 배경·오버레이 결선 포함** / **시안 = 기존 프레임 임포트 후 판단**(→ `AppShell.dc.html` 이 #084 이후 변경까지 반영되어 **제작 요청 불요**). 세션 중 **Master 추가 지시 2건**: `/ws` 인증은 이월이 아니라 **#110 확정 착수** · **빈 상태 공통 표면 신설**("데이터 없을 때 빈 여백 대신 대표 마크/안내").
**① Fleet WS 계약 확장**: `RobotPosition`→**`RobotLive`**(serial_number·velocity·mode·health·battery·current_task·**status**) · `events: Vec<String>`→**`Vec<FleetEvent>`**(sim_time·kind·**category 5레인**·robot/mission/order id·severity·detail) · **`MissionLive`** 신설. **판정을 서버에 모았다** — `roster_status` 우선순위 Offline>Fault>Charging>Working>Ready. 판정이 두 곳이면 맵의 로봇 색과 로스터 칩이 어긋나는 순간이 생긴다. **Offline 을 5번째 상태로 추가**(ui_spec 4종 → 5종): 보고 없는 로봇을 "준비"로 두면 배차 가능처럼 보이고 "오류"로 두면 없는 고장을 만든다. **충전 판정은 fanout 에서 join** — 충전 사이클은 `fleet_core` 소유라 로봇 스냅샷이 알 수 없다(`charging_robots()` 신설). **이벤트 문구는 서버가 만들지 않는다**(ids+detail 만 전송, 라벨은 클라 i18n `event.<kind>`) — 언어 추가가 서버 릴리즈를 요구하지 않게. openapi 재생성 + `gen:api:fleet`, **드리프트 가드가 먼저 실패**(의도된 작동).
**② B3 해소**: `RobotSession::with_serial_number` → 핸들 → fanout, 클라 `matchRobot` 이 runtime id·serial 양쪽 해석. 실 플릿의 공급원은 `InitFleet`(미구현, MS-003/008 — B12 로 등재), 지금은 러너가 `SIM-01/02`.
**③ 관제 맵 = 편집기 `LayoutCanvas` 공용**: `robots`/`selectedRobotId`/`onSelectRobot` prop + 로봇 레이어(**5 Hz 라 피처 재사용**, clear/add 하면 매 틱 피처를 새로 만든다) · 방향 삼각형·상태색·시드 반투명 · 클릭 히트테스트는 로봇 우선(존 위 로봇을 누르면 로봇이 잡혀야 한다). 배경·오버레이 출처 = **선택된 라이브 솔루션**. **구 `CanvasRenderer`/`MapRenderer` 폐지** → **ui_spec §5.4 개정**(ADR-023 단일 엔진으로 "구현체 교체" 전제 소멸 + 임시 2D 캔버스는 배경·오버레이 렌더 불가).
**④ 운영현황 통합 패널**: 칩 5 · **통계 행은 필터마다 재구성**(전체=규모 / 로봇=상태 분포 / 알람=미확인) · 타임라인 **링버퍼 200**(5 Hz 무한 누적 = 누수) · 로스터(`role=listbox/option`+`aria-selected` — 선택이 접근성 트리에 남아 E2E 가 딥링크를 확인) · 컨트롤 바(오더/미션 추가는 비활성으로 **자리만 유지** — #084 §7.1 "작업 명령의 홈" 배치를 화면에 남긴다). 라이브 셀렉터 = **승격축 `lifecycle=live` AND 실행축 `Running(...)`** 동시 참(한 축만 보면 안 도는 솔루션이 딸려온다).
**⑤ 공통 빈 상태(Master 지시)**: `EmptyState`(브랜드 마크+제목+설명+액션, 점선 박스 = 시안 `phWrap`) + `BrandMark`(AppBar 로고와 단일 출처). **`CrudTable.slots.noRowsOverlay` 로 배선** → 기준정보 11뷰가 한 번에 얻는다(뷰마다 붙이면 반드시 몇 개는 빈 여백으로 남는다). i18n 3개국어.
**⑥ 실행이 적발: 클라 타입체크 게이트가 증분 캐시로 통과 중이었다.** `tsc -b` 는 `.tsbuildinfo` 를 신뢰해 변경 없는 파일을 다시 보지 않는다 — **HEAD(내 변경 0)에서 `tsc -b --force` 를 돌리자 2건 실패**(`LayoutCanvas` TileLayer 제네릭 추론 · `BackgroundImportWizard` i18n 템플릿 키가 `string` 으로 넓어짐). 둘 다 수정. 이후 클라 검증은 `--force` 로 돌린다.
**⑦ 후반부 — Master 가 실제 화면을 열자 결함 7건 노출.** "검증 전부 그린" 보고는 사실이 아니었다: 테스트는 통과했지만 **내가 고른 경로만** 덮었고 앱을 실행해 보지 않았다. ⓐ 캔버스가 창 전체를 덮어 로그인 첫 화면이 회색(positioned 조상 부재 — 관제 E2E 3종이 전부 "라이브 없음" 경로라 캔버스 분기 미실행) ⓑ 컨트롤 바가 칩을 안 따라감(시안은 칩당 1액션) ⓒ 통계 행 고정·클릭 불가(시안은 칩별 재구성 + 각 칸이 필터) ⓓ 로봇 마커 미표시(배경 도착 → extent 변경 → 맵 재생성인데 피처 캐시가 폐기된 소스를 붙듦) ⓔ 유령 로봇(프레임에서 빠진 로봇 미정리 → 2대가 4대로) ⓕ 리사이즈를 OL 에 미통지 → 화면↔현장 좌표 어긋나 클릭 불발 ⓖ **401 미처리**(TTL 900초) → 세션 만료가 "빈 목록"으로 보임 + 무인증 WS 라 "라이브 없음 + 연결됨 2대" 자기모순. **전부 수정 후 브라우저에서 직접 확인**(칩 5종·로봇 수 서버 대조·마커 클릭 선택·세션 3경우). 부수 정리: E2E 다국어 종속 해소(`data-chip`/`data-stat` + ko 번들 참조 — 한국어 문구 하드코딩이라 문구만 고쳐도 깨지고 en/zh 는 아무도 검증하지 않았다) · **로케일 ko/en/zh 키 정합성 테스트 신설** · `deploy/purge-test-data.mjs` + DB 정리(솔루션 43→1 · 사용자 439→1). **미구현 잔여는 #110 전수 점검으로 이월**(SideNav 접기·뒤로/앞으로·브레드크럼 등).
**검증**: fmt · clippy -D · **fleet 69/0**(wire 9·serve 2 신규) · 클라 `tsc -b --force`·eslint 0 err·**vitest 117**(89→117) · **E2E 29/29**(관제 5종 — `page.routeWebSocket` 으로 계약 프레임을 주입해 두 서버를 띄우지 않고 계약→가드→store→로스터/타임라인 전 구간 확인) · **브라우저 육안·기능 확인**(칩 5종 전환 · 로봇 수 서버 대조 · 마커 클릭 선택 · 세션 만료 3경우).
**컷(→ B11 등재)**: Live Rewind · 오더/미션 다이얼로그 · 장비 오버레이·경로/궤적·Zone 점유 색상 · 복수 라이브+검색(IA-Q6) · KPI 스트립 · WebRTC(TASK-106).

**✅ 완료(#108) — 갭 2건 청산 + 프레임워크 v1.3.0 발행 + 스트림 B 심화 D1~D4 전건.** Master 지시("갭 2건 먼저, 그다음 ③ 스트림 B"). 결정 2건 전부 권장안(AskUserQuestion): **B 슬라이스 = D1+D4** / **백포트 = v1.3.0 정식 릴리즈 + 흡수**. **Master 예외 승인 1건**("이번에 한해 미검증을 미리 공지하면 진행 가능") → AI 방향 = 예외를 **검증 축소가 아니라 미검증 명시**에 쓴다(소비자 목록 선언 · 컷라인은 D4 우선 이월 · 미검증 발생 시 즉시 공지+등재). **결과적으로 예외는 사용되지 않았다** — 전 소비자 검증 완료.
**① 갭 A1** 상태문서 stale "커밋 대기" 9곳 정리(#106 `d86d045`~`17abba1` · #107 `aadd347`~`438eaab`; state_archive 2건은 append-only 원문이라 보존). **② 갭 A2 = dot-cowork v1.3.0** — **F-11**(게이트·불변식 변경의 종단 재검증: `quality_gate.md` 신설 섹션 + 게이트 4 판정 행 + `session_protocol` §2 소비자 목록·§4 종료 체크) · **F-12**(미결 위의 분기: `decision_authority_matrix.md` 신설 섹션 + `session_protocol` §6 — F-09 가 *결정된 것*의 드리프트를 본다면 이건 *미결정 위*의 분기라 안 걸린다). ko/en 양쪽 + VERSION/CHANGELOG/upgrade_manifest, PR #8 squash 머지 → **태그 v1.3.0 push**. Probe 흡수는 파일 교체가 아니라 **동일 편집 MERGE**(인스턴스 커스터마이즈·개행 보존). **③ D1 비동기 발행**(ADR-028 §7): `202` + `map_version_jobs`(0024) — **동기/비동기 경계를 "판정 가능한 것 / 비싼 것"으로** 갈라 파싱·검증·중복 판정은 요청 안에 남기고(404/422/409 전부 보존) 래스터화·기록만 작업으로. 작업 상태는 **DB**(인메모리면 재시작 시 위저드가 영원히 폴링) + 기동 시 고아 작업 실패 마킹(단일 인스턴스 가정 명시). 위저드는 폴링하며 **서버 보고 단계**를 표시(경과 시간 추정 제거). **④ D4 자산 위생**: 스테이징 TTL 24h janitor(기동 1회 + 매시) · 버전 삭제 시 자산 회수 · **참조 배경의 최신 버전 삭제 거부**(편집기가 계보 최신을 깔므로 저장된 오버레이 좌표 밑에서 CRS·extent 가 바뀐다). **⑤ D3 Layout Integrity 실검사**(ADR-020 §6 Amendment): 판정 3겹 = 핀 무결성 + 오버레이 구조 재검증 + **경로 그래프 강한 연결성**. 약한 연결성이면 **일방통행 함정**(들어가는 간선만 있는 노드)을 놓친다 — 캔버스에선 멀쩡히 이어져 보이는데 로봇이 갇힌다. 노드 0~1개는 통과(존만 그린 레이아웃은 정당한 산출물), **검사는 승격 시점만**(저장에 걸면 편집 불가 — 그리는 중 그래프는 정의상 끊겨 있다). 실패 사유 = 도달 불가 노드 이름을 `layout_integrity_detail`(0025)에 기록 → 게이트 다이얼로그 표시. **⑥ D2 PNG 래스터 소스**(ADR-028 §8 Amendment): 바이트(매직 넘버)로 포맷 판별 · **레이어 없음** → 위저드 매핑 단계 스킵(레이어 실어 보내면 422) · **축척은 운영자 입력**(이미지는 단위를 선언하지 않는다) · 깊이는 이미지 해상도가 결정(넘으면 순수 업샘플링) · extent·해시·피라미드·서빙은 전부 공유. 새 크레이트 0(tiny-skia `decode_png`). **⑦ 트립와이어 3건 실작동**: openapi 드리프트 가드 2회 · authz 인벤토리(신규 DELETE 라우트 티어 분류 강제) · **E2E 가 i18n 배너 문구 소비자 적발**. **검증**: fmt·clippy -D · **solution 실DB 전 스위트 0 failed**(lib 69 · map_versions 11 · lifecycle 12) · 클라 tsc·lint·vitest 89 · **E2E 24/24**. 5커밋 푸시 완료.

**✅ 완료(#107)** — TASK-059B 스트림 B 배경 파이프라인 tracer + ADR-028. 원문 = [state_archive.md](state_archive.md) `#110 이관분`.

**✅ 완료(#106)** — 이월 백로그 A1~A4 청산 + Docker 방침 교정 + ADR-027 프레임 정합 신설. 원문 = [state_archive.md](state_archive.md) `#109 이관분`.

**✅ 완료(#105)** — 소규모 이월 2건(RBAC 읽기전용 E2E · ports non_exhaustive 무료 9) + 4앵글 리뷰(HIGH 0·반영 7). 원문 = [state_archive.md](state_archive.md) `#108 이관분`.

**✅ 완료(#104)** — 지속 이월 일괄 청산 스위프(5묶음: TASK-139 결정론 CI·TASK-152 ①~④·클라 공통화·실소켓 스모크·소급 기록). 원문 = [state_archive.md](state_archive.md) `#107 이관분`.

**🆕 이전 완료 서사 / 열린 백로그:** #104 = [state_archive.md](state_archive.md) `#107 이관분`. #102 = `#105 이관분`. #101 = `#104 이관분`. #099~#073 완료 서사·#097 리뷰 백로그(11건)·부트스트랩/후속 이월 메모 = `#103 이관분` + 각 세션 로그. 현재 활성분은 위 §다음 시작점(#108)·§활성 Task 요약.

---

## AI 핸드오프 메모
> 다음 세션이 바로 이어받는 데 필요한 핵심만 2~5줄로 남긴다.

- **세션 #110 (2026-07-26, A1 시안↔실화면 동기화 — 공통 프레임·관제·기준정보 Pattern B)**: 상세는 위 ✅완료(#110). **핵심 교훈**: ① **대조의 첫 단계는 문서 열람이 아니라 실환경 기동이다** — 실행하지 않은 대조는 있는 것을 없다 하고(미니맵 드래그는 이미 동작 중이었다) 없는 것을 못 본다(실결함 3건은 목록에 없었다). ② **쓰기 전용 스트림 루프는 종료를 배우지 못한다** — 읽기 반쪽을 함께 구동해야 Close 가 성립하고, 증상은 서버가 아니라 **클라 화면의 자기모순**("연결됨"이 안 꺼짐)으로 먼저 나타난다. ③ **재생성되는 외부 객체(OL 지도)에 걸어 둔 설정은 재생성 트리거를 deps 에 물어야 한다** — 이 클래스의 본질은 **조용함**이다: 지도는 그려지고 히트테스트도 통과하므로 테스트도 육안도 "뭔가 그려져 있다"에서 멈춘다. ④ **계단형 뷰에서 `view.fit` 은 자르는 쪽으로 스냅한다** — 담기는 계단 중 가장 확대된 것을 고르도록 방향을 뒤집어야 하고, OL `View({ extent })` 는 그 위에 해상도 상한까지 **짧은 변**에 맞춰 자른다(`showFullExtent` 필요). ⑤ **판정 근거는 픽셀에서 가져온다** — `getPixelFromCoordinate` / `forEachFeatureAtPixel` 이 "안 보인다"를 "화면 밖이다 / 그려졌는데 기본 스타일이다"로 갈라 줬다. 추측 대신 좌표를 물어보는 것이 가장 빨랐다. ⑥ **속성은 문장이 아니라 격자에** — 대상을 바꿔 가며 볼 때 격자는 값만 갈아 끼워 읽히고, 문장형은 매번 처음부터 다시 읽어야 한다. ⑦ **공용 표면 한 곳을 고치면 여러 뷰가 함께 정렬된다** — #109 의 `EmptyState` 에 이어 이번엔 `MasterDetailShell`/`MasterDetailLayout` 하나로 Pattern B 두 뷰가 동시에 맞았다. **다음(#111) = 3택**(기준정보 7뷰 확산 / 솔루션·편집기 세부 대조 / A2 `/ws` 인증).
- **세션 #109 (2026-07-25, TASK-060 관제 상세 tracer + 공통 빈 상태)**: 상세는 위 ✅완료(#109). **핵심 교훈**: ① **게이트를 캐시된 상태로 돌리면 "그린"이 사실이 아니다** — `tsc -b` 가 `.tsbuildinfo` 를 믿고 건너뛰는 바람에 사전 결함 2건이 여러 세션 동안 통과했다. 검증 명령은 **무엇을 실제로 다시 보는지**까지 확인해야 한다(`--force`). ② **판정은 한 곳에** — 로봇 상태를 클라가 조합하면 같은 로봇이 맵에서는 초록, 로스터에서는 회색이 되는 순간이 반드시 생긴다. 서버가 정하고 클라는 표시만. ③ **상태 어휘는 "없는 값"까지 이름을 줘야 한다** — 보고 없는 로봇을 준비/오류 어디에 접어도 오보다(→ Offline 신설). ④ **문구는 서버가 만들지 않는다** — 프레임은 ids+detail 만, 라벨은 클라 i18n. 언어 추가가 서버 릴리즈를 요구하면 안 된다. ⑤ **추상화는 교체가 실제로 일어날 때만 값을 한다** — ADR-023 이 엔진을 단일로 못 박은 뒤 `MapRenderer` 는 유지비만 남았고, 그 자리를 편집기 캔버스 공용화로 대체하니 배경·오버레이가 공짜로 따라왔다. ⑥ **빈 화면은 공통 표면 한 곳에서 세운다** — `CrudTable` 오버레이 슬롯 하나로 11뷰가 동시에 해결됐다. ⑦ E2E 는 서버를 다 띄우지 않고도 계약을 지킬 수 있다(`routeWebSocket` 으로 실계약 프레임 주입 — 모양이 어긋나면 런타임 가드가 버리므로 정합까지 검사된다). **다음(#110) = `/ws` 인증(Master 확정)**.
- **세션 #108 (2026-07-25, 갭 청산 + 프레임워크 v1.3.0 + 스트림 B 심화 D1~D4)**: 상세는 위 ✅완료(#108). **핵심 교훈**: ① **자기가 만든 규칙을 그 세션에 먼저 적용해 본다** — F-11(게이트 변경 시 소비자 목록 + 종단 재검증)을 프레임워크에 올린 직후 D1·D3 계약 변경에 그대로 적용했고, 소비자 4건을 착수 전에 적어 두니 검증 누락 여부가 판정 가능해졌다(예외 승인을 받고도 쓰지 않게 된 이유). ② **비동기화의 경계는 "느린 것"이 아니라 "판정 가능한 것 / 비싼 것"** — 요청 전체를 작업으로 넘기면 404/422/409 의 의미가 HTTP 밖으로 새고 클라가 4xx 를 폴링으로 알아내야 한다. 파싱·검증·중복은 요청 안(밀리초~초), 래스터화만 작업. ③ **작업 상태를 인메모리에 두면 재시작이 클라를 무한 폴링에 가둔다** — DB 행 + 기동 시 고아 마킹이 폴링을 닫는 유일한 장치(단일 인스턴스 가정은 문서에 명시). ④ **게이트 판정이 깊어지면 불린으로는 안내가 안 된다** — "Layout Integrity 실패"를 멀쩡해 보이는 레이아웃 위에서 받으면 고칠 자리를 못 찾는다. 도달 불가 노드 이름을 기록(0025)하는 컬럼 하나가 게이트를 "막는 장치"에서 "고치게 하는 장치"로 바꾼다. ⑤ **도달성은 유향으로 봐야 한다** — 무향 연결성은 일방통행 함정(들어가는 간선만 있는 노드)을 놓치고, 그건 캔버스에서 가장 멀쩡해 보이는 결함이다. ⑥ 검사 시점 선택이 곧 기능 제약 — 도달성을 저장에 걸면 편집 자체가 불가능하다(그리는 중 그래프는 정의상 끊겨 있다). **다음(#109) = 2택(솔루션 그룹 / 관제 상세)**.
- **세션 #107 (2026-07-25, TASK-059B 스트림 B 배경 파이프라인 tracer + ADR-028)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#110 이관분`.
- **세션 #106 (2026-07-23, 이월 백로그 A1~A4 청산 + 프레임 정합 ADR)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#109 이관분`.
- **세션 #105 (2026-07-21, 소규모 이월 2건 + 4앵글 리뷰)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#108 이관분`.
- **세션 #104 (2026-07-21, 지속 이월 일괄 청산 스위프)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#107 이관분`.
- **그 이전(#099, #098, #097, #033~#068) 핸드오프·재개지점 상세는 [state_archive.md](state_archive.md) (`#106 이관분`·`#105 이관분`·`#104 이관분` 포함).**

---

## Human 확인 필요 사항
> 열린 항목만 유지하고, 해결된 이력은 세션 로그나 관련 기준 문서에 남긴다.

| ID | 항목 | 우선순위 | 관련 문서 | 상태 |
|----|------|---------|----------|------|
| HC-2026-04-24-001 | **SafetyZonePort 리네임 논의** — `ProtectiveStopPort` 로 확정 (2026-04-25 #054). IEC 61800-5-2 SS1/SS2 + ISO 13849 Protective Stop 매핑. ADR-012 Amendment 2026-04-25 + 12 파일 doc/doc-comment 치환 완료 | Medium | ADR-012 Amendment 2026-04-25, 세션 로그 #054 | **Resolved (2026-04-25 #054)** |

- `우선순위`: `High` / `Medium` / `Low`
- `상태`: `Open` / `Resolved` / `Deferred`

---

## 주요 리스크 / 주의사항
> 현재 영향이 있는 리스크 위주로 유지하고, 닫힌 리스크의 상세 이력은 별도 기준 문서에 남긴다.

| ID | 내용 | 대응 상태 | 비고 |
|----|------|-----------|------|
| ~~RSK-010~~ | ~~충전 세션 중 contactor Closed → 항상 Emergency alarm 표면화~~ | **Closed (2026-06-30 #071, TASK-104 Part B)** | `is_expected_charging_interlock` presentation contract — UI 소비는 MS-007 |
| RSK-011 | Fleet-facing 로봇 health snapshot 의 multi-mutex race 가능성 | Open | `risk_register.md` / TASK-103 RV-103-05 / MS-005 설계 input |
| ~~RSK-012~~ | ~~`MotionEnvelope` 회생 제동 CCL 제약 미표현~~ | **Closed (2026-06-30 #071, TASK-104 Part C, ADR-005 Amendment #4)** | `max_regen_accel` 분리 필드 + CCL 결선 |
| RSK-014 | **Depth-first 진행 순서 리스크 (트리거 3종)** — ~~① TASK-059 전 맵 스파이크(TASK-138)~~ **① 해소(#098, ADR-023)** · ~~② 플러그인 누적 전 결정론 회귀 CI(TASK-139)~~ **② 해소(#104, determinism.rs CI 게이트 + ADR-026 sans-IO)** · ③ 실드라이버 전 clippy unwrap 게이트(TASK-140)만 잔여 | Mitigating (②/3 잔여 1) | `risk_register.md` / #079 Fable 5 리뷰 / TASK-140 |
| ~~RSK-009~~ | ~~Thermal safety grade 가 BMS flag 에만 의존~~ | **Closed (2026-04-23 #048)** | ADR-005 Amendment #3 + TASK-125 Done |

- `대응 상태`: `Open` / `Mitigating` / `Closed`

---

## 최근 승인된 결정

> ADR 전체 목록·상태·번복(hard-reset/supersede) 이력은 **[adr_registry.md](../03_design_artifacts/adr_registry.md)** 단일 소스에서 관리한다. 현재 등록: **ADR-001~028** (ADR-013 = Superseded by ADR-016). **최근: ADR-028(#107) 배경 임포트 파이프라인 — 파싱·타일 렌더·해시 산출 전부 서버(클라 WASM 기각) · `MapVersion` 실체화(발행 후 불변) · 자산 = 파일시스템 + DB 메타 · 타일 = 256px z0~z9 희소 사전 렌더 · CRS 는 배경 버전에 고정, extent 는 산출값. OQ-UI-001 Closed, tech_stack·ui_spec "WASM" 표기 정정. 구현 = TASK-059B 스트림 B.** 직전: **ADR-027(#106) 로봇→CAD 프레임 정적 정합 — N-점 대응 SE(2) 강체변환(스케일 1 고정)·점별 평균·폐형 최소제곱·순수 변환 적용(fusion 전 단계, A1과 직교). 구현=TASK-156(MS-012). 동적 드리프트·3D는 후속.** 직전: **ADR-026(#104) sans-IO 도메인 전이 규율 — 신규 전이 코드=순수 `step(state,input)→(state',events)` 기본값, 소급 없음, TASK-139 게이트가 최후 방어선.** 직전: **ADR-025(#101) Fleet 실시간 채널 utoipa 편입 · ADR-024(#099) 배경/`Map`/레이아웃 3층 명명 — `layouts` 식별자 폐기, #097 백로그 D1 해소, 서버·클라 리네임 동반(별칭 없음).** 직전: **ADR-023(#098) 맵 렌더링 엔진 = OpenLayers 단일(MapLibre 대체) — 개념설계 OL 선정을 ADR 없이 뒤집은 2026-03-31 반전 정정, TASK-138 스파이크 실측 근거, 결정범위=실내 비지리 CAD.** 이 표는 stale 중복이라 제거(#074) — 상세는 registry → `adrs/ADR-*.md`. **최근: ADR-021·ADR-022 + ADR-002 Amendment(#083, 작업 명령 도메인) — ADR-021(Order/Mission/Task 3-tier + L0~L4 + VDA5050 3.0 경계 + StepKind 고정/지시 + 신규 JobTemplate·MissionGroup) · ADR-022(크로스맵 미션, "CAD당 단일 라이브"→"관제 연결" 정정) · ADR-002 Amendment(능력 원천=factsheet + Capacity 정량 층). 캐노니컬 domain_model/ui_spec/ia_map 편입은 TASK-141. 직전 ADR-020(#080) Layout/Solution/Bundle.**

---

## 최근 변경 파일 / 산출물
> 최근 핵심 변경만 짧게 남기고, 장기 이력은 세션 로그에 누적한다.

| 파일 | 변경 요약 | 관련 작업 |
|------|----------|----------|
| — | 최근 변경 파일 / 산출물 상세 이력(TASK-020 ~ TASK-123D)은 세션 로그 및 [state_archive.md](state_archive.md)로 이관 (MS-005/003/010/004 누적) | 이관됨(#074) |

---

## 활성 산출물
> Intent/Milestone 의 전체 목록·상태·비고는 registry 단일 소스에서 관리한다. 이 섹션은 중복 표를 두지 않고 현재 스냅샷 + 포인터만 유지한다(#075, 상태 drift 표면 제거).

- **Intent:** INT-001~008 전부 **Approved**. 목록/상세 = [intent_registry.md](../02_project_definition/intent_registry.md) → `intents/INT-*.md`.
- **Milestone:** 전체 목록·상태·의존·Task 범위 = [milestone_registry.md](../04_implementation/milestone_registry.md) → `milestones/MS-*.md` (SSOT). 현재 스냅샷:
  - **Done:** MS-001, MS-002, MS-003(#068), MS-005(9/9 #073), MS-010(#065)
  - **In Progress:** MS-007 Solution Client(#076 착수 — Slice 0 + Foundation Sprint P1~P4), MS-004 (Phase 6 잔여 — TASK-040/041, TASK-099)
  - **Planned:** MS-006, MS-008, MS-009, MS-011, MS-012, MS-013
- 상태값 범례(`Planned`/`In Progress`/`Review`/`Done` 등)는 각 registry 하단 정의를 따른다.

---

## 컨텍스트 로딩 가이드 (Context Loading Guide)

### 핵심 규칙

- 항상 로드: 이 문서(`project_state.md`), `02_project_definition/deliverable_plan.md`, `members/<이름>/workspace/my_state.md` (1인 프로젝트도 동일 경로), 최신 세션 로그
- 팀 프로젝트에서는 `members/team_board.md`도 함께 로드한다.
- 현재 Phase 관련 목록 문서를 먼저 읽고, 필요한 기준 본문과 상세 문서를 추가한다.
- `templates/`, `imported_context/`, `06_evolution/state_archive.md`, 오래된 세션 로그는 기본적으로 로드하지 않는다.
- **`06_evolution/state_archive.md`** = 과거 세션 서사·이력 아카이브(Log 역할). project_state 의 요약이 포인터로 가리키며, 특정 과거 세션(#0NN) 맥락이 필요할 때만 해당 섹션을 연다. 매 세션 로드 대상 아님.
- `cowork.md`, `session_protocol.md` 등 규칙 문서는 첫 세션 숙지 후 필요할 때만 관련 섹션을 참조한다.
- imported context는 필요한 사실을 추출해 기준 문서에 반영한 뒤 보조 근거로만 활용한다.

### 권장 로딩 순서

1. `project_state.md` -> `deliverable_plan.md`
2. `members/<이름>/workspace/my_state.md` + 최신 세션 로그
3. 현재 Phase 관련 목록 문서 / 기준 본문
4. 필요한 상세 문서 (`INT-*`, `MS-*`, `TASK-*`, `ADR-*`)

### 역방향 인덱스 (필요한 데이터 → 어디를 보나)

> project_state 는 "현재 + 포인터"만 유지한다. 상세가 필요하면 아래 표대로 한 단계씩 따라간다.

| 필요한 것 | 먼저 | 상세 |
|-----------|------|------|
| 과거 세션 맥락 / 완료 서사 | `06_evolution/state_archive.md` | 해당 `members/*/workspace/session_logs/session_*.md` |
| ADR 결정·상태·번복 이력 | `03_design_artifacts/adr_registry.md` | `adrs/ADR-*.md` (본문 = 현 결정만, Rule 1; 이력은 registry 비고 + commit + 세션 로그) |
| Task 상세·수락기준 | `04_implementation/task_registry.md` | `tasks/TASK-*.md` (있으면) — 없으면 registry 비고 + 세션 로그 |
| Milestone 범위·진척 | `04_implementation/milestone_registry.md` | `milestones/MS-*.md` |
| 리스크 상세 | project_state `주요 리스크` | `02_project_definition/risk_register.md` |
| 재사용 인사이트/패턴 | `06_evolution/knowledge_base.md` | 관련 세션 로그 |

- 개별 `tasks/TASK-*.md` 는 전 Task 에 존재하지 않는다(예: TASK-051/104 없음). 없으면 `task_registry.md` 비고 + 세션 로그가 SSOT.

### 단계별 로딩 맵 (Phase Map)

| Phase | 즉시 로드 | 필요 시 참조 |
|-------|----------|-------------|
| **Define** | `02_project_definition/intent_registry.md`, `02_project_definition/user_story_registry.md`, `02_project_definition/requirement_spec.md`, `02_project_definition/functional_spec.md`, `02_project_definition/risk_register.md`, `02_project_definition/deliverable_plan.md` | `02_project_definition/intents/INT-*.md`, `02_project_definition/user_stories/US-*.md`, `02_project_definition/domain_glossary.md` |
| **Design** | `03_design_artifacts/adr_registry.md`, `03_design_artifacts/domain_model.md`, `03_design_artifacts/interface_contract.md`, `03_design_artifacts/data_model.md`, `03_design_artifacts/tech_stack.md` | `03_design_artifacts/adrs/ADR-*.md`, `02_project_definition/requirement_spec.md`, `02_project_definition/functional_spec.md`, `03_design_artifacts/ui_spec.md` |
| **Build** | `04_implementation/milestone_registry.md`, `04_implementation/task_registry.md`, `04_implementation/coding_convention.md`, `04_implementation/review_checklist.md` | `04_implementation/milestones/MS-*.md`, `04_implementation/tasks/TASK-*.md`, `03_design_artifacts/interface_contract.md`, `03_design_artifacts/data_model.md` |
| **Verify** | `05_verification/test_strategy.md`, `05_verification/test_case.md`, `05_verification/verification_evidence.md`, `04_implementation/task_registry.md`, `05_verification/quality_gate.md` | `04_implementation/tasks/TASK-*.md`, `02_project_definition/requirement_spec.md`, `03_design_artifacts/*` |
| **Evolve** | `06_evolution/*` | 필요에 따라 전체 프로젝트 문서 |
| **Deliver** | `07_delivery/*`, `05_verification/quality_gate.md`, `05_verification/verification_evidence.md` | `02_project_definition/deliverable_plan.md`, 전체 프로젝트 문서 |

---

## 작성 / 유지 규칙

- 이 문서는 세션 로그를 대체하지 않는 공유 재개 인덱스다.
- 표와 요약 섹션에는 현재 실제 값만 적고, 값이 없으면 `없음`으로 적는다.
- `INT-*`, `MS-*`, `TASK-*` 표기는 형식 안내일 뿐이며, 실제 값이 생기면 바로 교체한다.
- **완료 서사 하베스트 규칙 (R1 — #103 신설, 재발방지):** 구 규칙("길어지면 압축")은 트리거가 없어 `다음 시작점`·`AI 핸드오프 메모`가 #073까지 append-only로 쌓였다(#074 다이어트 후 재증식, #103 진단 67 KB). → **`다음 시작점`·`AI 핸드오프 메모`는 최근 3세션만 본문 유지.** `마무리` 선언 시 그보다 오래된 완료 서사(✅완료/핸드오프 블록)는 [state_archive.md](state_archive.md) `이관분` 섹션으로 **원문 이관(append-only)** 하고 본문엔 1줄 포인터만 남긴다.
- `한 줄 상태`·`현재 작업 스트림`은 3~5줄 이내로 유지한다.
- 같은 사실을 여러 섹션에 반복하지 말고, 요약 1회 + 관련 ID/문서 경로로 연결한다.
- 세션 로그의 raw 메모, 미확정 가설, 1회성 디버깅 흔적은 그대로 복사하지 않는다.
- `최근 변경 파일 / 산출물`, `Human 확인 필요 사항`, `주요 리스크`는 항목이 없더라도 `없음` 상태를 명시한다.
