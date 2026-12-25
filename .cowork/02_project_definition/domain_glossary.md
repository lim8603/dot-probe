# Domain Glossary

> 도메인 용어집 — 프로젝트의 공통 언어를 정의한다

---

## 문서 정보

| 항목 | 내용 |
| --- | --- |
| 관련 Intent | INT-001 ~ INT-007 |
| 버전 | v1.0 (개념설계 V1.5 기반 초기 이관) |

---

## 목적

이해관계자 전원(Human, AI, 고객)이 **동일한 용어를 동일한 의미로** 사용하기 위한 기준 문서.
모든 산출물(요구사항, 기능 명세, 코드, 테스트)에서 이 용어집의 정의를 따른다.

---

## 작성 기준

- 이 문서에서는 예시 주석 대신 실제 등록값 또는 `현재 등록 ... 없음` 행을 사용한다.
- 용어, 약어, 규칙이 늘어나면 빈 예시를 복제하지 말고 실제 항목만 추가한다.
- 시나리오 흐름 순서로 정렬: 솔루션 구성 → 세계 정의 → 시간·결정론 → 명령·실행 → 로봇·프로토콜 → 기록·분석 → 장애 대응 → 운영 인프라 → 핵심 철학

---

## 한국어 표기 원칙 (#137 Master 확정)

**현장에서 사람이 실제로 쓰는 말이 따로 있으면 그 말을 쓴다. 없으면 정착된 기술어를 그대로 두되, 영문 약어는 풀어 쓴다.**

