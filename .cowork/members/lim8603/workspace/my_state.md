# My State — lim8603

> 개인 작업 상태 인덱스 — 내 세션의 AI가 가장 먼저 읽는 개인 문서. **현재 + 포인터만 유지**한다. 과거 세션 누적분은 [state_archive.md](../../../06_evolution/state_archive.md) `## my_state.md 이관분` 참조.

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 이름 | lim8603 |
| 역할 (Role ID) | Master (프로젝트 오너) |
| 활성 Milestone | **MS-005/007/008 병행 — TASK-064 ④-b-②b + ④-c-① Done (#155).** ②b = SoftwareUpdate → 로봇마다 최근접 service_point 핀 주차·hold 미션(1:N, hold=후행 task, Master ⓑ). ④-c-① = **Fleet→Solution 업데이트 준비 신호**(새 방향, 전용 포트 47421 · 코어가 hold 배차 시 방출·serve gRPC 클라·Solution 이 serial 해소·기록·유령 거절). 다음 = **④-c-②**(신호 받아 설치 관통). TASK-169 대기 |
| 마지막 갱신일 | 2026-08-14 (#155 — ④-b-②b + ④-c-①) |
| 참조 세션 로그 | session_2026-08-14_001.md (#155) |

---

## 현재 담당 작업

> 활성/근시일 Task만. 완료 Task 상세는 `04_implementation/task_registry.md` + [state_archive.md](../../../06_evolution/state_archive.md).

| Task ID | 제목 | 관련 Milestone | 상태 | 블로커 |
|---------|------|----------------|------|--------|
| **TASK-059** | **레이아웃 편집기 (배경 핀 + 오버레이 편집)** | MS-007 | **In Progress — 059A·059B-A·059B-B + 스트림 B 심화 D1~D4 Done (#099·#100·#107·#108)** · 잔여=PDF 임포트(배포 형상 결정 선행)·벽 통과 링크 검출·오브젝트 스토리지 — 전부 트리거 대기 · 상세=[tasks/TASK-059.md](../../../04_implementation/tasks/TASK-059.md) | 없음 |
| **TASK-060** | **관제 뷰 (실시간 맵 · 운영현황 · Live Rewind)** | MS-007 | **In Progress — 상세 tracer Done (#109) + 시안 정합·맵 렌더 복원 (#110)** · Live Rewind Done (#119) · **KPI/알람 스트립 Done (#122)** · 잔여 = 오더/미션 다이얼로그(계약 부재) · 복수 라이브(= Solution↔Fleet 라이프사이클, #122 실사) · WebRTC = project_state §이월 B11 | 없음 |
| **TASK-066** | **servers/order-sim (오더 시뮬레이션)** | MS-008 | **In Progress** — 슬라이스 ①~②-b2 + 시뮬레이션 작업 도메인(ADR-043, #135) Done · 잔여 = 발행 모드 B 확산(**B24-원안** 어휘 통일 동반) · **B21 환경 결함 주입**(예약 편집 표면이 전제를 채웠다) | 없음 |
| **TASK-160** | **소프트웨어 세 영역 화면 (패키지 · 릴리즈 · 인스턴스 + agent 발견)** | MS-007 | **In Progress — 슬라이스 0 Done (#145)** · 마이그레이션 **0031**(계열 실체화 + **OS 축** — `sw_packages`(계열 신설) → `sw_releases`(옛 표 개명) → `sw_release_artifacts` → `sw_instances` 는 **아티팩트를 가리킨다**) · **0032**(호스트 분류 + `agent_id` 열쇠 + 분류·결속 상호 CHECK). **승인이 이름·분류·개체를 함께 받는다.** 등록이 두 걸음(계열 → 릴리즈), 업로드 폼은 계열 + OS. 다음 = **시안 반영 확인 → 슬라이스 1(원격 조작 REST)**. 상세 = [tasks/TASK-160.md](../../../04_implementation/tasks/TASK-160.md) | 없음 |
| **TASK-064** | **`servers/agent` — 대리인(발견 · 코디네이션 · 원격 설치)** | MS-008 | **In Progress — ①②③ · ④-a (#151) · ④-b-① (#153) · ④-b-②a (#154) · ④-b-②b · ④-c-① Done (#155).** 〔④-b-②b〕 **service_point + SoftwareUpdate → 주차·hold** — `RouteNode += service_point: bool` · `nearest_service_point`(그래프 거리) · intake 전용 경로가 로봇마다 최근접 service_point 로 **핀된 주차·hold 미션**(1:N). hold = 미션 후행 `software-update` task(자기완결 안 함 → 도착 후 점유, 별도 맵 없이 `mission_robot`+`allocate_pinned`, Master ⓑ). **전선 노출**(proto `OrderKind += SOFTWARE_UPDATE`, robots 비면 INVALID_ARGUMENT) · admit `UnknownRobot`/`NoServicePoint`(5곳 미러) · **배정 코드 무변경**(②a 재사용). ⚠ **④-c 미탑재**(hold 완료·실제 설치·차량측 의미). 검증 world 57/fleet 160/serve 202·order-sim 55. 〔④-c-①〕 **Fleet→Solution 업데이트 준비 신호**(새 방향) — `fleet_signal.proto` · Solution 전용 포트(47421) `FleetSignalService`(serial→`robot_instances` 해소·`sw_update_signals` 기록·유령 거절, 마이그레이션 0035) · 코어가 hold 배차 시 신호 방출(1회) · 런타임 fire-and-forget 채널 · serve gRPC 클라. 검증 fleet 161/serve 203·solution 107. ⚠ **Solution 통합 테스트·실전송 미실행**(DB 게이트). 다음 = **④-c-②**(신호 받아 설치 관통). 〔④-b-②a〕 배차 전 로봇 핀 + `Move.robot` 소비처. ⚠ `muster_point`·`Zone.service_point`·다중프로세스 실기동 이월. 상세 = [tasks/TASK-064.md](../../../04_implementation/tasks/TASK-064.md) · [design §6-5](../../../03_design_artifacts/design_decisions_sw_update_order.md) | 없음 |
| **TASK-149** | **SW 패키지 서명 발급 도구 + 키 관리 절차** | MS-008 | **In Progress — 도구 Done (#144)** · `solution-sign-package`(keygen/sign/public/verify). 개인키는 파일로만 · 덮어쓰기 거절 · 종료 코드로도 말한다 · 회전은 `OTA_PUBLIC_KEY` 쉼표 목록. 잔여 = **키 보관·교체 운영 절차 문서** | 없음 |
| **TASK-065** | **OTA 배포 파이프라인 (첫 설치 · 개체 결속)** | MS-008 | **In Progress — 결속 Done (#144)** · 마이그레이션 0030(FK 2 + 최대 한 대 CHECK + 뷰가 시리얼) · `instance_config`→`env` 관통 · 첫 설치는 **사람만** 승인(`install::admit`). 잔여 = 안전 검사 순서 심화 · 무인 재설치 근거(TASK-150 과) | 없음 |
| ~~TASK-166~~ | ~~로봇 상태 축 분리 (모드=물리 키 / 활동 / 이상)~~ | MS-005 | **Done (#148·#150) — ①~④ 전부.** ④ 에서 시안이 ③ 의 로스터 확장을 되돌리게 했다(칩+태그 두 축). 색 규범 조사로 `docs/hmi/` 신설. 브라우저 실측 완료 | 해소 |
| **TASK-169** | **운반물 보유 잠금 (판정 · 할당 게이트 · 화면에서 푸는 자리)** | MS-005 + MS-007 | **Planned — #150 신설(B26 승격)** — Master 현장 지식: 짐 실은 로봇은 치우기 전까지 새 작업을 못 받는다. 실측 = 강제 취소가 `current_task` 를 지워 **할당 풀에 돌아온다**. 설계는 ADR-035 에 이미 있다 | TASK-166 ①②③ (해소) |
| **TASK-152** | **ports API 표면 경화 (ADR-019 §4 이행 장치)** | MS-011 | **In Progress** — ①~④ Done (#104) · **⑤ 분리 이월** | 첫 실어댑터 착수 전 |
| ~~TASK-058E~~ | ~~솔루션 라이프사이클 뷰~~ | MS-007 | **Done (#092)** — ⚠ **#141 정정**: 이 표와 `project_state` 활성 표에만 `Planned` 로 남아 있었다. 원장은 `Done (#092, Sage Review 반영)`. #136 정정(⑨)이 잡은 것과 같은 클래스의 잔존 1건 → 다음 정리에서 퇴장 | 없음 |
| TASK-129 | SimulatorControlPort (Solution↔Simulator 관리 평면) | MS-006 | Planned — **⚠ 형태 재고(#136)**: ADR-043/TASK-158 이 *"Solution DB = 설정 SSOT + 스냅샷·해시 push"* 관용구를 실증했다. 새 포트 신설 vs **그 관용구의 두 번째 소비자** | TASK-052/087/016 |
| TASK-156 | 로봇↔CAD 프레임 정합 (N-점 SE(2) 강체변환) | MS-012 | Planned (#106 신설, ADR-027 · 저장 키는 ADR-031 로 정정) | **이월 B14 트리거** — sim 측위 오차 모델 또는 첫 실어댑터 |

> **#136 정정** — `TASK-058`(**Done #111**)과 `TASK-130`(**Done #117**)이 이 표에만 활성으로 남아 있었다(원장 `task_registry.md` 는 둘 다 Done). 완료분 SSOT 는 원장이므로 이 표에서 퇴장. 진행 중 4건(059·060·066·152)과 근시일 3건만 남긴다. 전수 현황 = [work_status_snapshot.md](../../../06_evolution/work_status_snapshot.md).

- **직전 완료(요약):** MS-005(TASK-044~051+104) · MS-003(TASK-014~019) · MS-010(TASK-081~089+107~110) · MS-004 Infra(TASK-123A~H). 각 상세는 task_registry / state_archive.

---

## 오늘의 세션 Intent

> 최근 세션만. #001~#067 전체 이력은 [state_archive.md](../../../06_evolution/state_archive.md) `오늘의 세션 Intent`.

| 세션 | 날짜 | 세션 Intent | 대상 | 결과 |
|------|------|------------|------|------|
| **#155** | 2026-08-14 | **TASK-064 ④-b-②b(주차·hold) + ④-c-①(Fleet→Solution 신호)** — 브리핑 → 확장 교체(zxh404→drblury) → ②b 착수 실사 → **Master 결정 3건**(hold·전선노출·RouteNode만) → ②b 8레이어 구현 → ④-c 착수 설계(§7, 하위 슬라이싱) → **Master 결정 2건**(① tracer만·전용 포트) → ④-c-① 6레이어(proto·Solution 신규 포트·핸들러·코어 신호·런타임 채널·serve 클라) → 검증 → 기록 | ②b: proto·probe-world·포트·fleet·plugin·order-sim / ④-c-①: `fleet_signal.proto`·Solution(`fleet_signal`·serve·마이그레이션 0035)·fleet(fleet_core·runtime·bin/serve) · 설계 §6-5·§7 | ✅ **②b + ④-c-① Done.** ②b hold=후행 task(Master ⓑ). ④-c-① 새 방향(전용 포트·코어 방출·serve gRPC·Solution 기록/거절). fleet 161/serve 203·solution 107·clippy·fmt 0. ⚠ **④-c-① Solution 통합·실전송 미실행**(Docker 미기동, DB 게이트) — 코어 방출만 단위 통과. 다음 = ④-c-② |
| **#154** | 2026-08-12 | **TASK-064 ④-b-②a 배차 전 로봇 핀 기계 + `Move.robot` 소비처** — 브리핑 → 착수 실사(코드로 §6 검증: 핀은 `confirm_dispatch` 에서만·`begin_tick` partition 이 핀 작업을 떼어 준다) → Master 범위 결정(②a 선착수) → `RobotInput+serial`·`resolve_robot`·intake 선-바인딩·admit `UnknownRobot`·5곳 미러 → 테스트 3 → 검증 두 줄 → 기록 → 마무리 | fleet(fleet_core·order.rs·serve·runtime·server)·포트·proto·order-sim · 설계 §6-4 | ✅ **④-b-②a Done.** 배정 코드 무변경(기존 partition 존중). fleet 156/196·order-sim 55·신규 3·clippy·fmt 0. 커밋 2건(feat+docs, 미푸시). ⚠ **전선 미탑재**(ADR-021, 첫 생산자는 ②b) — 의도적 경계 명시. 다음 = ②b |
| **#153** | 2026-08-12 | **TASK-064 ④-b-① 작업양식 펼치기(엔드투엔드) + 이름·사전 확정** — 브리핑 → VSCode 확장 → ④-b 실사(**InitFleet 미인계 발견**) → Master 승인(끝까지 관통) → 전 레이어 배선 + `SubmitOrder` 전선(D6) → 검증 → 이름 확정(`service_point`/`muster_point`) + 도메인 사전 → ④-b-② 착수 실사(**배차 전 핀 미구현**) → 마무리 | proto·포트·fleet(`template.rs` 신설)·serve·Solution·order-sim · 도메인 사전 · 설계 §5·§6 · `.vscode/extensions.json` | ✅ **④-b-① Done.** 신규 테스트 13, 전 게이트 그린(fleet 153/193·solution 107·order-sim 55·clippy·fmt 0). 커밋 **5건 푸시**. ⚠ 다중프로세스 실기동·Solution skeleton target 형식화 이월. **⚠ 착수 실사: 「배차 전 로봇 핀」 미구현** → ④-b-②는 새 기계 슬라이스 |
| **#152** | 2026-08-11 | **메타/회고 세션 — `.cowork` 데이터 분석 리포트 2종(KO/EN)** — 브리핑 → 결함 회고(세션로그 #001~#151 → 8 서브에이전트 병렬 추출 → 파이썬 집계) → **오보고 축 추가**(Master 제안) → 주석 증가(762커밋 `git cat-file`) → 영문판 → 마무리 | `.cowork/06_evolution/ai_defect_retrospective_2026-08-11{,_en}.{md,html}` · `code_comment_growth_2026-08-11{,_en}.{md,html}` (8파일) | ✅ **TASK 진행 0.** 결함 **184건**(마스터개입 66% · 오보고 33/18% · 최다원인 C1+C2 40%) · 주석 1,620→**29,545**(비율 ~20% 안정). ⚠ **내 오보고 1건 자수·정정**(표본 85→66). 다음 시작점 불변 = ④-b |
| **#150** | 2026-08-10 | **TASK-166 ③④ 완주 + 정정 3건** — 브리핑 → 승인 → 계획(그림 4장) → **Master 질의 2건이 설계를 고쳤다**(차단기는 VDA5050 이 아니고 저자가 다르다 → 이월 · 운반물 R1~R4 → TASK-169) → ③ 표면 → 시안 회신 발견(사본이 뒤처져 있었다) → **④ 가 ③ 의 접힘을 되돌렸다** → 색 규범 조사 → 브라우저 실측 | `safetyState` 수용 · 로스터 두 축 · `docs/hmi/` 신설 · KB #56~58 | ✅ **Done.** 실AGV 비상정지가 처음으로 원장에 도달한다. ⚠ `serve` 피처가 **#148 이후 2주 파손**이었다(기본 피처 밖 = 검사 밖) |
| **#145** | 2026-08-08~09 | **TASK-160 슬라이스 0 + 시안 왕복 8건** — 브리핑 → Master 지시(시안부터) → 캔버스 정본 대조(**사본이 2세션 뒤처져 있었다**) → 계획 재수립 → Master 교정 2건(조직 상속 · 배포 대상 집합화, **둘 다 내 오류**) → 슬라이스 0 구현 → 시안 왕복(대상 기계 → 분류 · 기동/정지 상태축 · 강제 종료 · 승인 폼) → 마감 | 마이그레이션 **0031·0032** · `entities/sw_releases`(신설)·`sw_packages`(재작성)·`sw_instances`·`agent_discovery`·`release_delivery`·`test_support` · 클라 `SwPackagesView`·`SwPackageUploadDialog`·로케일 3종·E2E · `TASK-160.md`(신설) · `design-context.md`(재동기화 + 요청 8건) | ✅ **시안이 그리다가 없던 축을 찾아냈고 그것이 화면보다 도메인을 먼저 움직였다.** 검증 = solution **195** · agent **72+13** · clippy/fmt/tsc/eslint 0 · vitest **197**. 커밋 **9건 푸시**. ⚠ `SUM(bigint)`=numeric · backfill 실데이터 미검증을 **실행이 잡았다**. 이월 **B45·B46** 신설 |
| **#144** | 2026-08-08 | **ADR-048 Accepted + TASK-064 슬라이스 ③ 관통(a+b) + TASK-149 + TASK-065 결속** — 브리핑 → Master 승인(승격 + 착수) → ③ 착수 설계(구조 그림·결정 6건) → ③-a 전송 국면 + 서명 도구 → Master 질의 2건(발견 응답 · 어디에 무슨 용도) → Master 결정(zip · 매니페스트를 릴리즈 안에) → ③-b 설치 국면 + 결속 → 실기동 → B44 정련 → 마감 | `proto/agent.proto`(+`ReleaseDeliveryService`·`SafetyBasis`·`instance_config`) · Solution `release_delivery`·`bin/sign_package`·마이그레이션 **0030** · agent `trust`/`store`/`stage`/`manifest`/`install`/`peers/book` · 시험 2스위트 · ADR-048(Accepted + **Amendment 1**) · KB #51~#55 | ✅ **원격 손이 실제로 손이 됐다.** 서명 → 업로드 → Stage → Install → 뜨고 `Alive` → 업데이트가 **도는 프로세스에 안전 질의**. **실수가 진짜 롤백을 보여 줬다**(잘못 빌드한 order-sim). 검증 = agent **72+13** · solution **193** · clippy 0(워크스페이스 + serve 엣지 4) · fmt 0 · tsc 0. 커밋 **11건 푸시**. ⚠ 이름 3곳 일치가 후속 후보 |
| **#143** | 2026-08-08 | **TASK-064 슬라이스 ② 완주(a+b) — 아래 축 계약 + 헬스 축** | `managed_sw.proto` 신설 · agent `peers`·`supervise`·`health`·`reporting` · order-sim `managed` · Solution 인바운드 gRPC 47420 | ✅ **거부권이 실물이 됐다** — `Control(Stop)` 이 `QuerySafety` 를 먼저 묻고 거부를 존중한다. 실행이 결함 2건(정지가 자리를 비움 · **자기가 안 띄운 것에 `accepted`**)과 **`fleet-serve` 3일 파손**을 잡았다. TASK-065 신설 + 개체 결속 3건 확정(Master 위임). 실기동 4프로세스로 원장까지 관통 |
| **#142** | 2026-08-08 | **agent 정의 정렬 + ADR-048 + 권한 사다리 정리 + TASK-064 슬라이스 ① 완주** — 브리핑 → 승인 → 구조 그림 → **Master 질의(agent 를 어떻게 이해하나)** → 답변 5건으로 설계 이동 → 물리 키 정정 → **권한 정리 지시** → ADR-048 → Mermaid 뷰어 지적 → ①-a → ①-b → 마감 | `proto/agent.proto`(재작성) · `servers/agent`(신설) · `entities/agent_discovery.rs`(신설) · `auth.rs`+`rbac.ts`(사다리) · `adrs/ADR-048_*.md`(신설) · ADR-046/047 정정 · `ui_spec` §7.1 · `tasks/TASK-064.md`(신설) · `communication_convention` · `.vscode/extensions.json` | **Done.** solution **184** · agent **12** · vitest **197** · probe-tests **66**(라이선스 2/2) · clippy 0 · fmt 0 · **실기동**(udp/47411·tcp/47412·udp/5353 바인드) · mDNS 왕복 **5회 연속**. **내 모델이 좁았다**(원격 손 ⊂ 코디네이터) · **권한 사다리가 코드에 없어 두 곳이 뒤집혀 있었다** · ADR-047 한 줄이 실측으로 뒤집힘. 커밋 **11건 푸시**. ⚠ mDNS 크로스 OS 미확인 |
| **#141** | 2026-08-06 | **종속성 지도 재개정(거버넌스) + ADR-046 + 전체 재스케줄링** — 브리핑 → Master 지시(걷기 전에 거버넌스) → 지도 초안 + 실사 4건 → Master 결정 가·나·다 + 보강 2건 → 체크리스트 개정 → **워크스루 보류 지시** → ADR-046 → 원장 전수 재스케줄링 | `master_walkthrough_checklist.md` · `adrs/ADR-046_*.md`(신설) · `adr_registry` · `task_registry`(159~165 신설 + 064/065 갱신) · `milestone_registry`(MS-005·006·007·008) · `work_status_snapshot`(§1·§5·§6.1) · `project_state` · `my_state` | **진행 중.** 코드 변경 0(설계·문서 세션). 지도 실사가 **두 자리를 뒤집었다**(레이아웃은 이미 솔루션 안 · `sw_packages` 는 실은 릴리즈). Master 두 줄이 목적을 바꿨다 — **원격 운영**이 목적이고 **설치는 사람**. #140 「조직 상속」 폐기. **이월 원장 실종 발견**(B40·B41 이 어디에도 없었다) |
| — | — | 이전 세션(#140) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#143 마무리 하베스트 이관분` | — | — |
| — | — | 이전 세션(#139) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#142 마무리 하베스트 이관분` (R1 — 최근 3세션 = #142·#141·#140) | — | — |
| — | — | 이전 세션(#138) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#141 마무리 하베스트 이관분` (R1 — 최근 3세션 = #141·#140·#139) | — | — |
| ~~#138~~ | ~~2026-08-05~~ | ~~**#137 잔여 종결 + 아이콘 체계 단일화 + 라이선스 결정 + 채널 전환**~~ — 브리핑 → Master 지시 0번(잔여) → 아이콘 변형 통일 위임 → 라이선스 논의 → 디자인 회신 반영 → 마무리 | 시안 11/11 · `icons.ts` 배럴 · 대응표 19항 · ADR-045 · CI 정책 · `design-context.md` | **Done.** 배럴 밖 직접 임포트 **0건** · 글리프 12건 교체가 한 커밋 · 「가상 로봇」=`Navigation`(채움, 맵 마커와 동일 도형) · **ADR-045 Accepted**(AGPL+상용 이중 · 두 리포, 실행 1.0.0) · **CI 소진 실측**(759=실측분, 청구 ~2,031) · tsc 0 · lint 0 · vitest **195** · 육안 확인 · 커밋 24건 · 미푸시 0. ⚠ E2E 68 미실행(아이콘 변형만) |
| **#137** | 2026-08-05 | **한국어 어휘 관통 + 시뮬레이션 라벨 확정** — 사이드바 라벨 하나에서 시작해 화면 문자열 축 전체로 | 화면 문자열 · 캐노니컬 · 소스 주석 · E2E spec | **Done.** 페이로드→운반물 · 장비→설비 · SW 패키지→소프트웨어 · SideNav = 가상 오더/로봇/환경(**접힘 시 라벨이 혼자 서야 한다**가 근거). 식별자·라우트·권한 키·i18n 키 **0건** 변경. B11 stale 정정 · B24 완결 · ia_map 파킹(#084~) 해소. tsc 0 · vitest 195 · **E2E 68/68** · 커밋 14건 |
| — | — | 이전 세션(#136·#135·#134) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#139 마무리 하베스트 이관분` (R1 — 최근 3세션 = #139·#138·#137) | — | — |
| — | — | 이전 세션(#133) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#136 마무리 하베스트 이관분` (R1 — 최근 3세션 = #136·#135·#134) | — | — |
| — | — | 이전 세션(#132) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#135 마무리 하베스트 이관분` (R1 — 최근 3세션 = #135·#134·#133) | — | — |
| — | — | 이전 세션(#131·#130) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#134 마무리 하베스트 이관분` (R1 — 최근 3세션 = #134·#133·#132) | — | — |
| — | — | 이전 세션(#129~#124) 요약 = [state_archive.md](../../../06_evolution/state_archive.md) `#133 마무리 하베스트 이관분` (R1 — 표 원문의 SSOT 는 각 세션 로그·git 이력) | — | — |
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

> 단일 SSOT = `project_state.md` §다음 시작점. 아래는 요약.

**#155 = TASK-064 ④-c-②.** (#155 가 ②b 주차·hold + ④-c-① Fleet→Solution 신호(새 방향)를 세웠다.)

- **A = TASK-064 ④-c-②** — **신호를 받아 설치 관통**: Solution 이 준비 신호를 받아 그 로봇 호스트
  agent 에 `Stage`+`Install`(③ 파이프라인 + 안전 AND) → 실제 업데이트 · `software-update` hold task 의
  **차량측 의미** · 전송 **mTLS 경화**(④-c-① 은 평문 tracer). 그 다음 **④-c-③** = 완료 loopback(설치
  완료 → hold task 완료 → 미션 닫힘 → 로봇 복귀). 착수 지점 = 설계 §2·§7.
- **B = TASK-169** 운반물 보유 잠금 · **C = TASK-160 슬라이스 1** 원격 조작 REST.

**시안 열린 항목 0건.** ⚠ 이월: `muster_point`(비상 대피) · `Zone.service_point`(RouteNode 만 함) ·
**DB 통합 테스트 실행**(`fleet_signal.rs`·②b, Docker 데몬 미기동으로 미실행) · 다중프로세스 실전송
(②a·②b·④-c-①·#153 부류, 인프라 가용 시).

⚠ **검증은 두 줄** + 통합은 DB 를 붙여야 돈다 · ⚠ **총계 전에 파일별로 쪼갠다**(#151).
⚠ **설계 서사가 약속한 배선은 실사로 확인**(#153 — 메모리 `declared-is-not-effective`; ②b 도 hold·④-c
경계를 세 곳에 명시했다).

## 최근 결정/작업 메모

> 최근만. #061~#031 상세는 [state_archive.md](../../../06_evolution/state_archive.md) `최근 결정/작업 메모`.

- **#155 (2026-08-14)**: **TASK-064 ④-b-②b service_point + SoftwareUpdate → 주차·hold.** **교훈/부수 2건**: ① **Master 결정이 hold 기계를 갈랐다** — 「도착 후 거동」을 추론 않고 물으니(현장 지식 자리, 메모리 `master-amr-field-experience`) hold 를 골랐고, 그것이 미션을 **1 task 아닌 2 task**(nav→hold)로 만들었다. hold task 가 `charge` task 처럼 로봇을 점유하되 **별도 맵 없이**(Master ⓑ) `mission_robot`+`allocate_pinned` 재사용 — ②a 기계가 그대로 답이었다. ② **task 완료는 상태기계를 탄다** — hold 테스트 첫 판이 nav 를 `Dispatched`→`Completed` 로 바로 넘겨 실패(`TaskStarted` 누락). `Dispatched→InProgress→Completed` 라 **둘 다 먹여야** 다음 task 가 선다(충전 테스트는 synthetic 이라 이 경로가 아니었다). **의도적 경계**: ④-c(hold 완료·실제 설치·차량측 의미)를 세션로그·설계 §6-5·원장 3곳에 명시(「선언 ≠ 효과」 재발 방지). **이어서 ④-c-① Done(Fleet→Solution 신호, 새 방향)** — **교훈 2건**: ① **큰 슬라이스는 하위로 갈라 방향을 먼저 tracer 로 세운다**(②b→②a 규율의 재적용) — ④-c 를 신호/설치/완료 셋으로 나눠 Master 결정으로 이번은 신호만. ② **순수 코어 + 어댑터 경계로 async-trait 없이도 깔끔** — 코어는 `TickDecision.signals`(데이터)만 내고, 런타임이 fire-and-forget 채널로 흘리고, serve 가 gRPC 로 보낸다(port trait 대신 채널 — 신호는 게이트 아닌 보고). ⚠ **미실행 명시** — Solution 서비스·통합 테스트는 컴파일+DB 게이트지만 **Docker 데몬 미기동으로 이번 세션 실행 못 함**(코어 신호 방출만 단위 통과). 「선언 ≠ 효과」 재발 방지로 이 미실행을 세 곳에 박음. 커밋 = feat(②b) + chore(확장) + feat(④-c-①) + docs.
- **#154 (2026-08-12)**: **TASK-064 ④-b-②a 배차 전 로봇 핀 기계 + `Move.robot` 소비처.** **교훈/부수 1건**: **실사가 설계를 굳혔다** — §6-3 이 잠정으로 「`mission_robot` 재사용 vs 별도 맵」을 열어 뒀는데, `begin_tick` 이 이미 핀된 작업을 `partition` 으로 떼어 `allocate_pinned` 에만 준다는 것을 코드로 확인하니 **재사용이 배정 코드 무변경**을 뜻했다(맵을 인테이크에서 채우기만 하면 됨). ⚠ **의도적 경계 명시** — 소비처는 세우고 테스트했으나 operator 전선은 `Move.robot` 미탑재(ADR-021), 첫 생산자는 ②b. 「선언 ≠ 효과」(메모리 `declared-is-not-effective`) 재발 방지로 이 경계를 세션로그·설계·원장 3곳에 박았다. 커밋 = feat 1 + docs(예정).
- **#153 (2026-08-12)**: **TASK-064 ④-b-① 작업양식 펼치기 엔드투엔드 — 커밋 5건 푸시.** **교훈 1건**: **설계 서사가 약속한 배선은 실사로 확인한다** — 포트 주석의 *"양식은 InitFleet 이 넘겨준다"* 와 설계 §1-2 의 *"`Move.robot` 핀 경로를 탄다"* 가 **둘 다 미구현**이었다(grep 실사로만 드러남). 우리 옛 문서는 의도(TODO)를 완료처럼 적는다 → 메모리 `declared-is-not-effective` 확장. **부수**: JobTemplate 주문이 gRPC 로 들어오려면 ④-a 가 안 넓힌 `SubmitOrder` 전선(`OrderKind`+필드)을 넓혀야 했다(D6). ⚠ 이월 = 다중프로세스 실기동 · Solution `mission_skeleton` `target` 형식화(TASK-146).
- **#143 (2026-08-08)**: **TASK-064 슬라이스 ② 완주(a+b) — 커밋 9건.** **교훈 4건**: ① **없음에는 두 종류가 있다** — `peer_port=0`(선언된 부재)은 진행해도 되지만 첫 설치의 미도달에 같은 규칙을 쓰면 안전 정보 0으로 설치가 나간다(KB #48) ② **결정이 닫혔는데 「열려 있다」고 적어 둔 자리가 안 닫히면 다음 세션이 이미 있는 답을 다시 묻는다** — ADR-046 트리거가 8커밋 동안 두 곳에서 열린 채였다(KB #49) ③ **feature 뒤의 코드는 `--workspace` 가 안 본다** — `fleet-serve` 가 하드 컴파일 에러로 3일 죽어 있었고 CI 의 server-edges 목록에 agent 크레이트가 아예 없었다(KB #50) ④ **시험 7건 그린인데 실기동에서만 나온 결함** — 자기가 안 띄운 프로세스에 정지를 받으면 아무 일도 안 하고 `accepted` 를 답했다. 시험이 만든 세계에는 그 조합이 없었다. **Master 질의가 TASK-065 를 열었다** — 첫 설치가 하나하나인 이유는 번호 입력이 아니라 **안전**이다(관제도 아래 축도 그 시점엔 없다).
- **#141 (2026-08-06)**: **거버넌스 개정 + ADR-046·047 + TASK-159·161 완주 + 기준정보 시안 프롬프트 — 커밋 12건.** **교훈 5건**: ① **애매한 문장은 본문에서 열어 둔다** — *"인스턴스 설치 = 사람"* 을 두 해석 모두 결정으로 적고 각주에 안전판을 뒀는데, 계약은 본문에 있고 읽는 쪽은 본문을 읽는다. 절반이 근거 없는 결정이었다. ② **「선언 ≠ 실물」은 결함 프레임이 아니다**(Master 반복 지적) — 드리프트 / 회귀 / **의도된 선언**으로 갈린다. 셋째는 손대면 안 되고, YAGNI 로 자르면 나중에 못 만들거나 잊는다. ③ **그 사고를 내가 냈다** — #139 마감 R1 하베스트가 이월 백로그 표를 통째로 가져갔고, 첫 진단마저 틀렸다(항목은 처음부터 있었다). 깃 복원 + R1 보호 문구. ④ **낡은 규칙으로 재집계하면 두 번째 오류** — 「해소」 13행 중 7행이 부분이라 순진한 재집계는 대기 7건을 지웠을 것. ⑤ **구조 그림은 대화에 두면 사라진다** — 흐름/결정/스키마로 자리를 갈랐다. **부수**: 「1층 승격」이 기존 「승격」 셋과 겹쳐 **「계열 실체화」**로 개명 · authz 스윕이 **인가 대신 역직렬화를 재고 있었다**(`{}` 본문이 게이트 앞에서 422).
- **#135 (2026-08-05)**: **TASK-158 완주 — ADR-043 Accepted, 커밋 9건.** **교훈 4건**: ① **스케일 가정은 계약의 판정 기준이 된다** — "300대" 한 마디가 도메인(스케일 프리)과 그 아래층(인테이크 상수·프레임 계약)을 갈랐고, 하드코딩 200 이 로봇 수보다 작은 가드라는 것은 상수의 주석이 스스로 경고한 실패 모드였다. ② **편집이 런타임에 닿으면 재현성이 시간축을 얻는다** — "같은 시드·같은 예약"의 예약이 시점 함수가 되므로, 적용 시점 규칙(다음 발행 판정부터)과 발행 저널의 유효 해시 기록이 계약에 들어가야 BR-004 가 산다. ③ **레이트를 기동 변수에 캡처하면 sync 가 닿지 않는다** — 루프 배율·주입 다이얼이 시작값을 붙들고 있었고, 런타임 값으로 옮겨야 "다음 폴부터"가 성립한다. ④ **새 env 하나가 기존 표면의 계약을 바꿀 수 있다** — `PROBE_TLS_CLIENT_CA` 를 order-sim 에 주자 기존 `/state` HTTP 까지 클라 인증서를 요구했다(콘솔은 제시 불가). 게이트 전량 그린에서 실기동만 잡는 클래스 — fleet WS 가 같은 이유로 client_ca 를 벗겨내는 선례가 이미 리포에 있었다. **부수**: authz_sweep 인벤토리가 미등재 신규 라우트 8건을 잡아 세웠다(#101 가드의 설계대로 첫 발화).
- **#134 (2026-08-04~05)**: **TASK-157 되감기 재생기 완주 — ADR-042 Accepted, 커밋 8건.** **교훈 4건**: ① **전달 순서가 내용만큼 중요하다** — 곁가지(다이어트) 실사부터 꺼냈다가 Master 지적 3연속. 설계 작업의 첫 출력은 **구조 그림**(컴포넌트·시퀀스·선례 대응)이고, 실사 발견·범위 질문은 그 그림 위에서 말한다(메모리 `structure-before-details`). ② **진단은 상수와 대조하라** — 실측 220건 = `MAX_LIVE_ORDERS`(200) + `TERMINAL_ORDER_RETENTION`(20). 구성 숫자가 상수 합과 일치하면 그 상수들이 진단이다 — 계획서 3문서(조사·ADR·TASK)가 같은 오판독을 복제하고 있었고, 코드를 연 실사가 정정했다. ③ **라이브러리의 Drop 을 확인하라** — `mcap::Writer::drop` 이 `finish()` 를 불러 "drop = 크래시" 시뮬레이션이 성립하지 않았고, 진짜 크래시 형상(풋터 없음)은 읽기가 **Err** 를 내므로 Err 를 죽은 파일로 읽으면 입양분이 재생에서 빠진다(선형 폴백). ④ **소비자가 이주하기 전에 계약을 자르지 않는다** — 구 `/rewind` 대체·MAXLEN 축소를 ②에서 하라는 계획을 ③(클라 이주와 동시)으로 미뤘다 — 인터림 UX 후퇴 없이 같은 결과. **부수**: 실측 함정 2건(vite 는 5173 점유 시 조용히 5174 로 · E2E 저장 세션은 900 s TTL).
- **#129 (2026-08-02)**: **B29 보안 축 — 슬라이스 1(ADR-040) + 슬라이스 2(ADR-041), 커밋 9건 푸시.** **교훈 6건**: ① **"권고 0건"과 "안 보고 있었다"는 다르다** — 도구를 처음 켜자 10건이 나왔다. 새 감시 축의 첫 실행은 성적표가 아니라 **기준선**이다. ② **자동 게이트는 "고쳐라"가 답이 아닌 경우 즉시 거짓말한다** — 수정본이 없는 것(`rsa`, 컴파일도 안 된다)과 하향뿐인 것(`react-router`, RSC 미사용)이 첫 실행에 이미 있었다. 게이트를 만들기 전에 **분류 단계**를 설계한다. ③ **면제는 스위치가 아니라 판정이고, 판정에는 무효화 조건이 붙는다** — *"우리는 MySQL 을 안 쓴다"* 는 영원한 사실이 아니다. ④ **내가 준 선택지의 전제가 틀릴 수 있다** — *"GitHub 비공개 신고 = 지금 동작하는 유일한 경로"* 로 승인을 받았는데 **비공개 리포엔 없는 기능**이었다(404). 확인에 1분이 든다면 그 1분은 **질문 앞**에 쓴다. ⑤ **닿지 못하는 게이트는 못 본 코드에 그린을 보고한다** — `serve` feature 가 CI 에서 한 번도 안 돌고 있었다(미사용 import 1 + clippy 4가 그 뒤에). #128 이 *첫 관문이 막힌 것*이라면 이번은 *게이트가 그 코드를 안 고른 것*. ⑥ **새 계층은 부수 정보를 조용히 떨어뜨린다** — `PeerAddr` 를 세우지 않았으면 TLS 를 켠 순간 감사 로그의 클라이언트 IP 가 사라졌고, 규제가 요구하는 것이 하필 그 기록이다. 부수: **`| tail` 을 붙이면 종료코드가 파이프의 것이 된다**(테스트 통과를 잘못 읽을 뻔).
- **#125 (2026-08-01)**: **거부·취소 계약 관통(ADR-034) + 운반물 소재 판정 설계(ADR-035) — 커밋 7건 푸시.** **교훈 5건**: ① **침묵이 계약이었다** — 인테이크가 실패를 warn 한 줄로 삼켜 발행한 오더가 조용히 사라졌다. 계약이 없다는 것은 곧 그 침묵이 계약이라는 뜻 ② **상태 이름이 그럴듯하다고 지속 시간이 있는 것은 아니다** — CancelKind 를 Received/Processing 으로 가르려 했으나 인테이크가 계획·링크를 한 호출에 끝내 Received 는 한 틱도 없다. 테스트가 즉시 반증 ③ **누적 집계를 경계 있는 창에 묶지 않는다**(KB #49 재적용) — 사유별 분포를 이벤트 링에서 세면 #124 함정 재발. 이 하나가 세 옵션의 판정을 갈랐다 ④ **현장 지식은 유도되지 않는다** — Master 정정 6회 전건 적중(PIO 종료 조건 · 설비 단위 변이 · 이기종 · ID 축 · 정격 대비 비율 · 슬로싱). 특히 첫 번째가 설계 방향을 반전시켰다(*추측을 잘하자* → *관측을 받아 오자*) ⑤ **엮인 선택을 옵션으로 만들면 결합을 사람에게 떠넘긴다**(KB #31 승격) — 새 사실마다 옵션을 만들려 한 반응이 6회 전부 틀렸고, 답은 매번 **선언 → 유도**였다. **Master 작업 방식 제안 채택**: 자유 진술 대신 **정리된 현장 질문 → 답변**(field_knowledge_qa.md), 질문은 **계약의 모양(일찍) / 동작의 상세(착수 시)** 로 가른다.
- **(#124 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#135 마무리 하베스트 이관분` — R1)**
- **(#123 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#135 마무리 하베스트 이관분` — R1)**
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
- **단일 SSOT = project_state §이월 백로그 표(상시 휴대, #105 신설).** ⚠ **#141**: 그 표가 `0663d97`(#139 마감)의 R1 하베스트에 딸려 나가 **두 세션 동안 없었고**, `git show 0663d97^:…` 로 **전문 복원**했다. R1 규칙에 *"이 표는 하베스트 대상이 아니다"* 를 박았다. 본 문서의 구 저심각 목록(TASK-134·TASK-104 실드라이버 후속·e2e 헬퍼 추출·TASK-049 리뷰 노트 3건·TASK-130 de-sim)은 그 표의 C2 행으로 이관.

---

## 참조 세션 로그

> 최근만. #001~#043 전체 표는 [state_archive.md](../../../06_evolution/state_archive.md) `참조 세션 로그`.

| 세션 | 날짜 | 주요 내용 |
|------|------|----------|
| **#155** | 2026-08-14 | **TASK-064 ④-b-②b(주차·hold) + ④-c-①(Fleet→Solution 신호)** — ②b: `RouteNode += service_point`·intake 전용 경로가 SW 업데이트를 로봇마다 최근접 service_point 핀 주차·hold 미션(1:N)으로 편다(hold=후행 task, Master ⓑ)·전선 노출. ④-c-①: `fleet_signal.proto`·Solution 전용 포트 `FleetSignalService`(serial 해소·기록·유령 거절)·코어가 hold 배차 시 신호 방출·serve gRPC 클라. ⚠ Solution 통합·실전송 미실행(DB 게이트) → [session_2026-08-14_001.md](session_logs/session_2026-08-14_001.md) |
| **#154** | 2026-08-12 | **TASK-064 ④-b-②a 배차 전 로봇 핀 기계 + `Move.robot` 소비처** — intake 에서 지목 로봇을 미션 생성 즉시 `mission_robot` 선-바인딩(첫 배차 전) · `RobotInput += serial_number` · `UnknownRobot` 거부(5곳 미러) · **배정 코드 무변경**(기존 partition 이 존중) · ⚠ 전선 미탑재(첫 생산자는 ②b) → [session_2026-08-12_002.md](session_logs/session_2026-08-12_002.md) |
| **#153** | 2026-08-12 | **TASK-064 ④-b-① 작업양식 펼치기(엔드투엔드)** — Solution InitFleet 인계 → Fleet TemplateRegistry + intake `{자리}` 치환 → 미션 · `SubmitOrder` 전선 확장(D6) · 이름 확정(`service_point`/`muster_point`) + 도메인 사전 · ⚠ **배차 전 핀 미구현 발견** → [session_2026-08-12_001.md](session_logs/session_2026-08-12_001.md) |
| **#152** | 2026-08-11 | **메타/회고 세션(TASK 진행 0)** — AI 결함 회고(184건, 오보고 축 포함) + 코드 주석 증가(762커밋, 29,545줄) 리포트 KO/EN → `.cowork/06_evolution/` → [session_2026-08-11_001.md](session_logs/session_2026-08-11_001.md) |
| **#151** | 2026-08-10 | **TASK-167 잔여 · TASK-168 · TASK-064 ④-a** — 헬스 프레임 정적 셋 → 리비전 한 칸 · **로봇 층 세 축 분리 + teleop 결선**(`ManualControl` 이 미완이 아니라 **결함**이었다: 사람이 몰아도 `can_dispatch()` 가 참) · **오더가 원하는 것을 담는다**(이동 주문 접수 · `OrderIntent` 포트에 한 벌). ⚠ **같은 실수 3번 — 있는 것부터 안 셌다** · ⚠ **측정이 Master 판단을 흔들었다** → [session_2026-08-10_002.md](session_logs/session_2026-08-10_002.md) |
| #143 | 2026-08-08 | **TASK-064 슬라이스 ② 완주(a+b)** — 아래 축 계약(`managed_sw.proto`) · supervise · 헬스 축(Solution 인바운드 47420) · TASK-065 신설 + 개체 결속 확정 · `fleet-serve` 3일 파손 수리 → [session_2026-08-08_002.md](session_logs/session_2026-08-08_002.md) || ⚠ | — | **이 표는 #124~#142 가 비어 있다** — 세션마다 갱신되지 않았다(세션별 상세는 §오늘의 세션 Intent 와 각 세션 로그가 든다). 표를 살릴지 접을지 다음 정리에서 판단 |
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
