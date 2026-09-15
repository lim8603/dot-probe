# My State — lim8603

> 개인 작업 상태 인덱스 — 내 세션의 AI가 가장 먼저 읽는 개인 문서. **현재 + 포인터만 유지**한다. 과거 세션 누적분은 [state_archive.md](../../../06_evolution/state_archive.md) `## my_state.md 이관분` 참조.

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 이름 | lim8603 |
| 역할 (Role ID) | Master (프로젝트 오너) |
| 활성 Milestone | **MS-005/007/008 병행 — #201(2026-09-15~16, 마감): 디자인 회신을 반입하고 Master 판정으로 계약과 화면을 지었다.** ADR-073(로봇 배정 = 개체 하나 · 시뮬레이션과 실물은 접속 주소만 다르다) · TASK-186 S1 · S2 Done(커미셔닝 시리얼 조인 결함 · 0068 · 배정 탭) · TASK-187 S1~S4 · S6 · S8(셀 배열 모드 · 포트 표시 한 조각 · 설비 세 칸 · 편집기 포트 값 · 타임아웃 한 줄 · 링크 쌍). ▶ 다음 = TASK-187 S5 · S7 · S9. 상세 = [세션로그 #201](session_logs/session_2026-09-15_001.md). 〔직전〕 **MS-005/007/008 병행 — #200(2026-09-14, 마감): 디자인 4차 요청을 쓰던 중 Master 판정 넷이 나와 계약 둘을 끝까지 지었다.** TASK-184(ADR-072 링크 단방향 · 0066) · TASK-185(ADR-066 결정 4 개체 포트 수 = 타입 · 0067) Done · ADR-066 통합본 · UX 규칙 36 · 37. ▶ 다음 = TASK-175 S1. 상세 = [세션로그 #200](session_logs/session_2026-09-14_001.md). 〔직전〕 **MS-005/007/008 병행 — #199(2026-09-13, 마감): TASK-178 을 닫았다.** 문서가 #195 에 멈춰 있어 #196~#198 이 먼저 지은 절반을 재범위로 걸러 낸 뒤 S1(솔루션 한 페이지 · 0065 목록 행 뷰 · 선택 = URL) · S2(편집기 「배치 · 오버레이」 · 이동 잠금 · 「사용」 넷 · 위치 입력)를 지었다. 실측이 `tsc -b` 빨간불(#198 기록 0)과 MUI 7 `Switch` 이름 소실을 잡았다. ▶ 다음 = TASK-175 S1. 상세 = [세션로그 #199](session_logs/session_2026-09-13_002.md). 〔#198 = [state_archive.md](../../../06_evolution/state_archive.md) `#201 마무리 하베스트 이관분`〕 〔#197 이하 = [state_archive.md](../../../06_evolution/state_archive.md)〕
| 마지막 갱신일 | 2026-09-16 (#201 마감 — 디자인 회신 반입 · ADR-073 · TASK-186 S1 · S2 · TASK-187 S1~S4 · S6 · S8 + R1 하베스트. 상세 = [세션로그 #201](session_logs/session_2026-09-15_001.md)) 〔직전〕 2026-09-14 (#200 마감 — 디자인 4차 요청 · ADR-072 · ADR-066 통합본 · TASK-184 · 185 Done + R1 하베스트. 상세 = [세션로그 #200](session_logs/session_2026-09-14_001.md)) 〔직전〕 2026-09-13 (#199 마감 — TASK-178 재범위 → S1 · S2 → Done + `tsc -b` 오류 셋 + 관제 스위치 이름 + R1 하베스트. 상세 = [세션로그 #199](session_logs/session_2026-09-13_002.md)) 〔#197 이하 = state_archive.md〕
| 참조 세션 로그 | session_2026-09-15_001.md (#201) · session_2026-09-14_001.md (#200) · session_2026-09-13_002.md (#199)

---

## 현재 담당 작업

> 활성/근시일 Task만. 완료 Task 상세는 `04_implementation/task_registry.md` + [state_archive.md](../../../06_evolution/state_archive.md).

| Task ID | 제목 | 관련 Milestone | 상태 | 블로커 |
|---------|------|----------------|------|--------|
| **TASK-187** | **디자인 4차 반영 — 같은 대상은 한 조각으로** | MS-007 | **In Progress (#201)** — S1 · S2 · S3 · S4 · S6 · S8 Done · S5(편집 카드 한 틀) · S7(여러 개 고르기 + 정렬) · S9 남음 | 없음 — ▶ 다음 시작점 |
| **TASK-186** | **시뮬레이션과 실물은 접속 주소만 다르다 (ADR-073)** | MS-008 · MS-006 | **S1 · S2 Done (#201)** — 배정 = 개체 id · 커미셔닝 id 조인 · 0068 · 배정 탭 한 모양 | S3 = MS-006(소비처 · B64) |
| **TASK-188** | **기준정보 CRUD · UX 정합** | MS-007 | **Planned (#201)** | 없음 — TASK-187 뒤 |
| **TASK-185** | **개체 포트 수 = 타입 (ADR-066 결정 4)** | MS-007 | **Done (#200)** — `follow_type` · 다른 키 422 · 접점 409 · 타입 저장 전파 · 0067 · 개체 화면 추가/삭제 제거 | 없음 — 화면 재설계 = 디자인 4차 M12 · M13 |
| **TASK-184** | **링크는 방향 하나 (ADR-072)** | MS-005 · MS-007 | **Done (#200)** — `direction` 은퇴 · 옛 입력 펼침 `{id}~r` · 0066 · 편집기 한 방향 | 없음 — 반대 링크 쌍 표현 = 디자인 4차 질문 B |
| **TASK-176** | **기준정보 보강 (디자인 2차 A 회신 기준 · ②③④⑤⑥⑧⑨)** | MS-007 | **In Progress (#192) — 화면 = 사용자 · 조직 · 운반물(#189) · 로봇(#190) · 설비 · 배경(#191) · 작업지시서 · 작업양식 다이얼로그(#192) Done · ⑨ 전역 설정 + `SettingsView` 정합 Done · 페이지 안내 드로어 · 주문 프레임 · 「잠김」 칩(#192) Done → **TASK-176 Done (#192)**. 인계 = TASK-177 · TASK-178.** 〔#192〕 임포트 = 서버 JSON 왕복(계약 0 · zip 팩 `*`) · v1 꼬리말 · 해시 · 승인 철거 = TASK-177. 〔#191 원문〕 〔배경 계획 원문〕 배경(0052 설명 제거) → 다이얼로그 → 안내 드로어** | 없음 — 시안 전부 확정(A·B·C · **#191 셀/포트 enable · 설정 페이지 수신**) |
| **TASK-177** | **공통 버전 모델 UX (배경 · 규약 · 작업지시서 · 작업양식, ADR-065)** | MS-007 | **Done (#193) — S0 서버(#192 · 0053) · S1 공통 조각 · S2 넷 화면 정합(규약 인라인 · 작업지시서 셸 · 작업양식 카드 편집 · 배경 이관 + 「편집기 열기」 잠김 · 드로어 · 꼬리말 · e2e 21)** | 없음 — 시안 괴리 5 는 일괄 정리 회차 · 핀 기록자 오더 축(`*`) |
| **TASK-180** | **3차 마스터 시안 요청의 구현 몫 (기준정보 · 솔루션 · 편집기 정합 · ADR-069)** | MS-007 · MS-005 | **Done (#198) — S1~S13**(S13 = 실행 모드 화면 넷 · ADR-070 Amendment 1) | 없음 |
| **TASK-178** | **솔루션 1페이지 + 레이아웃 편집기 개편 (디자인 2차 C · ADR-067 월드팩 · ADR-066 Amendment 2)** | MS-007 · MS-005 | **Done (#199)** — S0(#194 · #195) · S1 솔루션 한 페이지(0065 · 선택 = URL) · S2 편집기 오버레이 정리(배치 칸 · 이동 잠금 · 「사용」 넷 · 위치 입력). 재범위 = TASK-178.md §S1 · S2 재범위 | 없음 — 후속 후보 넷(「정책」 칸 B60 · 노드 타입 칩 · 다중 포트 잇기 · 링크 통행 칩) |
| **TASK-179** | **관제 실시간 `enabled` 오버라이드 (ADR-068 · 여섯 = 영역 · 노드 · 링크 · 포트 · 설비 · 로봇)** | MS-005 · MS-007 | **Done (#198)** — S0 = `solution_overrides`(0064) · 엔드포인트 셋 · 매니저 이상 · 라이브만 · 승계(**ADR-068 A1** = 승계 축은 계열이 아니라 **현장**). S1 = **실효값이 관제에 선다** — 실사가 드러낸 것은 관제가 설계값 `enabled` 를 **전혀 읽지 않았다**는 사실이다(편집기에서 끈 링크로 계속 경로를 냈다). ⓐ 월드에 선다 ⓑ 도착(`InitFleet` 동봉 = **재시작 복원**) ⓒ 로봇 축(배차 제외 + 가동률 분모) · **ADR-068 A2**(라이브 층은 `FleetCore` 가 든다 · 로봇의 이름은 **시리얼** · 오버라이드는 **배차**를 막는다). S2 = **꺼짐이 화면에 선다** — 캔버스에 꺼짐 표현 자체가 없었다. 회색 · 점선 · 라벨 글자 한 어휘(편집기와 관제가 한 캔버스) · 객체 팝업 다섯이 한 카드 · 로봇 「비가용」 칩이 상태와 **나란히** · 「지금 꺼진 것」 맵 배지 · 가동률 부제가 분모를 설명. 현장 규칙 = 재승격 뒤 유지 · 매니저 이상 · 발행된 오더는 못 막음(B58) | 없음 — 후속 후보 = 예약 종료 시각 · B58
| **TASK-175** | **배경 에디터 (벡터 편집 · 보정 · 새 버전 발행)** | MS-007 | **In Progress (#188) — S0 서버 계약 Done(0046 · 회전 CRS · probe-vec · 빈 배경 · 소스 · 복원 발행) · S1 화면 착수 가능**(3차 B 회신 #195 수신) | 없음 — ▶ 다음 시작점 |
| ~~**TASK-173**~~ | ~~설비 세 층 (타입 · 개체 · 배치) 정합~~ | MS-007 · MS-005 | **Done (#182) — S1·S2·S3 한 세션 완주.** ADR-062. 후행 = ADR-060 Slice 2(`Port.equip_id` = 배치 id) → ADR-061 | 없음 |
| **TASK-059** | **레이아웃 편집기 (배경 핀 + 오버레이 편집)** | MS-007 | **In Progress — 059A·059B-A·059B-B + 스트림 B 심화 D1~D4 Done (#099·#100·#107·#108)** · 잔여=PDF 임포트(배포 형상 결정 선행)·벽 통과 링크 검출·오브젝트 스토리지 — 전부 트리거 대기 · 상세=[tasks/TASK-059.md](../../../04_implementation/tasks/TASK-059.md) | 없음 |
| **TASK-060** | **관제 뷰 (실시간 맵 · 운영현황 · Live Rewind)** | MS-007 | **In Progress — 상세 tracer Done (#109) · 시안 정합 (#110) · Live Rewind Done (#119) · KPI/알람 스트립 Done (#122) · Q2 오더 다이얼로그 4탭 Done (#177 운반·이동 + #178 작업양식).** 〔#178 작업 탭〕 자리(`{name}`) 형식화 — Solution 이 스켈레톤 target 에서 파생·노출(`JobTemplate.placeholders`·빈 자리 422), 오더 다이얼로그 작업 탭이 양식→자리 입력→`bindings` 제출(하류 `expand`=#176). D1 파생·문자열·범위 tracer([design_decisions_job_template_bindings.md](../../../03_design_artifacts/design_decisions_job_template_bindings.md)). Rust 5+실 바이너리 왕복·vitest 236·e2e 12. 〔#177 Q2〕 운반(origin→dest+payload)·이동(dest+지목 로봇) = 지점=라이브 오버레이·운반물=`/payloads`. 〔#178 둘째 층 L1〕 편집기 target 저작 Done(Master (가) 문자열 유지) — `MissionSkeletonEditor` 스텝 노드 입력·빈 자리 차단·미리보기 `@target`+상세 자리 칩, 자리 있는 템플릿 UI 저작 가능. 검증 jobTemplateMeta 6·vitest 242·job-templates e2e 5. 〔#178 Q4/Q5〕 **코드 완료 확정**(Explore) — Rewind·오버레이·경로 전부 구현됨, "잔여"는 ui_spec §3.2.1 문서 드리프트였고 정정. 유일 실갭=도어/엘리베이터 상태색=서버 계약 후속(설계상 충전기 중심). 〔#178 Q3〕 **처리량 카드 Done** — fleet `GET /timeline/throughput` → KpiStrip 「오늘 완료」(되감기 중 뺌). 평균 임무 소요는 후속(상관키 스키마). 〔#178 Q1〕 **별도 설계 세션 이월** — 백엔드 계약 선행(InitFleet 생명주기·주소 계약 부재·3축 A/B/C, B12). 잔여 = Q3 평균 소요 · Q1(설계 세션) · 자리 라벨/타입(D1 (A)→(B))·TASK-146(작업 탭 셋째 층) · WebRTC = §이월 B11 | 없음 |
| ~~**TASK-066**~~ | ~~servers/order-sim (오더 시뮬레이션)~~ | MS-008 | **Done (#159) — 종결.** ①②③(a:`DeadlineExceeded`·b:`AlarmRaised` 알람 ADR-050)④(재시작 생존 관측 tracer: `fleet-epoch` 헤더+고아 정리) 관통. 이월 라우팅: ④ 지속·복구→**TASK-170** · DB/3프로세스→TASK-067 · 대조 뷰→프론트 · B20→로봇축 · 복수 라이브→TASK-060. 상세=[task_registry](../../../04_implementation/task_registry.md) TASK-066 | 없음 |
| ~~**TASK-170**~~ | ~~Fleet 재시작 영속·복구 + 재커미션~~ | MS-005 + MS-008 | **S0~S5 Done + ㉮ 복구 드릴 실증 (#175) · ADR-051 Accepted (#160·#165).** ㉮(#175) = 전 mTLS·도커 3서버에서 Fleet mid-flight kill→동일 store 재시작 "restored 136 orders, 140 missions"·복구 후 처리 지속 · `run-local-stack.ps1 -RestartFleet` 재현 배선. 〔S5〕 무도커 2프로세스 "restored 12". S3b SQLite durable + S3 미션 재구성(conduit 실 gRPC). **잔여 = live 이어받기 루프**(=conduit-robot 구동 확장, `report_recovery` 계약 이미 존재 — B2/실 vda5050 게이트 아님). 상세=[tasks/TASK-170.md](../../../04_implementation/tasks/TASK-170.md)·[ADR-051](../../../03_design_artifacts/adrs/ADR-051_Fleet_Restart_Recovery.md) | 없음 |
| **TASK-171** | **`conduit` 네이티브 로봇 프로토콜 (Phase 1~2)** | MS-005 + MS-008 | **Phase 1 + Phase 2 착지 (#162·#163)** — 매처 게이트(비선형 DAG→`dag_execution`→VDA5050 거절) + `recovery_policy_for` 배선 + 포트 dispatch 완전 충실도(mission_id·depends_on·mission_source) + **MQTT B2(#163)**: 워크스페이스 최초 실 MQTT(rumqttc dep·rumqttd dev-dep) · `MqttConduitAdapter`+`MqttConduitRobot`(gRPC 형제·**연결방향 역전** robot→broker) · 같은 `pb` 계약(prost)·`to_pb_dispatch` 추출 · **앱-레벨 ack**(DispatchAck.task_id 상관·ack 토픽·dispatch accept/reject 왕복, gRPC 동등) · **mTLS**(probe-tls 재사용·`connect_mtls`/`serve_mtls`·rumqttc use-rustls-no-provider ring 일원화·rumqttd verify-client-cert·무인증서 거부 실증) · **오더 래퍼 전선**(external_id → §D2 ✗ 전량 커버) · **adapter I/O 전용 스레드**(런타임 소유 제거·단일 I/O 스레드·채널 통신·drop-guard 종료) · tracer 7. 검증 conduit 7·fleet lib 190·serve 233·probe-tests 72(라이선스 tripwire green)·workspace green·clippy/fmt 0. **Phase 2 코어 닫힘** — 잔여=실3프로세스(TASK-067). 상세=[tasks/TASK-171.md](../../../04_implementation/tasks/TASK-171.md) | 없음 |
| **TASK-160** | **소프트웨어 세 영역 화면 (패키지 · 릴리즈 · 인스턴스 + agent 발견)** | MS-007 | **슬라이스 0·1·2 Done · B46-A Done (#165) · B46-B Done (#166).** **B46-B** = 강제 종료 액션(`CONTROL_FORCE_STOP` verb·`kill_matching` pid kill·`POST /force-stop` developer·개체 결속 409 거절·확인 다이얼로그) — **실 hung 프로세스 브라우저 관통 실측 완료, 이월 없음**. 상세 = [tasks/TASK-160.md](../../../04_implementation/tasks/TASK-160.md §B46) | 없음 |
| ~~**TASK-172**~~ | ~~운영현황 하루 이력 (서버측 보존·집계, 달력일)~~ | MS-008 | **S0~S3 + S4a·S4b Done → 완주 (#169·#170, ADR-056).** 〔S4b #170〕 보존 설정 UI = **되감기 바 톱니 → 다이얼로그**(시안 회신이 Master 개입 3건으로 전역 페이지에서 이동 — 보존값은 fleet마다 다르니 관제 뷰 맥락에). `RetentionSettings.tsx`·RewindBar 톱니·`getRetention`/`putRetention`·RBAC `fleet:configRetention`(사다리 구현). vitest 235·e2e 24/24 실 스택 왕복. 〔S4a〕 fleet 소유·영속·런타임 실효 `GET/PUT /config/retention`(Administrator+). 상세=[tasks/TASK-172.md](../../../04_implementation/tasks/TASK-172.md) 〔S3 #170〕 프루닝을 이벤트 결속→**실 벽시계·유휴 안전**: 채널 `std::sync::mpsc`(`recv_timeout`)·startup+시간 기반 프루닝·`RETENTION_DAYS_DEFAULT` SSOT. **Master 결정 = mcap(24h)↔ops(30d) 두 축 유지 + 관계 문서화**(S4에서 함께 노출). writer_tests 3·serve 244·실 바이너리 구동(stale 프루닝·라이브 4행). 〔S0~S2 #169〕 카운트·목록을 클라 200-cap(개수축) 아닌 **서버 SQLite 이벤트 인덱스**에서 **오늘(달력일·서버 로컬 TZ) 창** 집계·페이지 → 세션 내내 누적 안 함·자정 리셋·리와인드 무관. S1=`timeline_index.rs`+writer 스레드+serve 세 번째 sink+`/timeline/summary`·`/list`(보존 30일 config). S2=클라 카운트(summary)+「더 보기」(list 페이징·카운트=목록 일치). 검증 serve 241·vitest 231·e2e 23/23. **다음 = S3 프루닝 정착 → S4 설정 페이지.** ⚠ S2b 교차 run 벽시계 후속. 상세=[tasks/TASK-172.md](../../../04_implementation/tasks/TASK-172.md)·[ADR-056](../../../03_design_artifacts/adrs/ADR-056_Ops_History_Daily_Index.md) | 없음 |
| **B20** | **로봇 fault 축 (알람 계약 배선 + 상시 활성 패널 + 원천 분류)** | MS-005 + MS-007 | **백엔드 관통(#167 ADR-054) + 프론트(#168 알람 탭 「활성」) + 원천 분류·미스매치(#169 ADR-055).** #169: 알람 원천 3값(Robot/Control/Platform 예약)·`AlarmOrigin` 필드·미스매치 감지기(`robot_state_mismatch` Control 상시)·타임라인 축 기동(접속 시 실 녹화 시드). 상세=[ADR-055](../../../03_design_artifacts/adrs/ADR-055_Alarm_Origin_Taxonomy.md). 〔#167 원문 ADR-054〕 — `AlarmGrade`/`SafetyZone`/`core/probe-alarm` 배선(호출자 0이었음): probe-alarm(`recovery`+`reconcile_source`)·계약(`ReportedAlarm`+`RobotStateUpdated.alarms`)·Fleet(`AlarmManager`·`FleetUpdate.alarms`+`RobotLive.alarm_grade`·AlarmRaised/**첫 AlarmCleared** 발행)·conduit(첫 발행자·loopback `report_alarms`)·vda5050(빈). 트레이서 `conduit_alarms`(실 gRPC 래치 E-stop→raise→clear). 상세=[ADR-054](../../../03_design_artifacts/adrs/ADR-054_Robot_Alarm_Contract_Shape.md)·[설계노트](../../../03_design_artifacts/design_decisions_robot_alarm_axis.md) | **프론트 상시 알람 패널 = 시안 대기**(Master 수정 후 회신) |
| ~~**TASK-064**~~ | ~~`servers/agent` — 대리인(발견 · 코디네이션 · 원격 설치)~~ | MS-008 | **Done (#157) · 종결 (#158).** ①②③·④-a/b/c/d 전부(발견·헬스·전송·설치·롤백·콘솔 SW 업데이트 주문 브리지). ⚠ 실 3서버 왕복·mTLS·per-robot 거부 → TASK-067. 상세=[tasks/TASK-064.md](../../../04_implementation/tasks/TASK-064.md)·[task_registry](../../../04_implementation/task_registry.md) | 없음 |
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
| **#201** | 2026-09-15~16 | **디자인 회신 반입 → 로봇 배정 = 개체(ADR-073) → TASK-186 S1 · S2 → TASK-187 S1 · S2 · S3(설비 세 칸) · S8 · S6 · S4 → 마감** | 0068 · solution · world · SolutionDetailView · 설비 · 편집기 · 규약 · e2e | ✅ TASK-186 S1 · S2 · TASK-187 여섯 슬라이스 · 코드 커밋 11 `[skip ci]` · vitest 304 · 결함 셋(시리얼 조인 · 막힌 타입 포트 입구 · 놓자마자 고친 값 소실) · 마감 푸시 1회 |
| **#200** | 2026-09-14 | **디자인 4차 요청 → Master 판정 넷 → ADR-072 · ADR-066 통합본 → TASK-184 · 185 → 마감** | 0066 · 0067 · world · solution · 편집기 · 설비 | ✅ TASK-184 · 185 Done · 커밋 6 `[skip ci]` · e2e 99 · 〔#201 보충 — #200 마감이 이 행을 남기지 않았다〕 |
| **#199** | 2026-09-13 | **브리핑(미푸시 25 · CI 9/5 뒤 없음) → 「정리 안 된 문서부터 · 계획대로」 → TASK-178 재범위(#196~#198 이 먼저 지은 것 대조) · TASK-179 머리 → S1-a 서버(0065 `solution_rows` · `SolutionRow`) → `tsc -b` 빨간불 발견 · fix 분리 → S1 솔루션 한 페이지 → S2 편집기 오버레이 정리 → e2e 가 스위치 이름 · 늦은 `singleclick` 을 잡음 → 전 게이트 → 마감** | TASK-178 · 0065 · SolutionsView/DetailView · LayoutEditorView/Canvas · OverrideSwitch · e2e 3 스펙 · 로케일 3종 · knowledge_base | ✅ **TASK-178 Done** · 커밋 7(코드 5 · 문서 2) `[skip ci]` · solution 299 + 308 · tsc/eslint 0 · vitest 293 · e2e 99 통과 · 1 skip · 실패 2 = sw-packages(기존) · 실측 스크린샷 4 · 마감 푸시 1회(#198 포함 32건) |
| — | — | 이전 세션(#198 · #197) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#201 마무리 하베스트 이관분` (R1 — 최근 3세션 = #201·#200·#199) | — | — |
| — | — | 이전 세션(#196 ~ #137) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#199 마무리 하베스트 이관분` (R1 — 최근 3세션 = #199·#198·#197) | — | — |
| — | — | 이전 세션(#140) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#143 마무리 하베스트 이관분` | — | — |
| — | — | 이전 세션(#139) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#142 마무리 하베스트 이관분` (R1 — 최근 3세션 = #142·#141·#140) | — | — |
| — | — | 이전 세션(#138) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#141 마무리 하베스트 이관분` (R1 — 최근 3세션 = #141·#140·#139) | — | — |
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

**#201 마감 → 다음 = ① TASK-187 S5 · S7 · S9**(편집 카드 한 틀 · 여러 개 고르기 + 정렬). ② 🎨 요청 19 회신 ③ ⏰ 9/21 CI 풀런(미검증 코드 커밋 82). ⚠ **로컬** — `solution-serve-test` · vite 는 마감 때 껐다 · docker `probe-postgres` · `probe-redis` Up · 개발 DB 마이그레이션 **68**. e2e 는 `solution-serve-test` 를 `test-support,insecure-plaintext` 로 빌드해 띄운다(OTA 키는 `solution-sign-package keygen` 으로 새로). 상세 = project_state §다음 시작점.
〔이전〕 **#200 마감 → 다음 = TASK-175 S1** · 디자인 4차 회신 대기 · 9/21 풀런. 〔#201 보충 — #200 마감이 이 줄을 남기지 않았다〕
〔이전〕 **#199 마감 → 다음 = ① TASK-175 S1**(배경 에디터 화면 · S0 서버 계약 #188 Done · 3차 B 회신 #195 수신). ⚠ **로컬** — `solution-serve-test`(:8080) 는 마감 때 **껐다**. vite dev(:5173) · docker `probe-postgres` · `probe-redis` 는 떠 있다. e2e 를 돌리려면 `solution-serve-test` 를 `test-support,insecure-plaintext` 로 빌드해 다시 띄운다(0065 까지 든 바이너리). ⚠ **세션 시작에 `tsc -b` 를 한 번 잰다** — 기록된 숫자는 틀릴 수 있다(#198 → #199). ⏰ **9/21 CI 풀런 1회**(미검증 코드 커밋 66). 상세 = project_state §다음 시작점.
〔#198 · #197 다음 시작점 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#201 마무리 하베스트 이관분` (R1)〕
〔#195 이하 다음 시작점 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#199 마무리 하베스트 이관분` (R1)〕

## 최근 결정/작업 메모

> 최근만. #061~#031 상세는 [state_archive.md](../../../06_evolution/state_archive.md) `최근 결정/작업 메모`.

- **#201 (2026-09-15~16)**: **Master 결정** — 디자인 회신부터 · 로봇 배정 = 개체 배정 하나(「모르게」 · 수량 = 개체 수 · 시뮬 ↔ 실물 = 접속 주소뿐 · 로봇마다 포트는 실측 전까지) · 나머지 권고대로(구성 탭 머리 = 요약 띠 · 패키지 보관 없음 · 주소 = 파생 + 덮어쓰기) · 「TASK-187 까지만」 · 설비만 세 칸 · M2 = 편집기 저장 때 함께 · 노드 제약 · 고아 오버라이드 = 반영 뒤 같이. **AI 판단** — TASK-186 S3 보류(소비처 없음). **교훈** — 🧭 항목 계약을 지었으면 📥 를 남긴다 · 저장 경로는 e2e 로 지나간다(놓자마자 고친 값 소실) · 프롭 이름이 `Object.prototype` 과 겹치지 않게.
- **#200 (2026-09-14)**: **Master 판정 넷** — 링크 단방향(ADR-072) · 포트 수 = 타입(ADR-066 결정 4 · 전파 동의) · 끄기 ≠ 삭제 · 개발 용어 금지. 상세 = [세션로그 #200](session_logs/session_2026-09-14_001.md). 〔#201 보충〕
- **#199 (2026-09-13)**: **Master 결정 둘** — 「정리 안 된 문서부터」(TASK-178 이 #195 에 멈춘 것 = 재범위가 먼저) · 「계획대로」(S1-a 서버 파생 칸 · S1 · S2 · 짓지 않을 넷). **AI 판단(Master #198 위임 범위)** — 행 액션 낱말 「복사」로 통일(시안 「복제」) · 삭제 아이콘 유지 · 목록 행은 `SolutionRow` 별도 타입(`Solution` 과 `RETURNING *` 일곱 곳 무변경) · 뷰는 열 명시. **교훈 3** — ⓐ 기록된 게이트 숫자는 HEAD 에서 다시 잰다(#198 「tsc 0」이 틀림) ⓑ 라이브러리가 넣는 기본 속성과 사용자 속성이 합쳐지는 방식은 소스로 확인한다(MUI 7 `Switch` — `inputProps` 는 덮이고 `slotProps.input` 은 대체한다) ⓒ 순서를 뒤집으면 이벤트 타이밍도 뒤집힌다(놓는 순간 도구가 바뀌어 늦은 `singleclick` 이 새 도구로 읽힌다).
- **(#198 · #197 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#201 마무리 하베스트 이관분` — R1 최근 3세션 = #201·#200·#199)**
- **(#194 · #187 · #186 · #185 · #182 · #164-B · #164 · #163 · #158 · #159 · #149 · #143 · #141 · #135 · #134 · #129 · #125 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#199 마무리 하베스트 이관분` — R1 최근 3세션 = #199·#198·#197)**
- **(#160 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#163 마무리 하베스트 이관분` — R1 최근 3세션 = #163·#162·#161)** — A(order-sim 대조 뷰) + B(TASK-170 재시작 복구 ADR-051 S0~S4). 교훈: 경계 주장은 구조체로 실측(복원 단위=미션·(미션+태스크)⊃VDA5050) · 파급은 코드가 정정(16곳→1곳) · tracer→slice→seam 점증 → 메모리 `verify-expressiveness-boundaries-against-structs`.
- **(#157 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#160 마무리 하베스트 이관분` — R1 최근 3세션 = #160·#159·#158)** — TASK-064 ④-d 콘솔 SW 업데이트 주문 다이얼로그 + 제출 브리지. 교훈: 「전선까지 서 있다」가 반쪽(`declared-is-not-effective`, ADR-049 신설) · 실 브라우저가 heading vs dialog 갈랐다(`verify-by-running`).
- **(#156 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#159 마무리 하베스트 이관분` — R1 최근 3세션 = #159·#158·#157)** — TASK-064 ④-c-②-a(신호→설치)+③(완료 loopback)+②-b(전송 mTLS) → ④ 백엔드 관통. 교훈: 신설 전 있는 것부터(4번째 재발) · 실사가 두 슬라이스 연속 계획 정정.
- **(#155 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#158 마무리 하베스트 이관분` — R1 최근 3세션 = #158·#157·#156)** — TASK-064 ④-b-②b 주차·hold + ④-c-① Fleet→Solution 신호. 교훈: Master 결정이 hold 를 2 task 로 갈랐다 · 큰 슬라이스는 tracer 로 방향부터 · ⚠ Solution 통합 미실행(DB 게이트).
- **(#154 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#157 마무리 하베스트 이관분` — R1 최근 3세션 = #157·#156·#155)** — TASK-064 ④-b-②a 배차 전 핀 + `Move.robot` 소비처. 교훈: **실사가 설계를 굳혔다**(`mission_robot` 재사용 = 배정 코드 무변경) · 의도적 경계(전선 미탑재는 ②b).
- **(#153 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#156 마무리 하베스트 이관분` — R1 최근 3세션 = #156·#155·#154)** — TASK-064 ④-b-① 엔드투엔드. 교훈: **설계 서사가 약속한 배선은 실사로 확인**(포트 주석·§1-2 둘 다 미구현이었다 → 메모리 `declared-is-not-effective`).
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

- **#201 — TASK-187 S5 · S7 · S9**(B61) · S3 손질(B62) · 노드 제약 `bidirectional` · 고아 오버라이드(B63 · Master 「반영 뒤 같이」) · TASK-186 S3 → MS-006(B64) · 디자인 요청 19 · TASK-188 · ⏰ 9/21 CI 풀런(82). SSOT = project_state §이월 백로그 표.
- **#199 — TASK-178 후속 후보 넷**(「정책」 칸 = B60 · 노드 타입 칩 = 계약 없음 · 여러 포트 한 번에 잇기 = 선택 모델 · 링크 통행 칩 = 계약 셋) · ⏰ **9/21 CI 풀런**(미검증 코드 커밋 66 · 의존성 변경 1) · ⚠ 아래 #188 · #187 · #186 항목은 대부분 해소됐다(TASK-176 · 177 · 178 Done · ⓕ 은퇴 · 디자인 회신 대기 0) — 살아 있는 이월의 SSOT 는 project_state §이월 백로그 표다.
- **#188 — TASK-176 화면**(A 회신 기준 · ⑧ 운반물 타입 계약 + `reach_mm` 서버 포함) · **TASK-175 S1~S3**(B 회신 뒤 · 위저드 `description` 필수 전환) · **디자인 B·C 회신 대기**(RBAC 표 되돌림 · 「출발점」 셀렉트 판단) · **TASK-174 ⓕ**(C 회신 뒤) · **조직 컬럼 rename**(화면과 함께) · **배치 시 포트 자동 생성**(ADR-066 결정 4 · C 뒤) · **Master 검수 대기 서버 판단**(조직 소유 = 필터 축 · `referenced_by.live` 은퇴 포함 · `comm_id` 보존 · 없는 사용자명 미기록 · #188 AI 판단 = 위저드 설명 선택 유지 · 잠금 = 무기한 `locked_until` · 활동 이력 = 행위자 기준 · 설비 배치 이름 = 시리얼 채번) · ⏰ 9/21 CI 풀런(미검증 코드 커밋 #187 4 + #188 1).
- **#187 — TASK-174 ⓕ**(설비 카드 오버라이드 축소 · Master 시안 손질본 뒤) · **ADR-064 확인** · **TASK-176**(②③⑥⑤④ 화면) · **TASK-175**(S0~S3) · **디자인 2차 마스터 요청 대기**(「출발점」 셀렉트 존치 판단 포함) · **월드팩 → 승격 산출물 정렬 ADR 후보** · **Master 검수 판단 15건**(#186 7 + #187 8) · 기존 결함 2(`sw_instances` 테스트 원시 파라미터 · `test_support_gate` expect_used).
- ~~**#186 — TASK-174 후속 6건**~~(5/6 Done #187 · ⓕ 만 위로) · ~~**Master 검수 판단 7건**~~(위 15건에 합류) · **⏰ 9/21 CI 풀런**(그전 `[skip ci]`) · **표준 행 표 액션 숨김**(공용 CrudTable) · **`tests/test_support_gate.rs` expect_used 3**(feature clippy 조합, CI 무관) · **`sw_instances` 테스트 원시 `?organization_id=`**(누적 행에 밀리는 기존 결함).
- **#130 신설 — CI 는 무료 분을 쓴다.** 비공개 리포라 실행마다 계정 쿼터를 소모하고(Free 월 2,000분 · macOS 10× · 결제수단 없으면 소진 시 **차단**), 8/1~8/2 이틀에 **69%** 를 썼다. 정책 SSOT = `CLAUDE.md` §CI 실행 정책(**기본 스킵**, 6조건일 때만 실행). **9월 이후 이 정책으로 무료 분을 쓴다**(Master).
- **#130 신설 — 공개 전환은 열린 판단.** 표준 러너가 무료가 되지만 **커밋 521개 전부**가 공개되고, `b9e0b3f`(#106 기록 문구 정리) **이전 327 커밋에 옛 문구가 남아 있다**. 실제 비밀키는 히스토리에 없다(확인 완료). **IP·고용 경계 판단이 선행하므로 AI 가 정하지 않는다.**
- **단일 SSOT = project_state §이월 백로그 표(상시 휴대, #105 신설).** ⚠ **#141**: 그 표가 `0663d97`(#139 마감)의 R1 하베스트에 딸려 나가 **두 세션 동안 없었고**, `git show 0663d97^:…` 로 **전문 복원**했다. R1 규칙에 *"이 표는 하베스트 대상이 아니다"* 를 박았다. 본 문서의 구 저심각 목록(TASK-134·TASK-104 실드라이버 후속·e2e 헬퍼 추출·TASK-049 리뷰 노트 3건·TASK-130 de-sim)은 그 표의 C2 행으로 이관.

---

## 참조 세션 로그

> 최근만. #001~#043 전체 표는 [state_archive.md](../../../06_evolution/state_archive.md) `참조 세션 로그`.

| 세션 | 날짜 | 주요 내용 |
|------|------|----------|
| **#201** | 2026-09-15~16 | **디자인 회신 반입 · ADR-073 · TASK-186 S1 · S2 · TASK-187 S1~S4 · S6 · S8** → [session_2026-09-15_001.md](session_logs/session_2026-09-15_001.md) |
| **#200** | 2026-09-14 | **디자인 4차 요청 · ADR-072 · ADR-066 통합본 · TASK-184 · 185** → [session_2026-09-14_001.md](session_logs/session_2026-09-14_001.md) |
| **#199** | 2026-09-13 | **TASK-178 재범위 → S1 · S2 → Done** — 0065 `solution_rows` · 솔루션 한 페이지 · 편집기 배치 칸 · 이동 잠금 · 「사용」 넷 · 위치 입력 · `tsc -b` 오류 셋 · MUI 7 `Switch` 이름 → [session_2026-09-13_002.md](session_logs/session_2026-09-13_002.md) |
| — | — | #198 · #197 행 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#201 마무리 하베스트 이관분` |
| — | — | #196 이하 행 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#199 마무리 하베스트 이관분` (이 표는 #189~#196 · #124~#142 가 원래 비어 있었다 — 세션별 상세 = 각 세션 로그) |

- 더 이전(#001~#066)은 `session_logs/` 디렉토리 + [state_archive.md](../../../06_evolution/state_archive.md).