| 영문 | 한국어 | 판정 |
|------|--------|------|
| Payload | **운반물** | 현장 말이 있다 — ADR-035 는 제목부터 「운반물 소재 판정」이고 Master 인용문이 전부 운반물이다. 화면만 외래어 음차로 남아 있었다 |
| Equipment | **설비** | 현장 말이 있다. **「장비」는 쓰지 않는다** — 지게차 같은 이동 장비도 장비라 불려 겹치고, 우리 `equipments` 는 충전소·도킹 스테이션·스테이션이라 **고정물**이다(Master #137). 이동체는 이미 「로봇」으로 서 있다 |
| Job Template | **작업양식** | B24 확정(#125). 용어집이 들고 있던 「작업 정의」와 ia_map 의 「작업 템플릿」은 **#137 에서 제거** — 한 개념에 이름이 셋이었다 |
| SW Package | **소프트웨어** | 현장 말은 따로 없다 — 그래서 **「패키지」를 번역하려던 첫 판정은 대상을 잘못 잡았다**(꾸러미·묶음은 뜻이 흐려진다). 문제는 **「SW」라는 영문 약어**였고, 풀어 쓰면 기준정보 9항목이 전부 한 단어 대상 명사로 정렬된다(조직·사용자·배경·로봇·설비·운반물·작업지시서·작업양식·소프트웨어). 상세 화면 안에서는 「패키지」가 그대로 산다 — 메뉴는 대상, 안쪽은 단위로 층이 갈린다(「가상 주문」↔「주문 시뮬레이터」와 같은 구조) |
| Order | **주문** | #139 Master 확정. 외래어 음차(「오더」)를 버린다 — 원칙의 첫 절대로 **현장에 있는 우리말**을 쓴다. 상위 시스템(MES/WMS)이 내려보내는 것은 사람들이 실제로 「주문」이라 부른다 |
| Mission | **임무** | #139 Master 확정. 같은 이유로 「미션」 음차를 버린다. 복합어도 함께 간다 — **임무 그룹 · 크로스맵 임무 · 임무 골격**(`mission_skeleton`) |
| Payload Tag (`payload_tags` · ADR-099 D4) | **주행 프로파일** | #442 Master 확정(「운반물 태그」에서 바꿈 — 운반물을 추적하는 것처럼 읽혔다). 이름(액체 · 진동 민감 등)을 붙여 여러 운반물에 다는 축별 제한값 · 마찰계수 · 떨림 대역의 묶음이다 — 「프로파일」은 이름 붙여 재사용하는 묶음에만 쓴다. 영문 화면 = Drive profile · 코드 · API 식별자는 그대로 |
| Drive Limits (`DriveLimits`) | **주행 제한값** | #442 Master 확정(「주행 한계」에서 바꿈 — 한계는 로봇이 낼 수 있는 능력처럼 읽힌다). 축마다 넘지 않는 값(속도 · 가속 · 감속 · 회전 가속 · 횡가속 · 저크) · 로봇은 출처들의 가장 낮은 값을 따른다(ADR-099). 로봇 모델의 축별 숫자 칸도 이 이름(옛 화면 「주행 프로파일」) · 운반물마다 따로 넣는 칸 = 「운반물별 주행 제한값」(옛 「운반물별 덮어쓰기」 — override 번역) · 영문 = Drive limits · **「넘어짐 한계」는 그대로**(정한 값이 아니라 무게중심 · 바퀴 간격에서 계산으로 나오는 물리 한계라 「한계」가 맞다 · 화면 반영 = Lux #448 `7b94af56`) |

- ⚠ **받침이 뒤집히므로 조사가 함께 바뀐다 (#139 실측).** 오더=모음 끝 → 주문=ㄴ 받침,
  미션=ㄴ 받침 → 임무=모음 끝. `오더가→주문이` · `오더를→주문을` · `오더는→주문은` ·
  `오더와→주문과` · `오더로→주문으로` / `미션이→임무가` · `미션을→임무를` ·
  `미션은→임무는` · `미션과→임무와` · `미션으로→임무로`. **단순 치환을 먼저 돌렸다가
  「주문가」가 나와서 잡았다** — 다음에 낱말을 옮길 때 받침부터 본다.
- ⚠ **보호어 「작업오더」 — 바꾸지 않는다.** 과거 대화에서 인용한 현장 용어이고,
  그것이 가리키는 것은 `Order` 가 아니라 **`Mission`** 이다(ADR-021 §대안 ·
  `design_decisions_task_command.md` A1). 「작업주문」이 되면 **두 번** 틀린다.
- **적용 범위 = 화면 문자열 + 살아 있는 캐노니컬 문서 + 소스 주석.** 코드 식별자(`payloads` · `PayloadInstance` · `equipments` · `job_templates`)·라우트·권한 키·i18n 키는 **바꾸지 않는다**.
- **`en`·`zh` 로케일은 유지** — `Payload`/`Equipment`/`Job Templates`, `载荷`/`设备`. 원 단어가 그것이다(B24 선례).
- **당시 기록은 옮기지 않는다**(#114 A11 선례) — ADR 본문·`adr_registry` 요약·세션 로그·`state_archive`·`imported_context`·Done Task 셀. 그때 그 말로 결정했다는 사실이 기록의 내용이다.
- **동음이의 예외 2종** — 「MQTT/WS 페이로드」는 **메시지 페이로드**라 운반물이 아니고, ia_map §1 의 「하위 장비(로봇)」는 계층을 가리키는 말이라 설비가 아니다.
- **「패키지」는 화면 안에서 그대로 산다 — 다시 논의하지 말 것(#137 실사 결론).** `sw_packages` 는 `(name, version)` 이고 목록이 `name` 으로 묶이는 **2-tier** 다: 마스터 행 = 버전들이 공유하는 정체성(**패키지명** — npm·cargo 관용구) / 디테일 행 = 서명·해시가 찍힌 **패키지**. 그래서 「패키지 식별명」·「패키지 파일」·「패키지가 등록되었습니다」는 전부 정확하다 — 마지막 줄을 「소프트웨어가 등록되었습니다」로 바꾸면 **오히려 부정확**하다(등록된 것은 버전 하나다). 식별자 `SwPackage*`·`sw_packages`·`/sw-packages` 도 같은 이유로 **원래 맞는 이름**이었다. 층은 **메뉴 = 영역(소프트웨어) / 화면 안 = 단위(패키지) / 식별자 = 단위**.
- **이름이 이상해 보이면 그 이름이 만들어진 구조를 먼저 찾는다(#137 교훈).** 이날 두 번 다 구조가 답을 갖고 있었다 — SideNav 의 「반복되는 섹션명」은 **접힘 상태**가 요구한 것이었고, 「패키지」는 **2-tier** 가 요구한 것이었다. 어색해 보이던 이름 셋 중 둘은 잘못 지어진 게 아니라 **근거를 우리가 잊은 것**이었다.

---

## 용어 정의

| 용어(영문) | 용어(한글) | 정의 | 비고 |
| --- | --- | --- | --- |
| Solution | 솔루션 | 레이아웃(World Pack) + 로봇 구성 + 관제 정책(Plugin 조합) + 소프트웨어를 묶은 실행 단위. 시뮬레이션 모드와 Live 모드로 시작 가능. 사용자가 Probe를 통해 만들고 실행하는 최상위 운영 단위. **배경 하나에 대한 솔루션**이다(배경마다 라이브 하나). **배경 ≠ 층** — 큰 층은 배경 여럿으로 나뉘므로 라이브 · 솔루션 단위를 「층」이라 부르지 않는다(#228 Master · ADR-082 D8). | INT-001 · #228 |
| Solution Lifecycle | 초안 · 라이브 · **보관** | 솔루션 승격 축 `draft → live ⇄ retired`. **「보관」(Master #190 확정)** = 라이브에서 내려왔으나 **삭제되지 않은** 상태 — 핀 · 참조는 살아 있다(롤백 · 재활성화 가능). 「은퇴」·「폐기」는 이 축에 쓰지 않는다(「폐기」는 개체 상태 `states.Retired` — 물리 개체의 낱말). 영문 식별자 `retired` 는 유지. 로케일 ko 초안 · 라이브 · 보관 / zh 草稿 · 在线 · 归档 / en Draft · Live · Retired | #190 |
| World Pack | 월드 팩 | 특정 현장을 재현 가능하게 묶은 배포 단위 패키지. `manifest.json + world.ir.json + meta_mapping.json` 구성. `world_pack_hash`가 재현성의 기준. DXF/DWG는 입력일 뿐, SSOT는 IR/Pack. DXF 우선 지원, DWG는 선택적 지원. | INT-002 |
| World Model (IR) | 월드 모델 | Probe가 사용하는 세계의 단일 진실(SSOT) 데이터 모델. Geometry / Semantic / Operational / Navigation 레이어 포함. Core, Orchestrator, Algorithm Plugin은 오직 IR만을 세계의 진실로 사용한다. | INT-002 |
| Zone Taxonomy | 영역 분류 체계 | World Model 위에서 구역을 분류하는 체계. **운영 용도축 6종** — work(작업 영역) / route(통행 영역) / restricted(금지 영역) / charge(충전 영역) / wait(대기 영역) / safety(안전 영역) (#099 Master 결정으로 구 제약종류축 대체, `domain_model.md` §ZoneTaxonomy). 관제 로직, 트래픽 제어, 안전 규칙의 기준 단위. | INT-002 |
| Service Point | 정비 지점 | 운영자가 **레이아웃 노드에 지정**하는(노드 카드의 칸 `service_point` · 존에는 없다) 「로봇을 정비·소프트웨어 업데이트하러 세워 두는 안전한 자리」 플래그. SW 업데이트 주문이 대상 로봇을 경로상 가장 가까운 정비 지점으로 보내 작업 중 통로를 막지 않게 한다 — 정지 금지 · 충전 전용 노드 · 도크 접점 · 제한 · 안전 구역 안의 정비 지점은 고르지 않는다(#319). 일 없는 로봇의 대기 노드 후보이기도 하다(ADR-095). ⚠ `ZoneTaxonomy::Safety`(=통행 금지 격리, 로봇이 **피해야** 하는 곳)와 **정반대** 개념이라 이름을 구분한다. 아래 「집결지」와도 **독립된 별개 축**. | INT-006 (TASK-064 ④-b-②, #153) |
| Muster Point | 집결지 | 화재·위험 등 **비상 시 로봇이 대피해 모이는** 지정 자리 — 사람의 피난소·대피 집결지에 대응하는 산업안전 표준 개념(muster/assembly point). 운영자가 **레이아웃 노드·존에 플래그**로 지정. 「정비 지점(`service_point`)」과 독립. `ZoneTaxonomy::Safety`(키프아웃)와 비충돌. | INT-002 (TASK-064 ④-b-②, #153) |
| Contact Node | 접점 노드 | 랙 · 설비에 붙은 **도크 안의 마지막 노드**. 로봇이 그 위에 서서 이재한다 · 회전 불가(노드 제약 `no-rotation` · `dock`). 포트의 `node_id` 가 가리키고, 다단 랙의 층들은 같은 접점을 공유한다(z 만 다름). 관제 이동의 목적지. ⚠ 충전기의 전기 접점은 「**충전 접점**」 · PIO 신호의 Active High/Low 는 「**접점 레벨**」로 가른다 — 「접점」만 쓰면 이 노드다. 설비 앞 노드가 아니다(그것은 진입 노드). | INT-003 · ADR-094 D1 (#301) |
| Entry Node | 진입 노드 | 접점 노드 **바로 앞** 노드. PIO 포트면 로봇이 여기서 도착 정지 → RF 맞춤 → 설비와 연결 → 허가를 받고 들어간다. 실패하면 여기로 물러나고 재시도도 여기서 한다. 일을 마친 로봇이 서는 자리. 디스패치에 칸이 없다 — 경로에서 접점 바로 앞 노드다. | INT-003 · ADR-094 D1 · D5 – D7 (#301) |
| Entry Link / Reverse Link | 진입 링크 / 반대 링크 | 진입 노드 → 접점 노드의 **경로망 링크**(도킹 = 이 링크 주행) / 접점 노드 → 진입 노드(이탈). 자세(후진 · 옆 · 고정 헤딩) · 회전 허용 · 정밀은 링크 속성이다. 진입 링크로 도착한 헤딩 = 반대 링크로 떠나는 헤딩. 로봇은 진입 링크를 달리며 포크를 오프셋 z 로 미리 올린다. | INT-003 · ADR-094 D3 · D9 (#301) |
| Dock | 도크 | 진입 링크 + 접점 노드. 「도크 안」 = 접점 노드 위. 도킹 표지(로봇이 「도크에 붙어 있다」고 기억하는 것)는 접점 id 를 함께 적는다. | INT-003 · ADR-094 D1 · D12 (#301) |
| Port Offset | 포트 오프셋 | 포트 위치 = 접점 노드 + 오프셋(x · y · z mm). 기준 축 = 진입 링크의 도착 방향(x = 도크 안쪽) · z = 접점 바닥에서 포트 적재면까지. 소유 = 설비 개체. 설비 원점 기준이 아니다(ADR-066 결정 5 정정). | INT-001 · ADR-094 D4 (#301) |
| Node Arrival Radius | 노드 인식 거리 | 로봇이 노드에 왔다고 보는 거리. 경로망 전역 값(기본 20 cm) + 노드별 덮어쓰기. 「설비 가까이」 = 접점 노드 인식 거리 안. 정밀 구간의 끝은 정밀 정지로 판정한다. | INT-003 · ADR-094 D2 (#301) |
| Scenario | 시나리오 | World 위에서 "실험 한 번"을 만들기 위한 초기 조건 세트. 로봇 수/타입/초기 위치, 장치 초기 상태. Mission과 분리하여 동일 Scenario에서 다른 Mission을 실험할 수 있다. | INT-002 |
| Simulation Clock | 시뮬레이션 클럭 | sim_time을 생성·제어하는 결정론적 시간 엔진. Step/tick 기반, pause/resume/step/rate 제공. 모든 이벤트·상태는 wall-time이 아닌 sim_time 기준으로 기록된다. | INT-002 |
| Determinism Level | 결정론 수준 | 실행의 재현성 수준. Level 0 (Fully Deterministic, Replay 완벽 재현), Level 1 (Semi-Deterministic, External Events 허용·기록), Level 2 (Non-Deterministic, Real-time Only, Live 운영용). | INT-002 |
| Simulation Fidelity | 시뮬레이션 정밀도 | 시뮬레이션의 물리적 정확도 수준. Low (순수 논리, 빠름), Medium (키네마틱스 고려, 기본), High (동역학 시뮬레이션, 느림·정확). | INT-002 |
| Determinism Input Set | 결정론 입력 집합 | 재현 가능한 실행을 규정하는 최소 입력 집합. `seed + world_pack_hash + mission_spec + plugin_set + instruction_pack_set + external_inputs`가 고정되면 Event Log와 KPI가 동일하게 재현된다. | INT-002 |
| Order | 주문 | 상위 시스템(MES/WMS) 또는 상위 시뮬레이션 서버가 관제에 보내는 외부 명령. 출발지+목적지 이송 요청 등. 관제 서버 내 Order Adapter에서 Mission으로 변환된다. | INT-004, INT-007 |
| Payload | 운반물 | 로봇이 이송하는 대상물의 기준정보. 명칭, 무게, 부피, 재질 등 타입 정의와 시리얼 번호 기반 인스턴스 관리를 포함한다. VDA5050의 `load`(로봇에 현재 적재된 물건)와 구분되는 기준정보 레벨 용어. | INT-001 |
| Payload Instance | 운반물 인스턴스 | 운반물 타입의 런타임 개체(예: 팔레트 #123). 시리얼·상태·계보(last_known_zone / last_robot / last_tracked_at)·로봇 슬롯 바인딩을 추적한다. 타입(기준정보 `Payload`)과 분리되며 신원이 확정된 짐의 자리가 정해질 때 위치·이력이 전진한다(TASK-218 S4 · 지금은 API 로만 바뀐다). 혼적 무결성(슬롯당 최대 1 인스턴스)의 기준. | INT-001, INT-004 (#083 신규 애그리거트) |
| Mission | 임무 | 운영자의 의도를 구조화한 실행 입력(JSON). 계획(plan)이 아닌 의도(intent). 로봇 ID·경로·알고리즘을 포함하지 않는다. "누가, 어떻게"는 Plugin이 결정한다. | INT-004 |
| Task | 태스크 | "할 일"의 최소 단위인 의도 단위 작업 명세. `type + target + constraints + parameters`로 표현. Probe가 UUID를 발급하며 추적·감사·Replay의 기준이 된다. | INT-004 |
| Orchestrator | 오케스트레이터 | Mission을 sim_time 위에서 실행 상태로 전개하는 임무 실행 엔진. Task DAG를 분석하고, Algorithm Plugin을 호출하여 Task를 로봇에게 할당하며, 모든 과정을 Event로 기록한다. | INT-004 |
| Algorithm Plugin | 알고리즘 플러그인 | Orchestrator가 의존하는 교체 가능한 전략 모듈. Required (TaskAllocation, PathPlanning) + Optional (TrafficManagement, EnergyOptimization 등). 동일 Rust Trait을 구현하여 Core 수정 없이 교체 가능. Plugin은 Core 제공 RNG만 사용하며 Event Log를 직접 수정할 수 없다. | INT-004 |
| Step Kind (Fixed / Instructed) | 스텝 종류 (고정작업 / 지시작업) | Task 스텝의 이원 분류. **고정작업(Primitive)** = 시스템이 의미를 아는 스텝(navigate/dock/load/unload → VDA5050 표준 action). **지시작업(PackRef)** = 시스템이 모르는 스텝으로 Work Instruction Pack을 참조해 로봇이 다운로드·해석. 스텝 시퀀스는 Fleet에 항상 열려 있고, 불투명(opaque)은 Pack 내부에만 허용된다. | INT-003, INT-004 (#083, ADR-021) |
| Job Template | 작업양식 | 재사용 가능한 명명 Mission 골격. 파라미터화된 TaskDag(payload/equipment/zone 미확정 슬롯)를 저장했다가 바인딩을 채워 Mission으로 인스턴스화한다. 실행 상태를 갖지 않으며 사용은 선택(ad-hoc Mission 직접 생성도 허용). | INT-004 (#083 신규 애그리거트, ADR-021) |
| Mission Group | 임무 그룹 | 서로 결합된 임무들의 조율 단위. CouplingConstraint(Formation=군집 실시간 동기 / Handoff=릴레이 인계 / Rendezvous=만남 동기)로 결합 성격을 규정. 멤버십은 동적(편대 재구성). 다중로봇 협업의 도메인 자리(L2). | INT-004 (#083 신규 애그리거트, ADR-021) |
| Composite Robot | 합성 로봇 | 협동 그룹(예: 4로봇이 큰 운반물 1개를 각 축으로 협력 이송)을 상위 계층엔 **단일 논리 AGV**로 표현하는 캡슐화. 위로는 하나의 factsheet/주행지시 계약을 제시하고 내부에서 N대를 동기 조율한다. 임무 층 단순성을 유지하며 결합 복잡도를 내부에 가둔다. | INT-003, INT-004 (#083, ADR-021) |
| Cross-Map Mission | 크로스맵 임무 | **여러 솔루션을 넘나드는 임무**(솔루션 = 배경 하나 · #228 Master). 솔루션마다 관제가 서므로(ADR-082 D4) 실행 경로는 관제와 관제 사이의 로봇 인계(이월 B28)이고, 배경 사이의 전환은 공유 자원(ResourceLease{Elevator})을 경유한다. 관제 "라이브"는 뷰 셀렉터(관제 연결) 축으로 임무 소유 축과 분리된다(ADR-020/#081 "CAD당 단일 라이브" 정정). | INT-002, INT-004 (#083, ADR-022 · ADR-082 D8 #228) |
| Capability | 캐퍼빌리티 | 로봇이 수행할 수 있는 기능을 선언하는 자기 기술(Self-Describing) 모델. 동적 `HashSet<CapabilityId>` + Well-Known 상수 구조. Device Provider는 커스텀 Capability 추가 가능. Probe는 Capability 기반으로 TaskAllocation을 수행한다. 보유 능력의 원천은 VDA5050 3.0 Factsheet(ADR-002 Amendment 2026-07-08). | INT-003, 개념설계 대비 변경 |
| Factsheet | 팩트시트 | VDA5050 3.0에서 로봇이 자기 능력·사양을 선언하는 표준 메시지(typeSpecification·physicalParameters·protocolFeatures.agvActions·loadSpecification·battery·supportedZones). Probe는 이를 수집·정규화해 Capability(이산)와 Capacity(정량)의 원천으로 삼는다. "이 로봇 무엇을 할 수 있는가" 쿼리의 응답 메커니즘(factsheetRequest). | INT-003 (#083, ADR-002 Amendment) |
| Capacity / Attribute | 용량 / 속성 | Capability의 정량 층. 슬롯 수·최대 무게·치수·환경등급·배터리·supportedZones 등 "얼마나/어떤 조건"을 표현한다. 매칭은 이산 Capability 부분집합(`⊆`) + Capacity 제약 만족(`≤/≥`)의 2단으로 수행된다. ADR-002의 `parameters` 채널에 대응. | INT-003, INT-004 (#083, ADR-002 Amendment) |
| Robot Adapter | 로봇 어댑터 | 로봇(시뮬레이터 또는 실로봇)을 Probe 계약으로 연결하는 anti-corruption layer. `dispatch`(정방향: 작업 부여)와 `interrupt`(역방향: 진행 중 개입) 두 메서드로 통신. 시뮬레이터와 실로봇 Adapter는 동일 Rust Trait을 구현하며, Core와 Plugin은 Adapter 종류를 알 필요가 없다. | INT-003, 개념설계 대비 변경 |
| Protocol Abstraction Layer | 프로토콜 추상화 계층 | Probe 내부 모델(Level 1)과 Protocol-specific 메시지(Level 2) 사이의 변환 책임을 전담하는 계층. VDA5050, ROS2, Custom Protocol을 통합한다. Protocol 변경 시 Core와 Plugin 수정이 불필요하다. | INT-003 |
| VDA5050 | - | AGV/AMR을 위한 국제 표준 통신 프로토콜. MQTT 기반 Order / State / Visualization / Connection 메시지 체계. Probe의 기본 로봇 통신 프로토콜로 채택. VDA5050 Adapter가 구현을 담당한다. | INT-003 |
| Event Log (SSOT) | 이벤트 로그 | 실행의 단일 진실이 기록되는 Append-only 사건열. Command ACK, UI 상태, 캐시는 진실이 아니다. Replay / 감사(Audit) / 비교 / 학습 데이터의 유일한 근거. | INT-002 |
| Run Bundle | 런 번들 | "한 번의 실행"을 재현 가능하게 포장한 실험 단위 산출물. 입력(world_pack_hash + seed + mission + plugin_set 등) + 출력(event_log + kpi_report + optional snapshot). 동일 Run Bundle → 동일 결과가 항상 보장되어야 한다. | INT-002 |
| Snapshot | 스냅샷 | 특정 시점의 World State를 저장하는 상태 스냅샷. Replay 시 Snapshot + 이후 Events로 빠른 재현이 가능하다. | INT-002 |
| Observability 3-Pillar | 관측성 3축 | Logs (Event Log, Structured JSON) + Metrics (KPI + Real-time, Prometheus 호환) + Traces (Request→Plugin→Adapter→Robot 전체 흐름, OpenTelemetry 호환). | INT-002 |
| Graceful Degradation | 점진적 성능 저하 | 일부 로봇 또는 컴포넌트 장애 시에도 나머지 자원으로 운영을 계속하는 설계 원칙. | INT-004 |
| Circuit Breaker | 서킷 브레이커 | 연속 실패하는 로봇 또는 컴포넌트를 자동으로 격리하는 장애 전파 방지 패턴. Open (차단) → Half-Open (시험) → Closed (정상 복귀). | INT-004 |
| SW Agent | SW 에이전트 | 각 장치(로봇 PC, 서버)에 탑재되는 경량 데몬. 단순 프로세스 관리자가 아니라 관리 대상 SW와 양방향 통신하는 코디네이션 계층. 장치 헬스(CPU, 메모리, 저장장치) 측정·전파, 안전 상태 질의 후 OTA 업데이트 실행을 담당한다. | INT-006, 개념설계 대비 변경 |
| Simulation-First | 시뮬레이션 퍼스트 | Probe의 핵심 철학. 시뮬레이션에서 검증된 동일한 코드를 실환경에 그대로 적용한다. 시뮬레이터 Adapter와 실로봇 Adapter가 동일 Rust Trait을 구현하기 때문에, Core와 Plugin은 Adapter 종류를 알 필요 없이 동일 코드로 동작한다. | 전체 |
| Safe Hold | 세이프 홀드 | 로봇이 관제와 연결을 상실했을 때, 현재 수행 중인 노드까지만 완료 후 안전하게 정지하는 상태. 재연결을 대기하며 외부 명령 없이는 이동하지 않는다. | INT-003, INT-004 |
| Zone Affinity | 영역 어피니티 | 수평 확장 시 로봇의 현재 위치 Zone에 따라 담당 관제 서버 인스턴스를 결정하는 매핑 전략. 인접 로봇을 같은 인스턴스가 관리하여 트래픽 제어 일관성을 보장한다. | INT-004 |
| Hand-off | 핸드오프 | 로봇이 Zone 경계를 넘을 때 담당 관제 인스턴스가 전환되는 프로토콜. Task 컨텍스트가 함께 이관되어 Task 중단 없이 연속 운영된다. | INT-004 |
| Tile Pyramid | 타일 피라미드 | 대형 CAD 이미지를 여러 줌 레벨의 타일로 사전 분할한 계층 구조. 현재 뷰포트에 필요한 타일만 로딩하여 부드럽게 렌더링한다. | INT-005 |
| Dual Write | 이중 저장 | Event Log의 무결성을 보장하기 위해 Append-only 파일(1차, SSOT)과 시계열 DB(2차, 인덱스 검색용)에 동시 기록하는 전략. 불일치 시 파일이 항상 우선하며 DB는 파일에서 재구축 가능하다. | INT-002 |
| Environment Profile | 환경 프로파일 | 동일 Solution 정의를 서로 다른 실행 환경에 오버레이하는 설정 묶음. `simulation / shadow / canary / live` 단계별로 연결점, 안전 제한, feature flag, rollout channel만 다르게 둔다. | INT-001 |
| Promotion Gate | 프로모션 게이트 | 한 실행 결과를 더 높은 운영 단계로 승격할 수 있는지 판단하는 승인 단위. Replay, Benchmark, Contract Test, Compatibility Manifest 검사 결과와 운영자 승인 이력 포함. | INT-001 |
| Shadow Mode | 섀도 모드 | 실환경 입력을 그대로 받아 새 정책/Plugin을 병행 실행하되, 실제 제어 권한은 부여하지 않는 검증 모드. 기존 활성 정책과의 차이를 비교한다. | INT-001 |
| Resource Reservation | 자원 예약 | 충전기, 엘리베이터, 도킹 포인트, 협소 통로 등 동시에 하나의 주체만 사용할 수 있는 운영 자원을 lease 기반으로 선점/점유/해제하는 메커니즘. | INT-004 |
| Compatibility Manifest | 호환성 매니페스트 | Core API, World IR, Protocol Adapter, Plugin ABI 범위의 호환 조건을 선언하는 메타데이터. Solution 시작과 승격 전 검증의 기준. | INT-001, INT-004 |
| Contract Certification Pack | 계약 인증 팩 | Device/Algorithm Provider가 Adapter/Plugin 호환성을 증명하기 위해 통과해야 하는 공식 검증 묶음. Golden Run Bundle, 계약 테스트, 결정론 검증 결과 포함. | INT-003, INT-004 |
| Work Instruction Pack | 작업지시서 팩 | **AGI 휴머노이드가 읽고 해석해 작업을 수행하는 상세 가이드**(경직된 opcode 스텝 머신이 아님). Humanoid/Mobile-Manipulator가 작업 존에서 수행할 절차를 정의한 버전형 아티팩트 — 문서·미디어·구조화 Step(이동→인식→조작→확인)·해시·요구 Capability 포함, 시뮬레이션과 Live에서 동일 사용. 해시(SHA-256)·버전·승인은 신뢰·감사·안전용(승인된 정본만 실행, 해시 불일치 시 안전중단 BR-ROB-06). 주행 임무(Fleet 소관)과 분리된 "도착 후 무엇을 하는가" 조작 층. (#077 도메인 정합) | INT-001, INT-003 |
| Zone Instruction Binding | 영역-지시서 바인딩 | 특정 Zone에 승인된 Work Instruction Pack을 연결하는 매핑 규칙. Zone 진입 후 어떤 Pack을 어느 버전으로 내려받을지 결정하는 기준. World Pack과 함께 버전 관리. | INT-001, INT-002 |

---

## 약어 정의

| 약어 | 풀네임 | 설명 |
| --- | --- | --- |
| SSOT | Single Source of Truth | 단일 진실 원천. World Model IR, Event Log 등에 적용 |
| IR | Intermediate Representation | World Model의 중간 표현. World Pack의 핵심 데이터 |
| OTA | Over-The-Air | 무선(네트워크) 기반 소프트웨어 업데이트 |
| KPI | Key Performance Indicator | 핵심 성과 지표. Makespan, Utilization, Autonomy 3축 |
| DAG | Directed Acyclic Graph | 방향성 비순환 그래프. Task 의존성 분석에 사용 |
| WASM | WebAssembly | Rust 코드를 브라우저에서 실행하기 위한 바이너리 포맷 |
| MQTT | Message Queuing Telemetry Transport | 경량 메시징 프로토콜. VDA5050 통신 기반 |
| SOC | State of Charge | 배터리 충전 상태 (%) |
| ACK | Acknowledgement | 명령 수신 확인. `accepted` / `rejected`만 보장 |

---

## 도메인 규칙 (Business Rules)

| ID | 규칙 | 근거 |
| --- | --- | --- |
| BR-001 | 동일 Determinism Input Set → 동일 Event Log + 동일 KPI. 항상. | Simulation-First 핵심 불변식 |
| BR-002 | Command ACK는 실행의 진실이 아니다. 실행 결과는 오직 Event 스트림으로만 확정된다. | Event-Sourced 아키텍처 원칙 |
| BR-003 | Core와 Plugin은 Adapter가 시뮬레이터인지 실로봇인지 알 수 없으며, 알 필요도 없다. | Simulation-First, Protocol-Agnostic |
| BR-004 | Plugin은 wall-time 기반 랜덤 사용 금지. Core 제공 RNG만 사용한다. | 결정론적 재현을 위한 Seed 관리 원칙 |
| BR-005 | Event Log 불일치 시 Append-only 파일이 항상 우선. DB는 파일에서 재구축 가능. | Dual Write SSOT 원칙 |
| BR-006 | SW 업데이트는 관리 대상 SW에 안전 상태를 질의하고 확인한 후에만 실행한다. | OTA 안전 업데이트 원칙 |
| BR-007 | 모든 Task ID는 Probe가 발급하는 UUID. 벤더 내부 Task ID는 Adapter 내부에서만 사용한다. | 추적·감사 일관성 |
| BR-008 | Mission은 로봇 ID, 경로, 알고리즘을 포함하지 않는다. "누가, 어떻게"는 Plugin이 결정한다. | What to do, not How to do 원칙 |
