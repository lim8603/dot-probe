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
| 활성 Task | **#107 TASK-059B 스트림 B(배경 파이프라인) tracer Done.** ADR-028 신설(서버 전량 파싱·렌더 / 파일시스템 자산 / `MapVersion` 실체화, **OQ-UI-001 Closed**) + migration 0023 `map_versions` + DXF 파싱·희소 타일 피라미드(dxf·tiny-skia) + 임포트 위저드 4단계 + **extent 서버 유래 전환** + 편집기 실배경 타일. **실행이 적발한 결함 2건 수정**(콘텐츠 해시 전역 유일 → 계보 스코프 · **clone 오버레이 미복사** = ADR-020 축2 위반, A3 이후 복사본 영구 승격불가였음). 검증 전부 그린(E2E 23/23). **다음(#108) = 미정 2택**(솔루션 그룹 / 관제 상세) + 스트림 B 심화. 〔이전〕 **#106 이월 백로그 A1~A4 청산 + Docker 방침 교정 + 프레임 정합 ADR 신설 Done.** ① **A1 fusion 랭킹 하이브리드**(에러 스트릭 소스 랭킹 강등+timeout 전 폴백 유지 — 동결 Tracking이 live Degraded 영구 격파 해소, `lost_timeout_cycles=0`에서도 안전) ② **A2 plugins 인벤토리 fail-closed 트립와이어**(디스크 14크레이트 vs EXPECTED, 새 크레이트=B2 강제) ③ **A3 Layout Integrity 오버레이 재검증**(promote 게이트=핀 pack AND 오버레이 존재+구조 재검증) ④ **A4 기록 문구 정리**(추적 기록 33건→0, imported_context 보존) ⑤ **ADR-027+TASK-156 프레임 정합 신설**(로봇→CAD SE(2) 강체변환). **다음(#107) = 미정 3택 유지**(059B 스트림 B / 솔루션 그룹 / 관제 상세). |
| 상태 | **Green** — #107 검증 전부 그린: fmt·clippy -D · **solution 실DB 전 스위트 0 failed**(lib 61 · map_versions 8 신규 · lifecycle 10 · authz 2 · 나머지 전부) · 클라 tsc·eslint·vitest 89 · **E2E 23/23**(임포트 위저드 신규 1). **RSK-014 ③**(실드라이버 전 clippy unwrap 게이트)만 잔여. **커밋 완료**(`aadd347`~`438eaab`, 8커밋). **과거 세션 누적 서사는 [state_archive.md](state_archive.md) 참조.** |
| 대화 언어 | 한국어 |
| 작업 문서 언어 | 한국어 |
| 공식 산출물 문서 언어 | 한국어 |
| 마지막 갱신일 | 2026-07-25 |
| 마지막 갱신자 | AI |
| 참조 세션 로그 | session_2026-07-25_001.md (#107) |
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

**Build Phase — MS-007 Solution Client (Green).** #107 = **TASK-059B 스트림 B 배경 파이프라인 tracer** — DXF 업로드→레이어 매핑→CRS→타일 발행→편집기 실배경까지 종단 관통. **ADR-028**(파싱·렌더·해시 전부 서버 / 파일시스템 자산 / `MapVersion` 실체화)로 **OQ-UI-001 Closed** + 문서 간 상충(tech_stack WASM vs ui_spec 서버) 종결. 클라 `DEFAULT_SITE_EXTENT` 800×600m 고정 해소(임포트 전 폴백으로만 잔존). **실행이 적발한 결함 2건**(해시 유일성 범위·clone 오버레이 미복사) 수정. **다음(#108) = 2택(솔루션 그룹 / 관제 상세) + 스트림 B 심화 중 지시.**

**(이전) #106** = **이월 백로그 A1~A4 전건 청산 + Docker 방침 교정 + 프레임 정합 설계 확정** — A1 fusion 랭킹 하이브리드(동결 소스 격파 해소) · A2 plugins 인벤토리 fail-closed 트립와이어 · A3 Layout Integrity 오버레이 재검증 · A4 기록 문구 정리(추적 33건→0) · **ADR-027+TASK-156** 로봇↔CAD 프레임 정합(SE(2) 강체변환, MS-012) 신설. Docker/DB는 이제 AI 직접 실행(VSCode 확장·#104 교정). **잔여 이월 = §이월 백로그 표(상시 휴대) 참조** — 트리거 대기 B1~B6 · 저심각 C1~C3 · 신규 TASK-156. **#107 = 스트림 B / 솔루션 그룹 / 관제 상세 3택 — 셋 다 게이트 없음**.

**(이력) #091 = Fable 5 아키텍트 종합 리뷰 세션**(Master 지시, 코드 변경 0). 평가 축 = SDK 확장성·알고리즘/로봇 모델 제작·진행 적절성, **기준 = "계획 등재분은 OK"**(Master). 판정: 미완성분 대부분이 등재된 마일스톤의 미도래분 — 계획과 코드가 정합. **계획 밖 갭 2건만 잔존 → 등재**: ① TASK-152 ports API 표면 경화(#[non_exhaustive] 부재·에러 6갈래·알고리즘 포트 무오류 설계·subscribe 계약 — ADR-019 "ports=semver 안정" 이행 장치, 트리거=첫 실어댑터 전) ② TASK-153 Fleet 실시간 계약화(`FleetUpdate` openapi 밖+WS 무검증 캐스트+proto 미소비+`/fleet?robot=` 죽은 딥링크, 트리거=관제 상세 전). **문서 정정 4건**: domain_model v1.3(§1 구 트리 잔재→ADR-016 실측) · ADR-019/가이드 Profile B·D stale · tech_stack MQTT 미도입 표기 · MS-002 범위 주기. KB #13(YAGNI 예외=API 형태 속성). **트리거 알림**: TASK-138·139 착수 시점 도래 중(신규 결정 불요). 직전 #090 = TASK-058D Done(Pattern B 2종, Sage 9건 반영, 클라 67·E2E 8/8). **다음 = TASK-151 → 058E**(변동 없음). 과거 서사는 [state_archive.md](state_archive.md).

### 현재 작업 스트림
> 핵심 작업 스트림만 3~5줄 이내로 유지한다.

- **현재:** MS-007 Solution Client — **TASK-059B 스트림 B 배경 파이프라인 tracer Done(#107)**. 기준정보 **9/9 완결**(#096) · 솔루션 라이프사이클 Done(#092) · 편집기 골격+오버레이 5종 Done(#099·#100) · Fleet 채널 계약화+거버넌스 스위프 Done(#101·#102) · 결정론 CI+ports 경화+클라 공통화 Done(#104) · RBAC E2E+리뷰 반영 Done(#105) · 이월 A1~A4 청산 Done(#106) · **배경 임포트 파이프라인 Done(#107, ADR-028)**. **다음 = 미정 2택**(솔루션 그룹 / 관제 상세) **+ 스트림 B 심화**(비동기 발행·래스터 임포트·Layout Integrity 실검사). 잔여 이월 전체 = **§이월 백로그 표(상시 휴대)** 단일 SSOT.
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

**⭐ 다음 시작점(#108) — 미정, 브리핑.** ① **솔루션 그룹**(비교/배포 — 신규 패턴, JIT 시안 판단) ② **관제 상세 착수**(선행 전부 해소 — 남은 선행성 이월은 robot_id↔serial 매핑뿐, 관제 세션 안에서 처리) ③ **스트림 B 심화**(비동기 발행+진행 조회 · PDF/PNG 래스터 임포트 · Layout Integrity route graph 실검사 · 스테이징 janitor — 전부 D 행). 이월·결정 대기 전체는 아래 **§이월 백로그 표**(상시 휴대 — Master 가 보고 그때그때 지시). **미커밋 없음** — #107 변경분은 `aadd347`~`438eaab`(8커밋)으로 반영 완료, 워킹 트리 clean.

### 이월 백로그 표 (상시 휴대 — #105 신설, Master 지시)

> **이월의 단일 SSOT.** 매 세션 브리핑에 포함하고, 항목 추가/해소 시(및 `마무리` 시) 이 표를 갱신한다. Master 가 보고 그때그때 착수를 지시한다. 상세 배경은 출처 세션 로그.

**지금 지시만 하면 착수 가능 (트리거 없음)**

| # | 항목 | 내용 | 출처 |
|---|------|------|------|
| ~~D1~~ | ~~비동기 발행 + 진행 조회~~ | **해소(#108)** — 202 + `map_version_jobs` 작업 리소스 + 위저드 폴링(ADR-028 §7). 동기/비동기 경계 = 판정 가능한 것(4xx 보존) / 비싼 것 | #107 → #108 |
| ~~D2~~ | ~~PNG 래스터 임포트~~ | **해소(#108)** — PNG 를 두 번째 소스 포맷으로 편입(ADR-028 §8). 바이트로 포맷 판별 · 레이어 없음(매핑 단계 스킵, 레이어 실으면 422) · 축척은 운영자 입력(픽셀당 미터) · 깊이는 이미지 해상도가 결정 · 나머지(extent·해시·피라미드·서빙) 전부 공유. **PDF 는 잔여** — Rust 네이티브 렌더러 부재로 네이티브 의존성 동봉 = **배포 형상 결정**이 선행되는 별건(리포트 PDF export 와는 무관) | #107 → #108 |
| ~~D3~~ | ~~Layout Integrity route graph 실검사~~ | **해소(#108)** — 판정 3겹(핀 무결성 + 오버레이 구조 재검증 + **경로 그래프 강한 연결성**), 실패 사유는 `layout_integrity_detail`(0025)에 도달 불가 노드 이름 기록. 승격 시점에만 검사(저장에 걸면 편집 불가). ADR-020 §6 Amendment. **잔여 = 벽 통과 링크 검출**(배경 기하 × 오버레이 교차 판정 — 별개 작업) | #100·#107 → #108 |
| D4′ | **배경 자산 — 오브젝트 스토리지 이관** | 스테이징 janitor·버전 삭제 자산 회수는 **#108 해소**. 잔여 = S3/MinIO 이관(ADR-028 B-3 기각·후속 여지) — **배포 형상 확정 시**로 성격상 트리거 대기 | #107 → #108 |

**트리거 대기 (도래 시 해당 세션이 흡수)**

| # | 항목 | 트리거 | 출처 |
|---|------|--------|------|
| B1 | TASK-152 ⑤ — `advance` 거취 + async-native 전환 ADR | TASK-142(첫 실어댑터) 전 | #104 |
| B2 | **실드라이버 전 묶음** — TASK-140 clippy unwrap 게이트(RSK-014 ③) · ports 생성자 동반 non_exhaustive ~15곳 · 센서 출력 struct 생성자 선제 제공 · IoSignalValue 등 enum 비대칭 | 첫 실드라이버/실어댑터 착수 전 — **A2 인벤토리 트립와이어(#106)가 새 plugin 크레이트 추가 시 자동 발화해 이 묶음으로 안내**(`core/probe-tests/src/plugin_inventory.rs`) | #104·#105 감사 |
| B3 | robot_id↔serial 런타임 매핑 | 관제 상세 세션 내 | #101 |
| B4 | ZoneTaxonomy 구 저장 태그(alias/변환/드롭 결정) | `load_world_model` 배선 시 | #102 |
| B5 | TASK-146 모델 상세화(시각 DAG 등) + PackRef Approved 서버 검증 | 모델 상세화 착수 시 | #096 |
| B6 | TASK-139 async 결정론 하네스 | MS-006 본격 착수 시 | #104 |
| B7 | **TASK-156 로봇↔CAD 프레임 정합**(ADR-027) + 후속(무효 정합 pose 품질 강등 A1 연결 · 동적 드리프트 보정 · 3D) | MS-012 착수 시 | #106 |

**저심각·기록 (지시 시에만)**

| # | 항목 | 출처 |
|---|------|------|
| C1 | VDA5050 미지 인터럽트 고정 action_id 중복(미확증) · governance 테스트 사용자 누적 · 삭제 다이얼로그 닫힘 잔상 · RBAC E2E 캔버스 Modify/Manager 미검증 · determinism in-process 한계 기록 | #105 리뷰 |
| C2 | TASK-134 고급 traffic(priority/예약/head-on) · TASK-104 실드라이버 후속(FINETECH/In2Power·Releasing 타임아웃·opportunity charging) · fleet e2e 헬퍼 추출 · TASK-049 리뷰 노트 3건 · TASK-130 struct de-sim | my_state 장기 이월 |
| C3 | #097 리뷰 백로그 잔존(C1 서버 CRUD 스캐폴드·C2 MasterFormDialog·C3 CrudTable 제네릭·C4 경로 타입·D2/D3) · 2차 백로그 트리(34건·★14) | state_archive·#086 |

**✅ 완료(#107) — TASK-059B 스트림 B 배경 파이프라인 tracer + ADR-028.** Master 지시("TASK-059B 시작"). 브리핑에서 **문서 간 상충 1건 우려 표명**(OQ-UI-001 Open 인 채 tech_stack=클라 WASM 파싱 vs ui_spec §5.2·시안=서버 렌더) → 결정 3건 전부 권장안 승인(AskUserQuestion): **실행 위치=서버 전량 / 자산=파일시스템+DB 메타 / 스코프=tracer 종단 관통**. **① ADR-028 신설**: 파싱·타일 렌더·해시 산출 전부 서버(클라 WASM 기각 — 파서 이중 존재·버전 스큐, 해시 산출 주체가 흔들리면 ADR-020 콘텐츠 주소화 전제가 깨짐) · `MapVersion` 실체화(캐노니컬 domain_model §3.7 에는 1급이나 DB·API 미구현이던 갭) · 자산 = `sw_packages.storage_path` 선례 · 타일 = 256px z0~z9 사전 렌더 + 빈 타일 스킵 · 레이어 시맨틱 3종(미매핑 기본=도면) · CRS 는 버전에 고정, extent 는 산출값. **OQ-UI-001 Closed** + tech_stack·ui_spec §4.3 "WASM" 표기 정정. **② 서버**: migration 0023 `map_versions` · `cad/parse.rs`(dxf 크레이트 — 레이어 인벤토리 이름순 정렬·고정 5° tessellation = 결정론) · `cad/tiles.rs`(tiny-skia — **격자 순회로 희소** 피라미드, bbox 근사였다면 z9 대각선 하나가 전체 격자를 채웠을 것 · **깊이는 현장 규모가 정한다**(1 cm/px 목표, 256 m 현장=z7·10 m 셀=z2) — 고정 z9 였을 때 테스트 1건이 108초였다) · `entities/map_versions.rs`(스테이징 → **재파싱** 발행 → 타일 서빙, 없는 타일 = 투명 PNG). **③ 클라**: `BackgroundImportWizard` 4단계(시안 정합) · `BackgroundsView` 임포트 진입점 + 배경 버전 계보(월드팩 계보와 분리 표기) · **extent 서버 유래 전환** · `LayoutCanvas` 타일 레이어(인증 tileLoadFunction + objectURL 회수, 다크 테마 필터 반전) · 도구 `C` 툴팁을 "후속 제공"→"기준정보 임포트에서 설정"으로(CRS 는 배경 버전에 고정 = 편집기 소관이 아니다). **④ 실행이 적발한 결함 2건**(단위·통합 테스트 전부 통과했는데 브라우저 E2E 가 잡음): ⓐ 콘텐츠 해시 유일 인덱스가 **전역**이라 같은 도면을 다른 배경에 임포트하면 409 — `(map_id, content_hash)` 스코프로 수정(+회귀 테스트) ⓑ **`clone` 이 오버레이를 복사하지 않았다**(ADR-020 축 2 "나머지 deep copy" 위반) — A3(#106)가 게이트를 오버레이 인지로 바꾼 뒤부터 **복사본은 영영 승격 불가**였는데 #106 이 E2E 를 돌리지 않아 지금 표면화 → 같은 트랜잭션 복사 + lifecycle 회귀 테스트. **⑤ 트립와이어 2건 실작동**: openapi 드리프트 가드(스키마 추가 → 재생성 강제) · authz 스위프 인벤토리(신규 변이 라우트 2건 티어 분류 강제). **검증**: fmt·clippy -D · **solution 실DB 전 스위트 0 failed**(map_versions 8 신규) · 클라 tsc·lint·vitest 89 · **E2E 23/23**(임포트 위저드 1종 신규 — DXF 픽스처는 손으로 쓴 ASCII, 서버 테스트가 상시 검증). **커밋 완료**(`aadd347`~`438eaab`, 8커밋 — 세션 마감 후 위저드 시안 정합·KB 안티패턴 2건 포함).

**✅ 완료(#106) — 이월 백로그 A1~A4 청산 + Docker 방침 교정 + 프레임 정합 ADR 신설.** Master 지시("트리거 대기 말고 A1~A4"). 결정 3건(AskUserQuestion): A1=하이브리드 / A3=얇은 슬라이스 / A4=전체 문구 정리. **① A1 fusion 랭킹 하이브리드**(`fusion.rs`): 에러 스트릭(`consecutive_lost>0`) 소스를 랭킹에서 rank 0 강등(살아있는 소스 못 이김)하되 timeout 전까진 후보 유지(전소스 다운 시 최고우선 동결 pose 폴백). `effective_rank` 자유함수+`select_best_quality`·`select_sticky` 반영. **종전 버그**: 동결 Tracking(rank 2)이 live Degraded(rank 1)를 이기고, `lost_timeout_cycles=0`이면 영구 — 이제 안전. 신규 테스트 3종. **② A2 plugins 인벤토리 fail-closed**(`core/probe-tests/src/plugin_inventory.rs`): 디스크 14크레이트 vs EXPECTED 집합+members 교차, 새 크레이트=실패로 B2 안내(무방비 트리거 구조화). **③ A3 Layout Integrity**(`solutions::promote`): layout_integrity=핀 pack AND 오버레이 존재+구조 재검증(`overlays::validate` pub(crate) 재사용). 신규 테스트 2종(존재 요구·SQL주입 방어심층). **④ A4 기록 문구 정리**: 추적 파일 33건→0(코드+설계/요구/ADR+로그+state 문서). imported_context는 gitignored 봉인 원문이라 보존(Master 지시). **⑤ ADR-027+TASK-156 프레임 정합**: A1 문의 중 Master가 좌표계 정합 상기→별개 주제 확인(A1=소스 선택, 이건 프레임 변환)→"지금 설계로 확정"→로봇 프레임→CAD 기준 프레임 정적 SE(2) 강체변환(스케일 1 고정·N점 대응·점별 평균·폐형 Umeyama·순수 적용, fusion 전·A1과 직교). MS-012 Planned. **Docker 방침 교정**: VSCode 확장(대화형)=AI 직접 실행, 샌드박스만 부탁(#104 과잉 일반화 정정, 메모리+my_state 갱신). **검증**: fmt·clippy -D(영향 3크레이트) · reflector 64/0 · probe-tests 57/0 · **solution DB 전체 그린**(lifecycle 10 신규 2 포함, 0 failed) · 클라 tsc·eslint. **DB 실행이 컴파일 못 잡는 형식 결함 적발**: seed_overlay가 overlay PUT `{"data":{...}}` 봉투 누락→422, 수정 후 그린. **커밋 완료**(`d86d045`~`17abba1`, 6커밋).

**✅ 완료(#105) — 소규모 이월 2건 + 4앵글 리뷰.** Master 지시(#103·#104 확인 → 소규모 2건 → 변경분 리뷰). **① 편집기 RBAC 읽기전용 E2E**: 클라 읽기전용 UI 는 완비 상태 실측(`usePermission('solution:write')` 도구 잠금·저장 부재·캡션) — Operator 시드(admin API)→빈 storageState UI 로그인→도구 레일 잠금·403 단언 E2E 신설. **② ports pub struct non_exhaustive 감사**: 전수 ~92 — 무의미 51(private 필드) · 생성자 동반+호출부 대량 수정 ~15 분리 이월(실드라이버 전) · **무료 9 즉시 적용**(ChargerReadout+new·Capabilities·MaintenanceRecord·RecordPoint·MaintenanceCounters+new·MountingPosition·IoMap·JoyStick·JoyTriggers). **③ 4앵글 리뷰**(`e57b432..HEAD`+작업 트리, 병렬 파인더→상위 교차 검증): HIGH 0 · **반영 7** — traffic 미지 verdict **fail-closed floor**(종전 `_=>{}` 는 Pause 미발행=침묵 진입, 주석과 정반대였음 — Grant 미수신 요청자 전원 pause) · reflector 에러 시 estimate 완전 불변(동결 pose 신선 위장 차단) · determinism **6-run**(2-run 검출력 ~50% 보완)+ZM 경합 단언 · 실소켓 스모크 10s 타임아웃(CI 행 방지) · RobotTaskEvent in-crate 전수 match **트립와이어**(종결성 variant 침묵 흡수 방지) · E2E 시드 부분 실패 잔여물 창 폐쇄 · subscribe exactly-once should_panic 2종 · **기각 1**(set_goal has_goal 주장 — 556행 미확인 오탐). **검증**: fmt·clippy -D · **실DB 1810/0** · 클라 lint·tsc · **E2E 22/22**(1차에서 셀렉터 strict 중복 1건 → `.first()`). Docker 는 Master 직접 기동(#104 교훈 준수).

**✅ 완료(#104)** — 지속 이월 일괄 청산 스위프(5묶음: TASK-139 결정론 CI·TASK-152 ①~④·클라 공통화·실소켓 스모크·소급 기록). 원문 = [state_archive.md](state_archive.md) `#107 이관분`.

**🆕 이전 완료 서사 / 열린 백로그:** #104 = [state_archive.md](state_archive.md) `#107 이관분`. #102 = `#105 이관분`. #101 = `#104 이관분`. #099~#073 완료 서사·#097 리뷰 백로그(11건)·부트스트랩/후속 이월 메모 = `#103 이관분` + 각 세션 로그. 현재 활성분은 위 §다음 시작점(#108)·§활성 Task 요약.

---

## AI 핸드오프 메모
> 다음 세션이 바로 이어받는 데 필요한 핵심만 2~5줄로 남긴다.

- **세션 #107 (2026-07-25, TASK-059B 스트림 B 배경 파이프라인 tracer + ADR-028)**: 상세는 위 ✅완료(#107). **핵심 교훈**: ① **미결(OQ) 이 열린 채 캐노니컬 두 문서가 서로 다른 답을 쓰고 있으면 착수 전에 못 박아야 한다** — OQ-UI-001(타일 생성 위치)이 Open 인데 tech_stack 은 클라 WASM, ui_spec §5.2·시안은 서버였다. 그대로 구현했으면 배경 해시의 산출 주체가 흔들려 ADR-020 콘텐츠 주소화가 무너졌다. F-09(결정 반전·드리프트 점검)가 겨냥한 바로 그 클래스. ② **브라우저 E2E 가 단위·통합이 전부 통과한 결함 2건을 잡았다** — 해시 유일성 범위(전역 → 계보)와 **clone 오버레이 미복사**. 후자는 #106 A3 가 게이트를 오버레이 인지로 바꾸면서 생겼는데 **#106 이 E2E 를 돌리지 않아** 두 세션을 묻혀 있었다 → **게이트/불변식을 바꾼 세션은 E2E 를 반드시 돌린다.** ③ **비용이 규모를 따라가게 설계한다** — 타일 깊이를 고정 z9 로 두니 소형 픽스처 테스트 1건이 108초였다. "1 cm/px 까지"라는 물리 목표로 바꾸자 1.6초. 같은 이유로 격자 순회(bbox 근사 아님)가 희소 피라미드의 전제다. ④ 인증 뒤 타일은 `<img src>` 로 못 받는다 — OL `tileLoadFunction` + objectURL(로드 후 회수)이 관용구. **다음(#108) = 2택(솔루션 그룹/관제 상세) + 스트림 B 심화(D1~D4).**
- **세션 #106 (2026-07-23, 이월 백로그 A1~A4 청산 + 프레임 정합 ADR)**: A1 fusion 하이브리드·A2 인벤토리 트립와이어·A3 오버레이 재검증·A4 기록 문구 정리·ADR-027/TASK-156 신설 — 상세는 위 ✅완료(#106). **핵심 교훈**: ① **Docker/DB는 VSCode 확장에선 AI 직접 실행**(#104 "금지"는 샌드박스 한정 과잉 일반화 — Master 교정, 메모리 [[docker-desktop-no-ai-shell]] 갱신). ② **실DB 실행이 컴파일 못 잡는 형식 결함 적발**(overlay PUT `{"data":{...}}` 봉투 누락→422) — 계약 있는 엔드포인트 테스트는 봉투 형식까지 실행 검증. ③ A1(소스 랭킹)과 프레임 정합(ADR-027 좌표 변환)은 **직교 층** — 정합이 랭킹보다 선행(정합 틀리면 랭킹 옳아도 pose 틀림). ④ fusion 동결 소스 격파는 랭킹 강등+폴백 유지 하이브리드로, `lost_timeout_cycles=0`에서도 안전. **다음(#107) = 미정 3택**(059B 스트림 B/솔루션 그룹/관제 상세).
- **세션 #105 (2026-07-21, 소규모 이월 2건 + 4앵글 리뷰)**: RBAC E2E·non_exhaustive 무료 9 적용·리뷰 반영 7 — 상세는 위 ✅완료(#105). **핵심 교훈**: ① 리뷰 파인더의 "보수적 폴백" 판정은 **정지 메커니즘까지 추적해야** 한다 — 로봇은 Pause 를 받아야 멈추므로 "무시" 폴백은 침묵 진입이었다(두 앵글이 "일치" 오판, 한 앵글만 메커니즘 추적으로 발견). ② in-process 2-run 결정론 비교는 검출력이 확률적(소형 맵 ~50%) — N-run 전일치가 관용구. ③ 이월 트리거 중 "새 크레이트 추가"류(실드라이버 전 묶음)는 어떤 문서도 자동으로 열리지 않는 클래스 — 인벤토리 fail-closed 테스트로 구조화하는 제안 계류 중. **다음(#106) = 미정 3택 + fusion 랭킹 Master 결정.**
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
