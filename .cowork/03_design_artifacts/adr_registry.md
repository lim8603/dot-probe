# ADR Registry

> 아키텍처 의사결정 인덱스 — 승인된 결정과 검토 중 결정을 짧게 추적한다

---

## 목적

- ADR의 상태와 제목, 날짜를 빠르게 확인한다
- 상세 결정 내용은 `adrs/ADR-*.md`에서 관리한다
- 기술스택, 설계 변경, 주요 예외 판단의 추적 기준으로 사용한다

---

## 기록 규칙

- registry에는 `ADR-000` 같은 더미 ID를 남기지 않는다.
- 항목이 없을 때는 표에 예시 행을 넣지 않고 `현재 등록 ADR 없음`만 남긴다.
- `관련 Intent`, `관련 Milestone`에는 실제 연결된 ID만 적고, 관계가 없으면 `없음`으로 적거나 비운다.
- 대체되거나 폐기된 ADR도 삭제하지 않되, 상태를 실제 값으로 갱신하고 대체 ADR이 있으면 `비고`에 남긴다.

---

## ADR 목록

| ADR ID | 제목 | 상태 | 날짜 | 관련 Intent | 관련 Milestone | 문서 경로 | 비고 |
|--------|------|------|------|-------------|----------------|----------|------|
| ADR-001 | FleetInterfacePort Trait API (구 RobotAdapter) — dispatch/interrupt 이원 구조 | Accepted | 2026-03-30 | INT-003, INT-004 | 없음 | `adrs/ADR-001_RobotAdapter_Trait_API_Redesign.md` | 개념설계 §11.4 대비 변경. **2026-06-15 (DD-002): trait RobotAdapter → FleetInterfacePort, 크레이트 probe-adapter → ports/probe-fleet-interface. dispatch/interrupt 설계 불변** |
| ADR-002 | Capability 동적 Set 모델 — HashSet + Well-Known 상수 | Accepted (Amendment 2026-07-08) | 2026-03-30 | INT-003, INT-004, INT-001 | MS-005, MS-007 | `adrs/ADR-002_Capability_Dynamic_Set_Model.md` | 개념설계 §11.3 대비 변경. **Amendment 2026-07-08 (#083): 능력 원천 = VDA5050 3.0 Factsheet(하이브리드 거버넌스) + Capacity/Attribute 정량 층 형식화 + 매칭 2단(⊆ ∧ 제약만족). ADR-021 동반** |
| ADR-003 | Event Log 저장 파이프라인 — Append-only File + Redis Stream + TimescaleDB 3계층 | Accepted | 2026-04-03 | INT-002, INT-004, INT-005 | 없음 | `adrs/ADR-003_EventLog_Storage_Pipeline.md` | CON-006 확정, Live Rewind 도입 |
| ADR-004 | Hexagonal Architecture + DDD 전술 패턴 + Event Sourcing 하이브리드 | Accepted | 2026-04-04 | INT-001 ~ INT-007 | MS-001 ~ MS-007 | `adrs/ADR-004_Hexagonal_Architecture.md` | Hexagonal/DDD/ES 핵심 결정 유효. **디렉토리 정본 = ADR-016** (R0 hard reset 2026-06-15: §4 구 트리 + amendment box 제거) |
| ADR-006 | Robot Port Architecture — 전체 시스템 플러그인 설계 | Accepted | 2026-04-06 | INT-001 ~ INT-007 | MS-004 ~ MS-009 | `adrs/ADR-006_Robot_Port_Architecture.md` | ADR-004 확장, Port Trait 전 계층 적용, 설정 기반 조립, §2 device runtime(TASK-082), ControlRuntime\<T\>. **trait/크레이트 위치 정본 = ADR-016** (R0 hard reset 2026-06-15: amendment 5건 제거, TASK-082 device 설계는 §2 본문 흡수). §3 ControlProfile 조립 = ADR-014 |
| ADR-007 | 경로 계획 알고리즘 선택 — Cost-Aware A* 우선, Hybrid A* 후속 | Accepted | 2026-04-07 | INT-003, INT-004 | MS-004, MS-005 | `adrs/ADR-007_Path_Planning_Algorithm_Selection.md` | JPS/Field D*/State Lattice/DRL 탈락 근거 포함, TASK-040 범위 변경 |
| ADR-008 | TraversalGrid Local Costmap 전환 | Accepted | 2026-04-07 | INT-003, INT-004 | MS-004 | `adrs/ADR-008_Global_Local_Costmap_Separation.md` | TraversalGrid 롤링 윈도우 전환, 전체 맵 단일 그리드 확장성 문제 해소 |
| ADR-009 | 3-Tier Navigation Architecture | Accepted | 2026-04-07 | INT-003, INT-004 | MS-004, MS-005 | `adrs/ADR-009_Three_Tier_Navigation_Architecture.md` | Fleet Routing / Robot Global / Robot Local 계층 분리, 실패 에스컬레이션 |
| ADR-010 | MPPI 로컬 플래너 알고리즘 선택 — DWA→MPPI 전환, DoubleSteer 커스텀 모델 | Accepted | 2026-04-08 | INT-003, INT-004 | MS-004 | `adrs/ADR-010_MPPI_Local_Planner_Selection.md` | ADR-007 대응 (글로벌→로컬), TASK-032 범위 변경 |
| ADR-011 | LocalizationPort 계약 — PoseQuality 필수 + CovarianceProvider 선택 | Accepted | 2026-04-09 | INT-003, INT-008 | MS-004, MS-012 | `adrs/ADR-011_LocalizationPort_Contract.md` | nav_ref Covariance-first 재해석, TASK-035 선행. Trait 위치 = `ports/probe-localization` (ADR-016 R2; 구 ADR-013 트리 `core/probe-port-localization`), 내용 동일 |
| ADR-012 | 2-Layer Device 추상화 — 행동 계약(Layer 1) + 하드웨어 확장(Layer 2) | Accepted | 2026-04-09 | INT-003 | MS-010, MS-006 | `adrs/ADR-012_Two_Layer_Device_Abstraction.md` | ADR-006 확장, 시뮬레이션 원칙 "행동, 물리 아님" 적용. Layer 1 trait 분산 위치는 ADR-013 따름 |
| ADR-013 | Port Slot Layout & Directory Convention — 슬롯 단위 룰 + 책임 카테고리 그룹화 | **Superseded by ADR-016** | 2026-04-10 | INT-001 ~ INT-008 | MS-004, MS-005, MS-009 ~ MS-013 | `adrs/ADR-013_Plugin_Architecture_Directory_Layout.md` | ADR-016 (2026-06-15) 이 디렉토리 룰북 대체. 슬롯/책임카테고리/명명/SDx framing 은 ADR-016 R1~R4 로 계승. amendment trail 3건 제거. 본문은 historical |
| ADR-014 | Bundle Architecture — robot-bundle/fleet-bundle 빌드/배포 단위 + 이기종 fleet | Accepted | 2026-04-10 | INT-001 ~ INT-008 | MS-004, MS-005, MS-009, MS-010 | `adrs/ADR-014_Bundle_Architecture.md` | ADR-006 §3 amend. ControlProfile = `ports/probe-profile` (ADR-016 R2; 구 트리 `core/probe-port-control-profile`), bundles/ 옵션 4, 이기종 fleet (fleet-bundle 이 여러 robot-bundle 에 의존), 첫 인스턴스는 MS-005/MS-009 진입 시 |
| ADR-015 | Fleet Server Internal Architecture — Dual-Loop + Robot Session Actor | Accepted (§8 Amendment 2026-06-25) | 2026-04-13 | INT-001 ~ INT-008 | MS-005, MS-011 | `adrs/ADR-015_Fleet_Server_Internal_Architecture.md` | ADR-004/006/014 확장. Dual-Loop (5 Hz tick + Fast Path), Robot Session Actor (Digital Twin), Plugin 동기/비동기 분리, Host/Client 연동 패턴. **§8 Amendment 2026-06-25: Fleet 도메인 위치 `core/probe-fleet/` → `servers/fleet/` (ADR-016 R2가 supersede, 공유 소비자 테스트 미달)** |
| ADR-016 | Probe Variant Hexagonal Architecture — 시스템 최상위 분류(hexagon) + 계약/구현/커널 3분리 + YAGNI 크레이트 승격 | Accepted | 2026-06-15 | INT-001 ~ INT-008 | 전 Milestone (특히 MS-005/MS-010/MS-011) | `adrs/ADR-016_Probe_Variant_Hexagonal_Architecture.md` | TASK-128 / PROP-001 (Approved) 근거. 룰북 R0~R4 + 목표 트리 + D1~D6. **robot hexagon 슬라이스 빌드+구동 검증 완료 (#061)** → 후속 ADR-001/004/006/013 hard reset + 나머지 크레이트 E2 점진 이주 |
| ADR-017 | Simulation Architecture — 2평면 분리 (로봇 제어 통일 vs 시뮬레이터 관리) + 디바이스 계층 스왑 + `SimulatorControlPort` (Solution↔Simulator) | Accepted | 2026-06-15 | INT-002, INT-003, INT-004 | MS-006, MS-010, MS-003 | `adrs/ADR-017_Simulation_Architecture.md` | sim/실물 동일 로봇 제어 계약(VDA5050/EX/Custom) 유지, sim = robot 코드 + 가상 디바이스. 시뮬레이터 관리는 Solution↔Simulator 별 평면. probe-adapter-sim = 테스트 stub 재분류. TASK-129/130 |
| ADR-018 | Teleop Input Binding Architecture — 3계층 분리 (원시 입력 디바이스 / 보편 게임패드 드라이버 / 모델별 바인딩 프로파일) | Accepted | 2026-06-16 | INT-003 | MS-010 | `adrs/ADR-018_Teleop_Input_Binding_Architecture.md` | TASK-083 후속. 게임패드 매핑이 키네마틱스×어태치먼트 조합마다 달라 바인딩을 ModelConfig 데이터로 집약. JoyAxes 차량의미→원시축 amendment(TASK-131), gilrs 드라이버(TASK-132), TeleopBinding(TASK-133). deadman=enable 버튼 홀드(teleop_twist_joy 선례) |
| ADR-019 | Framework Consumption — Probe 를 `.probe` 서브모듈로 vendor 하는 다운스트림 통합 모델 (헥사곤별 소비 프로파일) | Accepted | 2026-06-24 | INT-001 ~ INT-008 | MS-009, MS-010, MS-005, MS-006 | `adrs/ADR-019_Framework_Consumption_Downstream_Integration.md` | `.probe` 무수정, 벤더 prefix `{vendor}-{slot}-{name}` 공존(probe-=불변). **헥사곤별 mix-and-match 소비**(robot/fleet/solution/agent) × 2모드(extend=plugin작성 / adopt=config배포). ports=semver 안정. workspace exclude `.probe`. Sim-First 스왑. companion: `downstream_integration_guide.md`. 근거 TASK-086/087/088(#064) |
| ADR-020 | Layout / Solution / Bundle Domain Model — 하이브리드 레이아웃(배경 마스터+솔루션 오버레이) · 핀 통일(Draft·Live 배경 버전 핀) · 현장당 단일 라이브+게이트=전환 · Run Bundle | Accepted (2026-07-08 개정 #084) | 2026-07-03 | INT-001, INT-005, INT-002 | MS-007, MS-006, MS-003 | `adrs/ADR-020_Layout_Solution_Bundle_Domain_Model.md` | **#080 결정**: 시안 검토 중 맵/레이아웃 누락 발견 → 도메인 재정련. 배경(원본+타일+CRS)=전역 기준정보 공유참조 / 오버레이·트래픽=솔루션 소유(변형=복사). 현장당 LIVE≤1, 게이트 통과 시 스위칭(롤백=직전 번들). 배경 버전 불변+해시 핀(GB 복제 회피). 게이트에 Layout Integrity 추가·"변경 승격 관문"으로 일반화. ADR-014 "bundle"(크레이트)와 용어 구분. **↻ #084 개정**(구현·캐노니컬 반영 전, 본문 직접 개정): 축 4·5 "참조/스냅샷 분리" → **"핀 통일"**(Draft·Live 모두 배경 버전@해시 핀, 게이트=검증+active 전환·빌드 없음, 무음 전파 방지 로직/전파 팬아웃 삭제, 배경 변경=명시 "배경 업데이트" 액션). 레이아웃=합성 재프레이밍(소유 안 나뉨). SideNav 배경 마스터 라벨 = **"배경"**(맵/CAD 폐기, 역할 기반). 근거·상세 = `design_decisions_solution_client.md` §8, 세션 #084. **✅ 캐노니컬 반영 완료(TASK-141, #087)**: domain_model v1.2(Map/Overlay/RunBundle 핀 통일) + ui_spec v2.0 + ia_map v1.0 |

| ADR-021 | 작업 명령 도메인 & L0~L4 레이어링 — VDA5050 3.0 경계 + 기존 3-tier 채택 | Accepted | 2026-07-08 | INT-004, INT-003, INT-001 | MS-007, MS-005, MS-006 | `adrs/ADR-021_Task_Command_Domain_Layering.md` | **#083 결정**: Order/Mission/Task 3-tier를 캐노니컬 척추로 채택(새 JobOrder 타입 폐기). L0 VDA5050 3.0 경계 / L1 Mission / L2 조율 / L3 작업정의·워크플로우 / L4 원천·클라이언트. Task `StepKind{Primitive|PackRef}`(고정/지시). 신규 애그리거트 = `JobTemplate`+`MissionGroup`/`CompositeRobot`만. 원칙: 경계서 VDA5050과 안 싸움·조율 안 욱여넣음·포괄모델≠포괄구현. **✅ 캐노니컬 domain_model 편입 완료(TASK-141, #087)**: v1.2 §3.6(StepKind·L0~L4·MissionGroup)·§3.7(JobTemplate) |
| ADR-022 | 크로스맵 미션 & 라이브 경계 분리 — ADR-020/#081 "CAD당 단일 라이브" 정정 | Accepted | 2026-07-08 | INT-002, INT-004, INT-001 | MS-007, MS-005 | `adrs/ADR-022_Cross_Map_Mission_Live_Boundary.md` | **#083 결정**: 미션은 맵(층/CAD) 경계를 넘을 수 있고(플릿 전역 소유), 맵 전환은 `ResourceLease{Elevator}` 경유. "라이브"를 뷰 셀렉터(관제 연결) 축으로 좁혀 미션 소유 축과 분리 → UC-F3 해소. ADR-020 나머지 핵심(하이브리드 레이아웃·불변 번들)은 불변. **✅ ui/ia 반영 완료(TASK-141, #087)**: ui_spec §3.2.0(라이브 셀렉터=관제 연결 축) + domain_model §3.6/§3.7 불변식 |
| ADR-023 | 맵 렌더링 엔진 선정 — OpenLayers (MapLibre 대체, 단일 엔진) | Accepted | 2026-07-18 | INT-005 | MS-007 | `adrs/ADR-023_Map_Rendering_Engine_Selection.md` | **#098 결정(TASK-138 스파이크)**: tech_stack 의 MapLibre 채택은 개념설계 §7.6.2(OpenLayers 선정)를 ADR 없이 뒤집은 반전(2026-03-31, 품질저하 구간). 스파이크 실측 = OL 비지리 m CRS·편집 내장·통합 우세, 성능은 래스터타일+컬링으로 동등(AOI 40~47fps). 분리(편집기/모니터링 이원)는 유지보수 이중화로 기각. **maplibre-gl 제거, ol 단일.** tech_stack 정정 + TASK-138 Done + 스파이크 폐기 |
| ADR-024 | 배경 / Map / 레이아웃 3층 명명 확정 — `layouts` 식별자 폐기 | Accepted | 2026-07-18 | INT-005 | MS-007 | `adrs/ADR-024_Map_Background_Layout_Naming.md` | **#099 결정(#097 백로그 D1 해소)**: UI 라벨=**배경** / 도메인·코드·API=**`Map`/`maps`** / 합성 결과=**레이아웃**(별개 개념, `/solutions/:id/layout`). 캐노니컬(domain_model v1.2·ia_map v1.0)은 이미 `Map` 이행 완료였고 **코드만 `layouts`에 남은 드리프트** → 서버 `layouts`→`maps`·`world_packs.layout_id`→`map_id` 리네임 + openapi/클라 이행. 하위호환 alias 없음(공존 시 D1 미해소). 소비자=자사 클라 1뷰뿐이라 이행 비용 최저점. TASK-059 편집기가 첫 소비자 |
| ADR-025 | Fleet 실시간 채널 계약화 — utoipa/OpenAPI 편입 (proto/gRPC-web 소비 기각) | Accepted | 2026-07-19 | INT-005, INT-004 | MS-007 | `adrs/ADR-025_Fleet_Realtime_Channel_Contract.md` | **#101 결정(TASK-153 이행 방식)**: `FleetUpdate` WS 페이로드를 utoipa 계약에 편입 — fleet 서버 openapi 바이너리 신설(솔루션 관용구 복제)+드리프트 가드, 클라 수동 `fleetTypes.ts`→codegen 유래+런타임 가드 파싱. 전송=현행 WS JSON 유지. `fleet.proto`는 존치하되 웹 클라 계약 SSOT=openapi.json. 재평가 트리거=로봇 수백 대 고빈도 스트림(그때 proto 재검토) |
| ADR-026 | sans-IO 도메인 전이 규율 — 신규 전이 코드 = 순수 `step(state,input)→(state',events)` 기본값, 소급 없음 | Accepted | 2026-07-21 | INT-002 | MS-006, MS-005 | `adrs/ADR-026_SansIO_Domain_Transition_Discipline.md` | **#104 결정(TASK-139 동반 논의, KB #11-②)**: 결정론을 검증 속성→구조적 자명 속성으로. 전이 본문에서 I/O·벽시계·난수 직접 호출 금지(호출자 주입), HashMap 순회로 관측 순서 생성 금지(정렬). 대상=신규 플러그인·도메인 상태기계(어댑터/서버 I/O 계층 제외 — ADR-015 분리 담당). TASK-139 게이트(determinism.rs)는 최후 방어선으로 유지. 실측 근거=energy_tick HashMap 순회 수정(#104) |
| ADR-027 | 로봇 프레임 → CAD 기준 프레임 정적 정합 — N-점 대응 SE(2) 강체변환(점별 평균, 저장·적용) | Accepted | 2026-07-23 | INT-008 | MS-012 | `adrs/ADR-027_Robot_CAD_Frame_Registration.md` | **#106 결정(Master 지시 "지금 설계로 확정")**: localization 알고리즘 자기 프레임 → CAD 기준 프레임(ADR-024 `Map`) 변환을 정적 N-점(권장 ≥8, 최소 비공선 3) 대응 SE(2) 강체변환(스케일 1 고정)으로 세운다. 점별 M샘플 평균(Tracking만·이상치 게이팅), 폐형 최소제곱(2D Umeyama/Kabsch, 결정론적), 잔차 RMS·타임스탬프 저장. 적용=LocalizationPort 출력 후·fusion 전 **순수 변환 단계**(ADR-026). 스코프=(robot,frame,map). 기각: similarity(스케일 자유=오차 위장)·affine(비물리). 범위 밖: 동적 드리프트 보정·3D(후속). A1 fusion(#106)과 직교 선행 층. 구현=TASK-156 |
| ADR-028 | 배경 임포트 파이프라인 — 서버 전량 파싱·타일 렌더 + `MapVersion` 발행 단위 + 파일시스템 자산 저장 | Accepted | 2026-07-25 | INT-005 | MS-007 | `adrs/ADR-028_Background_Import_Pipeline.md` | **#107 결정(TASK-059B 스트림 B 착수 전)**: ① 실행 위치 = **서버 전량**(dxf 크레이트 파싱 + tiny-skia 래스터화 + 해시 산출) — 클라 WASM 파싱 기각(파서 이중 존재·버전 스큐, 해시 산출 주체가 흔들려 ADR-020 콘텐츠 주소화 전제 붕괴). **OQ-UI-001 Closed**, tech_stack §CAD 파서·ui_spec §4.3 의 "WASM" 표기 정정 동반 ② **`MapVersion` 실체화**(캐노니컬 domain_model §3.7 에는 1급이나 DB·API 미구현이던 갭) = 원본+레이어 매핑+CRS+extent+타일+콘텐츠 해시 한 벌, 발행 후 불변, 재임포트=v(n+1). `maps.version`(낙관락)과 **다른 축** ③ 자산 = **파일시스템 + DB 메타**(`sw_packages.storage_path` 선례, BYTEA·S3 기각) ④ 타일 = 256px z0~z9 발행 시 사전 렌더 + 빈 타일 스킵(투명 소비) ⑤ 레이어 시맨틱 3종(벽·구조물/도면/제외), 미매핑 기본=도면, 일괄지정 '나머지'=미매핑만(#102) ⑥ CRS(스케일·오프셋·Y축)는 배경 버전에 고정, extent는 산출값 — 클라 `DEFAULT_SITE_EXTENT` 800×600m 상수를 서버 유래로 대체. 범위 밖: PDF/PNG 래스터·오브젝트 스토리지·클라 WASM 미리보기 |
| ADR-029 | Fleet 실시간 채널 `/ws` 인증 — 서브프로토콜 Bearer + 공유 HS256 검증 + 만료 시 서버 종료 | Accepted | 2026-07-26 | INT-005, INT-004 | MS-007 | `adrs/ADR-029_Fleet_WS_Handshake_Authentication.md` | **#112 결정(이월 A2 해소, Master 3축 전부 권장안 승인)**: ① **전달 = `Sec-WebSocket-Protocol` 서브프로토콜**(`['probe.fleet.v1','bearer.<jwt>']`, 서버가 `probe.fleet.v1` 을 **에코**해야 브라우저가 연결을 유지) — 쿼리스트링 기각(액세스 로그에 평문 영구 보존, 회수 경로 없음)·단명 티켓 기각(Fleet↔Solution 공유 Redis + 왕복 1회, 비대칭 키와 함께 재평가) ② **검증 = HS256 공유 `JWT_SECRET`**(Fleet 은 발급 주체가 아니라 Solution 토큰을 검증만) — 대칭키라 **Fleet 도 발급 가능**한 것이 비용이고, 비대칭(EdDSA/RS256) 전환 트리거 = Fleet 이 별도 신뢰 도메인에 배포될 때. `token_type=access` 만 통과(refresh 는 발급용 자격), 실패는 종류 불문 **업그레이드 전 401** ③ **fail-closed 기동** — `fleet-serve` 는 `JWT_SECRET`(≥32B) 없이 뜨지 않는다 ④ **수명 = 서버가 `exp` 에 close 4401** → 클라는 재발급 후 재연결, 그 외 종료는 같은 토큰으로 재접속. 재발급은 REST 401 복구와 **단일 비행 공유**(refresh 회전 경합 = 멀쩡한 세션 로그아웃) ⑤ **검증 위치** — 콘솔 E2E 가 `routeWebSocket` 으로 `/ws` 를 가로채 브라우저가 이 핸드셰이크에 도달하지 않으므로 `servers/fleet/tests/ws_auth.rs`(실 TCP + 실 WS 클라)와 `fleetSocket.test.ts` 가 지킨다. 범위 밖: 인가(역할별 스코프)·로그아웃 즉시 소켓 폐기 |

- `상태`: `Proposed` / `Accepted` / `Deprecated` / `Superseded`
- `날짜`: `YYYY-MM-DD`

---

## 운영 규칙

- 모든 설계 메모를 ADR로 만들지 않는다. `제약`, `비용`, `확장성`, `보안`, `운영 영향` 중 하나라도 장기적이고 되돌리기 어렵거나 두 축 이상이 함께 얽힌 결정만 ADR로 승격한다.
- 위 기준에 못 미치는 소규모 결정은 관련 canonical 문서 또는 세션 로그에 남기고, ADR registry에는 등록하지 않는다.
- ADR 승격이 필요하다고 판단되면 `adrs/ADR-*.md`를 생성하고 이 문서에 등록한다.
- `tech_stack.md`, `domain_model.md`, `interface_contract.md`의 주요 결정은 관련 ADR과 연결한다.
- 폐기된 ADR도 삭제하지 않고 상태를 갱신한다.
