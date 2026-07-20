# My State — lim8603

> 개인 작업 상태 인덱스 — 내 세션의 AI가 가장 먼저 읽는 개인 문서. **현재 + 포인터만 유지**한다. 과거 세션 누적분은 [state_archive.md](../../../06_evolution/state_archive.md) `## my_state.md 이관분` 참조.

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 이름 | lim8603 |
| 역할 (Role ID) | Master (프로젝트 오너) |
| 활성 Milestone | **MS-007 Solution Client — In Progress** — #102 **이월 백로그 스위프 Done**(서버 거버넌스 이월 청산: trusted-proxy·403 전수 스윕·WI 전이 통합·sw target enum·E2E teardown + ZoneTaxonomy 코드-캐노니컬 정합 + Sage 4앵글 9건 반영). 직전 #101 = TASK-153+154(관제 선행 해소). 기준정보 9/9 유지. 다음(#103) = 미정 3택 — 059B 스트림 B(시안 클린) / 솔루션 그룹 / 관제 상세(게이트 없음) |
| 마지막 갱신일 | 2026-07-20 (#102) |
| 참조 세션 로그 | session_2026-07-20_001.md (#102) |

---

## 현재 담당 작업

> 활성/근시일 Task만. 완료 Task 상세는 `04_implementation/task_registry.md` + [state_archive.md](../../../06_evolution/state_archive.md).

| Task ID | 제목 | 관련 Milestone | 상태 | 블로커 |
|---------|------|----------------|------|--------|
| **TASK-059** | **레이아웃 편집기 (배경 핀 + 오버레이 편집)** | MS-007 | **In Progress — 059A tracer Done (#099) · 059B 스트림 A Done (#100)** — 오버레이 5종(존·노드·링크·앵커·장비, `probe_world::entity` 형태 준수) · 도구 8/9 활성(N/L/A/E/M 신규, `C`만 잠금) · 서버 검증 교차참조(끊어진 링크 422) · 명령 batch(노드 삭제=링크 동반, undo 1회 복원) · 미니맵(OverviewMap)·레이어 토글·속성 패널 4종. 검증 = 서버 실DB 74·클라 vitest 79·E2E 21/21. **059B 스트림 B 이월** = 임포트·타일 파이프라인·CRS UI(도구 `C`)·DXF 매핑·extent 서버유래·Layout Integrity 실검사 — 임포트 UI = JIT 시안 선행 | 없음 |
| TASK-138 | 맵 엔진 비교 스파이크 (OpenLayers vs MapLibre) | MS-007 | **Done (#098, ADR-023)** — OpenLayers 단일 엔진 확정, maplibre-gl 제거, 스파이크 폐기. TASK-059 게이트 해제 | 없음 |
| TASK-058 | 솔루션 관리 뷰 | MS-007 | **Decomposed (#078)** → 058A~E | 없음 |
| TASK-141 | design_decisions §1~13 캐노니컬 반영 (ia_map/ui_spec/domain_model) | MS-007 | **Done (#087)** — ia_map v1.0 + ui_spec v2.0 + domain_model v1.2 + adr_registry 표기 | 없음 |
| TASK-058A | 공통 CRUD 프레임 + 기준정보 셸 | MS-007 | **Done (#087, Sage Review Pass)** — 리뷰 Top10+다듬기 반영(원자 If-Match·version ETag·타입형 필터·설정 메뉴 복원 등). 실DB 47·vitest 51 그린 | 없음 |
| TASK-058B | 사용자 관리 뷰 + 실서버 E2E + useCrudEditDialog | MS-007 | **Done (#088, Sage Review 반영)** — users:manage(IA-Q1)·E2E 하네스 신설·리뷰 10건 반영. 서버 56·클라 52·E2E 3/3 그린 | 없음 |
| TASK-058C | 장비 동적 폼 + SW 패키지 뷰 | MS-007 | **Done (#089, Sage Review 반영)** — 서버 스키마 유래 동적 폼·SW 업로드(서명 검증)·공통 훅 3종·E2E 3종 신설. 서버 58·클라 59·E2E 6/6 그린 | 없음 |
| TASK-058D | 로봇·페이로드 뷰 (Pattern B) | MS-007 | **Done (#090, Sage Review 반영)** — 마스터-디테일 2종 신설(순수 클라·서버 변경 0)·CrudTable 행선택·InstanceRuntimeLink. 리뷰 9건 전건 반영. 클라 67·E2E 8/8 그린 | 없음 |
| TASK-058E | 솔루션 라이프사이클 | MS-007 | **Done (#092, Sage Review 반영)** — 서버 승격 축(0015: lifecycle·단일 라이브·Layout Integrity)+promote/clone/audit + 클라 J5 탭 상세·J6 게이트·J2 계보. Sage 확정 10건 전건 반영. 서버 실DB 그린·클라 67·E2E 10/10 | 없음 |
| TASK-151 | CI 액션 Node 20 deprecation 대응 | MS-007 | **Done (#092)** — checkout v7·cache v6·setup-node v7, setup-protoc=경고 수용(업스트림 node20). CI 5잡 그린 | 없음 |
| TASK-154 | Solution 서버 백로그 스위프 (쓰기 역할 티어·seed_pose·admin 가드·target 허용목록·promote 병렬화·전이 ETag 통일) | MS-007 | **Planned (#093 신설)** — 관제 상세 전 Forge 세션, TASK-153 묶음 권장 | 없음 |
| TASK-155 | 조직(Organization) 기준정보 뷰 | MS-007 | **Done (#094, Sage 결함 0)** — 풀스택 Pattern A(migration 0016+entity+뷰+i18n+E2E). 클라 67·서버 9/9·E2E 12/12 | 없음 |
| TASK-137 | 작업지시서(WI Pack) packs+steps+뷰 | MS-003→MS-007 | **Done (#095, 서버+클라 통합 Sage Pass)** — 서버(스코프 B)+클라(마스터-디테일·승인 워크플로우·리치 스텝 5종·E2E). 통합 Sage: delete FK 순서 버그 수정+생성/clone 최신순 스냅. 이월(§F)=required_capabilities·승인이력 UI·계보·첨부 | 없음 |
| TASK-136 | Solution 서버 users + auth (MS-003 갭 클로저) | MS-003→MS-007 관문 | Done (#077, Sage Review Pass) | 없음 |
| TASK-129 | SimulatorControlPort (Solution↔Simulator 관리 평면) | MS-006 | Planned | TASK-052/087/016 |
| TASK-130 | probe-adapter-sim → 테스트 stub de-sim | MS-006 | In Progress (rename Done #061, struct명 de-sim 잔여) | TASK-129 |

- **직전 완료(요약):** MS-005(TASK-044~051+104) · MS-003(TASK-014~019) · MS-010(TASK-081~089+107~110) · MS-004 Infra(TASK-123A~H). 각 상세는 task_registry / state_archive.

---

## 오늘의 세션 Intent

> 최근 세션만. #001~#067 전체 이력은 [state_archive.md](../../../06_evolution/state_archive.md) `오늘의 세션 Intent`.

| 세션 | 날짜 | 세션 Intent | 대상 | 결과 |
|------|------|------------|------|------|
| #102 | 2026-07-20 | **이월 백로그 스위프** — Master "이월 백로그 먼저" 지시 → 전수 분류 4그룹 제시 → **A 서버 7건 + D 2건 선택** → 구현 → Sage 4앵글(정확성·보안·계약·테스트) 병렬 리뷰 → 확정 12건 중 9건 반영 → Master "남은 이월도" 지시 → **동세션 3건 추가**(sw target enum 계약화·FK 핀 거부 409·teardown afterEach). D2 진단이 실체 발견: 드리프트=probe-world `ZoneTaxonomy` 구 축 → 운영용도축 재작성 | MS-007+core / 코드+E2E+문서 | 완료 (실DB 워크스페이스 1805/0 · 클라 89 · E2E 21/21 · 시드 잔여 0. Sage 핵심: 스윕 스캐너 fail-open(HIGH)→fail-closed·IPv4-mapped 정규화·ConnectInfo 통합 테스트) |
| #101 | 2026-07-19 | **TASK-153+154 관제 선행 Forge 스위프 + #097 B1~B4** — 브리핑 4택 중 AI 추천(③ 선행분) 승인 → Plan(결정 2건: ADR-025=utoipa / 역할 티어) → 티어 정책이 캐노니컬과 충돌 3곳 발견·질의 → **캐노니컬 미러링 재결정** → 구현 → Sage high(34후보→10검증 C8·P2) 전건 처리. 병행: 059B 임포트 위저드 브리프 작성→Master 시안 제작→리뷰 클린 | MS-007 / ADR+코드+E2E | 완료 (서버 실DB 80·fleet 64·클라 89·E2E 21/21 그린. Sage 핵심: XFF varchar 초과 500·Manager 버튼 미러 깨짐·412 오분류 3종 수정) |
| #100 | 2026-07-18 | **TASK-059B 스트림 A — 편집기 오버레이 도구 확장** — 브리핑 3택 중 ① 059B 선택 → AI 가 스코프를 스트림 A(오버레이 도구)/B(배경 파이프라인)로 분할 제안, Master 결정 2건(스트림 A 선행 / JIT 시안 생략 — 기존 셸 범위). 캐노니컬 선확인(#099 교훈) → `probe_world::entity` 형태 그대로 overlay 5종 확장 → 명령 제네릭+batch → 캔버스·뷰 리워크 → 미니맵·측정·레이어 토글 | MS-007 / 코드+E2E | 완료 (서버 실DB 74·클라 vitest 79·E2E 21/21 그린, 3커밋. 표면화 결함 2건 수정 + E2E 시드 잔여 107건 발견·정리) |
| #099 | 2026-07-18 | **TASK-059A 레이아웃 편집기 tracer** — 브리핑 3택 중 TASK-059 착수. Master 결정 3건(tracer=Zone 폴리곤 / D1 명명=결정+리네임 즉시 / JIT 시안=신규 프롬프트→제작). ADR-024 3층 명명 + `layouts`→`maps` 전면 리네임 → 시안 리뷰(ZoneTaxonomy 축 불일치 발견→캐노니컬 개정) → 서버 overlays → 클라 편집기(OL 최초 실채택) | MS-007 / ADR+코드+E2E | 완료 (서버 실DB 72·클라 vitest 67·E2E 19/19 그린, 5커밋. 브라우저 구동이 실결함 3건 표면화·수정) |
| #098 | 2026-07-18 | **TASK-138 맵 엔진 스파이크 → 결정** — 브리핑 3택 중 TASK-138 착수. Master 질문이 맵엔진 반전(개념설계 OL→tech_stack MapLibre, ADR 부재, 2026-03-31 품질저하 구간) 발견 → 비교형 스파이크 다축 실측(정합·성능·통합·유지보수) | MS-007 / 스파이크+ADR | 완료 (ADR-023: OpenLayers 단일 엔진. maplibre-gl 제거·스파이크 폐기·tech_stack 정정·RSK-014 ① 해소. tsc·lint·build 0, 2커밋) |
| #097 | 2026-07-18 | **기준정보 전체 흐름 코드리뷰(클라→DTO→서버→DB·역방향·이벤트)** — 한 축 아닌 흐름 관통 중복·적절성·네이밍 점검 → 3스트림 병렬 + 상위 직접검증 → 실기능 버그 2건 수정(A1 잘못된 엔드포인트·A2 zone_binding NULL 소실, #096 동형) + 회귀 2건, 나머지 백로그 등재(Master 결정) | MS-007 / 리뷰+코드 | 완료 (클라 vitest 67·E2E 16/16·서버 실DB 전체 그린, 백로그 11건 이월) |
| #096 | 2026-07-18 | **기준정보 잔여 2종(배경·작업양식) → 9/9 완결** — 스코프 4택(Master=옵션1: 작업양식 풀스택+배경 얇은 카탈로그) → 배경 `BackgroundsView`(순수 클라, world_pack 계보) + 작업양식 풀스택(migration 0018·`job_templates.rs`·`MissionSkeletonEditor` tracer) + 통합 Sage(created_by 소실 수정) | MS-007 / 코드+E2E | 완료 (클라 vitest 67·서버 실DB 전체·E2E 15/15 그린) |
| #095 | 2026-07-18 | **TASK-137 작업지시서 클라 포션** — W1 시안 리치 에디터 재작업 리뷰 → WorkInstructionsView(마스터-디테일)+승인 워크플로우+리치 스텝 5종+i18n+E2E → 서버+클라 통합 Sage | MS-007 / 코드+E2E | 완료 (통합 Sage HIGH 1(서버 delete FK)·MEDIUM 1 수정, 클라 vitest 67·E2E 13/13·서버 실DB 전체 그린) |
| #094 | 2026-07-17 | **기준정보 잔여 스위프(조직) + 작업지시서 서버 + 콘텐츠 모델 확정** — TASK-155 조직 뷰(풀스택 Pattern A) + TASK-137 서버(스코프 B: 승인 워크플로우·SHA-256·BR-SOL-08 계보·family_id) + 시안 리뷰 후 콘텐츠 모델 논의(§F: 리치=작업지시서/구조=작업양식, 이행가능=활용조건 합성) | MS-007 / 코드+설계 | 완료 (클라 67·서버 실DB 9/9·E2E 12/12·clippy -D클린, 커밋 4개 로컬→푸시) |
| #093 | 2026-07-17 | **이월 백로그 정리** — 클라 5건(useWorldPacks·사전 lazy+재시도·act sync 모드·E2E storageState·FormDialogFrame) + Sage /code-review high(28후보→확정 10건 승인·전건 반영) + TASK-154 신설(서버 이월 격상, Master 지시) | MS-007 / 코드+E2E+문서 | 완료 (lint·build·vitest 67·E2E 11/11 그린, 커밋 `922b950`/`263b2b2` 푸시) |
| #092 | 2026-07-17 | **TASK-151 Done + TASK-058E Done** — CI 액션 상향(5잡 그린) → 058E C안(최소 서버 확장+클라): JIT 시안 J5/J6 제작→임포트→구현, 서버 승격 축(단일 라이브·서버 평가형 게이트·audit 배선) + 클라 탭 상세/게이트/계보 + Sage /code-review high 확정 10건 전건 반영(핵심: start Live 자격=lifecycle 재정의) | MS-007 / CI+코드+E2E | 완료 (서버 실DB 그린·클라 67·E2E 10/10, 6커밋 push) |
| #091 | 2026-07-16 | **Fable 5 아키텍트 종합 리뷰** (Master 지시, 진행과 별개) — SDK 확장성·알고리즘/로봇 모델 제작·진행 적절성 평가. 기준 = "계획 등재분은 OK". 병렬 Explore 3전선 코드 실사 + 설계 문서 교차 | 전 영역 / 문서만 | 완료 (TASK-152/153 등재 + 문서 정정 4건 + KB #13, 코드 변경 0) |
| #090 | 2026-07-15 | **TASK-058D Done** — 로봇·페이로드 Pattern B 마스터-디테일 신설(순수 클라, 서버 완비 재사용) + CrudTable 행선택 확장 + InstanceRuntimeLink(§10.5) + E2E 2종 신설. JIT=스펙+디자인시스템 토큰(RobotMasterDetail 캔버스 DesignSync 밖) | MS-007 / 코드+E2E | 완료 (Sage 9건 전건 반영, 클라 67·E2E 8/8 그린) |
| #089 | 2026-07-15 | **TASK-058C Done** — JIT 시안 2장(J3/J4) 프롬프트→Master 제작→리뷰 클린 + 장비 동적 폼(서버 스키마 SSOT) + SW 업로드(Ed25519 검증 표시) + 공통 훅 3종 추출 + E2E 3종 신설(픽스처 키 실서명) + Sage 리뷰 10건 확정·8건 반영 | MS-007 / 코드+E2E | 완료 (서버 58·클라 59·E2E 6/6 그린) |
| #088 | 2026-07-15 | **TASK-058B Done** — 사용자 뷰 + users:manage(IA-Q1) + useCrudEditDialog + **Playwright 실서버 E2E 신설**(aria-hidden 실버그 발견·근본수정) + 부트스트랩 admin/admin·예약 사용자명(Master 지시) + Sage 리뷰 10건 전건 반영 | MS-007 / 코드+E2E | 완료 (서버 56·클라 52·E2E 3/3 그린) |
| #087 | 2026-07-14 | **TASK-141 Done** + JIT 시안 2장 + **TASK-058A Done(Sage Review Pass)** — 스키마 우선 계약·원자 If-Match·타입형 필터·클라 프레임·3섹션 셸·장비 레퍼런스 + 리뷰 Top10 반영 | MS-007 / 문서+코드 | 완료 (서버 47·클라 51 tests 그린, 5커밋 push) |
| #086 | 2026-07-14 | #085 이월 해소 + 1차 뎁스 완성(6종 프롬프트→제작→전수 리뷰 클린) + 결정 §11~13 + **TASK-141 게이트 해제** | MS-007 / 디자인 | 완료 (코드 변경 0) |
| #085 | 2026-07-09 | 기준정보 9종+AppShell 시안 리뷰(결정위반 2·경계 3·제안 4·확인 1) — 후속 처리는 #086 이월 | MS-007 / 디자인 | 리뷰 완료, 미마감 이월 |
| #084 | 2026-07-08 | A: CI 정식 수정(TASK-147/148 커밋·CI그린) / B: AppShell 메뉴 완결성 점검 → ADR-020 핀 통일 개정 + SideNav 확정 + 기준정보 패턴 카탈로그(§10) + 9종 프롬프트 | MS-007 / 디자인·CI | 완료 (CI 2건 외 코드 변경 0) |
| #083 | 2026-07-08 | 작업 명령 도메인 설계(유즈케이스·폭발반경·도메인모델) + ADR 3건 + 도메인사전 + 정합 백로그 등재 | MS-007 / 도메인 | 완료 (코딩 없음) |
| #082 | 2026-07-08 | MS-007 상태 정합화 + 검증 근거 승격 + CI 프론트 테스트 추가 | 문서/CI | 완료 (코드 기능 변경 없음) |
| #081 | 2026-07-06 | 시안 검토 기반 SideNav IA 재설계(운영/솔루션/기준정보) + 관제 뷰 구조(라이브 셀렉터·운영현황 통합 타임라인) 결정 | MS-007 / IA·관제 | 완료 (디자인 이터레이션, 코딩 없음) |
| #080 | 2026-07-03 | TASK-058A 착수 전 시안(Claude Design) 검토 → 도메인 divergence(맵 누락) → 도메인 모델 결정 ADR-020 + TASK-141 신설 | MS-007 / 도메인 | 완료 (코딩 없음) |
| #079 | 2026-07-03 | Fable 5 프로젝트 전반 리뷰(아키텍처/코드/설계 산출물) + 조치(RSK-014·TASK-138~140·KB #11) | 전 영역 | 완료 (코딩 없음) |
| #078 | 2026-07-03 | TASK-058 분해(A~E) + registry/milestone/state 반영 (착수 전 정합: 클라 공통 기반 확인 + 갭 G1 발견) | MS-007 | 분해 반영 완료 / IA·화면설계 논의 진행 중 |
| #077 | 2026-07-02 | MS-007 계획 정합화(백엔드 갭 발견) → TASK-136 users+auth 구현 + 클라 실 로그인 + Sage 리뷰 반영 | MS-003 갭 / MS-007 | 완료 |
| #075 | 2026-07-01 | 문서 내용 ↔ 구현(코드) 일치성 분석 + 정리 (활성 산출물 표 포인터화 + ADR 경로 정정) | 문서 정합 | 완료 |
| #074 | 2026-07-01 | `.cowork` 문서 다이어트(project_state/my_state/archive) + ADR 번복 잔재 정리 + 포인터 가이드 업그레이드 | 문서 위생 | 완료 |
| #073 | 2026-06-30 | TASK-051 Fleet Server E2E → MS-005 종결 | MS-005 | 완료 |
| #072 | 2026-06-30 | TASK-104 Part D (FleetCore 에너지 정책) | MS-005 | 완료 |
| #071 | 2026-06-29 | SAC off 확정 + TASK-049/050 Done + TASK-104 A~C | MS-005 | 완료 |

---

## 다음 시작점

>
> **✅ #102 완료 — 이월 백로그 스위프 + Sage 4앵글 + 이월 추가 처리.** 서버: trusted-proxy CIDR(`AUTH_TRUSTED_PROXY_CIDRS`, IPv4-mapped `to_canonical`) · `authz_sweep.rs`(소스 스캔 인벤토리 **fail-closed** + 49변이×4역할 양방향 — 새 변이 라우트는 EXPECTED 분류 강제) · WI 전이 `finalize_approval` 단일 골격 · `validate_pose_value` 공유 · `TargetDeviceType` enum 계약화(클라 `swPackageMeta`=generated 유도, Record 전수성) · 0022 world_packs 캐스케이드+E2E afterEach teardown(잔여 0) · FK 핀 거부 409+제약류 에러 제약명 기반(PG 원문 차단) · 테스트 헬퍼 common 승격. D: PUT 의미론(coding_convention §API 계약) · **ZoneTaxonomy 운영용도축 재작성**(probe-world — 3중 정의 미러 테스트로 고정). **#101 Sage 이월 7건 중 6건 해소**(잔여=robot_id↔serial). **환경 메모 추가**: ⑪ sed 일괄 치환이 헬퍼 자기 자신을 재귀로 만들 수 있음 — 치환 후 정의부 확인 ⑫ 리뷰 반영으로 DTO doc comment만 바꿔도 openapi 재생성 필요(드리프트 가드가 잡음, 2회 재현).
>
> **✅ #101 완료 — TASK-153+154 + #097 B1~B4 (관제 선행 Forge 스위프).** ADR-025(utoipa 편입 — `wire.rs` 분리로 CI 기본 빌드 드리프트 가드, `gen:api:fleet`, `parseFleetUpdate` 런타임 가드, `/fleet?robot=` 배선) + 역할 티어 캐노니컬 미러링(기준정보 변이=미들웨어 Dev/Admin·operate=+Manager) + audit 확장(users·WI, ip=IpAddr 검증 홉만) + 마지막 관리자/자기삭제 가드 + 전이 ETag/If-Match(클라 apply) + created_by/approved_by 토큰 유래 + seed_pose(0021) + stop 멱등 no-op. **Sage 교훈**: ⓐ 외부 입력을 DB 컬럼에 넣을 땐 파싱 검증(XFF→varchar 500) ⓑ 서버-클라 권한 미러는 **양방향** 점검(서버만 열면 UI 가 막는다 — Manager 버튼) ⓒ 0행 조건부 쓰기의 오류 분류는 "비재시도 조건 먼저"(가드→409, 그다음 412/404) — 사전검사 대신 0행 재진단이 정답. **환경 메모 추가**: ⑩ `cargo test` 전 백그라운드 serve 종료(파일 잠금 — #101 에서도 재현).
>
> **✅ #100 완료 — TASK-059B 스트림 A: 오버레이 도구 확장.** 도구 8/9 활성(N/L/A/E/M 신규, `C`=스트림 B). overlay 스키마 = `probe_world::entity` 캐노니컬 그대로(합성 무변환) + 서버 교차참조 검증(끊어진 링크 422). 명령 컬렉션 제네릭 + batch(노드 삭제=링크 동반·undo 1회 복원, **index 는 순차 시뮬레이션으로 기록**). 링크 선 = 노드 위치 **파생 채널**(renderKey 밖 — 드래그 즉시 추종). 미니맵=OL `OverviewMap`(소스 공유). 측정은 읽기 전용 허용. **환경 메모 추가**: ⑥ `npx tsc --noEmit` 는 솔루션 스타일 tsconfig 라 **아무것도 검사 안 함** — 타입 게이트는 `npm run build`(tsc -b) ⑦ 와일드카드 i18n 템플릿 키(`t(\`ns.${string}\`)`)는 그 ns 에 보간 필수 키가 추가되면 타입 불통 — 키 배열은 `as const` 리터럴 유니언으로 ⑧ E2E 전체 런 첫 시도의 무더기 실패는 vite dev 콜드 트랜스폼 타임아웃 — 웜업 후 재실행 ⑨ 미니맵 도입 후 `.ol-viewport canvas` 는 2개 — E2E 로케이터 `.first()`. 3커밋(`17f873a`·`f5e851e`·`cd3f0de`).
>
> **환경 메모(#099 갱신)**: E2E=Docker postgres→serve(env DATABASE_URL·JWT_SECRET·OTA fixture·BOOTSTRAP admin/admin)→playwright(vite 자동). openapi 재생성=`cargo run -p probe-solution-server --bin openapi > servers/solution/openapi.json`+`npm run gen:api` — **DTO/스키마 추가 시 재생성 필수**(드리프트 가드 테스트가 잡는다, #099에서도 실제로 잡힘). 마이그레이션 추가 시 lib `MIGRATION_COUNT` bump. **신규**: ① `cargo test` 전에 백그라운드 `serve.exe` 를 반드시 종료(파일 잠금으로 링크 실패) ② E2E 에서 OL 폴리곤 그리기는 **클릭 사이 간격 필수**(연속 클릭을 브라우저가 더블클릭으로 병합) ③ **도구 전환 후 힌트 문구를 기다린 뒤 클릭**(첫 클릭이 Draw 부착 전에 떨어져 정점 유실) ④ 캔버스 클릭 좌표는 boundingBox **비율**로(고정 px 는 폭 좁은 실행에서 바깥) ⑤ MUI `Tooltip` 은 접근성 이름을 주지 않는다 — 아이콘 버튼엔 `aria-label` 필수. **React 교훈**: setState 업데이터 안에서 다른 setState 를 호출하지 말 것(업데이터 재실행 시 이중 적용) — 맞물린 상태는 `useReducer` 로.
>
> **✅ #099 완료 — TASK-059A 편집기 tracer + ADR-024 + layouts→maps.** ADR-024 3층 명명(배경/`Map`/레이아웃) → #097 D1 해소, 서버·클라 전면 리네임(별칭 없음). 유지 판단 2건 = `layout_integrity_passed`(합성 무결성 검사) · `WorldPackManifest.layout_id`(공유 크레이트·팩 해시 구성요소라 개명 시 기존 해시 무효화). 서버 `overlays`(0020) 단일 문서 GET/PUT·행없음=version 0·draft 전용 SQL 가드·구조검증 422. 클라 `features/layout/*` OL 최초 실채택. **ZoneTaxonomy 캐노니컬 개정**(제약종류축→운영용도축, Master 결정 — 원인은 AI 브리프가 캐노니컬 미확인). 5커밋.
>
> **🆕 #097 리뷰 백로그(전체 흐름 코드리뷰 이월 11건):** B1 users·승인 audit 기록(HIGH) · B2 layouts.created_by 토큰 유래(HIGH, #096 근본) · B3 audit ip_address 죽은컬럼 · B4 WI 액션 If-Match · C1 서버 8종 CRUD 스캐폴드 · C2 MasterFormDialog 래퍼 · C3 CrudTable 제네릭 · C4 경로 타입/레지스트리(A1 근본) · D1 layouts↔map ADR · D2 DTO 접미사 통일 · D3 EditStep 이름 분리 · D4 소소. **B1·B2 = 관제 상세 전 Forge 세션(TASK-154 묶음) 권장.** 상세 = 세션 로그 #097.
>
> **✅ #097 완료 — 기준정보 전체 흐름 코드리뷰 + 버그 2건 수정.** 흐름 골격 건강 판정(codegen 드리프트 0·ETag/Paged 균일·SQL 가드·폼 미표시 필드 보존 일관). A1(`JobTemplatesView` 잘못된 엔드포인트→PackRef 팩 영구 미노출)·A2(WI update가 zone_binding NULL 소실, #096 동형) 수정 + 회귀 2건. 나머지 백로그. 검증 클라 vitest 67·E2E 16/16·서버 실DB 전체 그린.
>
> **✅ #096 완료 — 기준정보 잔여 2종 Done → 9/9 완결.** 배경=순수 클라 얇은 카탈로그(`BackgroundsView`, layouts+world_pack 계보, 임포트·미리보기·편집기 이연). 작업양식=풀스택(migration 0018·`job_templates.rs` 구조검증·`MissionSkeletonEditor` tracer 스텝 Primitive/PackRef). 통합 Sage HIGH 1(배경 created_by 소실→`originalCreatedBy` 보존). 검증 클라 vitest 67·서버 실DB 전체·E2E 15/15. **이월**: 서버 layouts→maps 리네임·PackRef Approved 서버 검증·layouts delete FK 가드·작업양식 시각 DAG(TASK-146).
>
> **✅ #095 완료 — TASK-137 작업지시서 클라 Done (서버+클라 통합 Sage Pass).** 클라 신규 5종(`workInstructionMeta`·`ApprovalWorkflowHeader`·`InstructionStepEditor`·`WorkInstructionDetailPanel`·`WorkInstructionsView`)+라우트+i18n 3언어+E2E 라이프사이클. 리스트=useCrudResource / 생성·상세·액션·삭제=apiClient(PackDetail 중첩). **통합 Sage: 서버 delete FK 순서 버그(#094 스코프 B) 수정**(스텝 먼저 삭제+crud.rs 204 가드)+생성/clone 최신순 스냅. 검증 클라 vitest 67·E2E 13/13·서버 실DB 전체 그린. 이월(§F)=required_capabilities·승인이력 UI·계보 패널·첨부(스코프 A)·zone_binding.
>
> **#094 완료 — 기준정보 잔여 스위프(조직) + 작업지시서 서버 + 콘텐츠 모델 확정.** **TASK-155 조직**(풀스택 Pattern A, Sage 결함 0) + **TASK-137 서버**(스코프 B — 승인 워크플로우·SHA-256 해시·BR-SOL-08 계보 자동 비활성·family_id migration 0017·Draft 전용 편집). 검증 그린. **작업지시서 콘텐츠 모델**: 시안 리뷰·논의 → **리치=작업지시서/구조 스텝=작업양식**(§F), "이행 가능=활용 조건 합성"(Capability 한 축), required_capabilities·활용 조건 = 관제 이월. 커밋 4개 로컬(f8d796d·42bf1e2·915cef9·4731022). **환경 메모**: E2E 기동=Docker postgres→캐시/재빌드 serve(env DATABASE_URL·JWT_SECRET·OTA fixture)→playwright. openapi 재생성=`cargo run -p probe-solution-server --bin openapi > openapi.json` + `npm run gen:api`. **fmt/clippy 검증 시 `| tail` 파이프 exit 오독 주의**(FMT_EXIT 별도 확인). 상세 = 세션 로그 #094.
>
> **① TASK-151 (Master 지시 #090 — 058E 착수 전 먼저):** CI 전 잡의 "Node.js 20 is deprecated" 경고 선제 대응. `.github/workflows/ci.yml`: checkout v4→v7 · cache v4→v6.1 · setup-node v4→v7. **`arduino/setup-protoc`는 v3이 최신인데도 Node 20 → 상향 불가**(3안 = 경고 수용/SHA 핀/protoc 수동 설치). 지금은 경고일 뿐이나 강제 실행이 끊기면 5잡 동시 붕괴. 수락 = develop CI 5잡 그린. 상세 = `task_registry.md` TASK-151.
>
> **② TASK-058E(솔루션 라이프사이클 뷰).** 솔루션 목록/상세(구성·로봇배정·정책·실행이력 탭) + Promotion Gate(Layout Integrity) + 복사(clone) + VersionLineagePanel(J2 시안, 버전 계보). ADR-020 핀 통일 상태 모델(Draft→Live⇄스위칭→Retired). 신규 패턴(탭 상세·게이트 체크리스트) → JIT 시안 확인 판단([[design-mockups-always-ask]]). 구현 전략 §13: 로그인✅→기준정보(사용자✅·장비✅·SW✅·로봇✅·페이로드✅; 조직·배경·작업지시서·작업템플릿 미착수)→**솔루션(지금)**→관제.
>
> **#090 완료 — TASK-058D Done.** Master 결정: JIT 시안=기존 임포트 → RobotMasterDetail 캔버스가 DesignSync(design-system 타입) 밖 확인 → **스펙+디자인시스템 토큰 진행**. 서버 4종 완비라 **순수 클라**: RobotsView(능력 Chip Autocomplete·factsheet)→RobotInstancePanel(model_id 필터) · PayloadsView(instance_tracking 게이팅)→PayloadInstancePanel(payload_id 필터) + CrudTable onRowClick/selectedRowId + InstanceRuntimeLink(§10.5, 헤더="운영"). **초기 위치 시드 pose 영속은 서버 확장 이월**(robot_instances에 필드 부재, §11.3 = 운영 딥링크). 클라 build/lint/**vitest 67**·E2E 8/8(신설 2, Docker+캐시 serve 실서버) 그린. **Sage /code-review high 9건 전건 반영** — 능력 비문자열 보존(`capabilityList.mergeCapabilities`)·max_usage int32 검증·액션 셀 stopPropagation·freeSolo 중복제거·추적off 경고·`useMasterDetailSelection` 추출·CrudTable title 옵셔널. 선택 수명 1건은 디바운스 레이스 유발로 되돌림(원 finding 과대평가). 이월 = seed_pose 서버필드(Forge)·override 동적폼·레이아웃 공통화(3번째 뷰).
>
> **#089 완료 — TASK-058C Done (Sage Review 반영).** Master 결정 4건(스코프=단순 CRUD·스키마=서버 제공·시안=프롬프트→제작·AGENTS.md 그대로 커밋). 신설: `GET /equipment-types`(스키마 SSOT — Charger/Conveyor 정의, 나머지 null=JSON 폴백, `x-unit`/`x-field-order`) · `schemaSpec`+`SchemaFields`(공용 동적 폼) · SwPackagesView+업로드 다이얼로그(`apiClient.postForm`) · 공통 훅 3종(useCrudGridModels/useDebouncedCallback/patchFilter) · `e2e/helpers.ts`+E2E 3종(SW 성공 경로 = **서버를 픽스처 OTA 키로 기동해야 돔**, playwright.config 헤더). Sage 8건 반영(스키마 레이스 게이트·타입 원문 유지·422 구분·JSON 재시드·파일 재선택·enum 보존·256MiB 마진·no-op 필터). 리뷰 이월 = CrudFormDialog 슬롯화·서버 target 허용목록(Forge)·schema minimum 매핑·레거시 숫자 완화 — 세션 로그 #089. 종반 등재 = **TASK-149**(서명 발급 CLI+키 관리) · **TASK-150**(배포 개방성 — 매니페스트+신뢰 모델, Master=타사 SW 수용 지향).
>
> **#088 완료 — TASK-058B Done (Sage Review 반영).** Master 결정: IA-Q1=`users:manage` 신설 · 시안 생략 · 기본 Active 필터. Master 지시: **부트스트랩 admin/admin**(활성 admin 부재 시만 시드 — 리뷰 반영으로 재시드 백도어 차단+마지막 admin 삭제 복구) + **예약 사용자명**(admin+역할명 4종, 대소문자 무시, keep-own-name 정확 일치만). 신설: `client/e2e/` Playwright 하네스(`npm run e2e`, 서버 선기동 필요 — config 헤더에 절차) + useCrudEditDialog + CrudTable editableRow/deletableRow(컨텍스트 액션 셀) + useCrudResource initialQuery/함수형 setFilters. **E2E 발견 실버그**: sidebarOpen:true → 안 보이는 Drawer Modal이 #root aria-hidden(접근성 전체 소실) → uiSlice+SideNav 근본 수정. 리뷰 이월 = E2E storageState·서버 자기삭제/마지막 admin 가드(Forge)·예약명/비번정책 계약화·서버 발행 권한(장기).
>
> **#087 후반 완료 — TASK-058A 구현(Review).** Master 결정: **G1 계약 = 스키마 우선**(utoipa → `servers/solution/openapi.json` → `npm run gen:api` → `generated.ts`; coding_convention "API 계약" 절) · **라우트 = `/master/*` 확정**(IA-Q4). 서버 `page.rs`(Paged·ListSpec 화이트리스트·400)+ETag/If-Match(412) → 11종 전환+8종 ETag+`list_contract.rs`, **실DB 47 tests**(Docker postgres 기동). 클라 `useCrudResource`+`CrudFormDialog`/`ConfirmDeleteDialog`(+스토리)+CrudTable 컨트롤드+SideNav 3섹션+전 노드 라우트+`solution` ns(3언어)+**EquipmentsView**(트레이서 불릿). build/lint/vitest 50 그린. deps: utoipa / rhf·zod·resolvers·openapi-typescript. 이월: 브라우저 E2E(058B)·VersionLineagePanel 구현(배경/WI/SW 뷰)·JSON 동적 폼(058C)·시안 "능력"→"기능" 라벨(극경미).
>
> **#087 완료 — TASK-141 Done (캐노니컬 반영).** ① `ia_map.md` v1.0 전면 개정(구 #078 Draft 대체 — 3섹션 사이트맵·SideNav 트리·RBAC·데이터소스·패턴 매핑·열린 항목 IA-Q4~7) ② `ui_spec` v2.0(§2 IA 3섹션+AppBar 탭 폐지 · §3.1.1 기준정보 패턴 카탈로그 · §3.1.2 핀 통일 라이프사이클 · §3.1.3 배포 하이브리드 · §3.1.5 비교 이동 · §3.2 관제 개편(§3.2.0 라이브 셀렉터) · §3.5 규칙 뷰 신설 · §4 편집기=배경 핀+오버레이 · §7.1 RBAC 갱신) ③ `domain_model` v1.2(Map(배경)이 Layout 대체 · Solution=핀 합성+승격 축 · Organization/JobTemplate/MissionGroup 신설 · OrderPattern 소유 HostSim→Solution · StepKind · RunBundle 핀 매니페스트 · OQ-DM-008/009 이월) ④ adr_registry 020/021/022 반영 완료 표기 ⑤ task_registry 141 Done + 058A 비고 갱신, project_state 구시효 "다음 시작점" 2건 정리. 코드 변경 0.
>
> **#086 완료 — 1차 뎁스 시안 완성 + 게이트 해제.** A: #085 이월 해소(수정 5건 확인 + §11 확정 3건 + Claude Design 파일 18종 정리). B: 미제작 6종(규칙/분석/솔루션 관리/비교/승격/배포) 프롬프트→제작→전수 리뷰 클린 + §12 확정(벤치마크=비교, 배포=하이브리드, 조직=용도 중립 라벨) + 다듬기 4건 재검증. C: 구현 전략 §13 + TASK-141 게이트 해제. **로그인 이후 1차 뎁스 16페이지 완성.** 코드 변경 0.
>
> **#084 완료 — A(CI 정식 수정 TASK-147/148, 커밋·CI그린) + B(대량 디자인 이터레이션).** B: AppShell 메뉴 완결성 점검 → ADR-020 축4·5 **핀 통일** 본문 개정 · SideNav 확정(운영=관제·규칙·분석 / 기준정보 9종=조직·사용자·배경·로봇·장비·페이로드·작업지시서·작업템플릿·SW) · 규칙=솔루션 소유·운영 배치(셀렉터 필수, §1 근거 3접근모드) · 조직=그룹 라벨(테넌시 파킹) · 기준정보 UI 패턴 카탈로그(§10, 2 아키타입)→TASK-058A 입력 · 배경 라벨=역할 기반 · 9종 시안 프롬프트 · KB #12. 결정 누적 = `design_decisions §7~10`.
>
> **#083 완료 — 작업 명령 도메인 설계.** 디자인 이터레이션 중 관제 메뉴 검토 계기로 작업/작업지시서 도메인을 설계: 유즈케이스 31종 · 폭발반경 스캔(재작업 거의 없음, 기존 3-tier+캐노니컬 ~80% 보유) · 도메인 모델 초안(델타: 확장 E1~4/신규 N1~3) · **ADR-021(L0~L4 레이어링·3-tier 채택)/ADR-022(크로스맵)/ADR-002 Amendment(factsheet)** · 도메인사전 8종 · 정합 백로그 TASK-142~146 등재. **도메인 모델 초안은 "큰 줄기 확정, 속성은 구현 때 다듬기"로 두고 캐노니컬 편입은 TASK-141 게이트.** 문서: `task_command_*`(4종). 코딩 없음.
>
> **#081 — 디자인 이터레이션 모드.** 시안 임포트·리뷰 → SideNav IA 3섹션(운영/솔루션/기준정보) + 관제 뷰(라이브 셀렉터 + 운영현황 통합 타임라인). 확정분은 `design_decisions_solution_client.md` 누적. [[ms007-design-iteration-gate]]

0. ~~(구 모드) 디자인 이터레이션~~ — **#086 종료.** 시안 임포트 루프는 JIT로만 유지 ([[claude-design-designsync]], [[design-mockups-always-ask]])
1. ~~TASK-141~~ — **Done (#087).** 캐노니컬 = ia_map v1.0 / ui_spec v2.0 / domain_model v1.2.
2. **(#088 첫 작업) TASK-058A — 공통 CRUD 프레임 + 기준정보 셸** — ⓪ JIT 시안 2장(CRUD 폼 프레임·버전/승인 계보, Master 제작) ① 서버 페이지네이션 계약(G1) ② `useCrudResource` ③ 폼 다이얼로그(rhf+zod) ④ CrudTable 정렬/필터 ⑤ 기준정보 셸(SideNav 3섹션 + `/master/*` 라우트 확정 + `solution` i18n). 클라 공통 기반(apiClient+CrudTable+RBAC+i18n+AppShell) + dev 프록시(`/api`→:8080) 완비.
2. **TASK-137(work_instructions)** 후속 — AGI 해석형 상세 가이드(승인/해시/콘텐츠 UX).
3. **환경:** dev 데이터티어 = `deploy/` compose(postgres, Docker Desktop). serve env: `DATABASE_URL`·`OTA_PUBLIC_KEY`·`JWT_SECRET`(≥32B)·`PROTOC`·부트스트랩 `BOOTSTRAP_ADMIN_USERNAME/PASSWORD`. 프론트 = Windows nvm node v24([[frontend-build-via-wsl]]).
4. **저심각 이월(TASK-136 후속):** for_tests 게이팅(cfg/feature), refresh 토큰 revocation(token_version, 비번변경 시 무효화), 401 자동 refresh 인터셉터, users list 페이지네이션.
2. **(#076 완료)** Claude Design(DesignSync) 연동 + 로그인 핸드오프(`1104755`). claude_design MCP는 local 스코프 등록(OAuth 인증만 남음). 프론트 빌드는 Windows nvm node([[frontend-build-via-wsl]]).
3. **환경:** Rust(stable-msvc)+protoc 설치됨. `--workspace`/`--features serve` 빌드 시 `$env:PROTOC` 필요. SAC off 확정(#071, 클린 풀빌드 그린). WSL Ubuntu CI 사전검증 환경 보유([[wsl-ubuntu-ci-verify-env]]).

---

## 최근 결정/작업 메모

> 최근만. #061~#031 상세는 [state_archive.md](../../../06_evolution/state_archive.md) `최근 결정/작업 메모`.

- **#098 (2026-07-18)**: **맵 엔진 결정 세션.** 브리핑 3택 중 TASK-138 착수. **Master 질문이 결정 이력의 반전을 드러냄**: 개념설계 SDD §7.6.2(OpenLayers 선정)를 tech_stack(2026-03-31)이 **ADR 없이 MapLibre로 뒤집음** — 그 날짜가 공개 문서화된 Claude Code 품질저하 구간 중앙, git 2026-05 중단과 정합. **비교형 스파이크(격리 dev 하네스, Playwright 실측)**: 정합(OL 비지리 m CRS·z0~z9·편집 내장 우세) + 성능(실규모 40k/30k AOI = OL 컬링 47·Canvas2D 40·MapLibre 61, render-all만 OL 저조=비현실). **핵심 통찰**(Master의 C# 기억): 정적 콘텐츠=래스터 타일 피라미드(두 엔진 동등, ui_spec §5.2)라 "7만 live 벡터" 시나리오 자체가 비현실. **결정=OpenLayers 단일**(편집기+모니터링; 분리는 유지보수 이중화로 기각). **정정 3건**: 대형 사례=다른 엔진(웹엔진 아님)·prior-art=패턴 실증만 / 커밋문서 고객사명 금지→익명화([[no-customer-names-in-records]]) / 결정범위=실내 비지리 CAD(실외 GPS면 MapLibre 유리, 재평가 트리거). 산출=ADR-023·tech_stack·registry·task_registry·maplibre-gl 제거·스파이크 폐기(tsc·lint·build 0). 2커밋(6bfebce·7491323). **교훈**: 스택 결정을 뒤집을 땐 실측으로. 품질저하 구간(2026-03~04) 결정 코호트는 재검토 후보([[map-engine-decision-suspect]]).
- **#096 (2026-07-18)**: **기준정보 잔여 2종 Done → 9/9 완결 세션.** 브리핑→"기준정보 잔여 시작"→병렬 Explore 2(서버/설계)로 배경=서버 완비·작업양식=서버 부재 판별→**우려 1회(RSK-014: 배경 핵심이 MapLibre 스파이크 게이트)**→스코프 4택(Master=옵션1)→Plan 승인→구현. **배경 얇은 카탈로그 관용구**: 서버 완비(layouts+world_packs) 위 순수 클라, world_pack 계보=`useWorldPacks` 재사용 읽기전용, 이연 배너로 스코프 명시. **작업양식 풀스택**: 조직(TASK-155)과 동형 + JSONB mission_skeleton, tracer 스텝 에디터(#095 `InstructionStepEditor` 위·아래 이동 재사용), PackRef=Approved 팩 셀렉트(존재성 서버 검증은 이월). **교훈 반복**: 마이그레이션 추가 시 lib `MIGRATION_COUNT` bump(clippy `doc_markdown`=`job_templates`/`PackRef` 백틱). 통합 Sage 자체 8앵글이 배경 created_by 소실(058D 보존 규칙 위반) 발견·수정. 다음(#097)=미정 3택.
- **#095 (2026-07-18)**: **TASK-137 작업지시서 클라 Done 세션.** 브리핑→승인→W1 시안 프롬프트→재제작·리뷰 클린→구현. 마스터-디테일(수직 스택 관용구)+승인 워크플로우(BR-SOL-08 확인)+리치 스텝(위·아래 이동 재정렬)+생성 다이얼로그. **임피던스 정합 관용구**: 리스트만 useCrudResource, 생성/상세/액션/삭제는 apiClient 직접(서버 create/get이 PackDetail 중첩이라 CRUD 프레임의 평면 T와 어긋남). **통합 Sage(자체 8앵글)가 #094 서버 결함 발견**: `delete`가 팩→스텝 순서라 FK 위반(스텝 있으면 삭제 불가) — 스텝 먼저 삭제로 수정, crud.rs cleanup에 204 단언 추가(원 테스트가 상태 미단언으로 놓쳤음). MEDIUM: 생성/clone 자동선택이 재정렬 시 페이지 밖→편집기 미개방 → setSort 최신순 스냅. **교훈**: 실서버 E2E가 단위/통합 테스트가 못 본 FK 순서 결함을 잡았다(스텝 없는 팩만 삭제 커버됐던 갭). 다음(#096)=미정 4택.
- **#091 (2026-07-16)**: **Fable 5 아키텍트 리뷰 세션.** 브리핑(TASK-151→058E 제시) 후 Master가 리뷰 모드로 전환. **Master 결정 = 평가 기준 "계획 등재분은 OK"** → 잔존 갭 2건만 조치: TASK-152(ports API 표면 경화 — KB #13 "YAGNI 예외=API 형태 속성" 근거, OQ-DM-002 해소 경로) · TASK-153(Fleet 실시간 계약화 — `FleetUpdate` openapi 밖·`/fleet?robot=` 죽은 딥링크). 문서 정정 4건(domain_model v1.3 — #087 때 §1 누락 발견 / ADR-019 B·D stale / tech_stack MQTT / MS-002 주기). **트리거 알림: TASK-138·139 도래 중 — 058E 전후 착수 판단.** 다음(#092) = TASK-151 → 058E 그대로.
- **#090 (2026-07-15)**: **TASK-058D 로봇·페이로드 Pattern B 세션.** 브리핑→"진행하자"→Plan(서버 4종 완비 발견=순수 클라)→JIT 시안 결정 2건(기존 임포트→캔버스 DesignSync 밖→스펙+토큰)→구현. 신규: RobotsView·RobotInstancePanel·PayloadsView·PayloadInstancePanel·InstanceRuntimeLink + CrudTable 행선택 확장 + 라우트 2 + i18n 3언어 + E2E 2. **마스터-디테일 구현 관용구**: 인스턴스 패널을 `key={parent.id}`로 렌더 → useCrudResource 초기 필터(model_id/payload_id)가 부모 전환마다 재고정(effect 불필요). **AI 스코프 판단(우려 표명 없이 tracer)**: robot_instances에 seed_pose 없음 → 초기 위치 영속 이월, 운영 딥링크로 대체. 검증 클라 59·E2E 8/8. Sage 리뷰는 미실행(다음 후보). 코드 커밋 대기.
- **#087 (2026-07-14)**: **TASK-141 완료 세션 (캐노니컬 반영, 문서만).** design_decisions §1~13 + ADR-020/021/022 → ia_map v1.0(3섹션 IA — 신규 열린 항목 IA-Q4 라우트 확정/IA-Q5 규칙 라벨/IA-Q6 플릿 전역 큐/IA-Q7 SW 라벨) · ui_spec v2.0 · domain_model v1.2. 도메인 모델 주요 변화: **Map(배경) 애그리거트가 구 Layout 대체**(버전 불변+해시), **Solution = [배경 핀+Overlay+TrafficPolicy+규칙+배정+SW 핀] 합성 소유자**(PromotionState 승격 축 신설), **Organization**(용도 중립 라벨)·**JobTemplate**·**MissionGroup/CompositeRobot** 신설, **OrderPattern 소유 HostSim→Solution 이관**(HostSim=Generator), Task **StepKind{Primitive|PackRef}**, RunBundle=**핀 매니페스트**(Draft·Live 균일). 데이터모델 상세 이월 = OQ-DM-008/009. 잠정 값(058A 확정): `/master/*` 라우트·i18n 키·규칙 노드 권한. 코드 변경 0.
- **#086 (2026-07-14)**: **1차 뎁스 완성 + 게이트 해제 세션.** #085 리뷰 결과 반영 확인(수정 5건, 결정위반 0) → 신규 관찰 3건 확정(§11: 배경 미리보기=배경만 / 딥링크 헤더 "운영" / "실측"=런타임→"초기 위치") → Claude Design 정리 18파일(빈 파일·쇼케이스 래퍼 6·구 IA SolutionHub+HubCard·탐색 잔재·스크린샷) → 미제작 6종 프롬프트 제작·전달 → Master 제작 후 전수 리뷰(§12: 벤치마크 비교=솔루션>비교 / **배포=하이브리드**(소속 솔루션 칩·필터+"솔루션에서 채우기") / **조직=용도 중립 그룹 라벨**(고객사 고정 아님, 계층은 파킹)) → 다듬기 4건(GatePanel props·레이더 3축·핀 버전 연동·"기능" 통일) 재검증 완료 → **구현 전략 §13**(순차 구현+JIT 시안, 2차 시안 전량 선행 ✗) → **TASK-141 게이트 해제(다음 세션 착수)**. 2차 백로그 트리 34건(★14) 세션 로그 기록. 코드 변경 0.
- **#084 (2026-07-08)**: **A(CI) + B(디자인 이터레이션 대량).** A: TASK-147(vitest chromium)·TASK-148(brake 테스트 heartbeat 결정론화) 커밋·push·CI 전잡 그린. B: AppShell 왼쪽 메뉴 적절성 검토가 근본 논의로 확대 → **ADR-020 축4·5 핀 통일 본문 개정**(구현 전이라 Amendment 아닌 직접 개정, KB #12-(1)). SideNav "3섹션=3서버"→**3접근모드** 재정식화(규칙 소유≠섹션 노출 계기). **규칙**=솔루션 소유·운영 배치·셀렉터 필수·Run Bundle 핀. **조직**=그룹/식별 라벨(격리 아님, 테넌시 파킹, 시뮬 서버 고객 데이터셋 그룹화 근거). **배경** 라벨=역할 기반(소스/표현 중립). **기준정보 UI 패턴 카탈로그**(§10): 2 아키타입(A 단일/B 레퍼런스+인스턴스)+2 서브(버전계보/인스턴스 딥링크), 기준정보=존재/운영=런타임. RobotMasterDetail=Pattern B 레퍼런스 확인. 9종 시안 프롬프트 작성(2 베이스+엔티티 스펙). 문서: ADR-020·design_decisions §4/5/7~10·adr_registry·KB #12. 코드 변경=CI 2건뿐.
- **#083 (2026-07-08)**: **작업 명령 도메인 설계 세션.** 관제 메뉴 검토 → "작업/작업지시서=기준정보?" 논의 → 작업(Order/Mission)=운영 / 작업지시서(Pack)=기준정보 분할. Capability(ADR-002)↔Task type↔Pack 체인 + 고정작업(primitive)/지시작업(pack-ref) 축. VDA5050 **3.0** 확정을 L0 경계로, 우리 도메인 L1~L4. 다중스텝/군집/크로스맵 유즈케이스로 stress test → **UC 31종 카탈로그**. **폭발반경 스캔**(병렬 Explore 3전선): 재작업 거의 없음 — ADR-002 Capabilities·Task DAG·payload_instances·work_instruction 스키마·ResourceLease(Elevator)·VDA5050 "3.0" 스탬프 이미 존재. **AB-7 해소**: 실코드 확인 → 기존 `Order`/`Mission`/`Task` 3-tier 채택, 새 JobOrder 폐기, 신규는 JobTemplate+MissionGroup만. 캐노니컬 domain_model이 이미 ~80% 보유. **ADR 3건 승격**(021 레이어링/022 크로스맵/002 Amendment) + 도메인사전 8종 + 정합 백로그 TASK-142~146(AB-4→137 흡수). 4문서 신규. 코드 변경 0. Master 방향: 포괄 모델 지금 수립(v1 최소화 아님), 도메인 초안은 이대로 두고 구현 때 다듬기.
- **#082 (2026-07-08)**: 분석 결과 중 즉시 적용 가능한 1/3/4 항목 반영. MS-007 registry/detail 상태를 In Progress로 정합화하고 TASK-057 Done(#076)을 반영. `verification_evidence.md`에 EV-001~006 추가(cargo test/fmt/clippy, client build/lint/Vitest, Storybook build, WASM 로컬 deferred). CI client job에 `npx vitest run` 추가. `npx vitest run` 재검증 통과(9 files / 44 tests). 코드 기능 변경 없음.
- **#081 (2026-07-06)**: **디자인 이터레이션 모드 진입.** #080 ADR-020 후, TASK-141 착수 전 시안을 계속 다듬기로. 시안 임포트(AppShell·OperationsPanel)·리뷰 → **SideNav IA 재설계**: 대분류 `기준정보/솔루션/배포`의 이질감 → **운영/솔루션/기준정보 3섹션**(비클릭 헤더·균일 뎁스·빈도 내림차순)로 확정. 근거 = 클라=3서버(솔루션/관제/로봇) 인터페이스. "현장" 단어 배제. **관제 뷰**: 라이브 셀렉터 바(라이브 복수=CAD당 1개) + **운영현황 통합 타임라인**(오더·미션·알람=이벤트 스트림 / 로봇=상태 로스터). **충전=로봇 필터 흡수, 트래픽/충전소/상세KPI=후속, 실시간KPI=선택, "맵/CAD" 네이밍.** 확정분 → 신규 `design_decisions_solution_client.md`(Log). **TASK-141 게이트 = Master 명시 신호.** 코딩 없음. [[ms007-design-iteration-gate]]
- **#080 (2026-07-03)**: **시안(Claude Design "프로브") 검토 세션.** TASK-058A 착수 전 Master가 만든 시안을 DesignSync로 임포트·검토 → **맵/레이아웃 누락** 발견 계기로 솔루션↔레이아웃 도메인 재정련. **ADR-020 Accepted**: ① 하이브리드 레이아웃(배경 CAD+CRS=전역 기준정보 공유참조 / 오버레이=솔루션 소유) ② 재사용=복사(clone) ③ 트래픽=독립 축 ④ 현장당 단일 라이브 + 게이트=전환 관문(롤백=직전 번들) ⑤ Draft=최신참조 / Live=게이트시점 얼린 **불변 Run Bundle(World Pack)** → 무음 전파 소멸 + Replay 아티팩트 공짜 ⑥ 배경 버전 불변+해시 핀(GB 복제 회피) ⑦ 게이트 Layout Integrity 추가·"변경 승격 관문" 일반화. 현행 ui_spec(솔루션 전용 레이아웃, Option A)과 상충 → **TASK-141**(스펙/IA/시안 반영) 신설. 데이터모델 상세(오버레이 소유 경계·복사 계보·트래픽 서브엔티티)는 이월. 다음 = TASK-141 → TASK-058A.
- **#079 (2026-07-03)**: **Fable 5 프로젝트 전반 리뷰 세션.** 총평 = 아키텍처 규율·코드 품질 상위권, 핵심 리스크는 코드가 아닌 진행 순서(depth-first). 조치: **RSK-014**(트리거 3종) + **TASK-138/139/140**(트립와이어) + **KB #11**(아키텍처 타이밍 3원칙: 구조는 늦게·핵심 속성은 일찍·계약은 한 곳에). 아키텍처 평가: Probe Variant Hexagonal + Shared Kernel 구조는 이 요구 조합(sim/real 공유+결정론+다중 서버)에 최적 판정 — 관찰 2건(ports/ 외부 소비자 시 semver, core/ 입주 심사 일관성). project_state 드리프트 수정(RSK-010/012 Closed). Change Proposal(tracer bullet 기본값 등 3종)은 미승인 보류.
- **#078 (2026-07-03)**: TASK-058(솔루션 관리 뷰) **분해** → 058A(공통 CRUD 프레임+기준정보 셸)/058B(사용자)/058C(장비·SW)/058D(로봇·페이로드)/058E(라이프사이클). 착수 전 정합에서 클라 공통 기반(apiClient+buildPageQuery·CrudTable·RBAC·i18n·AppShell) 확인 + **갭 G1(서버 list 11종 페이지네이션 부재)** 발견 → Master 결정으로 058A 포함. 이번 세션은 분해 반영만. Master가 **IA/화면설계(와이어프레임) 선행 여부** 제기 → 논의 진행.
- **#077 (2026-07-02)**: MS-007 기능 뷰 착수 전 계획 정합화 논의 → **MS-003이 6/6 종결됐으나 users(auth)·WI packs 미구현**(마이그레이션만 존재) 발견. **TASK-136** Solution 서버 users+JWT auth 구현 + 클라 스텁→실 로그인 교체. **Sage /code-review high(8 finder→9 confirmed)** — 최상위 **전 CRUD 미인증(권한상승)** 등 반영: require_auth 게이팅·user관리 admin-only·env 부트스트랩 admin·잠금 원자화·상수시간 로그인·비번정책·TokenResponse에 user_id+role(/me 왕복 제거). 실 DB 34 tests·클라 그린·스모크(operator→admin 403). develop 3커밋 pushed. work_instruction 도메인 정합(AGI 해석형 상세 가이드).
- **#075 (2026-07-01)**: 문서↔코드 일치성 분석(워크스페이스 52 크레이트 지도 + cargo 실측 대조). Fleet "62 tests(52+10)" cargo로 정확 확인(grep 오카운트 반증). 수정: project_state 활성 산출물 표 MS-003/005/010 stale(Planned→실제 Done) → **표 자체를 registry 포인터화**(중복 drift 제거), MS-004 문구 갱신, ADR-011/014 비고 구경로 정정. 테스트 수 전수검증은 막판 보류.
- **#074 (2026-07-01)**: `.cowork` 다이어트 — `state_archive.md`(Log) 신설, project_state/my_state 과거 서사 바이트 이관(사실 손실 0), task_registry 거대셀 요약, Context Loading Guide 역방향 인덱스, ADR-013 구 트리 정리(Rule 1). 다이어트 커밋 후 세션 종료.
- **#073 (2026-06-30)**: TASK-051 Fleet Server E2E Done(Sage Review Pass) → MS-005 MVP 9/9 종결. `servers/fleet/tests/e2e.rs` 10종(async 5 + sync 5).
- **#072 (2026-06-30)**: TASK-104 Part D — FleetCore 전용 에너지 정책(charger 레지스트리 + ChargeAssignment 상태머신 + sim charge). Essence Human 승인.
- **#071 (2026-06-29)**: SAC off 확정 + 클린 풀빌드 그린. TASK-049(Fleet 조립) Done, TASK-050(Redis Stream) Done, TASK-104 A/B/C(RSK-010·012 Closed).

---

## 이월 항목

- **저심각 후속:** TASK-134 고급 traffic(priority/예약/head-on 데드락), TASK-104 실드라이버(FINETECH/In2Power)·Releasing 타임아웃·opportunity charging, e2e 헬퍼 `tests/support.rs` 추출.
- **TASK-049 리뷰 노트 3건:** task_robot 누수·interrupt send 타임아웃·rate hot-loop (저심각 → TASK-134/135).
- **TASK-130:** probe-adapter-sim struct-level de-sim 잔여 (MS-006).

---

## 참조 세션 로그

> 최근만. #001~#043 전체 표는 [state_archive.md](../../../06_evolution/state_archive.md) `참조 세션 로그`.

| 세션 | 날짜 | 주요 내용 |
|------|------|----------|
| #099 | 2026-07-18 | **TASK-059A 편집기 tracer + ADR-024 명명 + layouts→maps** — 3층 명명 확정·전면 리네임(D1 해소) · 서버 `overlays`(0020, 단일문서·draft가드·422) · 클라 OL 편집기(m CRS·Draw/Modify/Snap·Command Pattern Undo/Redo·5패널·lazy) · ZoneTaxonomy 캐노니컬 개정 · 브라우저 구동이 실결함 3건 발견. 서버 72·클라 67·E2E 19/19. 5커밋 |
| #098 | 2026-07-18 | **맵 엔진 결정 → ADR-023 OpenLayers 단일 엔진** — 비교형 스파이크(정합·성능·통합 다축 실측): OL 비지리 m CRS·편집 내장 우세, 성능은 래스터타일+컬링으로 동등(AOI 40~47fps). MapLibre 반전(2026-03-31 ADR부재, 품질저하 구간) 정정. maplibre-gl 제거·스파이크 폐기·RSK-014 ① 해소. 2커밋 |
| #096 | 2026-07-18 | **기준정보 잔여 2종 Done → 9/9 완결** — 배경 얇은 카탈로그(순수 클라, world_pack 계보) + 작업양식 풀스택(migration 0018·`job_templates.rs`·`MissionSkeletonEditor` tracer). 통합 Sage created_by 소실 수정. 클라 vitest 67·서버 실DB 전체·E2E 15/15. 다음=미정 3택 |
| #095 | 2026-07-18 | **TASK-137 작업지시서 클라 Done** — 마스터-디테일+승인 워크플로우+리치 스텝 5종+i18n+E2E 라이프사이클. 통합 Sage: 서버 delete FK 순서 버그(#094 스코프 B) 수정+생성/clone 최신순 스냅. 클라 vitest 67·E2E 13/13·서버 실DB 전체 그린. 다음=미정 4택 |
| #091 | 2026-07-16 | **Fable 5 아키텍트 리뷰** — 계획 필터 판정 "계획-코드 정합" · TASK-152/153 등재(트리거 게이트) · 문서 정정 4건(domain_model v1.3 등) · KB #13 · TASK-138/139 트리거 알림. 다음 = TASK-151 → 058E |
| #090 | 2026-07-15 | **TASK-058D Done** — 로봇·페이로드 Pattern B 마스터-디테일 신설(순수 클라·서버 변경 0)·CrudTable 행선택 확장·InstanceRuntimeLink(§10.5)·E2E 2종 신설. JIT=스펙+토큰(캔버스 DesignSync 밖). Sage 9건 전건 반영. 클라 67·E2E 8/8. 다음 = TASK-058E |
| #089 | 2026-07-15 | **TASK-058C Done** — 시안 J3/J4 리뷰 클린 · 장비 동적 폼(서버 스키마 SSOT)·SW 업로드(서명 검증)·공통 훅 3종·E2E 3종 신설(픽스처 키 실서명) · Sage 10건 확정·8건 반영. 다음 = TASK-058D |
| #088 | 2026-07-15 | **TASK-058B Done** — 사용자 뷰·users:manage·useCrudEditDialog·Playwright E2E 신설(aria-hidden 버그 발견) · 부트스트랩 admin/admin+예약 사용자명 · Sage 10건 반영. 다음 = TASK-058C |
| #087 | 2026-07-14 | **TASK-141 Done**(캐노니컬 3종) + JIT 시안 2장 + **TASK-058A Done**(공통 CRUD 프레임+셸, Sage /code-review high 반영 — 원자 If-Match·version ETag·타입형 필터·스윕 테스트·openapi 드리프트 가드). 다음 = TASK-058B |
| #086 | 2026-07-14 | 1차 뎁스 16페이지 완성(신규 6종)·전수 리뷰 클린 · §11~13 확정(배경 미리보기=배경만·운영 헤더·초기 위치·벤치마크=비교·배포 하이브리드·조직 중립·구현 전략 JIT) · Claude Design 18파일 정리 · **TASK-141 게이트 해제** |
| #085 | 2026-07-09 | 기준정보 9종+AppShell 시안 리뷰 — 지적 10건 도출(#086에서 해소) |
| #084 | 2026-07-08 | A: CI 정식 수정(TASK-147/148 커밋·그린) / B: AppShell 메뉴 → ADR-020 핀 통일 개정 · SideNav 확정(운영3+기준정보9) · 규칙=솔루션소유·운영배치 · 조직=그룹라벨 · 기준정보 패턴 카탈로그 §10 · 9종 프롬프트 · KB #12 |
| #083 | 2026-07-08 | 작업 명령 도메인 설계 — UC 31종·폭발반경·도메인모델 초안 · ADR-021/022/002A · 도메인사전 8종 · 정합 백로그 TASK-142~146 |
| #082 | 2026-07-08 | MS-007 상태 정합화 · verification_evidence EV 승격 · CI Vitest 추가 |
| #081 | 2026-07-06 | 디자인 이터레이션 진입 — 시안 임포트·리뷰 → SideNav IA 3섹션 + 관제 구조 확정 · design_decisions 로그 신설 · TASK-141 게이트 |
| #080 | 2026-07-03 | 시안 검토 → ADR-020(Layout/Solution/Bundle) 결정 + TASK-141 신설 |
| #079 | 2026-07-03 | Fable 5 전반 리뷰 → RSK-014 + TASK-138~140(트립와이어) + KB #11(타이밍 3원칙) + state 드리프트 수정 |
| #078 | 2026-07-03 | TASK-058 분해(A~E) + registry/milestone/state 반영 · 갭 G1 발견 · IA/화면설계 선행 논의 |
| #077 | 2026-07-02 | TASK-136 Solution 서버 users+auth + 클라 실 로그인 + Sage 리뷰(9 findings) 반영 → develop 3커밋 pushed |
| #075 | 2026-07-01 | 문서↔코드 일치성 분석 + 활성 산출물 표 포인터화 + ADR-011/014 경로 정정 |
| #074 | 2026-07-01 | `.cowork` 문서 다이어트 + ADR 번복 잔재 정리 + 포인터 가이드 업그레이드 |
| #073 | 2026-06-30 | TASK-051 Fleet Server E2E Done → MS-005 종결(9/9) |
| #072 | 2026-06-30 | TASK-104 Part D — FleetCore 에너지 정책 |
| #071 | 2026-06-29 | SAC off 확정 + TASK-049/050 Done + TASK-104 A~C |
| #068 | 2026-06-25 | MS-003 종결(TASK-017/018/019) |
| #067 | 2026-06-25 | MS-003 착수 — 데이터티어 + TASK-014/015/016 |

- 더 이전(#001~#066)은 `session_logs/` 디렉토리 + [state_archive.md](../../../06_evolution/state_archive.md).
