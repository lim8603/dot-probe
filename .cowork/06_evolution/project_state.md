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
| 현재 Phase | Build |
| 활성 Intent | INT-001 ~ INT-008 (Approved) |
| 활성 Milestone | **MS-007 Solution Client — In Progress (#076)** — React 웹 클라이언트. **Slice 0(Fleet WS 실시간 로봇 뷰 + 초기 위치 지정) + Foundation Sprint(P1~P4) 완료.** MS-005 Fleet Server MVP Done(9/9, #073)이 dep 충족. |
| 활성 Task | **#102 이월 백로그 스위프 Done(A 서버 7건 + D 2건 + Sage 4앵글 리뷰 반영 9건 + 이월 3건 동세션 처리).** 직전 #101 TASK-153 + TASK-154 Done(관제 선행 Forge 스위프 + #097 B1~B4). ① **ADR-025**: Fleet 실시간 채널 = utoipa/OpenAPI 편입 — `wire.rs` 분리·`fleet-openapi` bin·드리프트 가드(CI 기본 빌드 작동)·클라 codegen+런타임 가드(수동 미러 소멸)·`/fleet?robot=` 배선. ② **서버 쓰기 역할 티어 = 캐노니컬 미러링**(Master 재결정): 기준정보 변이=미들웨어 Dev/Admin·start/stop=+Manager·promote=Admin. ③ **거버넌스 보강**: audit 확장(users·WI 전이 + ip)·자기삭제/마지막 관리자 가드·전이 ETag+If-Match·maps.created_by 토큰 유래·seed_pose(0021). **Sage high 10건(C8·P2) 전건 처리**(반영 8·이월 2 — XFF 500·Manager 버튼·412 오분류 등). 임포트 위저드 시안 리뷰 클린. **다음(#102) = 059B 스트림 B 착수 가능**(시안 게이트 해제) / 솔루션 그룹 / 관제 상세(선행 해소됨). |
| 상태 | **Green** — #101 검증 전부 그린: 서버 fmt·clippy -D·**실DB 80**(governance 6 신설 — 티어·가드·audit ip·If-Match/ETag·seed_pose) · fleet 64(드리프트 가드 2) / 클라 build·lint·vitest **89**(fleet 가드 10 신설)·**E2E 21/21**. **관제 상세 선행 조건(TASK-153·154) 해소.** **RSK-014 ① 해소 유지**(② TASK-139 트리거 여전히 도래 중 — 별도 슬롯 권장). 직전 #100 오버레이 5종, #099 편집기 tracer, #098 ADR-023. **과거 세션 누적 서사(#033~#073)는 [state_archive.md](state_archive.md) 참조.** |
| 대화 언어 | 한국어 |
| 작업 문서 언어 | 한국어 |
| 공식 산출물 문서 언어 | 한국어 |
| 마지막 갱신일 | 2026-07-20 |
| 마지막 갱신자 | AI |
| 참조 세션 로그 | session_2026-07-20_001.md (#102) |
| 팀 구성 | Master(lim8603) + Forge(Backend) + Lux(Frontend) + Sage(Reviewer) |

- `프로젝트 유형`: `Greenfield(신규)` / `Brownfield(기존)`
- `팀 구성`: `1인` / `확정팀` / `사전배분`
- `팀 규모`: `1인` / `소규모(2~5)` / `중규모(6~15)` / `대규모(16+)`
- `협업 모드`: `Inactive(준비 중)` / `Active(Task 할당 완료)`
- `현재 Phase`: `Define` / `Design` / `Build` / `Verify` / `Evolve` / `Deliver`
- `상태`: `Green` / `Yellow` / `Red`
- `활성 Intent`, `활성 Milestone`, `활성 Task`는 현재 실제 ID를 적고, 없으면 `없음`으로 적는다.
- `마지막 갱신자`: `Human` / `AI`
- `참조 세션 로그`: 최신 `session_YYYY-MM-DD_NNN.md`

### 한 줄 상태
> 현재 프로젝트 상태를 한두 문장으로만 요약한다.

**Build Phase — MS-007 Solution Client (Green).** #102 = **이월 백로그 스위프 Done** — 서버 거버넌스 이월 완전 청산: trusted-proxy audit IP(IPv4-mapped 정규화 포함)·403 전수 스윕(라우트 인벤토리 fail-closed 강제)·WI 전이 골격 통합·pose 검증 공유·sw target enum 계약화(클라 수기 미러 소멸)·E2E 시드 teardown(0022 캐스케이드)·PUT 의미론 명문화·ZoneTaxonomy 코드-캐노니컬 정합(운영용도축). #101 Sage 이월 7건 중 6건 해소(잔여 = robot_id↔serial — 관제 세션 내 처리). **#103 은 스트림 B / 솔루션 그룹 / 관제 상세 중 선택 — 셋 다 게이트 없음**. 아래 구 서사(#091)는 이력 참고용.

**(이력) #091 = Fable 5 아키텍트 종합 리뷰 세션**(Master 지시, 코드 변경 0). 평가 축 = SDK 확장성·알고리즘/로봇 모델 제작·진행 적절성, **기준 = "계획 등재분은 OK"**(Master). 판정: 미완성분 대부분이 등재된 마일스톤의 미도래분 — 계획과 코드가 정합. **계획 밖 갭 2건만 잔존 → 등재**: ① TASK-152 ports API 표면 경화(#[non_exhaustive] 부재·에러 6갈래·알고리즘 포트 무오류 설계·subscribe 계약 — ADR-019 "ports=semver 안정" 이행 장치, 트리거=첫 실어댑터 전) ② TASK-153 Fleet 실시간 계약화(`FleetUpdate` openapi 밖+WS 무검증 캐스트+proto 미소비+`/fleet?robot=` 죽은 딥링크, 트리거=관제 상세 전). **문서 정정 4건**: domain_model v1.3(§1 구 트리 잔재→ADR-016 실측) · ADR-019/가이드 Profile B·D stale · tech_stack MQTT 미도입 표기 · MS-002 범위 주기. KB #13(YAGNI 예외=API 형태 속성). **트리거 알림**: TASK-138·139 착수 시점 도래 중(신규 결정 불요). 직전 #090 = TASK-058D Done(Pattern B 2종, Sage 9건 반영, 클라 67·E2E 8/8). **다음 = TASK-151 → 058E**(변동 없음). 과거 서사는 [state_archive.md](state_archive.md).

### 현재 작업 스트림
> 핵심 작업 스트림만 3~5줄 이내로 유지한다.

- **현재:** MS-007 Solution Client — **이월 백로그 스위프 Done(#102)**. 기준정보 **9/9 완결**(#096) · 솔루션 라이프사이클 Done(#092) · 편집기 골격+오버레이 5종 Done(#099·#100) · Fleet 채널 계약화+서버 거버넌스 스위프 Done(#101) · 거버넌스 이월 청산+ZoneTaxonomy 정합 Done(#102). **다음 = 미정 3택**(059B 스트림 B — 시안 클린 / 솔루션 그룹 / 관제 상세 — 순차 구현 + JIT 시안, design_decisions §13). 2차 백로그 트리(34건·★14) = 세션 로그 #086. 잔여 이월 = **클라 공통화**(CrudFormDialog 슬롯화·마스터-디테일 레이아웃·usePagedList — 세션 로그 #088~#090) · robot_id↔serial 매핑(관제 세션 내) · #102 Sage 이월 3건(세션 로그 #102).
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

**⭐ 다음 시작점(#103) — 미정, 브리핑.** 3방향 전부 게이트 없음: ① **TASK-059B 스트림 B — 배경 파이프라인**(임포트 위저드 시안 `BackgroundImportWizard` 리뷰 클린 — 구현 시 확정 1건: 일괄 지정 '나머지'=미매핑 레이어만) ② **솔루션 그룹**(비교/배포 — 신규 패턴, JIT 시안 판단) ③ **관제 상세 착수**(서버 정지작업 완료 — 남은 선행성 이월은 robot_id↔serial 매핑뿐, 관제 세션 안에서 처리 가능) ④ Layout Integrity 실검사. **이월 지속**: TASK-152(ports 경화)·**TASK-139(결정론 CI — RSK-014 ②, 트리거 도래 중 — 별도 슬롯 권장)**·클라 공통화 묶음(CrudFormDialog 슬롯화·마스터-디테일 레이아웃·usePagedList)·PackRef Approved 서버 검증(TASK-146)·편집기 RBAC 읽기전용 E2E 미커버·**#102 Sage 이월 3건**(ZoneTaxonomy 구 저장 태그 결정 — `load_world_model` 배선 시점 / serve.rs connect_info 실소켓 스모크 / deploy 소급 차단 기록).

**✅ 완료(#102) — 이월 백로그 스위프(A 서버 7건 + D 2건) + Sage 4앵글 리뷰 + 이월 3건 동세션 처리.** Master 선택 = A+D(브리핑 4그룹 중), 이후 "남은 이월도 처리" 지시로 확장. **① 서버 스위프**: 테스트 헬퍼 common 승격(9스위트) · trusted-proxy CIDR(`AUTH_TRUSTED_PROXY_CIDRS`, 우측 비신뢰 홉, IPv4-mapped `to_canonical` 정규화) · sw target 허용목록→**enum 계약화**(`TargetDeviceType` openapi 노출, 클라 generated 유도 = 수기 미러 소멸) · WI 전이 골격 전면 통합(`finalize_approval`) · pose 검증 공유 · **403 전수 스윕**(`authz_sweep.rs` — 소스 스캔 인벤토리 fail-closed + 49변이×4역할 양방향) · E2E teardown(0022 world_packs 캐스케이드 + afterEach 정리, 잔여 0 실측). **② D**: PUT 의미론 명문화(coding_convention §API 계약 — PATCH 미도입 사유 코드 주석, Master 지시) · **ZoneTaxonomy 코드-캐노니컬 정합**(probe-world 구 제약종류축 → 운영용도축 6종 snake_case, 3중 정의 미러 테스트, 글로서리·INT-002 갱신). **③ Sage 4앵글(정확성·보안·계약·테스트) 반영 9건**: 스캐너 fail-closed(HIGH) · IPv4-mapped 정규화 · CIDR 운영 함정 문서화 · ClientIp ConnectInfo 통합 테스트 · teardown 단언 · 택소노미 미러 테스트 · 0022 경로 테스트 · FK 핀 거부 409 계약화(+제약류 에러 PG 원문 차단). **검증**: fmt·clippy -D 워크스페이스 · **실DB 워크스페이스 1805/0** · 클라 build·lint 0err·vitest 89 · **E2E 21/21**.

**✅ 완료(#101) — TASK-153 + TASK-154 + #097 B1~B4: 관제 선행 Forge 스위프.** Master 결정 3건(세션=③ 선행분+시안 프롬프트 병행 / ADR-025=utoipa 편입 / 역할 티어=캐노니컬 미러링 — Plan 표 충돌 3곳 AI 질의로 기각). **① Fleet 계약화(ADR-025)**: `wire.rs` 분리(serve feature 밖 → CI 기본 빌드 드리프트 가드)+`fleet-openapi` bin+`gen:api:fleet`+CI diff 가드+`parseFleetUpdate` 런타임 가드+`/fleet?robot=` 배선(강조+시드 프리필). **② 역할 티어**: 기준정보 13라우터 메서드 인지 미들웨어(변이=Dev/Admin)+solutions 핸들러별(operate=+Manager·promote=Admin). **③ 거버넌스**: users·WI 전이 audit(+ip — XFF 는 IpAddr 파싱 검증)·자기삭제/마지막 관리자 가드(0행 재진단 409)·전이 ETag+If-Match(클라 apply 전환)·maps.created_by/promotion_gates.approved_by 토큰 유래·seed_pose(0021, 폼+컬럼)·promote 게이트 병렬 평가·stop 멱등 no-op. **Sage high 34후보→10검증(C8·P2) 전건 처리**(반영 8·이월 2). 시안 `BackgroundImportWizard` 임포트·리뷰 클린. **검증**: 서버 실DB 80·fleet 64·clippy -D / 클라 build·lint·vitest 89 / E2E 21/21.

**✅ 완료(#100) — TASK-059B 스트림 A: 편집기 오버레이 도구 확장.** Master 결정 2건(슬라이스=스트림 A 선행 / JIT 시안 생략 — 기존 셸 범위 내). **① overlay 스키마 5종**: 클라 타입·파서(끊어진 링크 drop, 미지 키 보존) + 서버 구조검증(`probe_world::entity` 형태 — 노드 position·앵커/장비 pose·링크 from/to **교차참조 422**·방향 3종·음수 speed_limit/cost 거부). **② 명령 일반화**: 컬렉션 제네릭 add/delete/edit/move + reshape-zone + **batch**(`deleteNodeCommand` — 링크 index 를 순차 시뮬레이션으로 기록해 revert 정확 복원). **③ 캔버스**: 레이어 8종(배경/존/링크/노드/앵커/장비/핸들/측정), 링크 선 = 노드 위치 **파생**(노드 드래그 시 즉시 추종, renderKey 무관), 방향 화살표(중점), Draw Point 배치·링크 2클릭 연결(`singleclick`+pending ref)·측정(LineString 2점, 읽기 전용 허용), 미니맵 = OL `OverviewMap`(소스 공유). **④ 뷰**: 선택 일반화({kind,id})·속성 패널 4종 신설·레이어 가시성 토글·단축키 N/L/A/E/M·장비 타입 서버 유래(`GET /equipment-types` 세션 캐시, 목록 밖 값 원문 유지=058C 규칙). **표면화 결함 2건**: 미니맵 캔버스 2개→E2E strict `.first()` · i18n 보간 필수 키(`layers.toggle`) 추가가 `${string}` 템플릿 키를 불통시킴→리터럴 유니언 좁힘(`as const`). **검증**: 서버 fmt·clippy -D·실DB 74 / 클라 build·lint·vitest 79·**E2E 21/21**.

**✅ 완료(#099) — TASK-059A 레이아웃 편집기 tracer + ADR-024 명명 + layouts→maps.** 4커밋(`1de8b56` 리네임 소스 · `eb46137` ADR/브리프 · `29d8825` 서버 overlays · `2b40429`+`736448a` 클라 편집기). **① ADR-024**(#097 백로그 D1 해소): 배경/`Map`/레이아웃 3층 명명, 서버·클라 전면 리네임, 하위호환 별칭 없음. 판별력 실증 — `promotion_gates.layout_integrity_passed`(합성 무결성)와 `WorldPackManifest.layout_id`(공유 크레이트·팩 해시 구성요소)는 **의도적 유지**. **② 서버 overlays**(migration 0020): 1:1 단일 문서 GET/PUT, 행 없음=version 0 빈 오버레이(GET이 행 생성 안 함), draft 전용 SQL 술어 가드, 구조검증 422. **③ 클라 편집기**: OpenLayers 최초 실채택(`Projection{units:'m'}` 네이티브 — ADR-023 전제 실증), 뷰 줌 계단=타일 피라미드 해상도 배열 파생, 내장 Draw/Modify/Snap(오버레이+배경 벽 스냅), Command Pattern 델타 이력(ui_spec §4의 스냅샷 기각 준수), 편집기 라우트 lazy 분리(메인 번들 1654→1383kB). **④ ZoneTaxonomy 캐노니컬 개정**(Master 결정): 제약종류축(Physical/Semantic/…) → **운영용도축**(work/route/restricted/charge/wait/safety) — 시안 리뷰가 축 불일치를 드러냄(원인=AI 브리프가 캐노니컬 미확인). **버그 3건(브라우저 구동이 발견)**: setState 업데이터 안 setState → redo 이중적용(undo는 멱등이라 은폐) → useReducer 원자화 / 그리기 완료 더블클릭의 후행 click 이 새 존 선택 해제 → OL `singleclick` / Undo·Redo 접근성 이름 부재. **검증**: 서버 실DB 72 · 클라 vitest 67 · E2E 19/19.

**🆕 #097 리뷰 백로그(이월 — 전체 흐름 코드리뷰):** **B1 users·승인 워크플로우 audit 기록(HIGH)** · **B2 maps.created_by 토큰 유래로(HIGH, #096 근본원인 — 구 layouts)** · B3 audit_log.ip_address 죽은컬럼 · B4 WI 액션 라우트 If-Match · C1 서버 8종 CRUD 스캐폴드(매크로/제네릭) · C2 클라 MasterFormDialog 래퍼(8뷰 prop 복붙) · C3 CrudTable 제네릭화(9뷰 이중캐스트) · C4 경로 타입/레지스트리(A1 근본) · ~~D1 layouts↔map↔배경 3중명~~ **→ ADR-024 로 해소(#099)** · D2 DTO 접미사 규칙 통일 · D3 EditStep 동명 인터페이스 분리 · D4 소소(chip 헬퍼·인스턴스 i18n 키). **B1·B2는 관제 상세 전 Forge 세션(TASK-154 묶음) 권장.** 상세 = 세션 로그 #097.

**✅ 완료(#097) — 기준정보 전체 흐름 코드리뷰 + 실기능 버그 2건 수정.** Master 지시 = 한 축 아닌 흐름 관통(클라→DTO→서버→DB·역방향·이벤트) 중복·적절성·네이밍 점검. 3스트림 병렬 리뷰 + 상위 직접 검증. **판정 = 흐름 골격 건강**(codegen 드리프트 0·ETag/Paged 균일·SQL 가드·낙관락·폼 미표시 필드 보존 일관). Master 결정(3택→옵션1) = **버그 2건만 수정, 나머지 백로그**. **A1(HIGH)** `JobTemplatesView` 잘못된 `/work-instruction-packs`(→`/work-instructions`) — PackRef 스텝 팩 영구 미노출 수정. **A2(MED 잠복)** WI `update()`가 zone_binding NULL 소실(#096 created_by 동형) — update 미터치로 수정, create만 설정. **회귀 2건**(서버 `crud.rs` zone_binding 보존·클라 E2E PackRef 노출). openapi 재생성(doc 주석→description). 검증 클라 tsc·lint·vitest 67·E2E 16/16 · 서버 fmt·clippy -D·실DB 전체(crud 8 포함) 그린. 코드 커밋 대기.

**✅ 완료(#096) — 기준정보 잔여 2종 Done → 기준정보 9/9 완결.** Master 결정(스코프 4택→옵션1) = **작업양식 풀스택 완결 + 배경 얇은 카탈로그**. **배경(Map)**: 순수 클라 `BackgroundsView`(Pattern A on `/layouts` + world_pack 버전/해시 계보 읽기전용 + 이연 배너) — 임포트·타일 미리보기·MapLibre 편집기는 명시 이연(TASK-138/059, RSK-014). **작업양식(JobTemplate)**: 풀스택 — 서버 migration 0018(mission_skeleton JSONB+version 낙관락)·`job_templates.rs`(구조 검증 422)·mod/app/openapi 등록·마이그레이션 카운트 17→18·crud 테스트 / 클라 `MissionSkeletonEditor`(tracer 스텝 리스트, Primitive/PackRef, 위·아래 이동)·`JobTemplatesView`·`jobTemplateMeta`(원본 필드 보존). **통합 Sage(8앵글) HIGH 1 수정**: 배경 편집이 매 저장 `created_by:null` 전송→외부 생성 배경 소유자 소실(058D 보존 규칙 위반)→`originalCreatedBy` 보존. **검증 전부 그린**: 클라 tsc·lint·vitest 67 / 서버 fmt·clippy -D·실DB(lib 32·crud 7·auth 8·lifecycle 8·list_contract 4·ota 3·world_packs 3) / E2E 15/15(신설 배경·작업양식 2).

**✅ 완료(#095) — TASK-137 작업지시서 클라 포션 Done (서버+클라 통합 Sage Pass).** W1 시안 리치 에디터 재작업 리뷰 클린 → **클라 신규 5종**(`workInstructionMeta`·`ApprovalWorkflowHeader`(BR-SOL-08 확인 다이얼로그)·`InstructionStepEditor`(Draft 리치 스텝, 위·아래 이동 재정렬)·`WorkInstructionDetailPanel`(PackDetail+ETag·편집/읽기·submit/approve/reject/clone/delete)·`WorkInstructionsView`(마스터 목록+생성+상세)) + 라우트(placeholder 분리) + i18n 3언어 + E2E 승인 라이프사이클. **임피던스 정합**: 리스트=useCrudResource / 생성·상세·액션·삭제=apiClient 직접(PackDetail 중첩). **통합 Sage(8앵글) — HIGH 1·MEDIUM 1 수정**: ⓐ **서버 `delete` FK 순서 버그**(팩을 스텝보다 먼저 삭제 → 스텝 있는 팩 삭제 시 FK 위반 422 — #094 스코프 B 결함, cleanup DELETE 상태 미단언으로 놓침. E2E가 표면화) → 스텝 먼저 삭제(같은 tx)+`crud.rs` 204 회귀 가드 ⓑ 생성/clone 자동선택이 사용자 재정렬 시 페이지 밖→편집기 미개방 → `revealNewest`(최신순 스냅). LOW 2 수용(본문 비어있음 미강제·copied setTimeout=React18 no-op). **검증 = 클라 tsc·lint·vitest 67·E2E 13/13 · 서버 fmt·clippy -D·실DB 전체(auth 8·crud 6·lifecycle 8·list_contract 4·ota 3·world_packs 3·e2e 1) 그린.** **이월(§F)**: required_capabilities·승인이력 UI·버전 계보 패널·첨부(스코프 A)·zone_binding.

**✅ 완료(#094) — TASK-155 조직 뷰 Done + TASK-137 작업지시서 서버 Done + 콘텐츠 모델 설계 확정.** ① **TASK-155**(조직 기준정보, 풀스택 Pattern A) — migration 0016+entity+뷰+i18n+E2E, 검증 그린(클라 67·서버 실DB 9/9·E2E 12/12), Sage 결함 0. 커밋 `f8d796d`/`42bf1e2`. ② **TASK-137 서버**(스코프 B — 승인 워크플로우 Draft→Review→Approved+clone·서버 SHA-256 해시·**BR-SOL-08 계보 자동 비활성**·migration 0017 family_id·Draft 전용 편집), 검증 clippy -D클린·실DB lib 32/crud 6/list_contract 4·fmt. 커밋 `915cef9`/`4731022`. **정정**: TASK-155 때 놓친 마이그레이션 카운트 lib 테스트를 카운트 중립화. ③ **작업지시서 콘텐츠 모델 확정**(design_decisions_task_command §F): **리치=작업지시서 / 구조 스텝=작업양식** 책임 분할 → WI Pack=로봇이 읽는 해석형 리치 가이드(Opt 1). **"이행 가능=활용 조건 합성"**(Capability는 한 축) → required_capabilities·매칭·활용 조건 일체 = 관제(MS-006) 이월. W1 시안 재작업 브리프 v2 작성.

**✅ 완료(#093) — 이월 백로그 정리 (클라 5건 + Sage 리뷰 반영, Done).** Master 선택(브리핑 4택)으로 세션 방향 확정, 보류 3건은 **TASK-154**(Solution 서버 백로그 스위프 — 쓰기 역할 티어·seed_pose·admin 가드·target 허용목록·promote 병렬화·**전이 응답 ETag 통일**)로 격상 등재. **구현** = ① `useWorldPacks` 훅(3곳 복제 제거·최신순 통일·키 전환 시 캐시 폐기+truncated 신호) ② 탭 사전 lazy 활성화+실패 시 탭 재진입 재시도(리마운트 재조회 제거 유지) ③ act 명시적 sync 모드('apply'/'reload'/'none')+`putWithMeta`(PUT 2종 응답 직반영, clone 구 화면 재조회 생략) ④ Playwright storageState 로그인 1회화(모듈 기준 절대 경로) ⑤ `FormDialogFrame` 골격 추출(CrudFormDialog 래퍼화·SW 업로드 복제 프레임 제거). **Sage /code-review high**: 8앵글 28후보→검증 CONFIRMED 9·PLAUSIBLE 5·REFUTED 2, 상위 10건 Master 승인 후 전건 반영/등재. 이월 = usePagedList 일반화(다음 소비자 때). **검증 = lint·build·vitest 67·E2E 11/11 그린.** 커밋 `922b950`/`263b2b2` 푸시.

**✅ 완료(#092) — TASK-058E 솔루션 라이프사이클 (Done, Sage Review 반영).** 스코프=C안(Master 승인): **서버** = migration 0015(승격 축 lifecycle·layout_integrity 5번째 체크·배경당 단일 라이브 partial unique) + promote(서버 평가형 게이트+원자 스위칭, Admin 전용, retired 재승격=롤백) + clone + live/retired 불변(배정만 예외) + 재핀(draft·same-layout 검증) + audit_log 최초 배선(history API). **클라** = SolutionsView·SolutionDetailView(J5 탭 4종)·PromotionGateDialog(J6 강제 승인)·VersionLineagePanel(J2)·solution:promote(Admin만)·i18n 3언어. **Sage /code-review high 확정 10건 전건 반영**(핵심: 실행 중 라이브 스위칭 409 · set_profile draft 전용 · 게이트 자가신고 위조 차단 · start Live 자격=lifecycle(실패 promote가 시작 자격 뺏던 결함 해소) · 클라 412 conflict 안무 · SW 핀 사전 밖 보존). **검증 = 서버 실DB 그린·클라 vitest 67·E2E 10/10.** 커밋 `92854e7`/`3260058`. 이월 = 탭 사전 리프트·useWorldPacks·서버 쓰기 역할 티어(Forge) — 세션 로그 #092.

**✅ 완료(#092) — TASK-151 CI 액션 Node 20 deprecation 선제 상향 (Done).** `ci.yml` 단일 파일(`90f7051`): checkout v4→v7(3곳) · cache v4→v6(2곳) · setup-node v4→v7(1곳) — changelog 전수 확인, 우리 워크플로우 해당 breaking change 없음. **setup-protoc = (a) 경고 수용**(업스트림 main조차 node20 실측 → (b) SHA 핀 무효, (c) 수동 설치는 3-OS 분기 부담; deprecation = 차단 아닌 Node 24 강제 실행) + ci.yml 인라인 추적 주석. **수락 기준 충족 = develop CI 5잡 전부 그린**(Rust 3-OS·WASM·Client).

**✅ 완료(#091) — Fable 5 아키텍트 종합 리뷰 (코드 변경 0, 문서만).** Master 지시로 프로젝트 진행과 별개 수행. 병렬 Explore 3전선(core/ports 35 trait · plugins/servers 조립 14 plugin · 클라이언트/계약) + 설계 문서 교차 검증. **평가 기준 = "계획 등재분은 OK"(Master 결정)** → 판정 "계획-코드 정합 중간 단계". 산출: **TASK-152**(ports API 표면 경화 — semver 이행 장치, OQ-DM-002 해소 경로 포함, 트리거=첫 실어댑터/다운스트림 전) · **TASK-153**(Fleet 실시간 채널 계약화 + `/fleet?robot=` 딥링크 배선, 트리거=관제 상세 전) · 문서 정정 4건(domain_model **v1.3** §1 ADR-016 정합 + RobotAdapter→FleetInterfacePort 표기 정리 / ADR-019·다운스트림 가이드 Profile B·D "계획"→"본체 가용, 절차 문서화 잔여" / tech_stack rumqttd·rumqttc·VDA5050 미도입 표기(구현=TASK-142) / milestone_registry MS-002 범위 주기) · **KB #13**(YAGNI 예외 = API 형태 속성). 강점 확인 = Fleet 오케스트레이션 포트 3종 진짜 확장점·FleetInterfacePort 프로토콜 중립·Capability 개방 스키마·계약/리뷰 규율 상위권. 상세 = 세션 로그 #091.

**TASK-058E(솔루션 라이프사이클 뷰) 범위:** 솔루션 목록/상세(구성·로봇배정·정책·실행이력 탭) + Promotion Gate(Layout Integrity 포함) + 복사(clone) + VersionLineagePanel(J2 시안, 배경/WI/SW 버전 계보). ADR-020 핀 통일 상태 모델(Draft→Live⇄스위칭→Retired). 신규 패턴(탭 상세·게이트 체크리스트) → JIT 시안 확인 판단. 이후 솔루션 그룹 → 관제 상세(§13).

**✅ 완료(#090) — TASK-058D 로봇·페이로드 Pattern B (Done).** **Master 결정 2건**: JIT 시안=기존 임포트 선택 → RobotMasterDetail 캔버스가 DesignSync(design-system 타입) 밖임 확인 → **스펙+디자인시스템 토큰으로 진행**. **구현(순수 클라·서버 변경 0)**: 서버 4종(robot_models/instances·payloads/instances) 완비 재사용 → `RobotsView`(모델 factsheet+능력 Chip Autocomplete)→`RobotInstancePanel`(model_id 필터·능력 오버라이드·운영 딥링크) · `PayloadsView`(instance_tracking 게이팅)→`PayloadInstancePanel`(상태 칩·운영 딥링크) + `CrudTable` onRowClick/selectedRowId 확장 + `InstanceRuntimeLink`(§10.5 재사용, 헤더="운영"·런타임 복제 금지) + 라우트 2종 + solution i18n 3언어. **AI 스코프 판단**: robot_instances에 seed_pose 필드 부재 → "초기 위치(시드/미지정)" 영속은 서버 확장 이월, 현재는 등록정보+"운영" 딥링크(§11.3). **검증 = 클라 build/lint/vitest 67·E2E 8/8**(신설 로봇·페이로드 2 + 회귀 단언 2, Docker+캐시 serve 실서버 관통). **Sage /code-review high 9건 확정·전건 반영**: 능력 비문자열 보존(`capabilityList` 신설 — 이름만 고쳐도 구조화 능력이 지워지던 데이터 손상 차단, 058C "강제 변환 제거"와 동형) · `max_usage` int32 검증(장비용 소수 허용 규칙 오용) · 액션 셀 stopPropagation(편집 클릭이 상세 패널을 닫던 문제) · freeSolo 중복 제거 · 추적 off 경고 · `useMasterDetailSelection` 추출 · `CrudTable.title` 옵셔널. **선택 수명 1건은 되돌림** — 최초 수정안이 디바운스된 필터가 직전 선택을 지우는 레이스를 유발(E2E가 잡음), 원 finding이 과대평가였다고 판단.

**✅ 완료(#089) — TASK-058C 장비 동적 폼 + SW 패키지 뷰 (Done, Sage Review 반영).** **Master 결정 4건**: 스코프=단순 CRUD(2-tier 이월) · 동적 폼 스키마=**서버 제공**(`GET /equipment-types`) · JIT 시안=프롬프트→Master 제작 · AGENTS.md 그대로 커밋. **시안 J3/J4 리뷰 클린**(콘텐츠 확정 3건 서버 스키마 반영 — 반송 방향 3종·전압/속도 필수). **구현**: `schemaSpec`+`SchemaFields`(JSON Schema 동적 폼 공용 — `x-unit` 어도먼트·`x-field-order`) + EquipmentsView 동적 폼(no-schema JSON 폴백) + SwPackagesView/업로드 다이얼로그(multipart+Ed25519 검증 표시·해시+검증 칩) + **공통 훅 3종 추출**(useCrudGridModels·useDebouncedCallback·patchFilter — 058B 백로그 이행) + **E2E 3종 신설**(장비 동적 폼 / SW 업로드 성공[E2E 픽스처 키 실서명]·실패 배너) + `e2e/helpers.ts`. **Sage /code-review high 10건 확정·8건 반영**: 스키마 도착 레이스(로드 게이트) · 미등록 타입 강제 변환 제거(데이터 손상 차단) · 업로드 에러 422 구분 · 타입 전환 JSON 재시드 · 파일 재선택 · enum 원문 보존 · 256MiB 마진 · no-op 필터 가드. **검증 = 서버 실DB 58·클라 59·E2E 6/6 그린.** 이월 = 세션 로그 #089 리뷰 백로그(서버 target 허용목록=Forge 등).

**✅ 완료(#088) — TASK-058B 사용자 관리 뷰 + 실서버 E2E (Done, Sage Review 반영).** **Master 결정 3건**: IA-Q1 = `users:manage` 신설(A안) · JIT 시안 생략(Pattern A 재사용) · 논리삭제 기본 Active 필터. **Master 지시 2건**: 부트스트랩 기본 admin/admin(env 미설정 시) + 예약 사용자명(admin·역할명 4종, 대소문자 무시) 생성/개명 422. **구현**: UsersView(역할/상태 필터·비번 로테이션·412 안무·자기삭제/삭제행 아이콘 비활성) + `useCrudEditDialog` 추출(Equipments 리팩터 포함) + **Playwright 실서버 E2E 하네스 신설**(`client/e2e/`, 3 시나리오) + `useCrudResource` initialQuery/함수형 setFilters + CrudTable editableRow/deletableRow(컨텍스트 액션 셀). **E2E가 발견한 실버그**: `sidebarOpen:true` 초기값 → 열린(안 보이는) temporary Drawer Modal이 #root aria-hidden → 앱 전체 접근성 트리 소실 — uiSlice 초기값 + SideNav `open && !isDesktop` 근본 수정. **Sage /code-review high(8앵글) 10건 확정·전건 반영**: 시더를 "활성 Administrator 부재 시만"으로 게이트(개명→재시작 admin/admin 재시드 백도어 차단 + 마지막 admin 삭제 복구 부수효과) · keep-own-name 정확 일치('admin'→'ADMIN' 차단) · 반변수 env 폴백 경고 · 필터 stale 클로저(함수형 setFilters+필터 단일소스) · 삭제행 편집 데드엔드 · 비번 min 바이트 단위(서버 정합) · 컬럼 참조 안정화(컨텍스트 셀) · 예약검사 404 계약 정렬 · 경고 스팸/기동 bcrypt 제거 · SideNav 근본 수정. **검증 = 서버 실DB 56 tests·fmt/clippy 클린·클라 build/lint/vitest 52·E2E 3/3 그린.** 이월 = 세션 로그 #088 리뷰 백로그.

**✅ 완료(#087 종반) — TASK-058A Sage 리뷰 + 반영 → Done.** /code-review high(파인더 8앵글 41후보 → 검증 CONFIRMED 17·PLAUSIBLE 6·REFUTED 4). Top10 전부 + 다듬기 반영: **원자 If-Match**(선검사→UPDATE/DELETE WHERE 술어, TOCTOU 소멸) · **version 유래 ETag**(layouts/solutions) · **타입형 필터 ExactKind**(대문자 UUID 무음 0건→네이티브 바인드, 오값=400) · OFFSET checked_mul→400 · **설정 메뉴 SideNav 복원** · 삭제 If-Match+412 UX · 페이지 클램프 · getForEdit 에러 토스트 · **화이트리스트 스윕 테스트**(10 엔드포인트 전 칼럼) · **openapi.json 드리프트 테스트 + CI gen:api 가드** · crud.rs 플레이크 픽스 · DataGrid 참조 안정화·디바운스 클린업·footerCaption 배선 등. 리뷰 백로그(의도적 이월) = 테스트 헬퍼 common 승격·라우트-navConfig 단일화·useCrudEditDialog(058B)·RFC 7232 목록. 검증 = 실DB 47·클라 51 tests 그린. 커밋 분리 원칙 준수(소스/문서 분리 — 직전 혼입은 리뷰 지적으로 기록).

**✅ 완료(#087 후반) — TASK-058A 구현 (커밋 예정, Review 대기).** **Master 결정 2건**: G1 계약 = **스키마 우선**(utoipa ToSchema → `servers/solution/openapi.json` → `npm run gen:api` → `client/src/api/generated.ts`; coding_convention "API 계약" 절 신설) · 기준정보 라우트 = **`/master/*` 확정**(IA-Q4 해소). **서버**: `page.rs`(Paged 봉투·ListSpec 화이트리스트·QueryBuilder — 미허용 sort/filter=400) + ETag/If-Match 낙관 잠금(`PreconditionFailed` 412) → 11종 list 전환 + 8종 ETag, `list_contract.rs` 통합 테스트 2종, **실DB 47 tests 그린**(Docker postgres). **클라**: `useCrudResource` + `CrudFormDialog`(rhf+zod, 시안 정합)+`ConfirmDeleteDialog`+스토리 6종 + CrudTable 컨트롤드 서버 정렬/페이징 + SideNav 3섹션 트리 + 전 IA 노드 라우트(Placeholder) + `solution` i18n ns(한/영/중) + **장비 레퍼런스 뷰**(트레이서 불릿). build/lint/vitest 50 그린. deps 추가: utoipa(서버) · react-hook-form/zod/@hookform/resolvers/openapi-typescript(클라).

**✅ 완료(#087) — TASK-141 캐노니컬 반영.** design_decisions §1~13 + ADR-020/021/022 → ① **ia_map v1.0 신설**(3섹션 IA 사이트맵·SideNav 트리·노드별 RBAC·화면↔데이터소스·패턴 매핑, 구 #078 Draft 대체) ② **ui_spec v2.0**(AppBar 탭 폐지+SideNav 3섹션 §2 · 기준정보 패턴 카탈로그 §3.1.1 · 솔루션 라이프사이클 핀 통일 §3.1.2 · 배포 하이브리드 §3.1.3 · 비교 이동 §3.1.5 · 관제 라이브 셀렉터+통합 타임라인 §3.2 · 규칙 뷰 신설 §3.5 · 편집기=배경 핀+오버레이 §4) ③ **domain_model v1.2**(Map(배경) 애그리거트가 구 Layout 대체 · Solution=핀 합성 소유자+승격 축+불변식 · Organization/JobTemplate/MissionGroup 신설 · OrderPattern 소유 HostSim→Solution 이관 · Task StepKind · RunBundle=핀 매니페스트) ④ adr_registry 020/021/022 "반영 완료" 표기 ⑤ 데이터모델 상세 이월(OQ-DM-008/009) + task_registry 141 Done/058A 비고 갱신. 코드 변경 0(문서만). 라우트 경로(`/master/*` 등)는 잠정 — 058A에서 확정.

**✅ 완료(#086) — 1차 뎁스 시안 완성 + 게이트 해제.** #085 이월 해소(수정 5건 확인·§11 확정 3건·Claude Design 18파일 정리) + 미제작 6종(규칙/분석/솔루션 관리/비교/승격/배포) 프롬프트→제작→**전수 리뷰 클린** + §12 확정(벤치마크=비교 소속·배포=하이브리드·조직=중립 라벨) + 다듬기 4건 재검증 + **구현 전략 §13**(순차 구현 로그인→기준정보→솔루션→관제 + JIT 시안 — 2차 시안 34건 전량 선행 안 함, 신규 패턴만 착수 직전). 2차 백로그 트리 = 세션 로그 #086. 코드 변경 0.

**✅ 완료(#084) A — CI 정식 수정 2건.** **TASK-147** Done(`ci.yml`에 chromium 설치, storybook vitest=실제 Chromium) + **TASK-148** Done(`safety_thread::brake_binding_engages_on_estop` heartbeat 폴링으로 결정론화). develop CI 전 잡 그린 검증.

**✅ 완료(#084) B — 대량 디자인 이터레이션(문서만).** AppShell 메뉴 완결성 점검 → 근본 논의 다수. **결정 누적 = `design_decisions §7~10`.** (1) **ADR-020 본문 개정**: 축4·5 "참조/스냅샷 분리"→**"핀 통일"**(Draft·Live 배경 버전 핀, 게이트=검증+전환·빌드없음, 명시 "배경 업데이트", Run Bundle에 상시규칙 핀). 구현 전이라 Amendment 아닌 직접 개정. (2) **SideNav 확정**: 운영=관제·**규칙**·분석 / 기준정보 9종=**조직**·사용자·배경·로봇·장비·페이로드·작업지시서·작업템플릿·SW. (3) **규칙**(OrderPattern)=솔루션 소유·운영 배치(셀렉터 필수), §1 근거 "3서버→3접근모드". (4) **조직**=그룹/식별 라벨(격리 아님, 테넌시 파킹). (5) **기준정보 UI 패턴 카탈로그**(§10, 2 아키타입 A/B)→TASK-058A 입력. 배경 라벨=역할 기반(맵/CAD·도면·BIM 소스 중립). 기준정보 9종 시안 프롬프트 작성. KB #12 승격. **다음 = 기준정보 시안 세부 콘텐츠 다듬기 + 운영 그룹 논의 계속. TASK-141 게이트 유지.**

**#080 완료: 시안(Claude Design) 검토 → 도메인 모델 결정 ADR-020 (코딩 없음).** TASK-058A 착수 전 Master가 만든 시안(프로젝트 "프로브")을 DesignSync로 임포트·검토 → **맵/레이아웃 누락** 발견 계기로 솔루션↔레이아웃 도메인 재정련. 결정(ADR-020, Accepted): 하이브리드 레이아웃(배경 마스터 공유참조 + 오버레이 솔루션 소유) · 재사용=복사 · 현장당 단일 라이브 + 게이트=전환 관문 · Draft=참조/Live=불변 Run Bundle(무음 전파 소멸 + Replay 아티팩트) · 배경 버전 불변+해시 핀 · 게이트 Layout Integrity 일반화. 현행 ui_spec(솔루션 전용 레이아웃)과 상충 → **TASK-141**(스펙/IA/시안 반영) 신설.

**#079 완료: Fable 5 프로젝트 전반 리뷰 (코딩 없음)** — 논평 요약은 세션 로그 #079. 조치: **RSK-014**(depth-first 순서 리스크, 트리거 3종) 신설 + 트립와이어 Task 등재: **TASK-138**(맵 스파이크 — TASK-059 필수 선행) / **TASK-139**(결정론 회귀 CI — MS-006 착수 전 조기 권장) / **TASK-140**(clippy unwrap 게이트 — 실드라이버 필수 선행). 해당 트리거 Task 착수 판단 시 자동 점검 대상.

**#078 완료: TASK-058 분해(A~E) + registry/milestone/state 반영. 코딩 없음(분해 반영만).**

**부트스트랩 메모:** serve 기동 시 `BOOTSTRAP_ADMIN_USERNAME`/`BOOTSTRAP_ADMIN_PASSWORD` env로 첫 admin 시드(소스에 시크릿 무저장). dev 데이터티어 = `deploy/` compose(postgres). 서버 env: `DATABASE_URL`·`OTA_PUBLIC_KEY`·`JWT_SECRET`(≥32B)·`PROTOC`.

**(#076) MS-007 Slice 0 + Foundation Sprint(P1~P4) + i18n + Claude Design 연동 완료 (develop 8커밋 그린).**

**#074 완료 요약(`.cowork` 다이어트):** project_state 119KB→22KB / my_state 89KB→5KB / task_registry MS-005 거대셀 요약 / `state_archive.md`(Log) 신설로 과거 서사 바이트 이관(사실 손실 0) / Context Loading Guide에 역방향 인덱스+archive 등록 / ADR-013 "(최종)" 구 트리→ADR-016 포인터(Rule 1). ADR-004/006/015는 #061/#062에서 이미 정리됨(무변경).

**후속 이월(저심각):** TASK-134 고급 traffic(priority/예약/head-on 데드락), TASK-104 실드라이버(FINETECH/In2Power)·Releasing 타임아웃·opportunity charging, e2e 테스트 헬퍼 `tests/support.rs` 추출(2번째 통합 테스트 생길 때).

- ✅ **완료(#073): TASK-051 Fleet Server E2E** — `servers/fleet/tests/e2e.rs` 신규(통합 테스트, 추가 의존성 0). **async(FleetRuntime+SimAdapter, 실 물리) 5종**: 미션 완주+ZoneEntryGranted / 충전 사이클(20%→≥90%·ChargingStarted+Completed·charger Available 복귀) / 미션+충전 동시 / zone 경합 2/2 완주(데드락 없음) / 미션 취소→Cancelled. **sync(FleetServer+ScriptedPort, 결정 드라이버) 5종**: 미션 라이프사이클 / 취소→CancelTask interrupt+Cancelled / 저SoC reserve+nav-to-dock dispatch / healthy 미충전 / zone 경합 r2 Pause+ZoneEntryGranted. **설계 사실**: sync tick은 advance 미호출+세션 mut 미노출 → sim 물리 미구동(실 어댑터 I/O-driven·advance no-op), 상태 주입 방식이 sync E2E 정석. **Sage 리뷰(/code-review high, 4 finder)**: CONFIRMED 2 수정(불필요 `#[allow(dead_code)]` 제거·sync 경합 단언 r1=0/r2=1 강화), REFUTED(충전 타이밍 오산·cancel 동기 전이·spec 실사용·헬퍼 doc-comment 비대상), 이월(실시간 sleep=기존 runtime.rs 관례·헬퍼 중복). 62 tests(52 lib + 10 e2e), clippy 0, fmt clean. **→ MS-005 MVP 종결.**

---

## AI 핸드오프 메모
> 다음 세션이 바로 이어받는 데 필요한 핵심만 2~5줄로 남긴다.

- **세션 #099 (2026-07-18, TASK-059A 편집기 tracer + ADR-024 명명 + layouts→maps)**: 브리핑 3택 중 **TASK-059**(게이트 해제 직후) 착수. Master 결정 3건 = tracer 요소 **Zone 폴리곤** · D1 명명 **결정+리네임 즉시 실행** · JIT 시안 **신규 프롬프트→Master 제작**. **ADR-024** 3층 명명(배경/`Map`/레이아웃) — 캐노니컬은 이미 `Map` 이었고 **코드만 `layouts` 로 남은 드리프트**였음. 리네임이 명명 규칙의 판별력을 실증(합성 의미의 `layout_integrity`·공유 크레이트 `WorldPackManifest.layout_id` 는 유지). **시안 리뷰가 콘텐츠 결함 발견**: 브리프가 캐노니컬 `ZoneTaxonomy` 미확인 → 시안이 용도축 6종을 그림 → Master 결정으로 **캐노니컬을 용도축으로 개정**(운영자가 실제로 고르는 축). **서버 overlays** 단일 문서 계약 + draft 가드. **클라 편집기 = OL 최초 실채택**. **환경 메모**: E2E 에서 폴리곤 그리기는 클릭 간격 필요(연속 클릭=더블클릭 병합) + 도구 전환은 힌트 문구로 대기(첫 클릭이 Draw 부착 전에 떨어짐) + `cargo test` 전 백그라운드 `serve.exe` 종료 필요(파일 잠금). 상세 = 세션 로그 #099.
- **세션 #098 (2026-07-18, TASK-138 맵 엔진 스파이크 → ADR-023 OpenLayers)**: MapLibre 채택이 개념설계(OL 선정, SDD §7.6.2)를 **ADR 없이 뒤집은 반전**(2026-03-31, Claude 품질저하 구간·git 2026-05 중단과 정합)임을 발견. 비교형 스파이크(격리 dev 하네스, 정합+성능 2모드, Playwright 실측): OL 비지리 m CRS·z0~z9 피라미드·편집(Modify/Draw/Snap) 내장 우세 / 성능은 실규모(40k노드·30k링크·300로봇) AOI에서 OL 컬링 47·Canvas2D 40·MapLibre 61(둘다 usable), render-all(비현실)만 OL 저조 → 실 아키텍처=래스터타일(동등, ui_spec §5.2). **결정=OL 단일 엔진**(편집기+모니터링; 분리는 유지보수 이중화로 기각). **정정**: 대형(수만 노드) 사례는 OL 이 아닌 다른 엔진(느렸음), prior-art=패턴 실증만. **컴플라이언스**: 커밋/기록 문서 고객사명·국가·산업 특정 금지→익명화. **결정범위**: 실외 GPS면 MapLibre 유리(재평가 트리거, MapRenderer 추상화 보존). 산출=ADR-023·tech_stack 정정·registry·maplibre-gl 제거·스파이크 폐기(tsc·lint·build 0). 상세=세션 로그 #098.
- **세션 #097 (2026-07-18, 기준정보 전체 흐름 코드리뷰 + 버그 2건 수정)**: 3스트림 병렬 리뷰(클라/서버-DB/계층관통). **수정** = A1(`JobTemplatesView`가 없는 `/work-instruction-packs` 호출 → `/work-instructions`, PackRef 팩 영구 미노출) · A2(WI `update()`가 `zone_binding = $4` 무조건 바인딩 + 클라 body 누락 → NULL 소실; **#096 layouts.created_by 동형**; update 미터치·create만 설정으로 수정). **회귀** = 서버 `crud.rs::work_instruction_pack_update_preserves_zone_binding`(실DB) + 클라 E2E job-templates PackRef 노출. **환경 메모**: A2 doc 주석이 utoipa description으로 openapi 드리프트 유발 → `cargo run --bin openapi`+`npm run gen:api` 재생성 필수. E2E는 serve(:8080, env DATABASE_URL·JWT_SECRET·OTA fixture·BOOTSTRAP admin/admin) 선기동 후 playwright(vite 자동). **백로그 이월(11건)**: B1 audit 비대칭·B2 created_by 토큰유래·C1~C4 중복(서버 CRUD 스캐폴드·MasterFormDialog·CrudTable 제네릭·경로 타입)·D1~D4 네이밍 — 세션 로그 #097. **다음(#098)=미정 3택(변동 없음)**.
- **세션 #096 (2026-07-18, 기준정보 잔여 2종 Done → 9/9 완결)**: **배경**=순수 클라 얇은 카탈로그(`BackgroundsView`, `/layouts`+world_pack 계보, 임포트·미리보기·편집기 이연=TASK-138/059). **작업양식**=풀스택 Pattern A(migration 0018 mission_skeleton JSONB+version, `job_templates.rs` 구조검증, `MissionSkeletonEditor` tracer 스텝 리스트 Primitive/PackRef). **환경 메모**: openapi 재생성=`cargo run -p probe-solution-server --bin openapi > openapi.json`+`npm run gen:api`, 마이그레이션 추가 시 **lib `MIGRATION_COUNT` 수동 bump 필수**(#094 교훈 반복). 통합 Sage: 배경 created_by 소실 수정. **다음(#097)=미정 3택**(솔루션 그룹/관제(Forge 선행)/TASK-138). 상세 = 세션 로그 #096.
- **세션 #095 (2026-07-18, TASK-137 작업지시서 클라 Done)**: 마스터-디테일+승인 워크플로우+리치 스텝 신규 5종 + i18n 3언어 + E2E 라이프사이클. **통합 Sage가 #094 서버 결함 표면화·수정**: `delete`가 팩을 스텝보다 먼저 지워 FK 위반(스텝 있는 팩 삭제 불가) → 스텝 먼저 삭제+crud.rs 204 가드. 생성/clone 최신순 스냅(재정렬 시 편집기 미개방 해소). **환경 메모**: E2E=Docker postgres→serve(env DATABASE_URL·JWT_SECRET·OTA fixture)→playwright, 13/13. **다음(#096)=미정**(기준정보 잔여/TASK-138/솔루션 그룹/관제 4택). 상세 = 세션 로그 #095.
- **세션 #094 (2026-07-17, 기준정보 잔여 스위프 → 작업지시서)**: **TASK-155 조직 뷰 Done**(풀스택 Pattern A, Sage 결함 0) + **TASK-137 작업지시서 서버 Done**(스코프 B — 승인 워크플로우·SHA-256 해시·BR-SOL-08 계보·family_id migration 0017). **작업지시서 콘텐츠 모델 확정**(design_decisions_task_command §F): 리치=작업지시서/구조 스텝=작업양식, "이행 가능=활용 조건 합성"(Capability 한 축), 활용 조건 일체=관제 이월. **다음(#095) = TASK-137 클라** — W1 시안 리치 에디터 **재작업 선행**(브리프 v2), 이후 WorkInstructionsView. 커밋 4개(f8d796d·42bf1e2·915cef9·4731022) 로컬. 상세 = 세션 로그 #094.
- **세션 #093 (2026-07-17, 이월 백로그 정리)**: 클라 5건(훅·사전·act·E2E·프레임) + Sage high 10건 반영, **TASK-154 신설**(서버 이월 6항목). E2E는 이제 storageState 로그인 1회. 상세 = 세션 로그 #093.
- **세션 #091 (2026-07-16, Fable 5 아키텍트 리뷰)**: 코드 변경 0. **TASK-152/153 등재**(task_registry "#091 트리거 게이트" 섹션 — 152=ports API 표면 경화(첫 실어댑터 전), 153=Fleet 실시간 계약화(관제 상세 전)) + 문서 정정 4건(domain_model v1.3·ADR-019 B/D·tech_stack MQTT·MS-002) + KB #13. **다음(#092) = TASK-151 → 058E**(변동 없음). 참고: TASK-138·139 트리거 도래 중 — 058E 전후 착수 판단. 코드 실사 참고 사실(SimRobot=점질량 Fidelity Low·robot factory 다수 arm stub·클라 뷰당 ~350줄 복제 — 전부 계획/백로그 커버)은 세션 로그 #091 리뷰 요약 참조.
- **세션 #090 (2026-07-15, TASK-058D Done)**: 로봇·페이로드 Pattern B 마스터-디테일 신설 — **서버 완비(4종)라 순수 클라 작업**. RobotsView→RobotInstancePanel(model_id 필터·`key={model.id}` 재마운트로 초기 필터 고정) · PayloadsView→PayloadInstancePanel(payload_id 필터·instance_tracking=true만 개체 tier). CrudTable에 onRowClick/selectedRowId 추가. InstanceRuntimeLink(§10.5, "/fleet?robot=|payload=serial"). **다음(#091) = 058E**(솔루션 라이프사이클). **E2E 기동법**: Docker Desktop→`docker compose -f deploy/docker-compose.yml up -d postgres`→캐시 `target/debug/serve`(env: DATABASE_URL·JWT_SECRET·OTA_PUBLIC_KEY 픽스처키·BOOTSTRAP admin/admin)→`npx playwright test`. E2E 판정 = 다이얼로그 닫힘+행 등장(연속 생성 시 토스트 스택 strict 위반 회피). **Sage 리뷰 9건 전건 반영 완료** — 폼이 못 보는 값(비문자열 능력·런타임 필드)은 저장 시 원본 보존이 이 프레임의 규칙(`capabilityList.mergeCapabilities`). **이월(중요)**: robot_instances.seed_pose 서버 필드(Forge) · 인스턴스 override 동적 폼(058C schemaSpec 재사용) · 마스터-디테일 **레이아웃** 공통화(3번째 Pattern B 뷰에서 — 선택 로직은 `useMasterDetailSelection`으로 이미 공통화).
- **세션 #089 (2026-07-15, TASK-058C Done)**: 장비 동적 폼(서버 스키마 SSOT — `GET /equipment-types`, 클라 목록은 폴백 강등) + SW 업로드(`apiClient.postForm`). E2E 실행법 동일(`npm run e2e`) — **SW 성공 경로는 서버를 픽스처 OTA 키로 기동해야 돔**(playwright.config 헤더, 아니면 자동 skip). **다음(#090) = 058D** — Pattern B 마스터-디테일 JIT 시안 확인부터. 리뷰 이월: CrudFormDialog 프레임 재사용 슬롯화 · 서버 target_device_type 허용목록(Forge) · schema minimum 매핑 — 세션 로그 #089. 종반 신규 등재 = **TASK-149**(서명 발급 CLI+키 관리, MS-008 선행 갭) · **TASK-150**(배포 개방성 — 설치 매니페스트+신뢰 모델, Master 방향=타사 SW 수용).
- **세션 #088 (2026-07-15, TASK-058B Done)**: 사용자 뷰 + `users:manage` + useCrudEditDialog + **Playwright 실서버 E2E**(`client/e2e/`, `npm run e2e` — Docker postgres + `cargo run --bin serve` 선기동, config 헤더 참조) + 부트스트랩 admin/admin(활성 admin 부재 시만 시드) + 예약 사용자명. Sage 10건 전건 반영. **다음(#089) = 058C** — 착수 시 useCrudGridModels/useDebouncedCallback 추출 + JIT 시안(동적 폼·업로드 신규 패턴) Master 확인. 리뷰 이월: E2E storageState 로그인 1회화 · 서버 자기삭제/마지막 admin 가드(Forge) · 예약명/비번정책 계약화(openapi 주석) — 세션 로그 #088.
- **세션 #087 (2026-07-14, TASK-141 Done + JIT 시안 + TASK-058A 구현)**: ① TASK-141 — 캐노니컬 3종(ia_map v1.0 / ui_spec v2.0 / domain_model v1.2) + ADR 표기 (`8cdf279`) ② JIT 시안 2장(CrudFormFrame·VersionLineagePanel) 프롬프트→제작→리뷰 클린(다듬기 1건: "능력"→"기능") ③ **TASK-058A 구현 완료(Review)** — 스키마 우선 계약 + G1 페이지네이션(11종) + 낙관 잠금 + 클라 프레임(useCrudResource/CrudFormDialog/CrudTable) + 3섹션 셸 + 장비 레퍼런스 뷰. 실DB 47 tests·클라 vitest 50 그린. **다음(#088) = 058A Sage 리뷰 → 058B**(브라우저 E2E 포함). 잔여 극경미: 시안 "능력"→"기능" 라벨(구현은 "기능" 사용).
- **세션 #086 (2026-07-14, 1차 뎁스 완성 + TASK-141 게이트 해제)**: 로그인 이후 1차 뎁스 16페이지 시안 완성·리뷰 클린. 확정 = design_decisions **§11**(배경 미리보기=배경만·딥링크 헤더 "운영"·초기 위치) / **§12**(벤치마크 비교=솔루션>비교·**배포=하이브리드**·**조직=용도 중립 라벨**) / **§13**(구현 전략 = 순차 구현+JIT 시안). **#087 첫 작업 = TASK-141**(§1~13 → ia_map 신설+ui_spec+domain_model, ADR-020 개정본·021·022 정합). 2차 뎁스 백로그 트리(34건·★14) = 세션 로그 #086. Claude Design "프로브"는 현행 세트 16파일로 정리됨.
- **세션 #083 (2026-07-08, 작업 명령 도메인 설계)**: 관제 메뉴 검토 → 작업 명령 도메인 전체 설계. **VDA5050 3.0=L0 경계, 우리 도메인 L1~L4.** 기존 `Order`/`Mission`/`Task` 3-tier 채택(새 타입 없음), 신규는 `JobTemplate`+`MissionGroup`/`CompositeRobot`. 고정작업(primitive)/지시작업(pack-ref). **폭발반경 스캔 = 재작업 거의 없음**(캐노니컬 domain_model이 ResourceLease(Elevator)·WorkInstructionPack·EnergySchedule 등 ~80% 보유). 산출: `task_command_use_cases/blast_radius/design_decisions/domain_model`(4종) + **ADR-021/022 + ADR-002 Amendment** + 도메인사전 8종 + 정합 백로그 **TASK-142~146**(AB-4→137 흡수). 도메인 초안은 큰 줄기만 확정(속성=구현 때). 캐노니컬 편입은 TASK-141 게이트. 코드 변경 0.
- **세션 #082 (2026-07-08, 정합성/검증/CI 보완)**: MS-007 registry/detail 상태를 In Progress로 정렬하고 TASK-057 Done(#076)을 반영. `verification_evidence.md`에 최근 Green 검증(`cargo test`, fmt/clippy, client build/lint/Vitest, Storybook build)을 EV-001~006으로 승격. CI client job에 `npx vitest run` 추가. 코드 기능 변경 없음.
- **세션 #080 (2026-07-03, ADR-020 결정)**: 시안(Claude Design "프로브") 검토 → 맵/레이아웃 누락 발견 → 솔루션↔레이아웃 도메인 재정련. **ADR-020 Accepted**: 하이브리드 레이아웃 · 재사용=복사 · 현장당 단일라이브+게이트=전환 · Draft참조/Live=불변 Run Bundle · 배경 불변+해시핀 · 게이트 Layout Integrity. **TASK-141**(스펙/IA/시안 반영) 신설. 다음 = TASK-141 → TASK-058A. 코딩 없음.
- **세션 #073 (2026-06-30, TASK-051 Done → MS-005 종결)**: `servers/fleet/tests/e2e.rs` E2E 10종(async 5 + sync 5) 양 런타임 검증(충전 사이클·미션·zone 경합·취소). Sage 리뷰(/code-review high) Pass — CONFIRMED 2 수정. 62 tests, clippy 0, fmt clean. → **MS-005 MVP 9/9 종결.**
- **세션 #072 (2026-06-30, TASK-104 Part D Done)**: FleetCore 전용 에너지 정책 — charger 레지스트리 + ChargeAssignment 상태머신(reserve→dock→charge→SoC목표→release→복귀) + sim charge 거동 + 커널 ChargingStarted/Completed. Essence Human 승인. → TASK-104 종결(8/9).
- **세션 #071 (2026-06-29, 빌드 안정화 + TASK-049/050/104 A~C)**: SAC off 확정 + 클린 풀빌드 그린. TASK-049(Fleet 코어+async 런타임+WS/gRPC) Done, TASK-050(Redis Stream) Done, TASK-104 Part A/B/C(RSK-010·012 Closed).
- **그 이전(#033~#068) 핸드오프·재개지점 상세는 [state_archive.md](state_archive.md).**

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
| RSK-014 | **Depth-first 진행 순서 리스크 (트리거 3종)** — ~~① TASK-059 전 맵 스파이크(TASK-138)~~ **① 해소(#098, TASK-138 Done→ADR-023 OpenLayers)** ② 플러그인 누적 전 결정론 회귀 CI(TASK-139) ③ 실드라이버 전 clippy unwrap 게이트(TASK-140) 미이행 시 등급 상승 | Mitigating (①/3 해소) | `risk_register.md` / #079 Fable 5 리뷰 / TASK-139~140 |
| ~~RSK-009~~ | ~~Thermal safety grade 가 BMS flag 에만 의존~~ | **Closed (2026-04-23 #048)** | ADR-005 Amendment #3 + TASK-125 Done |

- `대응 상태`: `Open` / `Mitigating` / `Closed`

---

## 최근 승인된 결정

> ADR 전체 목록·상태·번복(hard-reset/supersede) 이력은 **[adr_registry.md](../03_design_artifacts/adr_registry.md)** 단일 소스에서 관리한다. 현재 등록: **ADR-001~024** (ADR-013 = Superseded by ADR-016). **최근: ADR-024(#099) 배경/`Map`/레이아웃 3층 명명 — `layouts` 식별자 폐기, #097 백로그 D1 해소, 서버·클라 리네임 동반(별칭 없음).** 직전: **ADR-023(#098) 맵 렌더링 엔진 = OpenLayers 단일(MapLibre 대체) — 개념설계 OL 선정을 ADR 없이 뒤집은 2026-03-31 반전 정정, TASK-138 스파이크 실측 근거, 결정범위=실내 비지리 CAD.** 이 표는 stale 중복이라 제거(#074) — 상세는 registry → `adrs/ADR-*.md`. **최근: ADR-021·ADR-022 + ADR-002 Amendment(#083, 작업 명령 도메인) — ADR-021(Order/Mission/Task 3-tier + L0~L4 + VDA5050 3.0 경계 + StepKind 고정/지시 + 신규 JobTemplate·MissionGroup) · ADR-022(크로스맵 미션, "CAD당 단일 라이브"→"관제 연결" 정정) · ADR-002 Amendment(능력 원천=factsheet + Capacity 정량 층). 캐노니컬 domain_model/ui_spec/ia_map 편입은 TASK-141. 직전 ADR-020(#080) Layout/Solution/Bundle.**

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
- `한 줄 상태`, `현재 작업 스트림`, `다음 시작점`, `AI 핸드오프 메모`는 보통 3~5줄 이내로 유지한다.
- 같은 사실을 여러 섹션에 반복하지 말고, 요약 1회 + 관련 ID/문서 경로로 연결한다.
- 세션 로그의 raw 메모, 미확정 가설, 1회성 디버깅 흔적은 그대로 복사하지 않는다.
- 어떤 섹션이 길어지면 먼저 요약으로 압축하고, 자세한 맥락은 목록 문서 / 상세 문서 / session log / 다른 기준 본문에서 참조하게 한다.
- `최근 변경 파일 / 산출물`, `Human 확인 필요 사항`, `주요 리스크`는 항목이 없더라도 `없음` 상태를 명시한다.
