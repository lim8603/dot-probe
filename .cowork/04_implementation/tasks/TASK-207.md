# TASK-207 — 로봇 누적 데이터 (라이프타임 카운터)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#578)** — S0 – S25 끝 · 마지막 = S25 관제가 Solution 이 가져갈 때까지 모든 사슬 행을 든다(구현 #568 · 리뷰 005 · D9 Solution 고침 · 드릴 3 차 PASS 11/11 #570 · 확인 리뷰 2026-12-19 003 – 006 처리 · 마지막 둘 0 건) · S12 실기 드릴 = D1 – D11 PASS · S11 콘솔 복구 단추 = `RobotCountersDialog.tsx` · 닫은 근거 = §기록 #578 · 카운터 시험 경합 고침 `9559bd5a`(시험만) |
| 담당 | Forge + Lux + Sage · 로봇 쪽 = Pulse |
| Milestone | MS-010 · MS-005 |
| Intent | INT-003 |
| 유래 | Pulse #276 → 메인 전할 말 A-2 · Master 질문 「로봇 누적 데이터(누적 운영 · 충전 시간 · 주행거리 · 작업 횟수) 계획 여부」 → 「따로 계획 · 메인에서」 |
| 관련 | ADR-006 §7 · TASK-089 · `design_decisions_robot_state_axes.md` §6-1 · MS-010 결선 트리거 표(Maintenance 행) |


> **#545 번호 다시 매김 — 끝난 조각까지(Master 「이미 지나간것도 고쳐놓고」)** — 옛 S2a = **S13** · 옛 S2b = **S14** · 옛 S2c = **S15** · 옛 S2d = **S16** · 옛 S2e = **S17** · 옛 S5a = **S18**. 커밋 메시지 · 세션 로그 · 리뷰 · 요청서는 옛 이름 그대로다(기록).

## 0. 유래

출고 · SW 설치 이후의 누적 운영 시간 · 충전 시간 · 주행거리 · 작업 횟수 같은 값을 관리하고 조회에 답하는 계획이 있는지 Master 가 물었다(#276). 조각은 있으나 하나로 묶인 계획은 없었다.

## 1. 있는 것 · 없는 것 (#276 Pulse 조사 · #277 대조)

- **① 장치 단위 누적 = 저장 경로만**(ADR-006 §7 · TASK-089 Done #065) — `ports/probe-recording` `MaintenanceStore` · `core/probe-runtime/src/maintenance.rs` `MaintenanceTask` · `plugins/adapters/maintenance/probe-maintenance-sqlite`(로봇 로컬 SQLite). **생산자가 없다**: `maintenance.rs` 모듈 문서가 「No producer is wired yet」라고 적고, `RobotProcess::attach_maintenance` 를 부르는 로봇 서버가 없다(호출처 = 시험뿐). 가상 장치는 `MaintenanceCounters::ZERO` 만 낸다.
- **MS-010 결선 트리거**(MS-010 문서 Maintenance 행): 「MS-005 와 묶어 — 가상 장치 카운터 누적 + Fleet 보고 동시」. **이월 표에 없었다** → 이 Task 가 그 트리거를 흡수한다.
- **② 부품 수명 KPI**(`design_decisions_robot_state_axes.md` §6-1 · #148) — `HealthGrade` 재정의(배터리 SoH · 사이클 · 모터 가동 시간 · 소모품 교체 주기 · 기준정보 「부품」 축 · 시계열 + 원장 · 프레임엔 revision 만). Task · 이월에 없었다 → 이 Task 의 범위로 묶는다.
- **없다**: 로봇 단위 누적(운영 · 충전 시간 · 주행거리 · 작업 횟수) · SW 재설치를 넘는 보존 · 관제 · 솔루션의 조회 경로 · 요구사항 항목(운반물 「사용 이력」 SOL-LOAD-002 뿐). 에이전트 `host_uptime_secs` 는 부팅 이후 값이다.

## 2. 계획 때 정할 쟁점

1. **정본 위치** — 권고 출발점(Pulse): 로봇 로컬이 정본(로봇은 관제 · 현장을 옮겨 다닌다) · 관제 · 솔루션은 사본으로 조회에 답한다.
2. **SW 재설치 · 교체를 넘는 보존** — 저장 위치(설치 디렉터리 밖) · 장치 교체 때 부품 단위 값의 이관 · 초기화는 누가.
3. **항목 목록** — 로봇 단위(가동 · 충전 · 주행거리 · 작업 · 비상정지 횟수) · 장치 단위(①) · 부품 수명(②)의 경계.
4. **생산자** — 주기 표본(장치 `maintenance()`) · 이벤트 누적(작업 완료 · 충전 종료) · 단조 시계(도메인 원칙).
5. **보고 · 조회 계약** — conduit 상태에 싣는가 별도 조회인가 · 관제 · 솔루션 저장 · 콘솔 화면(디자인 요청).
6. **ADR** — 승격 판단(저장 · 계약 · 보존 정책이 얽힌다).

## 3. 계획 초안 (#284 · 조사 = 두 트리 읽기 · Master 질문 대기)

**§1 재확인 + 새로 안 것**: 생산자 없음은 지금도 맞다(`attach_maintenance` 호출처 = 시험 하나 · `maintenance()` 를 구현한 장치 없음). 더해 셋 — ① **로봇 서버에 영속 저장이 하나도 없다**(SQLite 를 여는 코드도 없다 · 디스크 쓰기는 환경 변수로 켜는 tick 보고서뿐) ② 로봇은 `<install_root>/<pkg>/versions/<v>/` 에서 돌아 상대 경로로 저장하면 새 버전 · 롤백 · 같은 버전 재설치 때 잃는다(재설치를 넘는 자리 = 에이전트 `StateDirectory=/var/lib/probe/agent` · `/etc/probe/robot/`) ③ 관제 쪽 원천은 수명 누적이 될 수 없다 — 이벤트 색인 30일 · 주문 원장 90일 · 충전 이벤트는 관제가 관리한 충전만. 장치가 이미 주는 수명 값(BMS `cycle_count` · `soh` · 컨택터 `cycle_count`)은 계약으로 나가지 않는다. SQLite 어댑터의 키가 설정 이름이라 장치를 바꿔 끼우면 옛 값을 물려받는다.

| S | 무엇 | 몫 | 검증 |
|---|---|---|---|
| S0 | 새 ADR(정본 · 보존 위치 · 항목 · 계약 · 초기화 권한) · ADR-006 §7 포인터 · Master 답 | 메인 | Master 승인 |
| S1 | ✅ **Done (#292 Pulse `aed22ee8` · `042efef5`)** — 로봇 데이터 디렉터리 — OS 별 절대 기본값(리눅스 `/var/lib/probe/robot` · 설치 루트 밖) + `ROBOT_DATA_DIR`(ADR-091 · #292 구현 이름) · 기존 SQLite 어댑터에 로봇 단위 표(스키마 버전) · 장치 키 = 설정 이름 + 장치 시리얼(있으면) · `attach_maintenance` 결선 · 쓰기 = N초마다 + 종료 때 · 저장 실패 = `ROBOT_DATA_STORE_FAILED` Warning · 실측 = 커밋 한 번 WAL 8,240 B(60 s = 하루 11.9 MB · 연 4.3 GB · ADR-091 추정 안) | Pulse | 새 버전 → 롤백 → 같은 버전 재설치 뒤 값 유지 · `kill -9` 손실 ≤ 쓰기 주기 · 디스크 쓰기량 먼저 셈 |
| S2 | ✅ **Done (#293 Pulse `98b507da` S13 · `55e3141c` S14 · `68ae8e55` S15 · merge `57778cdf` · 리뷰 = REQ-064 → `review_2026-10-12_002.md` #296 처리: R4 첫 표본 · R5 건너뛴 작업 계수 · R6 `Unknown` 부팅 PC 시간 = Pulse 고침 대기 · S16 전)** 생산자 — 시간 넷(PC 켜짐 = 부팅 기준값 + 호스트 단조 시계 · 주행 서버 · 자동 · 작업) · 주행거리(제어 스레드 원자 누산 = 명령 속도 적분 · 밀림 · 미끄러짐 빠짐) · 비상정지 진입 · BMS 충전(전류가 흐른 시간 · Ah · 충전 횟수 — BMS `Charging` + 무전류 문턱 · 5 s 넘는 공백은 세지 않음 · 1 분 안 끊김은 한 번) · 작업 완료 · 설비 이재. 벽시계 ±1h 에 움직이지 않음(단조 시계만). 알려진 한계 = 기록기 시작 전 1 초 · 새 부팅 첫 기동이 첫 커밋 전에 죽으면 그 부팅 PC 시간 과소 | Pulse | 시뮬에서 증가 · 벽시계 ±1h 드릴에서 튀지 않음 |
| S16 | ✅ **Done (merge `a5a0649b`)** — 충전 한 번의 기록(ADR-091 D2) — 시작 · 끝 잔량 · 걸린 시간 · Ah · 최고 셀 온도 · 보존 개수 상한 = 저장소 사건 표(**스키마 v2** — 저장 형식 변경이라 따로 리뷰) | Pulse | 스키마 이관 · 롤백 |
| S17 | ✅ **Done (merge `25f5373f`)** — 부품 작동 횟수(ADR-091 D2) — 브레이크 체결 · 주 / 충전 컨택터 닫힘 · 키 = 장치 설정 이름(필드버스 슬레이브는 조립 때 이름) · 프로세스가 붙인 장치 이름을 기억하도록 배선 · **구현 #297 Pulse `e830adc4` · `59641034`(merge 대기)**: 체결 = 「모두 풀림 → 아님」 · 닫힘 = 「닫히지 않음 → 닫힘」 — 두 프레임이 본 전이만(첫 프레임 전 · 공백을 건넌 상태는 추측하지 않음) · 항목 = 부품 키 아래 `engagements` · `main_closes` · `charge_closes` · 필드버스 슬레이브 = 슬레이브의 `device_id()` | Pulse | 시뮬에서 증가 — 브레이크 = 프로세스 시험 · 충전 컨택터 = 충전 드릴(커밋된 값) |
| S3 | 계약 — conduit 별도 메시지 `RobotCounters`(접속 때 + 바뀌면 최대 N분마다) + `RobotState.counters_revision` 한 칸 · 보고 없는 로봇 = 0 이 아니라 「보고 없음」 | 메인 + Pulse | ✅ Done #349(Pulse `0e7b953a` · merge `fad42d55`) — 잎 `counters` retained `RobotCounters{robot_id, head}` · `CounterChainRow{seq, kind, body, hash}` · 몸통 `CountersBody{seq, prev_hash, robot_id, taken_ms, robot, parts}` 바이트의 SHA-256 = hash · `RobotState.counters_revision` = 21(보고 없음 ≠ 0) · 10 분 · 접속 · 멈춤 · 관제 허브는 모르는 잎을 버림(섞인 버전 안전) · 게이트 = RT PC 로봇 2,037 · Windows 워크스페이스 4,446 / 0 · merge 뒤 conduit 67 / 0 |
| S4 | ✅ **Done (#435 `b692a297`)** — 관제 사본 = 원장 `robot_counters`(로봇마다 최신 행 · 보존 정리 대상에서 뺌) · 조회 | 메인 | 승격 드릴에서 유지 |
| S5 | Solution 사본(**키 = `robot_instances.id`** · ADR-091 D5 · #535 정정 — 처음 초안은 `serial_number`) · **조각 = §7(S18 · S9 – S11 · #535)** · 조회 · 초기화 · 이관(감사) — 범위는 Q1 · Q3 답 · #292 Pulse 참고 = 「한 번도 센 적 없음」은 「보고한 사슬 행이 없음」(`StoredCounters::never_reported` — 새 PC 는 관제에 닿기 전에 기동부터 센다) → **복구 = 사본 + 로컬 값 · 사슬은 사본의 머리에서 잇는다**(보고 안 한 값은 사본이 없어 이중으로 세지 않는다) | 메인 | 통합 스위트 |
| S6 | 콘솔 — 로봇 상세 누적 칸(디자인 요청) · **Done #540 `9efe6e8a`** | Lux | vitest · e2e |
| S7 | 부품 수명 KPI(§6-1 `HealthGrade` 재정의 · 부품 축 · SoH) = **별도 Task 로 분리 권고** | — | — |
| S12 (옛 S8) | 실기 드릴 — 재부팅 · 재설치 · 관제 승격 · 현장 이동 모사 | Pulse + 메인 | 드릴 기록 |

**쟁점 권고**: ① 로봇 로컬이 정본 · 관제와 Solution 은 사본 — 거리 · 비상정지 · 충전 접촉은 로봇만 빠짐없이 본다. Solution 사본은 조회뿐 아니라 제어기 교체 때의 **복구 원천**을 겸한다 ② 설치 루트 밖 OS 상태 디렉터리 · 매니페스트에 데이터 디렉터리 선언은 TASK-150 으로 ③ 이번 범위 = 로봇 단위 + 장치 단위 결선 · 부품 수명은 분리 ④ 표본기 + 원자 누산기 · 저장 실패는 로봇을 막지 않는다 ⑤ 틱 프레임에는 revision 한 칸(§6-1 결론 · B38 · B44 와 같은 방향) · 화면 값 = 로봇이 보고한 값 그대로(관제가 이벤트로 따로 세지 않는다 — 두 번째 진실 금지) ⑥ 새 ADR.

**Master 에게 물을 운영 사실 (답에 따라 설계가 갈린다)**
- Q1 부품을 교체할 때 카운터는 누가 어디서 초기화하나(콘솔 · 로봇 화면 · 서비스 도구) → 콘솔이면 Solution → 관제 → 로봇 명령 + 감사 · 로봇 화면이면 로컬 입력(B98)
- Q2 로봇이 다른 현장으로 옮기면 값이 따라가나 · 다른 고객에게 갈 때 지우나 → 지우면 「출고 초기화」 동작과 권한
- Q3 로봇 제어기(PC)를 바꾸면 값을 옮기나 → 옮기면 Solution 사본을 새 PC 에 시드하는 경로가 필수
- Q4 「가동 시간」은 전원 켜짐 · 자동 모드 · 작업 중 중 무엇인가(셋 다인가)
- Q5 「작업 횟수」 단위 = 주문 · 미션 · 태스크 · 이재 중 무엇인가 → 주문 단위면 관제 몫
- Q6 충전 시간 = 접촉 시간인가 전류가 흐른 시간인가 · 배터리 교체 방식(B109)이면 배터리마다 세나 → 배터리마다면 부품 축이 앞당겨진다
- Q7 출고 전 공장 시운전 값을 포함하나 → 출고 때 기준점 이벤트
- Q8 보증 · 계약 근거로 쓰이나 → 쓰이면 정전 손실 0 · 위변조 방지 · 아니면 「N초 손실 허용」
- Q9 실물 배터리 · 모터가 시리얼과 누적값을 스스로 주나 → 주면 장치 값을 읽고 · 안 주면 우리가 센다

**미확인**: 관제 → Solution 으로 로봇 값을 보내는 기존 경로(S5 전 입구 코드 확인) · `EmergencyTriggered` 가 로봇마다인지 · Windows · macOS 로봇 호스트의 데이터 디렉터리 관례 · 쓰기 빈도별 디스크 마모량.

이웃: TASK-205 보존 정리(누적 행은 대상에서 뺌 · 규칙을 함께) · B93 충전 이력(원천이 다름을 ADR 에) · B109 · §6-1 · B38 · B44 · TASK-206(시험이 작동 횟수를 늘림) · TASK-208 `check_boot`(부팅 횟수) · TASK-150 · TASK-060 KPI 스트립(다른 축) · 요구사항에 로봇 누적 항목이 없다(SOL-LOAD-002 운반물 「사용 이력」뿐 — 행을 더할지 Master).

## 4. Master 답 (#284 · 한 개씩)

- **Q1 부품 교체 때 초기화** — 「아이폰은 부품마다 자기 인식을 해서 무엇이 바뀌었는지 알지만 로봇은 그렇지 못하다 · 가능한 부품도 있겠지만 드물다 · 사람이 콘솔 또는 로봇 화면에서 교체됐음을 알리는 수밖에 없다」 → **기본 = 사람이 알린다.** 콘솔 먼저(Solution → 관제 → 로봇 명령 · 감사 기록 · 누가 언제) · 로봇 화면은 입력 수단이 생길 때(B98) 같은 명령으로. **초기화 = 지우기가 아니라 교체 이력** — 교체 전 누적값은 「그 부품이 교체될 때까지 쓴 양」으로 남기고 새 부품을 0 부터(수명 분석 재료). 시리얼을 보고하는 부품(일부 BMS 등)은 시리얼이 바뀐 것을 관측 증거로 자동 교체 처리 + 이력.
- **Q2 현장 · 고객이 바뀔 때** — 「따라가기만 하면 된다」 → 로봇 로컬 정본이 그대로 따라간다 · 출고 초기화 · 고객용 / 제조사용 값 나누기 없음.
- **Q3 제어기(PC) 교체** — 「PC 만 바뀌는 경우도 있어서 · 옮겨 가면 좋은데」 → 권고 · Master 「승인」: **옮긴다.** 새 PC 의 로봇 서버가 「한 번도 센 적 없는 빈 저장소」로 시작했고 같은 로봇 시리얼의 사본이 Solution 에 있을 때만 사본을 넣어 준다(이미 세던 저장소에는 절대 덮어쓰지 않음 → PC 만 바뀐 경우를 따로 가릴 필요 없음) · 잃는 양 = 마지막 보고 뒤 센 양(보고 주기 이내) · 넣은 사실은 이력(누가 · 언제 · 어느 값). → Solution 사본 = 조회 + **복구 원천**(S5 범위 확정).
- **Q4 가동 시간** — 「권고대로」 → 셋 다 센다: 전원 켜짐(로봇 PC) · 자동 모드(운영 스위치 자동) · 작업 중(주행 · 이적재). 비율 = 가동률 분석. 화면에 무엇을 보일지는 디자인 요청 때.
- **Q4 덧붙임 충전 시간** — Master 「충전 중 시간도 재면 배터리 상태 체크에 도움이 되려나?」 → 시간만으로는 시작 잔량 · 충전 전류 · 온도에 따라 달라 판단이 안 된다 · **충전량(Ah = 전류 적분)과 함께** 세면 「같은 잔량 구간을 채우는 Ah」의 추세로 실제 용량(BMS 가 SoH 를 주지 않아도)을 추정할 수 있다. 로봇이 센다(관제는 자기가 보낸 충전만 안다): 누적 = 충전 시간 · 충전 횟수 · 충전량 Ah / 충전 한 번 기록 = 시작 · 끝 잔량 · 걸린 시간 · Ah · 최고 셀 온도(로컬 보존 개수 상한) → 이월 B93(충전 이력 · 배터리 성능 분석)의 재료.
- **Q5 작업 횟수** — 「권고대로」 → 로봇이 센다: **이적재 횟수**(이재 장치 마모와 바로 이어짐) · **태스크 완료 수**. 주문 · 미션 단위 통계는 관제만 아는 단위라 관제 원장 기록으로 집계(두 번째 진실을 만들지 않는다).
- **Q6 충전 시간 정의 · 배터리 교체 방식** — 충전 시간 = 배터리에 전류가 실제로 들어간 시간(접촉 시간 아님). Master 「배터리를 트래킹하고 꽂힌 배터리가 무엇인지 알아야 하는데 관리가 되려나? 로봇 SQLite 에 기록하고 나중에 취합?」 → 권고 · 「승인」: 교체 방식에서는 충전이 교체 장치 안에서 일어나 로봇 하나가 배터리 수명을 다 알 수 없다 → **로봇 = 「배터리 X 가 꽂혀 있던 구간」 기록**(꽂힘 · 빠짐 시각 · 쓴 Ah · 최고 온도) · **교체 장치 = 「배터리 X 를 충전한 구간」 기록**(설비 경로) · **취합 = Solution 이 배터리마다 조각을 더함**(배터리 정본은 중앙). 꽂힌 배터리 알아보기 = ① BMS 시리얼 ② 교체 장치가 핸드셰이크로 알림 ③ 사람 입력(틀리기 쉬움 → 교체 방식 현장은 ① 또는 ② 를 요구 조건으로). **지금은 만들지 않는다**(B109 트리거) — 로봇 누적 저장을 「부품 키(장치 이름 + 시리얼)」 단위로 설계해 두어 구간 기록을 나중에 얹는다.
- **Q7 공장 시운전 값** — Master 「출고 초기화 기능 하나는 만들어 두고 개발자 권한만?」 → 권고 · 「승인」: 시운전 값은 기본으로 누적에 포함 · **「출고 기준점」(Developer 만 · 감사 기록)** = 지우지 않고 그 순간의 값을 기준점으로 기록 → 화면은 기준점 이후만 보이고 전체 값은 남는다(잘못 눌러도 되돌릴 수 있다). Q1 부품 교체 이력과 같은 구조(로봇 전체를 한 번에 교체 이력으로 넘기는 것) — 따로 만들 것이 거의 없다.
- **Q8 보증 · 계약 근거** — Master 「계약 근거로 쓰이겠으나 무거운 보안은 아닐 것 · 로봇과 솔루션 서버가 주기적으로 원장을 블록체인처럼 나눠 가지면?」 → 권고 · 「승인」: **해시 사슬 + 두 곳 보관** — 보고마다 직전 보고의 해시를 싣고(가운데 하나를 고치면 뒤가 모두 어긋남) · 로봇은 자기 사슬, Solution 은 받은 사슬을 따로 가져 대조 · 누적값은 줄어들 수 없으므로 Solution 은 줄어든 보고를 거절(예외 = 기록된 부품 교체 · 출고 기준점). 블록체인 합의는 쓰지 않는다(참여자 둘 · 둘 다 우리 시스템). 전송 인증 = 우리 로봇의 관제 링크(conduit MQTT)는 TLS 빌드에서 mTLS 필수 + 로봇은 제 토픽 안에만(ADR-053 · Am.1 — 확인 #284) · **VDA5050 외부 로봇의 MQTT TLS 는 아직 도입 전**(ADR-041 · 그 로봇의 누적값을 계약 근거로 쓰려면 그때 함께). 손실 허용 = 보고 주기 이내(계약 단위는 시간).
- **Q9 장치가 시리얼 · 누적값을 스스로 주나** — 「몇 년 뒤엔 모를까 대부분 그렇지 않다 · 그런 제품이 있을 수는 있겠지만 대부분 없다고 봐도」 → **기본 = 로봇이 직접 센다**(부품 키 아래 · Q1 · Q6). 값을 주는 장치가 드물게 있으면 그 값을 쓸 자리만 열어 두고(값의 출처를 함께 기록), 지금 장치 포트에 그런 칸을 늘리지 않는다(BMS 의 사이클 수 · SoH 는 이미 있는 권장 항목).

### 질문 마감 (#284) — 계획에 반영할 것

- 범위 확정: 로봇 단위(가동 셋 · 주행거리 · 충전 시간 · 횟수 · Ah · 충전 1 회 기록 · 이적재 · 태스크 완료 · 비상정지 · 부팅) + 부품 키 단위(교체 이력) · 출고 기준점 · PC 교체 복구 · 해시 사슬. 부품 수명 KPI(§6-1)는 분리 권고 그대로.
- S1 에 더할 것: 부품 키 = 장치 설정 이름 + 시리얼(있으면) · 교체 이력 표 · 출고 기준점 · 「한 번도 센 적 없음」 표지(PC 교체 복구 판정) · 꺼지기 전 마지막 상태(TASK-206 Q8 의 「도킹 중」).
- S3 에 더할 것: 보고에 직전 보고 해시 · S5 에 더할 것: 줄어든 보고 거절 · 빈 저장소에 사본 넣기 · 교체 · 기준점 명령(콘솔 · 감사 · 기준점 = Developer).

## 5. S0 재료 — 로봇 쪽 사실 (Pulse #286 · 읽기 전용 조사 · 핵심 줄 직접 대조)

ADR 이 기댈 사실과, 사실만으로는 정할 수 없어 ADR 이 정할 것을 나눈다. 줄 번호는 `52e6a851` 기준.

**저장 — 있는 것을 잇는다**
- 그대로 쓸 것: `MaintenanceTask`(= `batch_task` · 종료 때 마지막 비우기 · `shutdown()` 이 제어 · 장치 스레드 뒤에 join) · SQLite 어댑터 골격(`spawn_blocking` + 배치 하나 = 트랜잭션 하나 · `rusqlite 0.32 bundled`).
- 바꿀 것: 키 = `device_id` 문자열 하나(→ 부품 키 = 설정 이름 + 시리얼 nullable) · 스키마 버전 표 없음 · **읽기 경로 없음**(`MaintenanceStore` = `upsert` · `flush` 뿐 — 기동 때 마지막 값을 읽어 누산을 잇지 못한다) · **PRAGMA 없음**(SQLite 기본 = rollback journal DELETE · synchronous FULL) · 채널이 차면 `submit` 이 기록을 버림(최신값 덮어쓰기면 다음 표본이 메우지만 이력 · 사슬 행에는 유실) · 교체 이력 · 출고 기준점 · 「한 번도 센 적 없음」 · 해시 사슬 · 로봇 단위 표 모두 없음. 로봇 서버 · 런타임에는 `rusqlite` 의존성이 아직 없다.
- **Q9 와 반대인 계약**: `DeviceInfo::maintenance()` 는 「장치가 스스로 센다」를 전제하고(기본 `ZERO` · 덮어쓴 구현 없음) 모듈 문서가 표본기가 없다고 적는다. Q9 답(로봇이 센다)이면 생산자는 로봇 누산기다 → `maintenance()` 계약을 걷어 낼지 · 「장치가 주는 값」 자리로 남길지 ADR 이 정한다.

**디스크 쓰기량 (계산 · 미실측)** — page 4096 B · 한 번 쓰기 = 트랜잭션 하나 · P = 갱신 페이지 수(1 = 로봇 행만 · 3 = 로봇 + 장치 + 이력 행). SQLite 논리 바이트이며 파일시스템 저널 · SSD 쓰기 증폭은 뺐다(DELETE 모드는 그 몫이 커서 1.5–2 배 추정).

| 쓰기 주기 | 하루 커밋 | DELETE P=1 | WAL P=1 | DELETE P=3 | WAL P=3 |
|---|---|---|---|---|---|
| 10 s | 8,640 | 111 MB/일 (40 GB/년) | 36 MB (13 GB) | 252 MB (92 GB) | 107 MB (39 GB) |
| 60 s | 1,440 | 18 MB (6.7 GB) | 5.9 MB (2.2 GB) | 42 MB (15 GB) | 18 MB (6.5 GB) |
| 300 s | 288 | 3.7 MB (1.3 GB) | 1.2 MB (0.4 GB) | 8.4 MB (3.1 GB) | 3.6 MB (1.3 GB) |

- 지금 기본 `flush_interval_ms = 5 000` 에 표본이 5 s 마다 오면 10 s 행의 두 배다. 60 s 이상 + WAL = 연 수 GB(SSD TBW 수백 TB 에 견주면 작다 · eMMC · SD 면 따로). 장치 행은 바뀔 때만 · 이력 행은 사건 때만 쓰면 P ≈ 1. WAL + `synchronous = NORMAL` 은 정전 때 마지막 몇 커밋을 잃는다 — Q8 「손실 ≤ 보고 주기」와 맞는지 판정. 실측(`/proc/diskstats`)은 S1 검증 항목.

**카운터 원천 (어느 스레드에서 보이나)**
- 주행거리 = 제어 스레드(실시간 · `assert_no_alloc`). 지금 오도메트리는 **명령 속도의 적분**(IK → 서보 → 포화 → `update_from_wheels`)이지 엔코더가 아니다 — 구동 모터 · 바퀴 엔코더 포트가 없다. 미끄러짐 · 밀려 움직인 거리는 빠진다. 틱 `dt` 는 `clamp(1, interval × 2)` 라 긴 정지 뒤에 튀지 않는다. 누산 자리 = `MotionSample` 한 칸 또는 원자값.
- 자동 모드 = `DutySample.mode`(Automatic · SemiAutomatic · Manual · Maintenance · Unknown) · 엣지 = `RuntimeEvent::ModeChanged`. 작업 중 = `DutySample.task: Option<Uuid>` 또는 `run`.
- 충전 = BMS 장치 스레드. `pack_current_a` 는 **방전 양수 · 충전 음수** · `charge_state` 있음 · 안전 스레드로 가는 `BatteryStatus` 에 전류 · 상태 · 최고 셀 온도는 있고 `soh` · `cycle_count` 는 빠진다 · 비실시간 읽기 = `SafetyInputs::battery_status()`(peek). 시뮬레이션 충전 모사는 이미 있다 — `virtual_battery` 가 충전 중 음수 전류 · `Charging` 을 낸다(`charge_per_cycle` · 관제 경유 충전 드릴 #283 에서 25 → 91 %). BMS 를 달지 않은 모델의 런타임 스칼라 배터리만 줄기만 한다.
- 이적재 완료 = `port_work::run` 의 `Ended`(관제 링크 tokio 태스크) — 충전도 같은 `run` 을 지나므로 `TransferDirection` 으로 가른다. 태스크 완료 = `fleet_link/mqtt.rs` `completed(run)` — **관제 링크가 있을 때만** 돈다(`ROBOT_ID` 없으면 링크 없음).
- 비상정지 = `DutySample.fault` 의 `None → EmergencyStop` 엣지(이벤트 broadcast 는 용량 64 라 지연되면 유실 → 상태 엣지가 강하다).
- 부팅: 로봇 `Boot.id` 는 **프로세스마다 새 UUID** · OS 부팅 판정 `check_boot` 는 에이전트만 쓴다(표지 파일 = 영속 디렉터리 필요).

**시계** — P6(단조 시계) 그대로: 경과는 `Instant` · 벽시계는 기록용. suspend · 하이버네이트를 다루는 코드는 없다(리눅스 `Instant` = CLOCK_MONOTONIC 은 suspend 를 세지 않는다 — 일반 지식 · macOS · Windows 미확인).

**데이터 디렉터리** — 에이전트 선례 = `/var/lib/probe/agent`(`StateDirectory` · `PROBE_AGENT_DATA_DIR`) · `/etc/probe/robot/model.toml`. 관리 프로그램의 작업 디렉터리 = 버전 디렉터리(`<install_root>/<dir>/versions/<v>/`) → 상대 경로 저장은 버전마다 갈린다. Windows · macOS 의 상태 디렉터리 관례는 **없다**(신설). 주행 서버 변수는 접두어 없는 `ROBOT_*`(`ROBOT_ID` · `ROBOT_PEER_ADDR` · `ROBOT_PACKAGE_NAME`)라 §3 S1 의 `PROBE_ROBOT_DATA_DIR` 와 관례가 갈린다.

**식별 — §3 초안과 다른 사실**
- 로봇 프로세스가 아는 것은 `ROBOT_ID`(= Solution `robot_instances.id` · conduit 토픽 키 · mTLS 인증서 이름) 하나다. `serial_number` 는 로봇에 없고 Solution 에서 **수정할 수 있는** 표시 값이다(`robot_instances.rs` PUT). → Solution 사본 · PC 교체 복구의 키는 `robot_instances.id` 가 맞다(§3 S5 의 「`serial_number` 키」 정정 후보).
- 장치 포트에 serial · part_number · vendor 칸이 하나도 없다 · `device_id` = 모델 설정 이름. Q9 대로 포트를 늘리지 않으면 시리얼은 당분간 늘 비어 있다 → 첫 구현의 부품 교체는 사람이 알리는 길뿐 · 스키마에 nullable 자리만.

**계약(conduit)** — `RobotState` 마지막 = `run_state = 20`(reserved 없음 → 다음 21). 접속 때 한 번 보내는 선례 = `RobotAnnounce`(retained · 접속마다 `introduce()`). 브로커 격리는 `/tenants/{robot}/` **접두어 단위**(ADR-053 · 확인 #286) → 새 잎 `…/conduit/counters` 는 브로커 규칙 변경 없이 관제 hub 의 구독 목록 · `deliver` 분기만 더한다. `CONTRACT_VERSION = 2`. 해시용 `sha2` 는 로봇 서버가 이미 의존.

**ADR 이 정할 것 (사실만으로 못 정함)**
1. 저널 모드 · synchronous · 쓰기 주기(손실 허용 ↔ 마모 · 로봇 PC 저장 매체는 현장 사실).
2. 주행거리 출처 — 명령 적분 오도메트리를 받아들이는가 · 위치 추정 · 엔코더가 생기면 출처를 바꾸는가(출처를 값과 함께 기록).
3. 「전원 켜짐」에 suspend 포함 여부 · 「부팅」 = OS 부팅 / 주행 서버 기동 / 둘 다.
4. 「자동 모드」에 반자동 포함 여부 · 「작업 중」 = 태스크 보유 / 실행 축.
5. Ah 적분 위치 — BMS 장치 스레드(프레임마다) / 표본기 peek(주기만큼 거침).
6. Solution 사본 키 = `robot_instances.id`(권고) / `serial_number`.
7. 데이터 디렉터리 변수 이름(`PROBE_` / `ROBOT_`) · Windows · macOS 기본 경로.
8. 생산자 구조 — `maintenance()` 계약의 처리 · `MaintenanceStore` 에 읽기 · 사건 기록을 더하는가 새 포트인가.
9. `RobotCounters` retained 여부 · `CONTRACT_VERSION` 을 올리는가.
10. 교체 방식 배터리(B109) 구간 기록의 자리를 지금 스키마에 두는가.

미확인: 디스크 쓰기 실측 · 로봇 PC 저장 매체 종류 · 에이전트가 주행 서버에 `ROBOT_ID` 를 넣는 경로.

## 6. S16 설계 — 충전 한 번의 기록 (Pulse #297)

정의 = ADR-091 D2 「시작 · 끝 잔량 · 걸린 시간 · Ah · 최고 셀 온도 · 로컬 보존 개수 상한」 · 저장 = D6 「`MaintenanceStore` 를 넓힌다」.

| # | 정할 것 | 설계 | 근거 |
|---|---|---|---|
| a | 한 번의 경계 | **S14 `ChargeMeter` 의 경계 그대로** — 처음 흐른 프레임에서 시작, 다음 흐름까지 60 s(`CHARGE_GAP_MS`)를 넘긴 프레임에서 끝 | 충전 횟수와 기록 수가 갈리지 않는다(같은 코드가 둘 다 정한다) |
| b | 생산 자리 | BMS 장치 스레드의 `ChargeMeter` 가 **열린 충전 하나**를 원자 값으로 낸다(seqlock · 쓰는 쪽 = 장치 스레드 하나 · 대기 없음 · 할당 없음): 충전 번호 · 시작 / 마지막 흐름 시각(BMS 단조 ms) · 흐른 시간 · mA·ms · 시작 / 끝 잔량 · 최고 셀 온도 + 마지막 프레임 시각. 기록을 만드는 일은 표본기(실시간 밖 · 1 s)가 한다 | 실시간 경로에 잠금 · 할당 없음(TASK-195 규칙) · 링 큐가 필요 없다 — 충전이 끝난 뒤 다음 충전이 시작되려면 60 s 가 지나야 하므로 1 s 표본기가 끝난 값을 반드시 본다 |
| c | 끝 판정(표본기) | 충전 번호가 바뀌었거나 `마지막 프레임 − 마지막 흐름 > 60 s` 면 끝 → 기록 확정. 번호가 둘 이상 건너뛰면(표본기가 60 s 넘게 멈춤) 빠진 수를 경고 로그 | 비정상 정지에서만 생기고 횟수 카운터(S14)는 그대로라 차이가 드러난다 |
| d | 열린 충전 | 커밋(1 분)마다 「열림」 행으로 덮어쓴다 → 프로세스가 충전 중에 끝나도(시스템 리셋 · 죽음) 기록이 남는다. 다음 기동은 남은 「열림」 행을 **「실행 끝으로 잘림」**으로 닫는다 | 도크에서의 시스템 리셋이 충전 기록을 지우지 않게 · 잃는 양 = 마지막 커밋 뒤(1 분 이내 · D1 과 같은 손실 허용) |
| e | 기록 칸 | 시작 · 끝 벽시계(기록용 · P6) · 흐른 시간 s(전류가 들어간 시간 · S14 와 같은 정의) · 처음~마지막 흐름 경과 s · Ah · 시작 / 끝 잔량 · 최고 셀 온도(셀 온도 최대 · 셀 값이 없으면 팩 온도 · 둘 다 없으면 비움) · 끝난 방식(`gap` · `run_end`) | 「걸린 시간」은 두 뜻(흐른 시간 · 경과)이 다 쓸모 있어 둘 다 둔다 — 비용 = 칸 하나. 잔량 = `soc_estimated` 가 있으면 그것, 없으면 `soc_reported`(BMS 계약의 대체 규칙) |
| f | 벽시계 | 기록의 시각은 표본기가 「지금 벽시계 − (마지막 프레임 − 그 시각)」으로 환산 | BMS 시각은 드라이버 시작 기준 단조 ms(BMS 계약)라 벽시계 기준이 없다 · 오차 = 표본 주기(1 s) 남짓 · 시간 길이는 단조 시계로만 |
| g | 저장 | 스키마 **v2** = 표 `charge` 하나 더함 · `MIN_READER` 는 1 그대로(표 추가는 옛 판이 잘못 읽지 않는다 — 어댑터의 기존 규칙) → **롤백한 v1 은 파일을 그대로 열고 표를 무시**, 다시 v2 로 오면 이어 쓴다. 옮길 데이터 없음(`CREATE TABLE IF NOT EXISTS`) · 포트 = `MaintenanceStore::record_charge` 하나(기본 = `Unsupported`) | 이관 · 롤백 = 시험으로(v1 메타 파일 → v2 열기 · v2 파일을 v1 규칙으로 열기) |
| h | 보존 상한 | 확정 기록을 넣는 같은 트랜잭션에서 상한을 넘는 **가장 오래된 확정 행**부터 지운다(열린 행은 지우지 않는다) | 값 = **20,000**(#297 Master 승인 · 한 행 약 100 B → 약 2 MB · 하루 20 회면 약 2.7 년) · `counters::CHARGES_KEPT` |
| i | 해시 사슬 · 보고 | 사슬 행이 아니다(사슬 = 보고 · 교체 · 기준점 · D4) · 관제 · Solution 으로 올리는 길은 S16 밖(S3 이후 · B93 화면의 재료) | 범위 |

구현 = #297 `43522d0e`(포트 · SQLite v2) · `29b31302`(측정기 seqlock) · `a6acb643`(표본기 · 기록기 · 기동 닫기 · 충전 드릴). 시험: 경계(60 s 안 끊김 = 한 번 · 넘으면 둘 — S14 횟수와 같은 수) · 열린 충전의 커밋과 다음 기동의 닫기 · 상한 넘김 · v1 → v2 → v1 열기 · 시뮬 BMS 로 충전 한 번이 기록되는 프로세스 시험.

## 7. S5 조각 (#535 · 근거 = ADR-091 D5 · 기존 경로 조사 = 세션 로그 #535)

> **#545 번호 다시 매김(Master 「S5a, S5b 등 만들지 말고 S5, S6 처럼」)** — 아직 안 한 조각에 실행 순서대로 다음 번호: 옛 S5b = **S9**(로봇 쪽은 #546 에 끝남 · 관제 쪽 남음) · 옛 S5c = **S10** · 옛 S5d = **S11** · 옛 S8 실기 드릴 = **S12**. 끝난 S5a 와 커밋 · 세션 로그 · Pulse 브랜치 이름은 옛 이름 그대로다.

**이미 있는 것(연결)**: 관제 원장 `ledger.robot_counters`(로봇마다 최신 행) · `Ledger::robot_counters()`(부르는 곳 = 시험뿐) · 로봇 저장소 `SqliteStore::replace_part` · `set_baseline` · `chain_after` · `CounterBook::began_unreported()`(부르는 곳 = 시험뿐) · Solution 의 관제 rpc 주기 작업기 선례 `override_delivery::run` · `audit::record` · `MIN_DEVELOPER`. 로봇 ↔ Solution 대응 = `RobotConfig.robot_id` = `robot_instances.id` = 로봇 `ROBOT_ID`(serial 변환 없음).

**관제는 사슬을 대조하지 않는다** — `record_robot_counters` 는 같은 (seq, hash) 만 거르고 순번이 낮아도 받는다(문서 = 「judging that is the Solution's」). 해시 · `prev_hash` 연결 · 줄어든 값 거절(예외 = 교체 · 기준점 · 복구) · 순번 빈 구간은 모두 Solution 몫이다. 관제가 최신 행만 들고 있으므로 빈 구간은 흔하다(행이 연달아 오면) → 빈 구간 요청은 대조의 일부.

| 조각 | 무엇 | 몫 | 로봇 · conduit 계약 변경 |
|---|---|---|---|
| **S18** ✅ #535 `b1f77175` · `97336f5a` · merge `f8b01826` | 읽기 경로 끝까지 — `FleetService` 에 counters 조회 rpc(`Ledger::robot_counters` 감쌈 · 로봇마다 최신 행) · Solution 마이그레이션(받은 사슬 행 + 해석한 값 + 검증 상태) · pull 작업기(`override_delivery` 모양 · 기동 때 + 주기) · 대조(해시 · 본문 `seq` · `robot_id` 일치 · `prev_hash` · 줄어든 값) · 조회 API `GET /robot-instances/{id}/counters`(보고 없음 ≠ 0 · 사슬 상태 `verified` / `unverified` / `mismatch`) · 빈 구간 = 「검증 안 됨」 표시만 | 메인 | 없음 |
| S9 ✅ #545 `9d383ce7` · 로봇 쪽 merge `df12a374` | 명령 그릇 — conduit counters 명령 잎 + 답 잎(Interrupt 모양 · 요청 id · 「로봇 SW 가 지원하지 않음」 · 「로봇 연결 없음」) · `RobotAnnounce` SW 기능 목록 칸 · 포트 메서드 · 관제 `ServerCommand` · 로봇 처리기 · 첫 명령 = 빈 구간 요청(`chain_after`) → S18 의 「검증 안 됨」을 채움 | 계약 메인 · 로봇 Pulse | 있음 |
| S10 | 부품 교체 · 출고 기준점 명령 — 로봇 `replace_part` · `set_baseline` 연결 · Solution 콘솔 API · 감사(같은 트랜잭션) · 기준점 = Developer | 메인 · Pulse | S9 그릇 위 |
| S11 | 빈 저장소 복구 — 로봇 저장소에 사본을 넣는 메서드(새로) · 관문 = `began_unreported` · 넣은 이력 감사 | 메인 · Pulse | S9 그릇 위 |

순서 근거: ① S18 는 로봇 · 계약을 건드리지 않아 Pulse 일정과 겹치지 않고 Lux S6 이 바로 붙는다 ② 명령 넷은 세 프로세스와 계약을 함께 바꾸므로 그릇을 한 번에 정하고 가장 위험이 낮은 읽기 명령(빈 구간)으로 먼저 검증한다 ③ 복구는 덮어쓰기 금지 판정이 틀리면 되돌릴 수 없어 마지막.

**S18 에서 정할 것**: 본문 해석 — `CountersBody` 는 conduit crate 의 `pb` 에 있고 Solution 은 그 crate 에 기대지 않는다 → rpc 응답에 원문 bytes 와 해석한 값을 함께 싣는다(관제가 이미 conduit 에 기댐 · Solution 은 해시를 원문 bytes 로 대조) 쪽을 먼저 본다. 화면 최소 모양 = `{ robot_instance_id, serial_number, reported: false | { seq, kind, taken_ms, received_at }, chain, baseline, robot: [ { item, unit, source, value, since_baseline } ], parts: [ { name, serial, values } ] }` · 교체 이력 · 사슬 행 목록은 따로 `…/counters/history`(S10).

**S18 결과 (#535)** — 관제 `FleetService.ListRobotCounters`(세션 검사 없음 · `Ledger::robots_counters` · 원장별 답 = 행 목록 / `Volatile` 빈 목록 / 연결 전 `UNAVAILABLE`) · `fleet.proto` 에 `CountersBody` · `CounterValue` · `PartCounters`(conduit 와 wire 같음 · 관제 시험이 지킴) · Solution 마이그레이션 `0009_robot_counters.sql`(받은 행 `robot_counter_rows` · 사본 머리 `robot_counters` · 키 = `robot_instances.id` · 로봇을 지우면 함께 지워짐 — 정본은 로봇에 남음) · `robot_counters.rs` 대조 `judge`(해시 · 본문 해석 · 본문 seq · robot_id · 첫 행 = seq 1 + 빈 prev_hash 면 verified · 이어진 행 prev_hash · 빈 구간 = unverified · seq 되감김 = `chain_restarted` · 줄어든 값 = 이어진 행에서만) · 상태는 나빠지는 쪽으로만(사람 조치 = S10 · S11) · 사유 = 처음 것 · pull 작업기(Running 솔루션마다 · 기동 + 주기) · `GET /robot-instances/{id}/counters`(모든 역할 · 받은 행 없음 = `chain: null` · `reported: false`).
- 정한 것: 줄어든 값 규칙 = 로봇 값은 어떤 행에서도 줄면 안 됨 · `part_replaced` 행은 부품 하나만 모든 값 0 으로 허용(**가정** — 로봇이 교체 행 본문을 어떻게 만들지는 S10 에서 Pulse 와 정함) · 같은 행 반복 = 한 번만 기록(유일 인덱스) · 동시 반입 = 로봇별 advisory lock.
- 게이트(Windows): fmt · clippy 관제 · Solution 두 벌씩 · 관제 1,443 / 0 · Solution 714 / 0 · 클라이언트 tsc 셋 · 메인 = `test_support_gate` + `robot_counters` `--features test-support` 14 / 0 · 변이 7 건 모두 잡힘. 미확인 = 실제 관제 ↔ 로봇 왕복 · `pull()` 의 솔루션 고르기(시험은 `pull_fleet` 부터) · WSL 게이트(마감 때).
- `Cargo.lock` = 관제 dev-dependency `prost` 간선 한 줄(새 크레이트 · 버전 없음) → CI 를 앞당기지 않음(12/15 정기가 덮음).

## 8. S9 계약 초안 (Pulse #546 · Forge 확인 전 · 코드 없음)

근거 = ADR-091 D4 · D5 · §7 S9 행. 기존 경로 = Interrupt(`interrupt` · `interrupt_ack` 잎 · `request_id` 대응 · 2 s 대기) · `counters` 잎(로봇 → 관제 · retained) · `DispatchReceipt`(답을 기다리지 않는 송신 · ADR-015 §11).

**① proto 잎 (`conduit.proto`)**

```proto
service Conduit {
  // Fleet -> Robot: a command on the robot's lifetime counters (ADR-091 D5).
  rpc Counters(CountersCommand) returns (CountersReply);
}

message CountersCommand {
  string request_id = 1;            // uuid, fresh per command; the reply carries it back
  oneof command {
    ChainAfter chain_after = 2;     // S9
    // S10: replace_part = 3 · set_baseline = 4 / S11: restore = 5
  }
}

// The report chain's rows after `seq`, oldest first.
message ChainAfter {
  uint64 seq = 1;
  uint32 limit = 2;                 // at most this many; 0 = the robot's own cap
}

message CountersReply {
  string request_id = 1;
  CountersOutcome outcome = 2;
  string reason = 3;                // set when outcome is not DONE; for people and logs
  repeated CounterChainRow rows = 4;  // CHAIN_AFTER: oldest first, as stored
  bool more = 5;                    // rows past the last one remain: ask again after it
}

enum CountersOutcome {
  COUNTERS_OUTCOME_UNSPECIFIED = 0;
  COUNTERS_OUTCOME_DONE = 1;
  COUNTERS_OUTCOME_UNSUPPORTED = 2; // the robot's software does not carry this command
  COUNTERS_OUTCOME_FAILED = 3;      // its store failed; asking again may succeed
}

message RobotAnnounce {
  // ...
  repeated string software_features = 10;  // what this software carries, beside the fitted `capabilities`
}
```

- MQTT 잎 = `…/conduit/counters_cmd`(관제 → 로봇 · retained 아님 · QoS 1) · `…/conduit/counters_reply`(로봇 → 관제 · retained 아님). 브로커 규칙 변경 없음(접두어 단위) · 로봇 `command_filters` 4 → 5 · hub `report_topics` 6 → 7.
- 줄 상한: 로봇은 `limit`(0 이면 128 줄)과 인코딩 크기 512 KiB 중 먼저 닿는 곳에서 끊고 `more = true` 로 답한다(브로커 `max_payload_size` = 1 MiB). 요청한 쪽이 마지막 `seq` 뒤로 다시 묻는다.
- 「로봇 연결 없음」은 로봇이 보낼 수 없는 답이라 wire enum 에 두지 않는다 → 포트의 `AdapterError::NotConnected`.

**② 기능 목록 칸** — `software_features`(필드 10) · S9 값 = `counters.chain_after`(명령마다 이름 하나 · S10 = `counters.replace_part` · `counters.set_baseline` · S11 = `counters.restore`). 명령마다 이름을 두면 관제가 S9 로봇에 S10 명령을 왕복 없이 「로봇 SW 가 지원하지 않음」으로 답한다. 로봇은 **사슬을 가진 저장소를 열었을 때만** 이 이름을 싣는다(데이터 디렉터리 없는 시연 · 저장소 열기 실패 = 싣지 않음).
- `CONTRACT_VERSION` 은 올리지 않는다(ADR-091 D5 그대로). 근거를 다시 확인했다: 지금 계약 번호 선례(문 3 · 구간 4 · 재합류 5 · 링크 6 · 속도 상한 7)는 모두 **작업에 쓰이는** 기능이고, 관제는 `ACCEPTED_CONTRACTS` 밖의 번호를 알리는 로봇에 일을 주지 않는다 → 카운터 명령 때문에 번호를 올리면 옛 관제가 새 로봇에게 일을 주지 않는다. 일과 무관한 선택 기능은 목록 칸이 맞다.

**③ 포트 (`probe-fleet-interface`)**
- `RobotAnnounce.software_features: Vec<String>`(serde default) · 이름 상수 = `handover::features::COUNTERS_CHAIN_AFTER`.
- `CountersCommand::ChainAfter { seq, limit }`(non_exhaustive) · `CountersAnswer::{ Done { rows: Vec<RobotCounters>, more }, Unsupported(String), Failed(String) }` — 줄 모양은 기존 `RobotCounters`(seq · kind · body · hash) 그대로.
- `FleetInterfacePort::send_counters(&mut self, &CountersCommand) -> CountersReceipt` — `DispatchReceipt` 모양(곧바로 돌아오고 답은 기한까지 온다 · 기한 5 s · 기한을 넘기면 `NotConnected`) · 기본 구현 = 곧바로 `Unsupported`. 관제 코어 루프가 막히지 않도록 `interrupt` 처럼 기다리는 메서드로 만들지 않는다. `DispatchReceipt` 내부를 제네릭으로 바꿔 둘이 함께 쓴다(공개 API 그대로).

**④ 옛 로봇 · 모르는 명령**
1. S9 이전 로봇 = 기능 이름을 싣지 않는다 → 관제가 보내지 않고 `Unsupported` 로 답한다. 잘못 보내도 그 잎을 구독하지 않아 답이 없다 → 기한 뒤 `NotConnected`(그래서 관제 쪽 관문이 먼저다).
2. S9 로봇이 S10 명령을 받음 = prost 가 모르는 oneof 를 `command: None` 으로 읽는다 → `UNSUPPORTED`(「unknown command」). `InterruptKind` 의 「모르는 종류는 거절」과 같은 규칙.
3. 이름을 실은 로봇의 저장소가 실행 중에 실패 = `FAILED`(이유 포함) · 저장소 실패 알람(`DataStore::Counters`)은 지금처럼 따로 선다.

**⑤ 로봇 처리기 (Pulse)** — `fleet_link/mqtt.rs` 에서 `counters_cmd` 를 받으면 **명령마다 따로 태스크**로 처리한다(받은 순서 태스크 · `order` 잠금 밖 → 저장소 읽기가 뒤에 오는 dispatch · interrupt 를 늦추지 않는다 · 읽기 명령이라 순서가 필요 없다. S10 쓰기 명령은 그때 다시 정한다). `RobotFeed` 에 저장소 손잡이(`Arc<dyn MaintenanceStore>`)를 더해 `chain_after` 를 부르고, 답은 `counters_reply` 로 QoS 1. 크레이트 안의 시험용 로봇(`ConduitRobotServer` · `MqttConduitRobot`)은 카운터가 없으므로 `UNSUPPORTED` 로 답한다.

**⑥ 관제 최소 배선 (Pulse · 컴파일까지)** — conduit 어댑터 셋(hub · MQTT · gRPC)의 `send_counters` 구현과 `counters_reply` 분기 · `RobotAnnounce` 변환. 관제 `ServerCommand` · `FleetService` rpc · 온라인 판정으로 「로봇 연결 없음」을 곧바로 답하는 쪽 · Solution pull 이 빈 구간을 채우는 쪽 = Forge(TASK-260 뒤).

**Forge 에게 묻는 것 — 하나**: 포트 `RobotAnnounce` 에 칸을 더하면 구조체 리터럴이 있는 `servers/fleet/src/fleet_core/tests.rs` · `wait_bench.rs` 의 두 곳이 컴파일되지 않는다. 권고 = 두 곳에 `software_features: Vec::new(),` 한 줄씩만 Pulse 가 더한다(merge 충돌 위험은 한 줄 · 다른 `fleet_core` 는 건드리지 않음). 대안 = 칸을 포트에 두지 않고 어댑터가 announce 에서 기능을 기억해 스스로 `Unsupported` 로 답하는 것인데, 관제 코어가 announce 로 기능을 가르는 선례(`contract_version` 다섯 곳)와 갈라지므로 권하지 않는다.

> Forge 확인(#545 메일) = 초안 그대로 · 묻은 것 = 예(`fleet_core` 리터럴 두 곳에 한 줄씩).

**S9 로봇 쪽 결과 (Pulse #546 · 브랜치 `pulse/task207-s5b-robot-commands`)**
- 계약 = 초안 그대로(`rpc Counters` · `CountersCommand` · `ChainAfter` · `CountersReply` · `CountersOutcome` · `RobotAnnounce.software_features = 10` · 잎 `counters_cmd` · `counters_reply`).
- 포트 = `CountersCommand` · `CountersAnswer` · `CountersReceipt`(`DispatchReceipt` 와 같은 내부를 제네릭으로 나눠 씀 · 공개 API 그대로) · `send_counters` 기본 = 곧바로 `Unsupported` · `RobotAnnounce::carries(feature)` · `handover::features::COUNTERS_CHAIN_AFTER`. `CountersCommand` 는 `non_exhaustive` 를 두지 않았다 — 명령이 늘면 작업공간의 모든 `match` 가 컴파일 오류로 알린다.
- conduit = 새 모듈 `counters_cmd.rs`(변환 · 줄 상한 `chain_reply` · 답 대기 `CountersReplies`) · 어댑터 셋(hub · MQTT · gRPC) `send_counters` · 시험용 로봇 둘(`with_counters_chain`)이 사슬을 가지면 기능을 알리고 답한다.
- 저장소 = `MaintenanceStore::chain_after(seq, limit)` — 상한을 더했다(몇 년 치 사슬을 통째로 읽지 않게 · SQL `LIMIT`). 호출처 = 로봇 `read_head`(1 줄) · 시험.
- 로봇 = `CounterBook::chain()`(보고 기록기가 시작될 때 저장소를 한 번 넣음 → 조립부 배선 변경 없음) · 접속마다 announce 에 기능 이름(사슬이 있을 때만) · `counters_cmd` 를 받은 순서 태스크 밖의 별도 태스크로 처리 · 사슬 없음 · 모르는 명령 = `UNSUPPORTED` · 저장소 실패 = `FAILED` + 경고 로그.
- 관제 = `RobotAnnounce` 리터럴 여섯 곳에 `software_features: Vec::new()` 만(그중 `fleet_core` 두 곳 = Forge 허락) · 관제 쪽 관문 · `ServerCommand` · rpc 는 없음(Forge 몫).
- 시험(빨간 것부터): 로봇 2 — 사슬을 가진 로봇이 기능을 알리고 빈 구간 요청에 저장된 그대로(본문 · 해시) 답하고 상한에서 `more` · 모르는 명령 = 지원 안 함 / 카운터 없는 로봇 = 기능 없음 · 지원 안 함(구현 전 둘 다 실패 확인). conduit 9 — 명령 · 답 변환 · 모르는 명령 · 답 종류 해석(모르는 결과 = 실패) · 줄 수 · 크기 상한(첫 줄은 무거워도 보냄) · 세 전송 왕복(답 · 지원 안 함) · 아무도 답하지 않으면 곧바로 돌아오고 기한 뒤 `NotConnected`. SQLite 1 — 상한이 오래된 줄부터 자름.

**S9 관제 · Solution 쪽 결과 (Forge #545 · `9d383ce7`)** — S9 Done(로봇 쪽 = Pulse #546 merge `df12a374`).
- 계약 = `FleetService.RobotCountersAfter`(`robot_id` · `after_seq` · `limit`) → `RobotCountersOutcome`(DONE · UNSUPPORTED · NOT_CONNECTED · FAILED) · `reason` · `rows`(`RobotCountersRow` 재사용 · 관제가 보관하지 않으므로 `fleet_received_at_ms` = 0) · `more`.
- 관제 = rpc → `ServerCommand::CountersCommand` → `FleetRuntime::counters_command`: 로봇이 없거나 들리지 않음(`silent` · 보고 없음) = 곧바로 `NotConnected` · 부팅 신고에 명령 이름이 없음 = 곧바로 `Unsupported` · 그 밖 = 액터 `Command::Counters` → `RobotSession::send_counters` → 영수증은 `spawn_blocking` 에서 기다려 답(관제 루프 · 액터가 막히지 않음) · 액터 큐가 차면 `NotConnected`.
- Solution = `fill_gap`: 처음부터 끊김 없이 가진 마지막 seq 뒤를 요청(한 번에 답 8 개까지) · 줄마다 바로 앞 줄과 대조(`judge`) · 이어지지 않으면 사슬 `mismatch`(사람) · 끝까지 이어지면 `unverified` 였던 줄을 다시 판정해 사슬 `verified`(`settle_filled`) · 매 pull 에서 `unverified` 로봇마다 시도(실패 = 다음 회차). 대역 관제에 `hold_chain` · rpc 답.
- 시험 = 관제 왕복 `conduit_counters.rs`(사슬 가진 conduit 로봇이 2 · 3 줄 · 사슬 없는 로봇 = 곧바로 지원 안 함 · 모르는 로봇 = 곧바로 연결 없음) · rpc 중계 `a_counters_command_relays_the_robots_answer` · Solution DB `a_gap_in_the_chain_is_filled_from_the_robot` · `a_filled_row_that_does_not_follow_makes_the_chain_a_mismatch`(처음부터 초록 → 변이 = `verified` 갱신을 `unverified` 로 바꾸면 실패 확인).
- 확인 = Solution 717/0 · 관제 1,486/0 · fmt · clippy 워크스페이스 둘(지적 둘 고친 뒤 통과).

**S9 리뷰 006 처리 (Forge #547 · `fc1a646b` · REQ-181 · 높음 4 · 중간 3 · 처리 절 = `review_2026-12-09_006.md`)**
- Forge 몫 고침: 관제 = 지금 부팅의 신고 전(신고 없음 · 상태 프레임의 부팅 ID ≠ 신고의 부팅 ID)에는 `NotConnected`(R7) · 로봇마다 카운터 명령 하나만 대기, 그동안 온 것 = 곧바로 `Failed`(R5 관제 쪽). Solution = 같은 순번 · 다른 해시 = `chain_restarted` 로 사슬 mismatch(R2) · 다시 판정해 거절된 행 = 행 · 사슬 mismatch(R3) · 머리보다 새 채움 행 = `take` 로 머리를 옮김(R4) · `pull` 은 채울 로봇만 돌려주고 채움은 배경 회차(앞 회차가 끝나야 다음 · 동시 4)(R6).
- 시험(빨간 것부터 · 고치기 전 실패 확인): 관제 2 · Solution 3. R6 = 자동 시험 없음(늦게 답하는 대역 관제가 없음 · 미확인).
- **Pulse 몫 남음** = R1(**범위가 지적보다 넓다**: 운영 rumqttc 클라이언트 — 로봇 `robot_mqtt_options` · 관제 로봇별 `connect_inner` — 모두 기본 10 KiB 받기 · 보내기, 브로커 1 MiB → 10 KiB 를 넘는 모든 잎이 링크를 끊을 수 있다 · 「클라이언트 한도 = 브로커 한도, 한 상수에서」) · R5 로봇 쪽(요청마다 태스크 → 동시 상한). S10 보다 먼저. → Pulse #548 이 끝냄 = `pulse/review006-r1-packet-limit` `0fea868d`(미푸시 · Windows 게이트 통과 · RT PC 게이트 · merge 남음).

## 9. S10 계약 초안 — 부품 교체 · 출고 기준점 (Pulse #548 · Forge 확인 전 · 코드 없음)

근거 = §7 S10 행 · §8(S9 그릇) · ADR-091 D3 · D4 · D5 · 📨 〔#547〕 (a) – (g). 조사로 확인한 사실: ① 저장소 `SqliteStore::replace_part` · `set_baseline` 은 SQLite 고유 메서드라 로봇 처리기가 쓰는 `dyn MaintenanceStore` 로는 부를 수 없다. ② 저장소 `commit` 은 부품을 **이름으로** 찾아 `max(값)` 으로 쓴다. 그래서 교체 뒤에도 장부(`CounterBook`)가 옛 값을 들고 있으면 다음 커밋이 옛 값을 새 부품에 다시 써 넣는다. 시리얼이 다르면 반대로 그 이름의 셈이 영영 저장되지 않는다(「교체가 기록될 때까지 기다림」 경고만 남는다). ③ 로봇이 세는 부품 = 기동 때 정해지는 브레이크 · 접촉기(`Sources::parts`) · 장부는 부품을 이름으로 찾는다. ④ Solution `judge` 는 부품을 **이름 + 시리얼**로 짝짓고, 짝이 없으면 비교하지 않으며, `part_replaced` 행에서는 짝지어진 부품 하나만 모든 값 0 으로 돌아가는 것을 허용한다.

**(a) 명령 · 기능 이름**

```proto
message CountersCommand {
  string request_id = 1;
  oneof command {
    ChainAfter chain_after = 2;
    ReplacePart replace_part = 3;
    SetBaseline set_baseline = 4;
  }
}

// A part was replaced: the one fitted under `name` keeps what it counted, and the
// new one counts from zero.
message ReplacePart {
  string name = 1;              // the part's name in the robot's model, as its counters carry it
  optional string serial = 2;   // the new part's serial, when people know it
}

// The values at this moment become the baseline, the factory's "since delivery".
message SetBaseline {}
```

- 기능 이름 = `counters.replace_part` · `counters.set_baseline`(사슬 저장소가 있을 때만 싣는다 · S9 와 같은 규칙).

**(b) 답에 새 사슬 행을 싣는다(권고 그대로)** — `CountersReply.rows` 에 이 명령이 만든 행을 오래된 것부터 싣는다(`more = false`). Solution 은 다음 pull 을 기다리지 않고 바로 대조 · 사본에 넣는다. 교체는 행이 둘일 수 있다(아래 (e) ①).

**(c) 두 번 적용하지 않는다(권고 그대로 + 저장 자리)**
- 사슬 행 본문 `CountersBody` 에 `string request_id = 7`(교체 · 기준점 행만 · 보고 행은 비움). Solution 이 행을 명령과 짝지을 수 있다.
- 로봇 저장소에 표 `command (request_id TEXT PRIMARY KEY, seq INTEGER REFERENCES chain(seq))` 를 더한다(스키마 버전 + 1 · 읽기 하한 그대로 · 표 추가 = 옛 판이 잘못 읽지 않는 기존 규칙). 행과 같은 트랜잭션에 넣는다.
- 같은 `request_id` 가 다시 오면 새 행을 만들지 않고 그때의 행(들)으로 `DONE`. 본문을 뒤지지 않고 표로 찾는다.
- `fleet.proto` 의 `CountersBody` 에도 같은 칸 7 을 더해야 Solution 이 읽는다(wire 는 그대로 맞고 · 더하지 않아도 prost 는 모르는 칸을 버린다) → Forge 몫으로 둔다.

**(d) 잘못된 입력 = 새 결과값** — `COUNTERS_OUTCOME_REFUSED = 4`(「주어진 대로는 할 수 없다 · 같은 명령을 다시 보내도 같다」 · 이유 칸에 무엇이 틀렸는지).
- 거절 사유: 로봇이 세지 않는 부품 이름 · 빈 이름 · 지금 끼워진 부품과 같은 시리얼(같은 부품을 다시 끼운 것은 교체가 아니다).
- `FAILED` 는 저장소 실패(다시 하면 될 수 있음)로만 남긴다. 옛 관제 · Solution 이 4 를 모르면 S9 규칙대로 `Failed` 로 읽는다(안전한 쪽).

**(e) 장부와 저장소의 순서 — 쓰기는 기록기 태스크 하나에서**
- 쓰기 명령은 링크의 받은 순서 태스크 밖 **별도 태스크**에서 받되(S9 와 같음 · dispatch · interrupt 를 늦추지 않음), 실제 적용은 **카운터 기록기 태스크**(`spawn_reporting` 의 루프)에 넘겨 커밋 · 보고와 한 줄로 세운다. 기록기가 커밋 중간에 교체가 끼어 옛 값이 새 부품에 써지는 일이 구조상 없다.
- ① 교체: 기록기가 **먼저 장부를 커밋하고, 커밋된 값이 마지막 보고 뒤 바뀌었으면 보고 행을 하나 만든다**(옛 부품이 교체 직전까지 센 양이 사슬에 남는다 · `judge` 는 그대로) → 저장소 `replace_part`(교체 행 · 옛 부품 은퇴 · 새 부품 = 같은 항목을 0 으로) → 장부의 그 이름 값을 0 으로 · 시리얼을 새 것으로 → 머리(`head`)를 교체 행으로. 다음 보고는 0 에서 센 새 부품 값을 싣는다 = 옛 값을 되살리지 않는다.
- ② 기준점: 기록기가 먼저 커밋 → `set_baseline` 의 본문 = **방금 커밋된 값**(저장소가 같은 트랜잭션에서 `robot_counter` · `part_counter` 를 `baseline_value` 로 베끼는 값과 같다) → 머리를 기준점 행으로.
- 정전: 각 단계는 저장소 트랜잭션 하나라 중간에 끊기면 행이 없거나 다 있다. 교체 행이 커밋되고 장부를 0 으로 돌리기 전에 프로세스가 죽어도, 다음 기동이 저장소에서 장부를 읽으므로(새 부품 = 0) 옛 값이 되살아나지 않는다.
- 포트: `MaintenanceStore` 에 `replace_part(name, serial, request_id, at_ms, body)` · `set_baseline(request_id, at_ms, body)` · `command_rows(request_id)` 를 더한다(기본 = `Unsupported` · SQLite 가 구현 · 기존 고유 메서드를 옮긴다).

**(f) 행 본문 모양**
- 교체 행(`PART_REPLACED`) 본문 = 교체 뒤 커밋된 값 전부: 로봇 값 그대로 · 다른 부품 그대로 · **새 부품 = 이름 + 새 시리얼 + 옛 부품의 항목 · 단위 · 출처를 값 0 으로** · `request_id`. `judge` 의 가정(그 부품 하나만 모든 값 0)과 맞는다. 시리얼이 바뀌면 `judge` 는 새 부품을 옛 부품과 짝짓지 않아 비교하지 않고, 시리얼이 같거나 둘 다 없으면 「하나만 0」 규칙으로 통과한다 — 둘 다 `Verified`.
- 옛 부품의 마지막 값은 교체 행이 아니라 그 바로 앞 보고 행((e) ①)에 있다 → 계약에 「은퇴한 부품」 칸을 새로 만들지 않는다.
- 기준점 행(`BASELINE`) 본문 = 커밋된 값 그대로 + `request_id`. `judge` 의 가정(값 그대로 · 줄지 않음)과 맞는다. 「기준점 이후」 값은 읽는 쪽이 두 행을 빼서 구한다(로봇은 지우지 않는다 · ADR-091 D3).

**(g) 시각** — `at_ms` · 본문 `taken_ms` = 로봇이 명령을 적용한 때의 **로봇 벽시계**(기록용 · P6). 사람이 누른 시각 · 누가 · 역할은 Solution 감사가 든다 · 로봇 행에 사람 이름은 싣지 않는다.

**Pulse 몫 · Forge 몫** — Pulse = proto 잎(위 셋 + `REFUSED` + 본문 칸 7) · 포트(`CountersCommand::ReplacePart` · `SetBaseline` · `CountersAnswer::Refused`) · 저장소 포트 메서드 · SQLite(표 · 트랜잭션) · conduit 어댑터 셋 · 로봇 처리기와 기록기 경로 · 시험. Forge = 관제 중계 · Solution API · 감사 · `judge` 갱신(`request_id` · `REFUSED`) · `fleet.proto` 칸 7. `servers/fleet/src/fleet_core/` 는 건드리지 않는다.

**Forge 에게 묻는 것 — 하나**: (e) ① 「교체 직전 보고 행」을 만들면 교체 명령의 답이 행 둘(보고 + 교체)이 될 수 있다. 권고 = 그대로 둘을 싣는다 — 옛 부품이 마지막까지 센 양이 사슬에 남는 유일한 길이고, `judge` 를 바꾸지 않는다. 대안 = 교체 행 본문에 「은퇴한 부품」 칸을 더해 한 행으로 끝내는 것인데, 계약 칸 하나와 `judge` 규칙 하나가 늘어 권하지 않는다.

**Forge 확인 (#548)** — 초안 그대로. 조건 = 시리얼 거절은 **두 시리얼이 모두 있고 같을 때만** · 시험 「시리얼 없이 두 번 교체 = 둘 다 DONE」.

**로봇 쪽 구현 (Pulse #550 · `pulse/task207-s10-robot-parts`)** — 초안과 달라진 것과 정한 것만 적는다.
- 쓰기 명령 = `CounterBook::write(request_id, ChainWrite)` → 기록기 태스크의 차례(`Turn::Write`)에서 수행 · 표본 → (같은 `request_id` 면 `command_rows` 로 곧바로 DONE) → 거절 검사 → 커밋 → (교체만) 바뀐 값이 있으면 보고 행 → 저장소에서 커밋된 값을 읽어(`load_counters`) 본문 → `replace_part` · `set_baseline` → 머리 갱신. 답의 행 = 그 명령이 만든 행 전부(보고 + 교체 또는 기준점 하나).
- 교체 뒤 장부는 그 부품 값을 0 · 시리얼을 새 것으로 바꾸되 **「바뀜」으로 표시하지 않는다** — 저장소가 이미 새 부품을 0 으로 들고 있어, 표시하면 다음 교체 앞에 아무 말도 없는 0 보고 행이 하나 더 생긴다(시험 「시리얼 없이 두 번 교체」가 잡았다). 기준점 · 교체 행이 커밋된 값을 모두 싣으므로 그 커밋은 다시 보고하지 않는다.
- 세는 부품 목록 = `Sampler::with_parts` 가 장부에 알린다(브레이크 · 접촉기 이름). 거절 = 빈 이름 · 세지 않는 이름 · 두 시리얼이 모두 있고 같음.
- 기능 이름 = 사슬 저장소가 있는 로봇은 셋 모두(`chain_after` · `replace_part` · `set_baseline`) 싣는다. conduit 의 대역 로봇(메모리 사슬)은 쓰기를 하지 않아 `UNSUPPORTED`.
- 포트 `CountersAnswer::Refused` 를 더해 관제 `servers/fleet/src/serve.rs` 의 match 에 한 갈래를 넣었다(`Refused` → `RobotCountersOutcome::Failed` · 안전한 쪽) — `fleet.proto` 에 `REFUSED` 를 더할 때 Forge 가 바꾼다.
- 시험 = 로봇 카운터 5(교체 행 둘 · 새 부품 0 에서 · 다음 커밋이 옛 값을 되살리지 않음 · 같은 id 한 번 · 시리얼 없이 두 번 · 거절 셋 · 기준점 = 커밋된 값) · 링크 왕복 1(교체 · 거절 · 기준점 · 기능 셋) · conduit 2(명령 왕복 넷 · 대역 로봇 · `REFUSED` 읽기). 빨간 것 확인 = 기록기 통로를 잇기 전 5 실패.
- 관제 시험 `the_counters_body_reads_the_same_in_both_contracts`(두 계약의 `CountersBody` 바이트가 같다)는 `request_id` 를 비워 둔다(TODO) — `fleet.proto` 에 칸 7 을 더할 때 값을 채워 두 계약이 그 칸까지 같은지 보게 한다(Forge 몫). 관제는 행 본문을 바이트 그대로 나르므로 그 전에도 칸 7 은 Solution 까지 간다 · Solution 이 그 칸을 읽는 것은 칸을 더한 뒤.

**관제 · Solution 쪽 구현 (Forge #549)** — 정한 것과 초안에서 달라진 것만 적는다.
- **`request_id` 는 묻는 쪽(Solution)의 것이다** — 로봇 쪽 merge 뒤 대조에서 conduit 어댑터가 명령마다 `request_id` 를 새로 만드는 것을 찾았다(그대로면 답을 잃은 Solution 의 재시도가 새 명령이 되어 교체 행이 둘 생긴다 · (c) 가 끝에서 끝까지 서지 않음). 포트 `CountersCommand::ReplacePart` · `SetBaseline` 이 `request_id` 를 품고(`SetBaseline { request_id }`), 어댑터 둘(MQTT `CountersReplies::expect` · gRPC)이 쓰기 명령이면 그 id 로 보낸다(읽기 `ChainAfter` 는 전처럼 어댑터가 만든다). 로봇 쪽 `counters_command_from_pb` 는 메시지의 `request_id` 를 그 칸에 넣는다 · 로봇 처리기는 패턴만 바뀜.
- `fleet.proto` = rpc `ReplaceRobotPart` · `SetRobotBaseline`(답 = `RobotCountersWriteResponse` · 행 = 그 명령이 만든 행) · `ROBOT_COUNTERS_OUTCOME_REFUSED = 5`(fleet 계약의 4 는 이미 `FAILED`) · `CountersBody.request_id = 7`. 빈 `request_id` = `INVALID_ARGUMENT`. 세션 검사 안 함(같은 id 의 반복은 해가 없고 누가 할 수 있는지는 Solution 이 판정 · 소프트웨어 업데이트 결과 rpc 와 같은 이유).
- 관제 = 답 매핑을 `RelayedCounters` 하나로 모음 · `Refused` → `REFUSED`(Pulse 의 임시 `Failed` 매핑을 걷음) · 두 계약 본문 시험에 `request_id` 를 채움.
- Solution API = `POST /api/v1/robot-instances/{id}/counters/part-replacements`(본문 `part` · `serial?` · `request_id?` · **Manager 이상**) · `POST …/counters/baseline`(본문 `request_id?` · **Developer**). 두 경로는 기준정보 쓰기 관문(Administrator 이상) **밖**에 둔다 — 기준정보 편집이 아니라 로봇 정비 기록이고 처리기가 제 역할을 본다(설비 켜고 끄기 `solution_overrides` 와 같은 자리). `request_id` 가 없으면 Solution 이 만든다(그 호출은 새 교체가 된다 · 콘솔은 창마다 하나를 들고 재시도에 같은 것을 보낸다).
- 흐름 = 로봇을 든 실행 중 솔루션의 관제 → 관제 중계 → **답의 행을 곧바로 `take`**(다음 pull 을 기다리지 않음 · 반복은 받은 행이라 아무것도 두 번 넣지 않음) → 감사(`robot_counters.replace_part` · `set_baseline` · `request_id` · 만든 행 번호) → 갱신된 누적 기록을 답. 오류 = 로봇 거절 422 · 로봇 안 들림 409 `robot_counters_not_connected`(5 초 뒤) · 지원 안 함 409 `robot_counters_unsupported` · 저장소 실패 · 관제 실패 409 `robot_counters_failed` · 솔루션 없음 409 `robot_counters_no_fleet`.
- **감사는 같은 트랜잭션이 아니다**(§7 S10 행 「같은 트랜잭션」과 다름) — 쓰기는 로봇에서 일어나 Solution DB 트랜잭션에 넣을 수 없다. 로봇이 적은 뒤 감사가 실패하면 같은 `request_id` 의 재시도가 로봇에서는 그때의 행으로 끝나고 감사는 그때 남는다.
- 시험 = 관제 계약 본문 · Solution `a_manager_records_a_part_replaced_and_its_rows_are_taken_in_at_once`(Operator 403 · 로봇에 묻지 않음 · Manager = 같은 id 로 물음 · 교체 행 곧바로 사본 · 감사 1 · 재시도 = 같은 id · 행 그대로 · 거절 422 · 안 들림 409 코드 · 빈 부품 422) · `only_a_developer_sets_a_robots_factory_baseline`. 남은 몫 = **콘솔(Lux)** · S11 · S12.

## 10. S11 계약 초안 — 빈 저장소 복구 (제어기 PC 교체 · Pulse #550 · Forge 확인 전 · 코드 없음)

근거 = ADR-091 D1 · D4 · D5 · §7 S11 행 · §9(S10 그릇 · `request_id` 는 포트 쓰기 명령이 품는다 = develop `5f010929`) · Forge 배정 (a) – (f). 조사로 확인한 사실:
- ① 포트 `StoredCounters::never_reported`(= 저장소에 사슬 행이 없음)의 문서가 이미 규칙을 적어 두었다: 「보고한 적 없는 저장소만 사본을 받는다 · 그 저장소가 센 것은 아무도 사본을 갖고 있지 않으니 **사본과 자기 셈을 더해도** 두 번 세지 않는다 · 세기만으로는 이 상태가 끝나지 않는다(새 제어기는 관제에 닿기 전에 기동을 센다)」. 장부의 `began_unreported` 가 그 값이다.
- ② 그러나 기록기는 **첫 커밋에서 곧바로 보고**한다(`Reporter.reported = None`) → 새 PC 는 기동 몇 초 만에 seq 1 · 영 prev_hash 행을 내고 `never_reported` 가 거짓이 된다. 관문을 `began_unreported` 로 두면 복구 창이 사람이 손쓰기 전에 닫히고, 재기동 한 번으로도 닫힌다(시운전 중 흔하다) = 복구를 영영 못 하는 덫.
- ③ Solution 은 그 seq 1 행을 `chain_restarted` 로 거절하고 **머리를 옮기지 않는다**(거절 행은 머리를 바꾸지 않음 · `robot_counter_rows` 키 = (robot, seq, hash)) → Solution 머리는 옛 PC 사슬의 끝(seq k)에 그대로 있다. 사슬 상태는 `mismatch` 로 남아 「사람이 손쓸 때까지」 나빠지기만 한다 — 이것이 사람에게 가는 신호다.
- ④ 로봇 저장소에서 `chain(seq)` 를 가리키는 것 = `part.retired_seq`(교체) · `baseline_value.seq`(기준점) · `command`(쓰기 명령). 새 PC 사슬이 보고 행뿐이면 그 행을 가리키는 것이 없다.
- ⑤ `PC_ON_BOOT_BASE_S` 는 누적이 아니라 「이 호스트 부팅이 시작될 때의 `PC_ON_S`」다(표본 = 기준 + 호스트 부팅 뒤 경과). 그대로 더하면 PC 켜짐 계산이 어긋난다.

**(a) 명령 · 기능 이름**

```proto
oneof command { …; RestoreCounters restore = 5; }

// The robot's counters were kept elsewhere before this controller: the last row the
// Solution holds of the robot's chain before it, to go on from. Carried out once per
// request id, and only by a store whose own chain is its own fresh start.
message RestoreCounters {
  CounterChainRow head = 1;               // the copy: seq, kind, body and hash as the Solution keeps them
  optional bytes first_hash = 2;          // the hash of that chain's row 1, when the Solution holds it
}
```

- 기능 이름 = `counters.restore`(사슬 저장소가 있을 때만 · S9 · S10 과 같은 규칙). 포트 = `CountersCommand::Restore { request_id, head: RobotCounters, first_hash: Option<Vec<u8>> }`.
- 로봇이 확인하는 것(어긋나면 `REFUSED` · 이유 칸): `sha256(head.body) == head.hash` · 본문이 읽힘 · 본문 `seq == head.seq` · 본문 `robot_id` = 자기 `ROBOT_ID`.

**(b) 사슬 잇기 = Forge 권고 그대로** — 새 행 kind `restored`(`CounterRowKind` 에 `RESTORED = 4` · 저장소 `KIND_RESTORED = "restored"`) · `seq = head.seq + 1` · `prev_hash = head.hash`. Solution 머리가 옛 사슬 끝(③)이므로 그대로 이어지고, Solution 은 빈 구간 없이 `verified` 로 잇는다.
- 로봇의 살아 있는 사슬은 그 행부터 다시 이어진다. 새 PC 가 복구 전에 쓴 보고 행(seq 1 … n)은 **지우지 않고** 같은 트랜잭션에서 새 표 `chain_before_restore`(같은 칸 + `restored_seq`)로 옮긴다(D1 = 지우지 않는다 · n 이 k 보다 클 수 있어 같은 표에 둘 수 없다). `chain_after` · `command_rows` 는 살아 있는 사슬만 읽는다. Solution 은 그 행들을 이미 `chain_restarted` 로 들고 있다.
- **Solution `judge` 의 `restored` 판정** = 보고 행과 같은 규칙이면 된다(새 예외 규칙이 필요 없다): 직전 행 = 사본 머리 · 값 = 사본 + 새 PC 가 센 양 ≥ 사본 → 「줄지 않음」이 그대로 맞는다(⑤ 의 기준값도 아래 (e) 로 줄지 않는다). 부품은 이름 + 시리얼로 짝 · 시리얼이 갈리면 짝 없음(S10 과 같음). 더해서 Solution 이 볼 것 = 본문 `request_id` 가 자기가 보낸 복구이고 `prev_hash` 가 자기가 보낸 사본 hash 인가 · 그 복구 뒤 사슬 상태를 `mismatch(chain_restarted)` 에서 되돌리는 것(사람이 건 명령 = 「사람이 손쓸 때」) — Forge 몫.

**(c) 관문 — 「한 번도 센 적 없는」 = 「자기 사슬이 자기 시작뿐」 · 보고는 미루지 않는다**
- 받는다: 살아 있는 사슬에 `restored` 행이 없고 · 모든 행이 `report`(사람 명령 행 = 교체 · 기준점이 없음 = ④ 로 옮길 수 있음) · 사본 머리 hash 가 자기 사슬(살아 있는 것 + 옮긴 것)에 없음 · `first_hash` 가 오면 자기 seq 1 의 hash 와 다름. 사슬이 비어 있으면(보고 전) 당연히 받는다.
- 거절(`REFUSED`): 이미 복구됨 · 교체나 기준점을 받은 사슬 · 사본이 자기 사슬의 행(같은 계보 = 두 번 세게 됨 · 디스크 복제 PC 포함) · 다른 로봇의 사본 · hash 불일치.
- **보고는 미루지 않는다** — 새 PC 는 지금처럼 곧바로 보고한다. 미루면 ① 복구할지 정해 줄 주체(Solution)가 없거나 옛 판이면 보고가 영영 시작되지 않는 무언정지가 되고 ② 끝을 타이머로 두면 그 뒤 복구가 막혀 이력을 잃는다. 대신 ③ 의 `chain_restarted` 가 「사본이 있는 로봇의 사슬이 새로 시작됐다 = 제어기 교체로 보임 · 복구를 기다림」 신호다 → **알람 · 복구 버튼은 Solution 쪽**(Forge 몫 · 사본이 있을 때만). 로봇은 기다리지 않으므로 로봇 쪽 알람은 없다.
- 창의 끝 = 복구 한 번(그 뒤 영구 거절) 또는 새 사슬에 사람 명령(교체 · 기준점)이 들어감. 창이 스스로 닫히지 않으므로 재기동 · 몇 달 뒤에도 복구할 수 있다 — 더하기(e)라 그동안 센 양을 잃지 않고, 계보 검사로 두 번 세지 않는다. **한계**: 새 PC 에서 교체 · 기준점을 먼저 받으면 그 뒤 복구는 거절된다(복구를 먼저) — 거절 이유 칸이 그렇게 말한다.
- **ADR 문구와의 관계(Forge 판단 · 필요하면 Master)**: D5 는 「한 번도 센 적 없는 빈 저장소로 시작했고」다. 이 초안은 「세기 · 보고만 한 새 사슬」도 받는다 — 포트 문서(①)의 「세기만으로는 끝나지 않는다」를 「보고만으로도 끝나지 않는다」로 넓힌 것이고, D5 의 목적(덮어쓰지 않음 · 두 번 세지 않음)은 더하기 · 계보 검사로 지킨다. 원문 그대로(`began_unreported`)는 ② 의 덫이 있어 권하지 않는다.

**(d) 한 번만 = S10 과 같다(리뷰 2026-12-10 002 R3 고침 포함)** — 같은 `request_id` · **같은 모양**(`restore` + 사본 머리 seq · hash)이면 `command` 표로 그때의 행으로 `DONE`, 같은 id 에 다른 모양이면 `REFUSED`. 관문보다 먼저 본다 — 답을 잃은 재시도가 「이미 복구됨」 거절이 되지 않게. 본문 `request_id = 7` 에 싣는다. 진행 중에 같은 id 가 다시 오면 답 없이 버린다(R4 고침 그대로).

**(e) 합치기 = 더한다**(사본 값 + 이 저장소가 커밋한 값) — 새 PC 에서 센 것은 이 로봇이 실제로 쓴 양이다(버리면 잃고, 사본으로 덮는 것도 버리는 것). 두 번 세지 않는 것은 (c) 의 계보 검사가 막는다.
- 로봇 항목: 이름마다 더한다 · 한쪽에만 있으면 그대로 · 단위 · 출처 = 이 저장소 것(없으면 사본 것). **예외 `PC_ON_BOOT_BASE_S` = 이 저장소의 기준 + 사본의 `PC_ON_S`**(⑤ — 표본이 「기준 + 경과」로 PC 켜짐을 내므로 더한 PC 켜짐과 맞고, 사본의 기준 · 이 저장소의 기준보다 작아지지 않는다). `pc_boot`(호스트 부팅 식별)은 이 저장소 것.
- 부품: 이름으로 짝 · 시리얼이 한쪽만 있으면 같은 부품(PC 만 바뀌었다 · 브레이크는 그대로) → 더하고 시리얼은 있는 쪽 · 둘 다 있고 다르면 다른 부품 → 이 저장소 것만 남긴다(사본의 그 부품 값은 사본 머리 행에 남아 있다).
- 장부: 기록기 차례에서 저장소 트랜잭션이 끝난 뒤 **사본 값을 장부에 더한다**(덮지 않는다) — 그 사이 다른 태스크가 센 양(이적재 · 태스크 완료)을 잃지 않는다. 저장소 커밋은 이름마다 `max` 라 장부가 늦게 따라와도 복구 값이 줄지 않는다. 충전 기록(`charge`)은 사본에 없다 — 옛 PC 의 충전 기록은 옛 PC 에 남는다.

**(f) 반쯤 복구된 상태 없음** — 확인(관문 · 계보) · 새 PC 행 옮기기 · `robot_counter` · `part` · `part_counter` 를 더한 값으로 · `restored` 행 추가 · `command` 행 · 표식(`restored` 행 자체가 표식)을 **저장소 트랜잭션 하나**에서 한다. 중간에 정전이면 아무것도 없고, 커밋 뒤 장부에 더하기 전에 프로세스가 죽어도 다음 기동이 저장소(복구된 값)를 읽는다. 스키마 = 5 → 6(5 = 리뷰 002 R3 의 명령 모양 칸 · 6 = 표 `chain_before_restore` 추가 · 읽기 하한 그대로 = 옛 판은 그 표를 모르고 살아 있는 사슬만 읽는다).

**Pulse 몫 · Forge 몫** — Pulse = conduit 잎(`restore = 5` · `RestoreCounters` · `RESTORED = 4` 행 종류) · 포트(`CountersCommand::Restore` · 기능 이름) · `MaintenanceStore::restore_counters`(기본 `Unsupported` · SQLite 구현 · 스키마 6) · conduit 변환 · 로봇 기록기 경로(S10 의 `Turn::Write`) · 시험. Forge = 관제 중계 · Solution API(사본 머리 · `first_hash` 고르기 = Solution 이 가진 **옛 사슬 머리** · 새 PC 의 `chain_restarted` 행이 아니다) · 감사 · `judge`(`restored` = 보고 규칙 + 자기가 보낸 복구인지 · 복구 뒤 사슬 상태) · 「제어기 교체로 보임 · 복구 대기」 알람과 버튼 · `fleet.proto`. `servers/fleet/src/fleet_core/` 는 건드리지 않는다.

**Forge 에게 묻는 것 — 하나**: (c) 관문을 D5 원문(`began_unreported` = 보고 전에만)이 아니라 「자기 사슬이 자기 시작뿐 + 계보 검사 + 더하기」로 넓히는 것. 권고 = 넓힌다(원문은 새 PC 가 기동 몇 초 만에 첫 보고를 내 창이 닫히고, 재기동으로도 닫혀 복구를 영영 못 하는 덫이다). ADR 문구를 바꾸는 것이라 Master 확인이 필요한지는 Forge 가 정한다.

**Forge 확인 · Master 결정 (#549)** — (a) (b) (d) (e) (f) 그대로. (c) 관문 넓힘 = Master 「응 권고대로 넓혀서 진행해」 → ADR-091 Amendment 2. 포트 = `CountersCommand::Restore { request_id, head: RobotCounters, first_hash: Option<Vec<u8>> }` · 행 kind 문자열 = `restored`(Solution 이 그 이름으로 본다). 관제 · Solution = `fleet.proto` `RestoreRobotCounters` rpc(Forge 몫).

**로봇 쪽 구현 (Pulse #550 · `pulse/task207-s11-restore`)** — 초안과 달라진 것과 정한 것만.
- 저장소 포트 `MaintenanceStore::restore_counters(from: RestoredFrom, counters, command, body)` · 오류 변형 `MaintenanceError::Refused`(저장소가 거절 = 다시 보내도 같다). 거절 검사(`restore_refusal`) · 값 커밋 · 새 PC 행 옮기기 · `restored` 행 · `command` 행 = SQLite 트랜잭션 하나. 옮긴 행의 `restored_seq` 는 외래 키를 두지 않는다(옮기기 → 지우기 → 복구 행 순서라 · 새 PC 행의 seq 가 복구 행 seq 와 겹칠 수 있다).
- 더한 값은 로봇이 만든다(기록기 차례 = 저장소에 쓰는 것이 기록기 하나뿐이라 커밋 → 읽기 → 더하기 사이에 끼어드는 쓰기가 없다) · 저장소는 그 값을 `commit`(이름마다 `max` · 시리얼 없는 부품에 시리얼을 채움)으로 넣는다. 장부에는 같은 규칙으로 사본을 더한다(`add_copy`).
- 사본 확인(로봇) = hash 32 바이트 · `sha256(body)` · 본문이 읽힘 · 본문 seq · 본문 `robot_id` = 자기. 저장소 확인 = 옮긴 행이 있음(복구된 적 있음) · `report` 아닌 행 · 사본 hash 가 자기 사슬에 있음 · `first_hash` = 자기 seq 1 hash.
- 명령 모양(리뷰 002 R3) = `restore <seq> <hash hex>`.
- 시험 = 로봇 카운터 3(더하기 · 기준값 · 부품 짝 · 옮김 · 다음 보고가 복구 행에 이어짐 / 거절 다섯 / 한 번만) · SQLite 1(옮긴 행 · 값 · 두 번째 거절) · 링크(기능 넷 · 명령 받은 사슬의 복구 = REFUSED) · conduit 왕복. **빨간 단계 대신 변이 다섯**(구현을 시험보다 먼저 씀): 저장소 거절 끄기 · 기준값 규칙 빼기 · hash 검사 끄기 · 옮기지 않기 · 로봇 id 검사 끄기 → 모두 시험이 잡음.

**관제 · Solution 쪽 구현 (S11 · Forge #549)** — `fleet.proto` rpc `RestoreRobotCounters`(robot_id · request_id · head = `RobotCountersRow` · first_hash) · 관제 = `CountersCommand::Restore` 로 중계(head 의 kind 문자열 → `CounterRowKind` · 왕복 단위 시험) · Solution API `POST /api/v1/robot-instances/{id}/counters/restore`(**Manager 이상** · 부품 교체와 같은 정비 기록) · 사본 = `robot_counters` 머리 행(옛 사슬 · 새 PC 의 `chain_restarted` 행은 거절 행이라 머리가 아님) + seq 1 의 hash · 답 검증 = 마지막 행 `restored` · 본문 `request_id` · 복구가 되면 `chain_restarted` 로만 생긴 불일치를 `unverified` 로 다시 열고 행을 채움 경로로 받아 정산(그 밖의 불일치는 그대로) · `parts_mismatch` 는 `restored` 행의 시리얼이 갈린 부품을 바뀐 부품으로 보지 않음 · 조회 결과 `restorable`(사슬 불일치 사유 = `chain_restarted` 이고 거절된 seq 1 행이 있음) · 사본 없음 409 `robot_counters_no_copy`. 시험 = `a_replaced_controller_is_restored_from_the_newest_row_held`(restorable · Operator 403 · 사본 = 머리 3 · 첫 행 hash · 복구 뒤 verified · restorable false · 사본 없는 로봇 409) · authz 목록 · 관제 `a_row_kind_reads_back_as_the_fleet_spells_it`.

## 11. S12 실기 드릴 계획서 (Pulse #550 · Forge 확인 전 · 코드 · 실행 없음)

근거 = §7 S12 행(재부팅 · 재설치 · 관제 승격 · 현장 이동 모사) + Forge #549 배정(S10 · S11 장면 더함) · ADR-091 D1 · D4 · D5 · Am.2. 조사로 확인한 사실:
- ① **robot-sim 은 누적 카운터를 갖지 않는다**(`CounterBook` · 기록기는 `servers/robot` 에만) → 카운터 장면은 모두 **실제 `robot-serve`** 로 한다. 선례 = `deploy/drills/handover_drill.py` `run_robot_of_its_own`(평문 스택 브로커 1883 · `ROBOT_ID` · `ROBOT_DATA_DIR` = 드릴 폴더 · 모델 `deploy/robot-sim/handover-reboot.toml` · CONDUIT-01 을 자기 robot-serve 로).
- ② 로봇 저장소 = `ROBOT_DATA_DIR/robot.sqlite`(스키마 6). 보고 = **10 분마다 · 링크가 붙을 때 · 멈출 때**, 커밋 = 1 분마다 · 멈출 때. 주기를 바꾸는 설정은 없다 → 드릴은 새 설정을 만들지 않고 **로봇을 멈추고 다시 띄워** 보고를 끌어낸다(멈춤 = 커밋 + 보고, 기동 = 접속 보고).
- ③ Solution 복구 API(`restore`)는 `restorable` 을 확인하지 않고 가진 옛 머리 · 첫 행 hash 를 보낸다 — 받을지는 로봇이 정한다(D10).
- ④ Solution 읽기 = `GET /robot-instances/{id}/counters`(`chain` · `mismatch_reason` · `restorable` · 값) · 쓰기 = `POST …/counters/part-replacements`(Manager 이상) · `…/baseline`(Developer) · `…/restore`(Manager 이상) — 셋 다 `request_id` 를 선택 칸으로 받는다(같은 id = 같은 쓰기 · 다른 쓰기에 쓴 id = 거절) · 감사 = 쓰기마다 한 줄(`robot_counters.*`).
- ⑤ 이중화 승격의 실물 드릴은 TASK-193 R11b(`r11b_failover.py` · 복제 쌍 · 증인 = Solution)가 이미 있다. 카운터의 승격 복구 원천은 「로봇이 접속 때 머리를 다시 발행」(D4)이라 관제 사본이 비어도 로봇이 다시 채운다.

**도구(Pulse 가 만든다 · 드릴 전에 · 실행 없이 리뷰 가능)**
- `deploy/drills/counters_drill.py` — 장면을 `--run N` 으로 고르는 드릴(handover 드릴과 같은 꼴 · 평문 스택 · 스택은 띄우지도 내리지도 않는다 = 메인 몫). 로봇 = CONDUIT-01 자기 robot-serve(데이터 폴더 `storages/counters-drill/data*`) · CONDUIT-02 = robot-sim 그대로.
- `deploy/drills/counters_store.py` — `robot.sqlite` 를 **읽기만** 하는 검사기: 사슬을 seq 순으로 다시 hash 해 `prev_hash` 가 잇는지 · 본문 값 · `part` · `command` · `chain_before_restore` · `baseline_value` 를 표로. RT PC(파이썬 3 · 표준 `sqlite3`)에서도 같은 파일로 돈다.
- 판정은 드릴 안의 함수(`judge_*`)로 두고 단위 시험을 붙인다(`deploy/drills/tests/` · 다른 드릴과 같은 관행) — 스택 없이 판정 규칙만 시험.

**공통 합격 = 셋이 모두 맞을 때** — (가) Solution `counters` 의 `chain = verified`(장면이 기대하는 다른 값이면 그 값) · 값이 기대대로 · (나) 로봇 저장소 검사기의 사슬이 끊김 없이 이어짐 · 값이 Solution 과 같음 · (다) 쓰기 장면은 감사 한 줄(누가 · 무엇 · `request_id`). 그리고 **무언정지 없음** — 거절 · 실패는 모두 답과 이유가 있다(대기로 끝나는 장면 0).

**남기는 것** — `storages/counters-drill/<장면>/`(무시 경로): 로봇 로그 · 장면 끝 `robot.sqlite` 사본 · 검사기 출력 · Solution `counters` JSON(전 · 후) · 감사 행 · 판정 출력 · 드릴 보고서(`report.md` = 장면별 합격 · 수치 · 시각). 결론은 세션 로그와 이 Task 문서에.

**장면**

| # | 장면 | 어디서 | 어떻게 | 합격 |
|---|---|---|---|---|
| D1 | 서버 재기동 | 메인 PC 스택 · CONDUIT-01 robot-serve | 1 분 넘게 돌린 뒤 프로세스를 죽이고(커밋 없이) 같은 데이터 폴더로 다시 띄움 · 한 번은 정상 멈춤으로도 | `server_starts` +1 · `os_boots` 그대로 · 값 줄지 않음 · 잃은 양 ≤ 마지막 커밋 뒤(죽임) / 0(정상 멈춤) · 사슬 이어짐 · Solution `verified` |
| D2 | OS 재부팅 | **RT PC** robot-serve 단독(관제 없음 · 데이터 `/data/counters-drill`) | 기동 → 2 분 → 정상 멈춤 → **재부팅(사람)** → 다시 기동 → 2 분 → 멈춤 | `os_boots` +1 · `pc_on_s` 가 끊기지 않음(새 부팅의 기준 = 직전 값) · `pc_boot` 기록 = 새 부팅 · 사슬 이어짐(검사기). 관제 없이 저장소만 본다 — 메인 PC 는 재부팅하지 않는다 |
| D3 | 재설치 · 섞인 버전 | 메인 PC · CONDUIT-01 | 같은 데이터 폴더로 ① S10 전 빌드(스키마 3 · 교체 · 기준점 · 복구 기능 없음)로 기동 ② 그 상태에서 Solution 이 교체 요청 ③ 새 빌드로 다시 기동 | ① 옛 빌드가 스키마 6 저장소를 읽고 이어 셈(읽기 하한 1) · 알리는 기능 = `chain_after` 뿐 ② Solution 답 = 지원하지 않음(로봇에 보내지 않음) · 감사는 요청만 ③ 사슬 이어짐 · 기능 넷 · `verified` |
| D4 | 관제 승격 모사 | 메인 PC 스택 | 관제를 원장을 비우고 다시 띄움(`run-local-stack.ps1 -RestartFleet` · 원장 비움 = 메인이 정함) — 새 관제가 사본 없이 받는 경우 | 로봇이 접속 때 머리를 다시 발행 → 관제 사본 복구 · Solution pull 이어짐(빈 구간이면 로봇에서 채움) · `verified`. **실물 승격**(R11b 복제 쌍)에 카운터 판정 한 줄을 붙일지는 Forge 판단 |
| D5 | 현장 이동 | 메인 PC 스택 | Solution 에서 그 로봇의 카운터 사본만 지움(`robot_counters` · `robot_counter_rows` · 개발 DB) + 관제 원장 비움 → 로봇 재기동 | Solution 이 첫 행(seq N)을 받고 1 … N−1 을 로봇에 요청해 채움 → 행 수 = 로봇 사슬 길이 · `verified`. 사본 없는 Solution 에 처음 붙는 로봇 = 이 경로 |
| D6 | 부품 교체 | 메인 PC · CONDUIT-01 | Manager 로 `part-replacements`(브레이크 · 새 시리얼 · `request_id` 지정) → 브레이크를 몇 번 걸게 주행 → 재기동 | 답 = 행(보고 + 교체 또는 교체 하나) · 로봇 `part` 표 = 옛 은퇴 · 새 시리얼 · 다음 보고 = 새 시리얼 0 부터 · Solution `verified` · 감사 한 줄 |
| D7 | 출고 기준점 | 메인 PC · CONDUIT-01 | Developer 로 `baseline` | `baseline` 행 · `baseline_value` 행 수 = 로봇 항목 + 부품 항목 · 값 = 직전 커밋 · `verified` · Manager 가 하면 403 |
| D8 | 같은 id 재시도 | 메인 PC · CONDUIT-01 | D6 의 `request_id` 로 같은 교체를 다시 · 같은 id 로 다른 부품 · 같은 id 로 기준점 | 같은 것 = 같은 행 · 새 행 없음 · 감사 늘지 않음 · 다른 것 = 거절(Solution 이 로봇에 보내기 전 · 「다른 쓰기에 쓴 id」). 로봇 쪽 거절(R3)과 중복 전달(R4)은 단위 시험이 맡는다 — 스택에서 QoS 중복을 만들 방법이 없다 |
| D9 | 제어기 교체 | 메인 PC · CONDUIT-01 | 같은 `ROBOT_ID` 로 **빈 데이터 폴더**에서 기동 → 첫 보고 → 2 분 주행 → Manager 로 `restore` → 재기동 → 다시 `restore` | 첫 보고 뒤 Solution `chain = mismatch(chain_restarted)` · `restorable = true` → 복구 답 = `restored` 행(seq = 옛 머리 + 1 · prev = 옛 머리 hash) · Solution `verified` · `restorable = false` · 값 = 옛 머리 + 새 PC 셈(`pc_on_boot_base_s` 는 새 기준 + 옛 `pc_on_s`) · 로봇 `chain_before_restore` = 새 PC 보고 행 · 재기동 뒤 보고가 복구 행에 이어짐 · 두 번째 복구 = 거절 · 감사 한 줄씩 |
| D10 | 디스크 복제 거절 | 메인 PC · CONDUIT-01 | D9 전 데이터 폴더를 복사해 둠(시각 t) → 원본으로 더 돌림(보고 몇 행) → 멈춤 → **복사본으로** 같은 `ROBOT_ID` 기동 | 복사본의 보고 = 같은 seq 다른 hash → Solution `mismatch`(갈래) · `restorable = false` → 그래도 콘솔에서 복구를 걸면 Solution 은 가진 머리와 첫 행 hash 를 보낸다(복구 API 는 `restorable` 을 보지 않는다 = 확인함) → **로봇이 거절**(자기 seq 1 hash = `first_hash` = 같은 계보) · 아무것도 쓰지 않음 · 거절 이유가 콘솔까지 옴. 이 장면이 계보 검사의 실물 확인이다 |

**순서 · 시간(가늠)** — D1 → D6 → D7 → D8 → D3 → D4 → D5 → D10 → D9(D9 가 데이터 폴더를 바꾸므로 끝에서 둘째 · D10 은 D9 전 폴더 사본이 필요해 D9 앞) · 장면마다 커밋 · 보고를 끌어내는 재기동 1 – 3 번 · 메인 PC 장면 모두 약 60 – 90 분(스택 기동 제외). D2 = RT PC 따로 · 약 20 분 + 재부팅.

**나눔**
- Pulse = 두 도구 · 판정 단위 시험 · RT PC 준비(D2 = `/data/build/target` 로 robot-serve 빌드 · 드릴 데이터 폴더 · 검사기) · D2 실행 · 메인 PC 장면의 드릴 실행(메인이 스택을 띄운 창 안에서).
- 메인(Forge) = 스택 기동 · 내림 · 시드(`dev-robot-cells`) · 원장 비움(D4 · D5) · Solution 개발 DB 의 사본 지우기(D5 · psql) · Manager · Developer 토큰.
- **사람이 하는 물리 절차(→ Forge → Master)** — **D2 의 RT PC 재부팅 한 번**(root · `sudo reboot`). 그 밖에는 없다(제어기 교체 · 디스크 복제는 데이터 폴더로 모사).

**Forge 에게 묻는 것 — 하나**: D4 를 모사(관제 재시작 + 원장 비움)로 끝낼지, R11b 실물 승격 드릴에 카운터 판정을 붙일지. 권고 = 모사로 끝낸다 — 카운터의 승격 복구는 관제 원장 복제가 아니라 로봇의 재발행에 기대므로(D4), 「사본이 빈 새 관제」가 승격의 나쁜 쪽 경우를 이미 덮는다.

**Forge 확인 (#549)** — 계획 그대로 · D4 = 모사로 끝낸다(R11b 에 붙이지 않음) · 드릴 실행 = 리뷰 REQ-184 지적을 고친 뒤 메인이 스택 창을 열 때 · D2 재부팅 부탁 = 그 시점에 Forge → Master.

**도구 (Pulse #550 · `pulse/task207-s12-drill-tools`)** — `deploy/drills/counters_drill.py`(`--run restart|versions|promotion|move|replace|baseline|retry|restore|clone|all|reboot`) · `deploy/drills/counters_store.py`(읽기 전용 · 표준 라이브러리만 · protobuf 본문을 자체 파서로) · 모델 `deploy/robot-sim/counters-drill.toml`(boot-brake-tested 에 시작 자리 = 기동마다 브레이크 해제 시험이 부품 `brake` 걸림을 하나 셈 → D6 이 주행 주문 없이 새 부품 셈을 만든다) · 판정 시험 `deploy/drills/tests/test_counters_drill.py` 14.
- **순서를 바꿈 = D10 을 맨 끝으로**: 계획대로 D10(복제) 을 D9 앞에 두면 Solution 사슬이 갈래 `mismatch` 가 되고, 사슬 상태는 사람이 손쓸 때까지 나빠지기만 해 D9 의 `restorable` 이 켜지지 않는다. 그래서 D1 끝에 데이터 폴더를 떠 두고(사슬 = 보고만) D10 이 그 사본으로 기동 → Solution 이 보내는 `first_hash`(옛 사슬 1 행) = 복제본 1 행 → 로봇이 계보로 거절. D9 뒤에는 새 제어기 폴더가 로봇의 폴더가 된다.
- 계정 = 기본 둘(`admin` = Manager 이상 · `developer`)만 · D7 의 「Manager 403」은 `admin` 의 기준점 요청 = 403 으로 본다(사용자를 만들지 않음).
- 확인한 것(실행) = 이 PC 에서 robot-serve 를 드릴 모델 · 빈 폴더 · 관제 없이 75 초 → `CTRL_BREAK` 로 정상 멈춤 → 행 2(첫 커밋 보고 + 멈춤 보고) · 부품 `brake` 걸림 1 · 검사기 문제 0 · 스키마 6. 스택 장면(D1 · D3 – D10)은 **미확인**(실행 = 메인 창).
- **로봇 id = Solution 인스턴스 id (Pulse #554 · D1 첫 실행 404 뒤)** — 개발 스택은 두 로봇을 개발 우회 `CONDUIT_MQTT_ROBOTS`(1111 · 2222)로 잇고, seed 의 인스턴스 id 는 API 가 만든 임의 값이라 관제 원장의 카운터(1111)와 Solution 이 묻는 id(CONDUIT-01 인스턴스)가 어긋났다. 현장은 InitFleet 의 `RobotConfig.robot_id`(= 인스턴스 id)로 채널을 열어 맞는다(ADR-091 전제 · 개발 스택만의 문제). 고침 = `run-local-stack.ps1 -FirstRobotId <uuid>`(`-FirstRobotOutside` · `-RestartFleet` 와만 · 첫 로봇 id 를 바꿈) · 드릴은 시작 때 Solution 에서 시리얼 `CONDUIT-01` 의 인스턴스 id 를 읽어 로봇 · API · 원장에 쓰고 관제 재시작(D4)에도 같은 id 를 넘긴다 · 판정 시험 16. 스택 명령 = `-Conduit -Plaintext -NoPatrol -FirstRobotOutside -FirstRobotId <CONDUIT-01 인스턴스 id>`.

**실행 결과 (Forge #553 · 2026-12-10)** — D2 = RT PC(Pulse #554 · Master 재부팅 21:06) **합격**: `os_boots` 1 → 2 · `server_starts` 1 → 2 · `pc_on_s` 10,728.95 → 10,936.83(새 부팅 기준 = 직전 `pc_on_s`) · 사슬 2 → 4 행 끊김 없음 · 관찰(결함 아님) = 서버 멈춤부터 전원 끔까지는 `pc_on_s` 에 안 들어감. 메인 PC(develop `2ddddfa5` · 평문 스택 · `-FirstRobotId` · 깨끗한 상태 21:45 – 21:57) = **D1 · D3 · D4 · D5 · D6 · D7 · D8 합격** · D9 = 3 실패 · D10 = 1 실패.
- D9 실패 셋 = 시간 항목(`automatic_s` · `pc_on_s` · `server_run_s`)이 사본 + 새 제어기 값보다 약 20.2 초 큼 → 판정의 기대값 문제로 봄(새 제어기 값을 복구 전 대기 앞에서 읽음 · 로봇은 복구 때 커밋된 값을 더한다) · Pulse 확인 · 판정 고침 중. 나머지 기대(복구 행 · 두 번째 복구 거절 · 감사 · 옮긴 행 · 다음 보고가 이어짐)는 통과.
- D10 실패 하나 = Solution 이 복제본의 사슬을 `chain_restarted` · `restorable = true` 로 읽음(D9 의 거절된 1 행이 이력에 남아 재시작 추론이 켜짐). **로봇의 계보 거절은 통과**(복제본에 아무것도 쓰지 않음). 고침 = S19 사슬 신원(복제본은 든 사슬의 신원을 실어 「다른 제어기」가 아니라 갈래가 된다 · ADR-091 Am.3) — D10 기대값은 그대로 두고 S19 뒤에 다시 돌린다.
- 이 결과는 도구 결함 둘을 고친 뒤의 것: ① 로봇 id ≠ 인스턴스 id(위 줄) ② `reported_now` 가 기동 행 커밋 전에 저장소를 읽음(Pulse `a529ba09` · 장면마다 실패 내용 출력). 증거 = 메인 checkout `storages/counters-drill/`(장면별 폴더 · `failed.json`).

## 12. S19 계약 초안 — 사슬 신원 (Pulse #554 · Forge 확인 전 · 코드 없음)

근거 = ADR-091 D4 · D5 · Am.2 · **Am.3(#553 Master 결정)** · §10(S11 복구 그릇) · Forge 배정 (a) – (e). 조사로 확인한 사실:
- ① 본문은 로봇이 만든다 — 저장소는 `insert_row(tx, kind, at_ms, link, body)` 에서 `ChainLink { seq, prev_hash }` 를 넘기고 로봇의 `command_body` 가 `CountersBody` 를 인코딩한다 · 저장소는 그 바이트를 hash 하고 다시 인코딩하지 않는다. 그러니 신원이 hash 안에 들어가려면 **body 를 만들기 전에 링크가 신원을 품어야** 한다.
- ② 복구는 `DELETE FROM chain` 앞에서 살아 있는 사슬을 통째로 `chain_before_restore` 로 옮긴다 → **복구 뒤 `chain` 표에는 복구 행과 그 뒤 행만** 남는다. 「지금 사슬의 신원」을 `chain` 표에서 찾으면 옮겨 둔 행과 섞이지 않는다.
- ③ 지금 로봇의 복구 관문(`restore_refusal`) = 복구한 적 있음 · 보고 아닌 행 있음 · 사본 머리가 자기 사슬에 있음 · `first_hash` 없음(리뷰 003 R2) · `first_hash` = 자기 1 행. 계보는 `first_hash` 하나로만 가린다.
- ④ 관제는 본문을 바이트로 넘긴다(원장 · `RobotCountersRow.body`) → 관제 코드 변경 없음. Solution 은 `fleet.proto` 의 거울 `CountersBody`(칸 1 – 7 · 「wire-identical」)로 읽는다 → 그 거울에도 칸 8.
- ⑤ 저장소 크레이트는 `uuid` · 난수에 의존하지 않는다(의존 = `rusqlite` · `sha2` · `tokio` · `tracing`).

**(a) 칸 — `CountersBody.chain_id = 8`**

```proto
message CountersBody {
  …
  string request_id = 7;
  // The chain this row belongs to: a random UUID, lowercase and hyphenated, the
  // store picks when the chain starts; a restored row and the rows after it carry
  // the copy's. Empty from a build that does not know it: the chain is then told
  // by number and hash alone. See ADR-091.
  string chain_id = 8;
}
```

- **형 = UUID 문자열**(소문자 · 하이픈 · 36 자). 16 바이트 `bytes` 보다 20 바이트 길지만 같은 본문의 `robot_id = 3` · `request_id = 7` 과 같은 모양이고, 감사 · 콘솔 · 드릴 검사기(`counters_store.py`)가 그대로 읽는다. 잎 크기 여유 = 실측 최대 state 502 B · counters 365 B · 상한 1 MiB(R1 · #550) → 문제없음.
- **새 잎 · 새 메시지 없음** — 본문은 이미 `counters` 잎(`RobotCounters.head.body`) · `CountersReply.rows[].body` · `RestoreCounters.head.body` 로 다닌다. `CONTRACT_VERSION` · 기능 이름도 그대로(빈 칸 = 옛 판 · (e)).
- `fleet.proto` 거울 `CountersBody` 에 같은 칸 8 + 두 계약 바이트 대조 시험에 칸 8 을 채운 본문 = Forge 몫.

**(b) 저장소가 신원을 정하는 때**

- **지금 사슬의 신원 = `chain` 표에서 신원이 있는 가장 새 행의 신원.** 없으면(빈 저장소 · 칸 전 행뿐) 다음 행을 쓸 때 무작위 UUID 를 하나 정한다 — 그 행을 쓰는 같은 트랜잭션 안에서(행과 신원이 따로 디스크에 있을 수 없다).
- 저장 = `chain` · `chain_before_restore` 에 `chain_id TEXT` 열(NULL = 칸 전 행 · 옛 판이 쓴 행). 본문에도 있지만 저장소는 본문을 읽지 않으므로(①) 열로 둔다.
- 포트: `ChainLink` 가 `chain_id` 를 품는다 → `command_body` 가 그대로 본문에 싣는다. 난수 = 저장소 크레이트에 `uuid`(v4 · workspace 의존) 추가.
- **기존 저장소(행이 있고 신원 없음)** = 열 추가만 하고, 신원은 **업그레이드 뒤 첫 행**(대개 기동 직후 링크 보고)을 쓸 때 정한다 — 열 때 쓰는 것과 결과가 같고, 행 없이 신원만 남는 상태를 만들지 않는다.
  - **이미 hash 된 옛 행은 그대로 둔다** — 다시 인코딩하면 hash 가 바뀌어 Solution 이 든 사슬 · 관제 사본이 모두 어긋난다(D4). 그래서 한 사슬 안에 「빈 행들 → 신원 X 행들」이 있다. 로봇이 보장하는 것 = 첫 X 행은 마지막 빈 행에 번호 · `prev_hash` 로 이어진다(같은 사슬의 다음 행) — Solution 은 든 머리에 이어지는 첫 신원 행에서 그 사슬의 신원을 배운다(Forge 판정).
  - 옛 판으로 되돌렸다가 다시 올라온 경우(D3) = X 행 → 빈 행(옛 판) → 새 판은 「신원 있는 가장 새 행」= X 로 잇는다 → X · 빈 · X 가 번호 · hash 로 이어진 한 사슬.

**(c) 복구**

- 복구 행과 그 뒤 행 = **사본 사슬의 신원**. 복구 트랜잭션이 복구 행을 그 신원으로 쓰고, 뒤 행은 (b) 규칙(신원 있는 가장 새 행 = 복구 행)으로 저절로 잇는다.
- 신원의 출처 = **`RestoreCounters.chain_id = 3`(새 선택 칸) → 없으면 사본 본문의 `chain_id`**. 사본 머리가 빈 행일 수 있어서다 — 든 사슬이 X 를 배운 뒤 옛 판으로 되돌린 동안의 행(X · 빈 · 빈)이 머리이면 본문만으로는 X 를 모르고, 복구 행이 다른 신원을 달면 Solution 이 머리를 옮기지 않는다. Solution 은 든 사슬의 신원을 알면 늘 이 칸에 싣는다(Forge 몫).

```proto
message RestoreCounters {
  CounterChainRow head = 1;
  optional bytes first_hash = 2;
  // The identity of the chain the copy is a row of, as the Solution knows it:
  // the restored row and the rows after it carry it. Empty when the Solution
  // knows none; the robot then takes the copy body's. See ADR-091.
  string chain_id = 3;
}
```

- 칸과 사본 본문이 둘 다 신원을 싣는데 서로 다르면 = **거절**(`REFUSED` · 「사본이 그 사슬의 행이 아님」) — 둘 중 하나가 잘못 짝지어졌다.
- **둘 다 없으면**(옛 판 제어기의 사본 · Solution 도 모름) = 복구 행에 **새 무작위 신원** — 새 제어기가 복구 전에 쓰던 자기 신원은 쓰지 않는다. 그 신원의 행은 Solution 이 이미 「다른 제어기의 사슬」로 보았으므로, 같은 신원으로 이으면 복구 행이 머리를 옮기지 못한다(Am.3 「신원이 다른 행 = 머리를 옮기지 않음」의 반대편 함정).
- 따로 옮겨 둔 행(`chain_before_restore`) = 본문 · 열 모두 자기 신원 그대로(바이트를 건드리지 않는다).
- **스키마 7** = 두 표에 `chain_id` 열 추가(`ALTER TABLE … ADD COLUMN` · 5 의 `command.shape` 와 같은 방식). **읽기 하한(`MIN_READER`) 은 1 그대로** — 옛 판은 열을 모르고 NULL 로 쓸 뿐 잘못 읽지 않는다. 옛 판이 이 저장소에 쓴 행 = 빈 신원(= (e)).
  - 옛 판(S11 판)이 스키마 7 저장소에서 복구까지 하면 `chain` 표에 신원 없는 복구 행만 남는다 → 새 판은 (b) 로 새 신원을 정한다 · 옮겨 둔 행의 신원은 따로 있으므로 섞이지 않는다(②).

**(d) 로봇의 복구 관문에 신원을 더한다 — 권고 = 더한다(`first_hash` 옆에)**

- 아래 「사본 신원」 = (c) 의 출처(명령 칸 → 사본 본문).
- **사본 신원이 자기 `chain` 표의 어느 행 신원과 같으면 거절** — 「사본은 이 저장소 자기 사슬의 것(같은 계보)」. 디스크 복제(D10)는 원본과 같은 신원을 잇으므로 여기서 걸린다. Solution 이 1 행을 못 가져 `first_hash` 가 없어도 가려진다(리뷰 003 R2 의 거절이 「알 수 없음」에서 「같은 계보」로 정확해진다).
- **자기 1 행이 신원을 싣고 사본 신원과 다르면 = 다른 계보로 판정, `first_hash` 없이도 받는다.** 1 행이 신원을 실었다 = 이 저장소는 신원을 아는 판에서 빈 채로 시작했다 = 그 신원은 이 저장소가 처음 뽑은 것이다. 같은 계보라면 1 행이 같으니 사본 쪽도 그 신원을 이었을 것이다.
- **그 밖(자기 1 행에 신원이 없음 · 사본에 신원이 없음)** = 지금 규칙 그대로(`first_hash` 필수 · 같으면 거절). 칸 전에 시작한 사슬은 복제본 둘이 업그레이드 뒤 서로 다른 신원을 뽑으므로, **신원이 다르다는 것만으로 다른 계보라 할 수 없다.**
- 나머지 관문(복구한 적 있음 · 보고 아닌 행 · 사본 머리가 자기 사슬에 있음)은 그대로.

**(e) 칸을 비우는 옛 판 — Solution 에게 뜻하는 것**

- 빈 신원 = **모름** → 그 행은 번호 · hash 규칙(지금 규칙)으로 판정한다. 「다른 신원」이 아니다 — 머리를 막지도, 갈래로 세지도 않는다.
- 한 사슬 안에서 빈 행과 신원 행이 섞일 수 있다((b) 업그레이드 · D3 되돌림). 로봇은 그 경계도 번호 · `prev_hash` 로 잇는다.
- Solution 이 든 사슬의 신원이 아직 없을 때(모두 빈 행) 새 제어기가 신원 Y 행을 보내면 신원 판정은 쓸 수 없다(든 쪽이 모름) → 지금의 `chain_restarted` 규칙. 신원 판정은 든 사슬이 신원을 배운 뒤부터 성립한다.
- 옛 판 로봇에 복구를 보내면 복구 행도 빈 신원 → Solution 의 「재시작 끝 = 든 신원의 복구 행」은 번호 · hash(사본 seq + 1 · prev = 사본 hash)로 대신 판정해야 한다.

**조각 (로봇 쪽 · Forge 확인 뒤)** — proto 칸 8 · `RestoreCounters.chain_id = 3` · 포트 `ChainLink.chain_id` · SQLite 스키마 7(열 둘 · 신원 정하기 · 복구 행 신원) · 로봇 `command_body` · `RestoreCopy::read`(사본 신원) · 관문 (d) · 드릴 검사기 `counters_store.py` 가 칸 8 을 읽고 「한 사슬에 두 신원(빈 것 빼고)」을 문제로 보인다. 빨간 시험 먼저: 새 저장소 첫 행에 신원 · 이어지는 행 같은 신원 · 칸 전 저장소의 첫 새 행이 빈 행에 이어짐 · 복구 행 = 명령 칸 신원(사본 본문이 빈 행이어도) · 명령 칸 없으면 사본 본문 신원 · 둘이 다르면 거절 · 둘 다 없음 = 새 신원(자기 것 아님) · 같은 신원 사본 거절(`first_hash` 없이) · 다른 신원 + 신원 있는 1 행 = `first_hash` 없이 받음 · 신원 없는 1 행 = 지금 규칙.

**Forge 에게 묻는 것 — 하나**: (d) 의 「자기 1 행이 신원을 싣고 사본 신원과 다르면 `first_hash` 없이 받는다」를 넣을지. 권고 = 넣는다 — Solution 이 옛 사슬의 1 행을 못 가진 로봇(리뷰 003 R2 = 지금은 거절)도 칸 뒤에 시작한 사슬이면 복구할 수 있다. 넣지 않으면 관문은 「같은 신원 = 거절」만 더하고 `first_hash` 필수는 그대로다.

**Forge 확인 (#553)** — (a) – (e) 그대로. (d) 질문 = **예**: 자기 1 행이 신원을 싣고 사본 신원이 다르면 `first_hash` 없이 받는다(그 저장소는 이 칸 뒤에 스스로 시작한 사슬이라 다른 신원 = 다른 계보 · 칸 앞에서 시작한 사슬 = 지금의 `first_hash` 규칙). Solution 쪽(Forge) = `fleet.proto` 칸 8 + `RestoreCounters.chain_id = 3` · 바이트 호환 시험 둘 · 든 사슬의 신원(가장 최근에 신원을 실은 행) · 신원이 다른 행 = 머리 · 사본 · 갈래 밖 · 재시작 끝 = 든 신원 + 감사 사본에 이어짐(빈 신원 = seq · prev 로 대체) · 낡은 사본 = 성공이라 하지 않음 · 리뷰 003 고침의 번호 추론 조건 걷어 냄 · `restorable` = 다른 신원의 행이 있고 든 사슬의 1 행이 있거나 1 행이 신원을 실음.

**로봇 쪽 구현 (Pulse #554 · `60079d9a`)** — 초안 그대로 · 다른 점 하나 = 저장 열은 `TEXT` 가 아니라 `BLOB`(16 바이트 · 본문에는 UUID 문자열). 관제는 아직 신원을 보내지 않는다(`fleet.proto` 에 칸이 없어 빈 값 · TODO 둘 = Forge 몫). 확인 = Windows fmt · clippy 6 크레이트 · 시험 실패 0(저장소 35 · 로봇 counters 25 · 드릴 검사기) · 변이 넷 모두 잡힘 · RT PC 게이트 22:11 – 22:17 fmt · clippy 셋 · 시험 2,450 / 0.

**Windows D2 (Pulse #554 · 예비 노트북 · Master 재부팅)** — 통과. 재부팅 전 os_boots 1 · server_starts 1 · pc_on_s 14815.2 → 재부팅 뒤 os_boots 2 · server_starts 2 · pc_on_boot_base_s 14815.2 (= 재부팅 전 pc_on_s) · pc_on_s 15106.3 · 사슬 4 행 · 문제 0. Windows 의 부팅 판정(HKCU 휘발성 키 · 사용자 실행)이 실제 재부팅을 처음 거쳤다. 서비스 실행(HKLM)과 「종료 → 켜기」(빠른 시작)는 미확인.

**Solution 쪽 구현 (Forge #555)** — 계약 = 위 「Forge 확인 (#553)」 그대로. 관제 = `fleet.proto` `CountersBody.chain_id = 8` · `RestoreRobotCountersRequest.chain_id = 6`(Solution → 관제 · 관제는 로봇 `RestoreCounters.chain_id = 3` 으로 넘김 · TODO 둘 걷음) · 시험 둘 = 칸 8 바이트 대조 · Restore 중계가 사본 · 첫 행 hash · 신원을 로봇 명령에 싣는다. Solution = 마이그레이션 0011(`robot_counter_rows.chain_id` · `robot_counters.chain_id` = 든 사슬의 신원 · 신원 실은 행이 든 사슬에 들어올 때 배움).
- **판정 하나(`placed`)를 수집 · 채움 · 쓰기 답이 함께 쓴다**: 신원이 다른 행 = 번호와 상관없이 `chain_restarted`(머리 · 사본 · 갈래 밖) · 감사에 남긴 사본(seq · hash)을 잇는 복구 행이 든 행과 번호가 겹치면 = **`copy_stale`**(쓰기 답 = 409 `robot_counters_copy_stale` · 재시도도 같은 답 · 사슬 사유가 `chain_restarted` 를 대신해 `restorable` 이 꺼짐) · **신원이 같은 행이 든 행과 번호가 겹치면 = 새 사유 `forked`**(아래 정한 것 ①) · 재시작 끝 = 감사의 사본을 잇는 복구 행이 든 사슬에 들어올 때(쓰기 답 · 수집 · 채움 같은 판정 = 리뷰 004 R6).
- **재시작을 기다리며 복구를 이미 물은 사슬도 채움을 예약한다**(`robots_to_fill`) — 복구 답을 잃고 수집이 복구 행을 건너뛰어도 채움이 그 행을 가져와 재시작을 끝낸다(리뷰 004 R2 뒤쪽).
- `restorable` = 재시작 상태이고 (든 신원이 있고 다른 신원의 행이 있으며 든 사슬의 1 행이 있거나 새 제어기의 1 행이 신원을 실음) 또는 (옛 규칙: 새 1 행 거절 + 든 1 행). 복구 입구는 첫 행이 없어도 새 제어기의 1 행이 다른 신원을 실었고 든 신원이 있으면 보낸다(로봇 관문 (d) 와 짝) · 사본에 든 신원을 싣는다.
- **정한 것 ① `forked`**: 신원이 같은 갈래(D10 디스크 복제)를 지금처럼 `chain_restarted` 로 두면, 앞선 복구(D9)에서 거절된 다른 신원 행이 이력에 남아 `restorable` 이 다시 켜진다(D10 실패와 같은 모양). 갈래는 새 제어기가 아니므로 사유를 갈랐다. 콘솔 문구 = Lux.
- **정한 것 ② 리뷰 003 의 번호 추론 조건은 「신원을 모를 때」만 남긴다**(「걷어 냄」을 좁힘): 든 사슬이나 그 행이 신원을 모르면(옛 판 로봇 · 칸 전 사슬) 남은 근거는 번호뿐이고, 걷어 내면 옛 판 제어기 교체에서 리뷰 003 R1(새 사슬 행이 사본 머리를 덮음)이 되살아난다. 신원을 아는 행에는 그 조건이 닿지 않는다 → 리뷰 004 R1 · R2 는 신원으로 풀린다.
- **S12 D6 · D7 `decreased` 원인 = Solution 의 JSON 소수 읽기**(Forge #555 · 재현됨): Solution 은 머리 값을 JSONB 로 들고, `serde_json` 기본 파서는 소수를 마지막 자리(1 ULP)까지 정확히 읽지 않는다 — 행 17 의 `server_run_s` `445.20597469999973` 이 `445.2059746999998` 로 되읽혀, 값이 그대로인 교체 행 18 이 「줄었다」로 거절됐다(D7 = 그 불일치가 남은 것). 드릴의 실제 행 18 개를 시험 관제로 재생해 결정적으로 재현 · `judge` 만 돌리면 통과. **공통 결함**: 머리와 값이 똑같은 다음 행(교체 · 기준점 · 값이 그대로인 보고)이면 어디서나 난다 · 21:45 실행이 합격한 것은 그때 값이 우연히 정확히 되읽혔기 때문. 고침 = 작업 공간 `serde_json` 에 `float_roundtrip`(JSON 으로 소수를 왕복하는 모든 자리) · 빨간 시험 `a_row_with_the_values_of_the_head_held_follows_it`(고치기 전 = 같은 증상으로 실패) · 드릴 행 재생 = 행 18 verified. `Cargo.lock` 변화 없음.
- 확인 = Solution 카운터 스위트 28/0(새 7 · 옛 21 그대로) · 관제 칸 8 · 중계 시험 2/0 · **변이 8 모두 잡힘**(신원 규칙 · 갈래 사유 · 낡은 사본 · 사본 대조 · 재시작 채움 예약 · 신원 안 보냄 · 첫 행 필수 · 채움 경로 신원). 변이 하나(사본 대조)를 처음엔 못 잡았다 = 시험의 복구 행 값이 늦은 행보다 작아 `decreased` 로 먼저 거절됨 → 값을 맞추고 「행은 받았으나 재시작은 안 끝남」을 단언. 새 시험은 구현 전에 빨갛게 돌려 보지 않았다(변이로 대신).
- **리뷰 2026-12-11 001 처리 (Forge #555 · REQ-186 회신 · 높음 4 · 중간 3 · 모두 받음)** — 수집과 채움이 같은 아래 번호 경로(`take_older`)와 같은 재시작 규칙(`in_restart`)을 쓴다 · 든 신원은 머리 본문에서도 배운다(0011 이전 행) · 복구 감사에 보낸 신원을 남겨 신원 없이 보낸 사본의 복구 행을 그 복구의 행으로 본다 · 재시작 채움은 감사 사본 번호부터 · 든 복구 행 아래 빈 구간은 묻지 않음 · 새 것이 없으면 그 회차를 끝냄 · 재시작 증거는 마지막 복구 뒤의 거절 행만. 빨간 시험 7(고치기 전 7 실패 확인) · 스위트 35/0 · 변이 7/7. 처리 절 = review_2026-12-11_001.md.
- **리뷰 2026-12-11 002 처리 (Forge #555 · REQ-187 회신 · 높음 3 · 중간 4 · 모두 받음) · 구조 변경 = 교체 기록(Master 「교체 기록을 두는 구조로」)** — `robot_counter_restarts`(마이그레이션 0012 · 로봇마다 열린 기록 하나 · 다른 신원의 제어기가 보이면 앞 기록을 닫고 새로 엶 · 증거 = 새 신원 · 첫 행 · 첫 행 신원 · 신원으로 갈림) · 복구 요청은 감사에 열린 기록 id(`restart`) · `restorable` · 「신원으로 가림」 · 채움 예약 · 채움 시작점(묶인 요청 사본 중 가장 앞) · 재시작 끝은 열린 기록만 읽는다(리뷰 001 처리의 「마지막 복구 뒤 증거」 추론을 대신함). 그 밖 = 든 신원을 한 번 든 행 전체에서 찾음(`identity_read`) · 감사 사본을 잇는 복구 행은 신원과 상관없이 그 복구의 행 · 쓰기의 자기 행이 거절되면 성공이라 하지 않음 · 재시도는 입구 조건을 다시 보지 않음 · 재시작 중 신원 모르는 행은 든 행에 대어 확인된 경우만 잇는 행. 빨간 시험 7 · 스위트 42/0 · 변이 7/7.

## 13. S20 – S24 — 복구 계약 리팩토링 (Forge #555 · Master 「그 방향으로 진행해, 이건 개발 진행 중 리팩토링이겠네. 계획부터 잘 세워보자」)

### 13.1 왜 — 리뷰 22 건의 원인

리뷰 2026-12-11 001 · 002 · 003(7 · 7 · 8 건)이 회차마다 새 도착 순서를 찾았다. 지적마다 「Solution 이 무엇을 알아야 했나」를 적으면 넷으로 모인다. 그중 RC1 · RC2 는 **복구 프로토콜이 싣지 않는 사실**이고, RC3 은 그 사실이 없어 Solution 이 **도착 순서로 짐작한 모델**이다. 조건을 더해도 짐작은 다른 순서에서 깨진다 → 사실을 싣는다.

| 원인 | 빠진 사실 · 모델 | 지적 |
|---|---|---|
| **RC1** | 복구 명령에 「어느 제어기에 보내는 복구인가」가 없다 → 아직 복구 안 한 제어기라면 어느 것이든 적용하고, Solution 이 「그 복구가 지금 제어기 몫이었나」를 뒤에서 짐작 | 001 R5 · 002 R5 · 002 R6 · **003 R1**(옛 요청 재시도를 새 제어기가 실제로 적용) · 003 R4 |
| **RC2** | 「복구된 사슬이 어느 신원으로 이어지나」를 Solution 이 정하지 않는다 → 모르면 로봇이 임의로 만들고 Solution 이 낯선 신원을 짐작 | 001 R4 · 002 R2 · 003 R3 |
| **RC3** | 교체를 「로봇마다 하나」로 보고, 어느 제어기가 지금 것인지 · 증거가 어느 교체 몫인지를 도착 순서 · DB id 로 가른다 | 001 R7 · 002 R3 · 003 R2 · 003 R6 · 003 R7 |
| **RC4** | 신원 이전 데이터의 이행(0011 이전 행 · 0012 이전 감사) | 001 R3 · 002 R1 · 003 R5 |
| 독립 결함 | 한 자리의 구현 실수 | 001 R1 · R2 · R6 · 002 R4 · R7(모두 고침) · 003 R8(콘솔 답 코드 · 남음) |

과정의 원인 = 1 회차부터 조건을 더했고 2 회차의 「교체 기록」도 「로봇마다 열린 기록 하나 · 다른 제어기가 보이면 닫음」이라는 같은 짐작이었다. 늦어도 2 회차에서 빠진 사실을 찾았어야 했다(메모리 `generalize-not-patch` 「Reviews that keep finding new orderings」).

### 13.2 설계 — ADR-091 Am.4 초안 (Master 결정 #555 「그 방향으로 진행해」)

- **D1 복구는 대상 제어기를 이름한다** — `RestoreCounters.for_chain_id = 4`(conduit) · `RestoreRobotCountersRequest.for_chain_id = 7`(fleet) = 이 복구가 향하는 새 제어기의 **자기 사슬 신원**. 로봇의 순서 = ① 같은 요청 id 의 반복은 **이 저장소의 명령 행**으로 판정해 한 일로 답한다(명령 행은 그 명령을 수행한 저장소에만 있다 → 반복 답은 정의상 이 제어기의 몫 · 복구를 마친 제어기의 사슬 신원은 사본의 신원으로 바뀌므로 신원으로 반복을 막으면 정당한 재시도가 거절된다 = Pulse #556 지적) ② 처음 보는 요청은 대상 신원을 자기 사슬(`chain` 표 · 신원 있는 가장 새 행)의 신원과 대조 · 다르거나 자기 사슬에 신원이 없으면 **거절 = 새 결과 `WRONG_CONTROLLER`** ③ 사본 읽기 · 나머지 관문. 다른 제어기(Z)는 그 요청 id 의 명령 행이 없으므로 ②에서 거절된다. 빈 칸 = 옛 Solution → 지금 규칙. 신원을 모르는 옛 판 제어기는 칸을 모른다(한계 · 13.5).
- **D2 이어질 신원은 Solution 이 정한다** — Solution 은 복구마다 `chain_id`(이어질 신원)를 **늘** 싣는다 = 사본 본문의 신원 → 없으면 든 사슬의 신원 → 그것도 없으면 교체 기록이 하나 만들어 든 값(`continue_chain_id` · 같은 기록의 모든 요청 · 재시도에 같은 값). 사본 본문의 신원과 다른 값을 보내면 로봇이 거절하므로(`copy_chain_id`) 본문이 우선이다. 로봇은 이미 그 칸을 복구 행 · 뒤 행에 싣는다(S19). → 감사 사본을 잇는 복구 행의 신원은 **보낸 신원과 같아야 한다** — 다르면 그 복구의 행이 아니다(S19 리뷰 002 R2 의 「신원과 상관없이 받음」을 걷어 냄).
- **D3 교체 기록은 제어기 신원마다 하나** — 새 제어기의 행이 거절될 때 증거는 **그 행의 신원의 기록**에 붙는다(신원 없는 제어기는 익명 기록 하나). 다른 제어기가 보여도 기록을 닫지 않는다. 기록이 끝나는 길 = 그 기록에 묶인 복구의 행을 받음(받음 · 낡은 사본) — 사슬의 대표 사유와 상관없이(003 R7). 끝난 기록의 신원으로 늦게 온 행은 기록을 다시 열지 않는다(그 제어기는 이미 복구됐다 · 003 R2).
- **D4 지금 제어기 = 가장 최근에 증거를 보낸 열린 기록** — 복구 제안(`restorable`) · 「신원으로 가림」 · 복구 입구는 그 기록을 본다. 복구 요청은 감사에 그 기록 id 와 대상 신원(D1)을 남긴다. 채움 예약 · 시작점은 열린 기록들에 묶인 요청의 사본으로. **고르는 것이 틀려도 사실로 바로잡힌다**: 로봇이 `WRONG_CONTROLLER`(D1 · 자유 글이 아니라 결과 값 · conduit `CountersOutcome` · fleet `RobotCountersOutcome` 에 같은 값 · 관제는 그대로 중계)로 거절하면 그 기록의 제어기는 지금 연결된 것이 아니다 → 그 기록을 끝내고 다음 제안은 남은 열린 기록으로(도착 순서 짐작이 틀려도 피해 = 거절 한 번).
- **D5 같은 요청 id 의 재시도** — 감사의 대상 신원 · 이어질 신원 · 사본을 그대로 다시 보낸다(D1 이 다른 제어기의 적용을 막는다 · 003 R1). 감사의 기록이 이미 끝났으면 로봇의 답(반복 = 한 일)을 그대로 읽는다.
- **D6 쓰기는 적용됐는데 행이 사슬에 못 들어감** — 새 답 코드 `robot_counters_row_refused`(409 · 결과를 아는 실패 · 사유를 함께) · 콘솔 = 「적용됨 · 사람 확인」(003 R8 · Lux).
- **D7 이행** — 0011 · 0012 는 아직 푸시 전이다(이 PC 의 개발 · 시험 DB 에만 적용). 고칠 것은 새 마이그레이션 0013 으로(체크섬 · 적용된 DB 를 지우지 않음): 기록에 `continue_chain_id` · 신원별 유일 열린 기록 · 0012 이전 감사(기록 · 대상 없음)는 아무 기록도 끝내지 않음(003 R4 · R5).

### 13.7 설계 리뷰 반영 (리뷰 2026-12-11 004 · REQ-189 · Master 결정 둘 · 13.2 보다 우선)

- **D1′ 대상 = 사슬 신원 + 하드웨어 값** (R1 · Master 「모른다 · 둘 다 대비」) — 로봇은 읽을 수 있으면 PC 하드웨어 고유값(메인보드 · 제품 UUID 등 · 디스크에 있지 않은 값)을 사슬 행 본문 새 칸 `host_id = 9` 에 싣는다(못 읽으면 빈 값 · 가상 머신 등). 복구 명령은 대상의 사슬 신원과 `for_host_id` 를 함께 이름하고, 로봇은 처음 보는 요청에서 둘 중 어느 하나라도(값이 있는 것) 다르면 `WRONG_CONTROLLER`. 교체 기록의 열쇠 = (사슬 신원, 하드웨어 값) → 새 제어기 Y 의 디스크를 복제한 Z 도 첫 행부터 다른 제어기다. 하드웨어 값을 못 읽는 PC 끼리의 복제는 사슬 신원만으로 남는 한계(13.5) — 그 복제는 지금처럼 갈래(`forked`)로 감지된다.
- **D1″ 대상 칸은 필수** (R2) — 출시 전이라 옛 Solution 과의 호환이 필요 없다. 로봇은 대상 칸이 빈 복구를 거절하고(`WRONG_CONTROLLER`), Solution 은 기능 이름(`counters.restore_target`)을 알리지 않는 관제로는 복구를 보내지 않는다(관제가 칸을 빠뜨릴 길을 막음). 신원 없는 옛 판 제어기는 복구 대상이 아니다 — 먼저 소프트웨어를 올린다(`restorable` 은 거짓 · 이유를 붙여 보인다).
- **D2′ 예약한 이어질 신원의 행** (R4) — 열린 기록이 예약한 이어질 신원(`continue_chain_id`)을 실은 행은 복구 행보다 먼저 와도 든 사슬 쪽 행(같은 계보)으로 판정하고, 빈 구간은 채움으로 검증한다. 예약은 머리를 옮기지 않는다(행이 와야 옮긴다).
- **D3′ 겹친 교체의 사본** (R3 · Master 「마지막 사본으로 복구 + 드러내기」) — 앞선 복구의 결과를 모르는 채 다음 제어기를 복구할 때는 Solution 이 아는 마지막 사본으로 보낸다. 복구 창(콘솔)은 「이전 제어기의 복구 결과를 모름 · 그 제어기가 센 값은 빠질 수 있음」을 보인다(답에 `previous_restore_unknown`). 나중에 앞선 복구의 행이 오면 두 복구가 같은 사본에서 갈라진 것을 감지하고(새 사유 `restores_overlapped`), 빠진 양 = 앞선 복구 행 이후 그 제어기가 센 값을 계산해 보인다.
- **D4′ `WRONG_CONTROLLER` 는 「지금 연결 아님」만 증명** (R5) — 그 기록을 끝내지 않고 「연결 아님」 표시만 한다(복구 제안 후보에서 빠짐). 그 제어기의 새 증거가 오면 표시를 푼다. 기록이 끝나는 길은 그 기록의 복구 행(받음 · 낡은 사본)뿐이다.
- **D5′ 옛 감사** (R6) — 대상이 없는 옛 감사(0013 이전)의 같은 요청 id 재시도는 거절한다(새 요청을 받는다 · 답 코드 `robot_counters_request_outdated`). 이미 적용된 결과를 회수하는 채움은 옛 감사의 사본도 시작점 후보로 읽는다(읽기만).
- **시험 보강** (R7) — 순서 무작위 시험의 세계는 Solution 과 독립된 **정답 상태**를 든다: 지금 연결된 제어기 · 제어기마다 실제로 적용한 복구 · 제어기마다 센 값. 성질에 더함 ⑦ 확정된 각 제어기의 누적값 보존(빠질 수 있는 몫은 D3′ 로 드러난 것뿐) ⑧ 같은 저장소의 재시도 = 같은 답 ⑨ 시간이 지난 `WRONG_CONTROLLER` 가 지금 연결을 끝내지 않음. 사건에 더함 = 대상 디스크 복제 · 중계에서 대상 칸 소실 · 거절 직후 재연결. 드릴 D11 에 대상 복제(Y 데이터 폴더를 Z 로 복사 · 하드웨어 값을 바꿔 띄움)를 더한다.
- 조각 영향: **S21(Pulse)** 에 `host_id` 읽기(Linux · Windows · 못 읽음) · 본문 칸 9 · `for_host_id` 대조 · 빈 대상 거절 · 기능 이름. **S22** 에 열쇠 (신원, 하드웨어) · D2′ · D3′ · D4′ · D5′ · 기능 이름 확인. **S23(Lux)** 에 `previous_restore_unknown` 안내 · `restores_overlapped` · `request_outdated` 문구.

### 13.8 설계 리뷰 2 차 반영 (리뷰 2026-12-11 005 · REQ-190 · Forge #558 · 13.7 · 13.2 보다 우선)

**빠진 사실(이번 회차).** 지적 여덟은 다시 「Solution 이 짐작한 것」 셋과 규칙의 빈칸 둘로 모인다 — 조건을 더하지 않고 사실을 싣는다(13.1 과 같은 방식).

| 짐작한 것 | 빠진 사실 | 지적 | 고침 |
|---|---|---|---|
| 지금 연결된 제어기가 누구인가 — 증거의 도착 순서 · 「연결 아님」 표시로 | 관제가 지금 연결에서 받은 로봇의 알림(자기 신원 · 하드웨어 값) | R7 · R2 일부 | E3 |
| 어느 복구에서 나온 행인가 — 사본 (seq, hash) · 예약 신원으로 | 행이 자기 복구 요청을 이름함(요청마다 새 신원 · 복구 행의 요청 id) | R4 · R5 · R6 | E5 · E6 |
| 받는 로봇이 대상을 지키는가 — 관제의 기능 이름으로 | 대상을 모르는 로봇은 그 명령 자체를 모름(새 명령 태그) | R3 | E4 |
| (규칙의 빈칸) 하드웨어 값의 빈 값 비교 · 기록 열쇠 | — | R1 · R2 | E1 · E2 |
| (규칙의 빈칸) 옛 감사의 읽기 | — | R8 | E7 |

- **E1 하드웨어 값은 빈 값까지 「같음」으로만 대조한다** (R1) — 로봇은 처음 보는 복구 요청의 대상 하드웨어 값과 자기 값을 빈 값을 포함해 그대로 비교한다: (있음 A, 있음 B) · (없음, 있음) · (있음, 없음) = `WRONG_CONTROLLER` · (있음 A, 있음 A) = 통과 · (없음, 없음) = 사슬 신원만(한계 13.5). 펌웨어가 주지 않은 값(모두 0 · 모두 F)은 빈 값으로 읽는다. 출처 = Linux DMI `product_uuid`(SMBIOS Type 1 · 커널 파일 권한 0400 → **서비스 계정에서 읽히는지 S21 이 RT PC 에서 실측** · 못 읽으면 기동 단계에서 root 가 읽어 프로세스 환경으로 넘긴다 · 디스크에 적지 않는다) · Windows `Win32_ComputerSystemProduct.UUID`. `/etc/machine-id` 는 쓰지 않는다(미리 채운 디스크를 따라온다). 값이 잠깐 비거나 돌아오면 그 순간의 요청은 거절 한 번이고, 다음 요청은 E3 의 지금 값으로 간다.
- **E2 교체 기록의 열쇠 = 사슬 신원만 · 하드웨어 값은 행의 속성** (R2 · 13.7 D1′ 의 열쇠 (신원, 하드웨어) 를 되돌림) — 같은 신원에서 하드웨어 값이 바뀌는 것은 ⓐ 같은 PC 의 읽기 실패 · 복원 ⓑ 디스크를 다른 PC 로 옮김(사슬이 그대로 이어지므로 복구가 필요 없다)이고 둘 다 같은 기록이 맞다. 같은 신원의 두 제어기가 함께 살아 있으면(복제) 둘 다 다음 번호를 쓰므로 기존 `forked`(같은 신원의 번호 겹침)로 감지된다. 복제본의 잘못된 적용을 막는 것은 로봇 쪽 대조(E1)이고, 기록 열쇠는 그 일을 하지 않는다. 행에 실린 하드웨어 값은 진단 · 콘솔 표시에 쓴다.
- **E3 지금 연결된 제어기 = 지금 연결의 알림** (R7 · 13.2 D4 「가장 최근에 증거를 보낸 열린 기록」 · 13.7 D4′ 「연결 아님」 표시와 풀림을 대체) — 로봇은 연결마다 내는 알림(`RobotAnnounce` · 이미 기능 목록을 싣는다)에 자기 사슬 신원 · 하드웨어 값을 더 싣는다. 관제는 지금 연결의 값을 로봇 상태로 Solution 에 넘긴다. Solution 은 복구 제안(`restorable`) · 복구 요청의 대상을 그 값으로 정한다 — 증거의 도착 순서로 「지금」을 정하지 않는다. 로봇이 연결돼 있지 않으면 지금은 복구할 수 없다(보낼 곳이 없다 · 「복구를 기다림」은 그대로 보이고 이유를 붙인다). 늦게 온 `WRONG_CONTROLLER` 는 **그 요청만** 끝낸다(감사 = 다른 제어기가 거절 · 기록 · 지금 연결 판정은 그대로) · 거절 답은 거절한 제어기의 신원 · 하드웨어 값을 함께 싣는다(진단). 알림을 읽은 뒤 배달 전에 제어기가 바뀌는 경우는 E1 · 13.2 D1 의 로봇 쪽 대조가 막는다.
- **E4 대상 복구는 새 명령 태그** (R3 · 13.7 D1″ 의 「기능 이름을 알리는 관제에만」을 1 차 관문에서 내림) — 대상 칸을 옛 `RestoreCounters`(oneof 태그 5)에 더하지 않고 새 명령 `RestoreCountersTo`(새 태그 · 대상 신원 · 대상 하드웨어 값 · 이어질 신원 · 사본 · `first_hash` · 대상 필수)로 보낸다. 태그 5 는 `reserved`. 옛 판(S19 이하) 로봇은 모르는 명령에 `UNSUPPORTED` 로 답하므로(`CountersCommand` 의 정해진 동작) 대상 검사 없이 사본을 적용할 길이 구조로 없다 — 되돌린 로봇 · 옛 판 예비 제어기 포함. 관제는 지금 연결이 `counters.restore_target` 를 알렸을 때만 중계하고, 아니면 보내지 않고 이유를 답한다(진단 · 콘솔 안내).
- **E5 이어질 신원은 복구 요청마다 새로** (R4 · 13.2 D2 의 세 갈래(사본 신원 → 든 신원 → 예약)와 13.7 D2′ 를 한 규칙으로) — Solution 은 복구 요청을 만들 때 새 UUID 를 하나 정해(같은 요청 id 의 재시도는 같은 값) 이어질 신원으로 보낸다. 사본 본문의 신원을 잇지 않는다(로봇의 `copy_chain_id` 대조는 걷어 낸다 · S21). 복구 행은 그 요청 id 를 본문 `request_id = 7` 에 싣는다(지금은 교체 · 기준점 행만). → 행의 신원이 곧 「어느 복구에서 나온 행인가」다. 그 신원의 행은 복구 행(그 요청 id · 감사 사본의 seq · hash 에 이음)을 받을 때까지 **보류**한다 — 머리 · 조회 · 다음 복구의 사본에 들지 않고, 보류 행 사이의 빈 구간은 채움으로 받는다. 복구 행을 받은 계보만 든 사슬이 된다. 두 복구가 모두 확인되면 머리 = **나중에 만든 요청**의 계보(Solution 자기 요청 순서 · 도착 순서가 아님) · 앞 계보는 곁가지로 보관하고 E6 으로 드러낸다.
- **E6 겹친 복구는 요청을 만들 때 기록하고, 앞 요청의 결과로 판정한다** (R5 · R6 · 13.7 D3′ 를 다듬음) — 앞선 복구 요청 U 의 결과를 모른 채 V 를 만들면 V 의 감사에 「결과를 모르던 앞 요청 = U」를 적는다(`overlaps_request`). 판정은 두 사본이 같은지가 아니라 U 의 결과로 한다: U 의 복구 행을 받으면 `restores_overlapped`(V 의 사본에는 U 의 계보가 없다 — V 를 만들 때 이미 사실) · U 가 거절로 확정되면 표시를 지운다 · 둘 다 아니면 「앞 복구 결과 모름」을 그대로 보인다(첫 경고가 아직 미확인임을 구분). **빠진 양**(항목마다) = U 계보에서 받은 마지막 행의 값 − U 가 쓴 사본의 값(그 제어기가 복구 전에 센 몫 + 복구 뒤 센 몫 · R6 의 예 = 110 − 100 = 10 · 복구 직후 멈추면 107 − 100 = 7). U 계보에 교체 · 기준점 행이 있으면 그 항목은 「확인 불가」 · U 계보의 끝을 받았는지 모르면 「최소 N」.
- **E7 옛 감사는 이행에서 닫는다** (R8 · 13.7 D5′ 의 「회수 채움은 옛 감사 사본도 읽음」을 지움) — 0013 이전 감사(대상 · 이어질 신원 없음)는 출시 전 개발 · 시험 DB 에만 있다(현장 DB 없음 · 0011 · 0012 는 푸시됐지만 배포된 곳이 없다). 0013 이 그 감사를 모두 「옛 계약으로 닫힘」으로 표시한다 — 채움을 깨우지 않고 시작점 후보로도 읽지 않는다. 같은 요청 id 의 재시도 = `robot_counters_request_outdated`(새 요청을 만든다).
- **E8 같은 정책을 교체 · 기준점 명령에도** (일반화 — 같은 증상) — 교체 · 기준점도 「요청 id 마다 한 번」을 그 저장소의 명령 행으로 지킨다 → 답을 잃은 요청의 재시도가 다른 제어기로 가면 그 제어기가 다시 적용한다. 대상(신원 · 하드웨어 값)을 `CountersCommand` 머리 칸에 두어 쓰기 명령 모두에 같은 대조를 건다(E1). 대상을 모르는 옛 판에서 교체 · 기준점 재시도가 겹치는 경우는 피해가 작아(부품 하나의 새 계수) 관제의 기능 확인으로만 막는다(한계 13.5). 읽기(`ChainAfter`)는 행이 자기 신원을 싣으므로 대상이 필요 없다.
- **시험 보강** — 정답 상태에 「지금 연결(알림)」과 「Solution 의 요청 순서」를 둔다. 성질 ⑨ 를 바꿈 = 늦게 온 거절 · 늦게 온 행은 지금 연결의 판정을 바꾸지 않는다. 더함 = ⑩ 보류 행은 머리 · 조회 · 사본에 들지 않는다 ⑪ 겹침 표시가 앞 요청의 실제 적용과 맞고, 빠진 양 = 정답 상태의 그 제어기 몫(확인 불가 · 최소 표시 포함) ⑫ 옛 판 로봇(새 태그를 모름)은 어떤 순서에서도 사본을 적용하지 않는다 ⑬ 하드웨어 값 (있음 · 없음) 짝 넷. 사건 더함 = 하드웨어 값 잠깐 소실 · 복구 직후 제어기 정지 · 옛 판 예비 제어기 연결 · 원래 행(X4)이 늦게 와 마지막 사본이 바뀜 · 0013 이전 감사 · 교체 명령 재시도가 다른 제어기로. 드릴 D11 에 하드웨어 값을 비운 Z 를 더한다.
- **API 형태 (S22 · S23 합의 · Lux 질문 `msg_c237d793a7f1`)** — 409 `robot_counters_row_refused`(적용됨 · 사람 확인 · 사슬 사유 = 거절 `params.reason`) · 409 `robot_counters_request_outdated`(적용 안 됨 · 새 요청 id) · 409 `robot_counters_wrong_controller`(답한 제어기는 적용 안 함 · 그 요청만 끝남 · 다음은 새 요청) · 409 `robot_counters_restore_target_unsupported`(새) · `robot_counters_not_connected`(있음). `RobotCountersView` 에 더함 = `restore_blocked`(`not_connected` · `needs_update` · null — 복구를 기다리는 동안만) · `previous_restore_unknown`(bool) · `overlap_missing`(늘 있음 · `[{ request_id, part: string|null, item, unit, value: number|null, at_least: bool }]` · null = 확인 불가 · 13.9 F6 = 요청마다) · `unknown_restores`(결과 미확인 요청 수 · 13.9 F6) · 사유 값 `restores_overlapped`.
- **조각 영향** — **S21(Pulse)** = 새 태그 `RestoreCountersTo` · 태그 5 `reserved` · `CountersCommand` 머리의 대상 칸(교체 · 기준점 포함) · 하드웨어 값 읽기(빈 값 규칙 · 서비스 계정 실측) · 대조 = 빈 값 포함 같음 · 복구 행 `request_id` · `copy_chain_id` 대조 걷어 냄 · 알림에 자기 신원 · 하드웨어 값 · 거절 답에 자기 신원 · 기능 이름 · 옛 판 디코더 시험(새 태그 = `UNSUPPORTED`). **S22(Forge)** = 0013(기록 열쇠 = 신원 · 요청마다 이어질 신원 · 보류 행 · `overlaps_request` · 옛 감사 닫기) · 관제 = 알림 값을 로봇 상태로 · 새 태그 중계 · 기능 확인 · 시험 ⑦ – ⑬. **S23(Lux)** = 13.7 의 문구 + 「로봇 연결 없음」 · 「최소 N」 · 「확인 불가」.

### 13.9 설계 리뷰 3 차 반영 (리뷰 2026-12-12 001 · REQ-191 · Forge #558 · 13.8 보다 우선)

여덟 모두 받음. 이번 지적은 새 짐작이 아니라 13.8 규칙과 기존 계약 · 구현의 맞물림이다 — 규칙을 바로 쓴다. 설계 리뷰는 여기서 닫고, 나머지 순서 가족은 S22 의 순서 무작위 시험(성질)과 S24 코드 리뷰가 맡는다.

- **F1 `WRONG_CONTROLLER` 는 요청의 결과를 정하지 않는다** (R1 · 13.8 E3 · E6 고침) — 거절은 「답한 제어기는 적용하지 않았다」만 증명한다. 같은 요청 id 가 앞서 다른 제어기에 닿았을 수 있으므로, 요청의 결과는 그 요청의 복구 행(적용)이 올 때만 정해진다. 거절을 받은 요청은 「미확인」으로 남고 다시 보내지 않는다(감사 = 거절한 제어기 · 그 시각). 겹침 경고는 그 요청이 적용으로 확정될 때까지 「미확인」으로 남고, 적용되면 겹침으로 바뀐다. 「거절로 확정」은 같은 요청이 어떤 제어기에도 닿지 않았음이 증명될 때뿐인데 그런 사실은 없다 → 쓰지 않는다.
- **F2 사본의 출처 신원과 이어질 신원을 따로 싣는다** (R2 · E5 고침) — 복구 명령에 `copy_chain_id`(사본이 든 사슬의 신원 = Solution 이 아는 X · 본문에 신원이 없는 옛 행이어도 Solution 이 안다)를 다시 싣는다. 로봇은 지금처럼 그 신원 · `first_hash` 로 「자기 사슬이 사본의 계보인가」를 대조하고(같은 계보 = 거절), 복구 행 · 뒤 행에는 `continue_chain_id` 를 싣는다. `copy_chain_id` 대조는 걷지 않는다(13.8 E5 의 「걷어 낸다」를 되돌림).
- **F3 요청은 처음 기록할 때 입력을 고정하고, 재시도는 그 기록을 보낸다** (R3) — 복구 · 교체 · 기준점 모두: 요청 id 의 첫 기록(로봇 잠금 안 · 한 번만 들어감)에 대상 · 이어질 신원 · 사본을 함께 적고, 같은 요청 id 의 모든 시도(동시 포함)는 그 기록을 읽어 보낸다. 지금 연결(E3)은 **새 요청**의 대상을 정할 때만 쓴다. → Y 에 적용된 교체의 재시도가 Z 로 가면 기록된 대상 (Y, A) 이 실려 Z 가 거절한다.
- **F4 사본 뒤로 원래 계보가 나아갔으면 `copy_stale` 이 앞선다** (R4 · E5 머리 규칙의 조건) — 복구 행이 오면 먼저 든 사슬에 **사본과 같은 계보**(사본의 신원 · 사본 행에 해시로 이어진 행)의 사본보다 큰 번호가 있는지 본다 → 있으면 `copy_stale`(지금 규칙 · 머리를 옮기지 않음 · 적용 사실은 조회에 남음). 사본 뒤의 행이 **다른 복구의 계보**(앞 요청 U 의 행)이면 `copy_stale` 이 아니라 겹침(E6)이다. 쓰기 답 · 수집 · 채움이 같은 판정을 쓴다.
- **F5 지금 연결의 값은 로봇이 신원이 바뀔 때도 다시 알린다** (R5) — 로봇은 연결할 때와 함께 **자기 사슬 신원이 바뀔 때**(복구 직후) 알림을 다시 낸다(S21). 관제는 알림을 부팅 id 와 함께 받고, 같은 부팅의 재연결 직후 옛 보존 알림과 새 상태가 짝지어지는 짧은 창 · 주 · 예비 전환 직후의 낡은 값은 남는다 — 그 피해는 새 요청이 `WRONG_CONTROLLER` 한 번을 받는 것뿐이고(E1 이 적용을 막음 · F1 로 결과를 흐리지 않음), 콘솔은 다음 알림 뒤 새 요청을 만든다. 이 창을 지우는 연결 세대 칸은 두지 않는다(한계 13.5).
- **F6 겹침은 「그때 결과를 모르던 요청 모두」** (R6 · E6 고침) — 새 복구 요청은 만들 때 결과가 미확인인 같은 로봇의 앞 요청 **전부**를 감사에 적는다(목록). 빠진 양 = 그중 적용으로 확정된 요청마다 따로 계산해 출처와 함께 보인다(요청 U 의 몫 7 · 요청 V 의 몫 …) · 미확인인 것은 「미확인 요청 n 건」으로 따로 보인다. 새 요청 자신이 적용되지 않은 동안은 겹침을 확정하지 않는다(그 요청의 사본으로 아직 아무것도 덮이지 않았다).
- **F7 보류 계보의 회수 = 그 계보를 든 제어기가 연결돼 있을 때만, 사본 번호부터** (R7) — 미확인 복구 U 의 행(이어질 신원 C)이 보류돼 있거나, U 가 미확인인데 지금 연결의 신원이 C 이면(복구를 마친 Y 는 신원이 C 다 · F5) 채움을 예약하고 `ChainAfter(copy_seq)` 로 읽는다 — 복구 행 C4 부터 회수. 지금 연결이 다른 제어기(Z)면 예약하지 않는다(Z 의 답은 U 를 증명하지 못함 · 같은 조회를 되풀이하지 않음) · U 는 미확인으로 남고 보류 행은 지우지 않는다. Y 가 다시 연결되면(알림 신원 = C) 회수가 다시 열린다.
- **F8 갈래 검사를 모든 신원으로 넓힌다** (R8 · E2 · 13.5 고침) — 같은 신원 · 같은 번호 · 다른 해시의 두 행 = 그 신원의 갈래. 든 사슬이면 지금처럼 `forked` · 교체 기록의 신원이면 그 기록에 갈래 표시를 붙이고 복구를 제안하지 않는다(대상이 둘이라 고를 수 없다 · 사람에게) · 보류 계보면 그 복구를 겹침과 같이 드러낸다. 시작 때의 겹침 검사도 거절 행 · 보류 행을 포함해 신원별로 센다. 같은 해시의 재전달은 갈래가 아니다.
- **시험 보강** — 각 지적의 재현 초안을 빨간 시험으로(리뷰 2026-12-12 001 §지적의 초안 그대로) · 순서 무작위 시험의 사건에 = 한 요청의 적용 뒤 다른 제어기 거절 · 같은 요청 동시 두 번 · 앞 요청 셋 · 사본 뒤 원래 계보 진전 · 같은 부팅 재연결 · 다른 신원 디스크 복제를 더한다.
- **조각 영향** — **S21(Pulse)** 에 `copy_chain_id` 칸(복구 명령 · 대조 유지) · 신원이 바뀔 때 다시 알림. **S22** 에 F1 · F3 – F8 · 감사 = 요청 기록 표(`robot_counter_restores` · 교체 · 기준점의 대상은 감사 상세에 고정).

### 13.10 S22 줄이기 (Master #558 「둘 다 걷어내고 진행해」 · 13.8 · 13.9 보다 우선)

리뷰 10 회차 69 건을 모두 자동 처리로 받아 Solution 카운터 코드가 1,998 → 3,471 줄로 늘었다(Master 「스파게티가 되는 건 아닌지」). 지적 분류 규칙(Sage 프로필 · 드물고 · 드러나고 · 사람이 바로잡을 수 있으면 감지 · 표시)과 D1″(출시 전 · 호환 불필요)로 두 가지를 걷어 낸다.

- **G1 신원 없는 행은 받지 않는다** — S21 부터 저장소는 문을 열 때 신원을 정하므로 모든 행이 신원을 싣는다(첫 출시 = S21 판 이상). 신원 없는 행 = 사유 `identity_missing` 으로 거절(콘솔 = 소프트웨어 먼저 · `restore_blocked = needs_update` 와 같은 안내). 걷는 것 = 번호 · 해시로 재시작을 짐작하던 갈래(`in_restart` · 신원 모름 판정 · 옛 행에서 신원 찾아 채우기 · 「첫 행을 봤나」 칸 · 「첫 행 없음」 거절)와 그 시험. 든 사슬의 머리 · 갈래 · 채움의 번호 · 해시 검증은 그대로(같은 신원 안의 사슬 검증). 0013 이 쓰지 않는 칸을 지운다(아직 푸시 전).
- **G2 겹친 복구는 표시만** — 「빠진 양」 계산(`overlap_missing` · 항목별 값 · 최소 · 확인 불가)을 걷고, 사유 `restores_overlapped` 와 겹친 앞 요청 목록(`overlapped_restores` = 요청 id)만 보인다. 사람이 그 제어기의 기록을 보고 바로잡는다. 겹침 감지(요청 때 결과 미확인 요청 목록 · 그 요청의 적용 확인)는 남긴다.
- 남기는 것 = 대상 지정 · 요청마다 새 신원 · 보류 · 입력 고정 · 갈래 감지 · 옛 감사 거절 — 값이 조용히 두 번 더해지는 것을 막는 장치다.
- API 바뀜(S23 Lux): `overlap_missing` → `overlapped_restores: string[]`(겹친 앞 요청 id · 늘 있음 · 없으면 빈 배열) · 사유 값 `identity_missing` 더함.
- **S22 구현 기록(#561 · `18724bf7` · merge `a5f6a60a`)** — G1 · G2 와 결함 B(끝난 교체 기록은 다시 열지 않음 · 디스크 사본이 두 번 세지 않음) · 결함 A(성질 `written_row_in_chain` 은 결과 미확인 · 겹친 복구 아래 보류 행을 받음 · F1) · **결함 C(순서 시험 1,000 판에서 찾음 · 시드 446 · 616)** = 복구 행이 `copy_stale` 로 판정된 복구의 뒤 행이 사유 없는 보류로 남아 쓰기 답이 200(완료) — 그 계보는 사슬에 들지 않으므로 조용한 오류 → 그 계보의 행(먼저 와 보류된 것 포함)은 복구 행과 함께 `copy_stale` 로 거절 · 쓰기 답 = `CopyStale`(재현 시험 = 8 사건). 공통 정책 = 「사슬에 들지 않는 쓰기 행은 완료로 답하지 않는다」(겹침은 G2 대로 표시만). 게이트 = Solution clippy 0 · 스위트 766/0 · 순서 시험 1,000 판 0 · openapi · gen:api · tsc · eslint · vitest 933/0. Solution 카운터 줄 수(실측) = 코드 3,471 → 3,224(−247) · 시험 4,291 → 4,138(−153).

### 13.3 조각

| 조각 | 담당 | 내용 | 끝 |
|---|---|---|---|
| **S20** | Forge | 이 계획 · ADR-091 Am.4 · 계약 초안(proto 두 칸 · 로봇 관문 · 답) · Sage **설계 리뷰**(코드 전 · REQ-189) | 설계 리뷰 처리 |
| **S21** | Pulse | 로봇 쪽: conduit `for_chain_id = 4` · 결과 `WRONG_CONTROLLER` · 관문(반복 = 명령 행 → 대상 대조 → 사본) · 자기 사슬에 신원이 없는데 대상이 오면 거절 · 포트 `CountersCommand::Restore` 칸 · 관제 생성처는 빈 값(중계 칸 = S22) · 시험(빨간 시험부터 · 다른 제어기가 같은 요청 id 를 받음 · 복구를 마친 제어기의 같은 요청 재시도 = 한 일 · 빈 칸 = 지금 규칙) · RT PC 게이트 | `merge_ready` |
| **S22** | Forge | Solution: 마이그레이션 0013 · 기록을 신원별로(D3 · D4) · 이어질 신원(D2) · 재시도(D5) · 답 코드(D6) · 관제 중계 칸 7 · **순서 무작위 시험**(아래) · 리뷰 003 처리 절 | 게이트 · 변이 |
| **S23** | Lux | `robot_counters_row_refused` 문구(ko · en · zh) · 분류 = 결과를 아는 실패 · e2e | `merge_ready` |
| **S24** | Forge | Sage 코드 리뷰(REQ-190) · 드릴 전체 다시(D1 – D10 + 아래 D11) · WSL 게이트 · 푸시 | 리뷰 처리 · PASS |
| **S25** | Forge · 드릴 장면 = Pulse | **관제가 Solution 이 가져갈 때까지 모든 사슬 행을 든다**(ADR-091 Am.5 · §13.12): 관제 원장 마이그레이션(열쇠 = 로봇 · 번호 · 해시) · `ListRobotCounters` 가 가져가지 않은 행 전부 + 요청에 「가져간 행」 · 쌓임 상한 + 알람 · Solution 수집 · 확인 · 빈칸 너머 값 검사 · 끊긴 채 교체된 구간의 사유 · 빨간 시험(오늘 드릴 순서 재현) · 드릴 장면(행을 만든 뒤 수집 전에 제어기 교체 → 관제 사본으로 채워짐) | Windows 서버 게이트 · 드릴 PASS · Sage 리뷰 |

### 13.12 S25 — 관제가 가져갈 때까지 든다 (#565 · Master 「그래 S25로 등재하고 진행해」)

- **왜** — §13.11 「드릴이 드러낸 결함」. 관제 원장이 로봇마다 한 행만 덮어써 들어서(`servers/fleet/src/ledger.rs:901-903` · 이유 주석 `servers/fleet/src/robot_counters.rs:52` 「새 행이 옛 행을 쓸모없게」 = 누적만 본 전제) Solution 의 1 분 수집 사이 행은 로봇 PC 에만 있었다. 근거 리포트 = `members/lim8603/workspace/report_2026-12-18_unfillable_gap.md`. 설계 = ADR-091 Am.5.
- **계약(초안 · 구현 전 확정)** — `ListRobotCountersRequest` 에 `repeated RobotCountersTaken taken`(robot_id · seq · hash = 지난 수집에서 Solution 이 저장한 행) · 응답 `rows` = 그 로봇의 가져가지 않은 행 전부(오래된 순 · 한 번에 상한 · 남으면 `more`) · 관제 원장 새 표(`ledger.robot_counter_rows` · 열쇠 = robot_id · seq · hash) · 옛 표 `robot_counters` 는 머리 읽기 자리가 남으면 함께 두고 아니면 걷는다(출시 전 · 호환 불필요).
- **쌓임** — 로봇당 상한(값 = 설계에서 · Solution 이 하루 끊겨도 넘지 않는 크기)과 상한에 다가가면 알람 · 넘을 때 조용히 버리지 않는다.
- **Solution** — 수집이 여러 행을 받는다(지금은 로봇당 한 행) · 저장한 행을 다음 요청의 `taken` 으로 · 빈칸 너머 값 검사(`judge` 의 「a row past a gap」 갈래에 Solution 이 든 마지막 행과의 값 비교) · 끊긴 채 교체된 구간 = 사유 있는 표시 + 다시 채우지 않음.
- **진행(#565)** — 빨간 시험 = 브랜치 `forge/task207-s25` `87a3593a` · `servers/fleet/tests/ledger_intake.rs` `the_fleet_service_lists_every_row_reported_since_the_last_read`(행 25 · 26 · 27 을 받은 관제가 `[27]` 만 돌려줌 → 실패 확인 · 기능 `serve` · `TEST_FLEET_DATABASE_URL`). 다음 = 관제 원장 새 표 · 가져감 확인 계약 · Solution 수집 · 값 검사 · 드릴 장면.
- **시험 · 확인 (빨간 시험부터)** — ① 대역 관제를 실제 관제처럼(한 행만 듦) 두고 「수집 사이에 두 행 → 제어기 교체 → Solution 사슬」 = 지금 `unverified` 로 남는다(빨강) → 고친 뒤 `verified` ② 관제 원장 시험: 행이 가져감 확인 전에는 남고 확인 뒤 지워짐 · 상한 · 알람 ③ 빈칸 너머 값 감소 = 거절 ④ 드릴 장면(Pulse) · 순서 무작위 시험에 「수집 사이 여러 행 · 제어기 교체」 사건.
- **계약 확정 (Forge #568 · 위 초안보다 우선)** — proto = `ListRobotCountersRequest.taken`(3 · `RobotCountersTaken` = robot_id · seq · hash) · `ListRobotCountersResponse.more`(4). 결정과 이유:
  - **F1 표** — `ledger.robot_counter_rows`(열쇠 = robot_id · seq · hash · kind · body · received_at). 마이그레이션 0022 가 옛 `robot_counters` 의 행을 옮기고 옛 표를 지운다(「최신 한 행」 뜻이 남으면 오독 · 출시 전 · 0009 선례).
  - **F2 받기** — 같은 행 = 그대로(`ON CONFLICT DO NOTHING`) · 그 로봇이 든 가장 큰 번호보다 낮은 새 행 = 경고 기록만(판정은 Solution).
  - **F3 목록** — 요청의 `taken` 을 먼저 지우고(한 트랜잭션) 남은 행을 로봇 · 받은 순서(received_at · seq)로 한 답에 **1,000 행**까지 · 남으면 `more`. Solution 이 묻지 않은 로봇의 행은 남는다(쌓이면 F4 알람이 알린다).
  - **F4 쌓임** — 로봇당 상한 **5,000 행**(10 분 보고 = 하루 약 150 행 → 약 한 달) · **1,000 행**(약 일주일)부터 관제 알람 `fleet_counters_untaken`(Warning · 자동 해제 · 값 = 로봇 수 · 가장 많은 행 수 · 상한에 닿은 로봇 수) · 상한을 넘으면 가장 오래된 행을 지우고 지운 번호 범위를 error 로그로 남긴다(로봇은 사슬 전체를 여전히 든다 · 알람이 이미 떠 있어 조용하지 않다). 알람 주인 = tick(다른 관제 알람과 같이) · 행 수는 보관 작업이 30 초마다 세어 알린다.
  - **F5 원장이 없을 때** — 보관 작업의 대기열도 로봇마다 최신 한 행이 아니라 **받은 순서 전부**(상한 F4 와 같음 · 넘으면 오래된 것부터 버리고 error 로그).
  - **S1 수집 · 확인** — 받은 행 중 `take` 가 오류 없이 끝난 행(새로 든 행 · 이미 든 행)을 다음 요청의 `taken` 으로 · `more` 면 같은 회차에 바로 다음 쪽(한 회차 20 쪽까지 · 새로 확인할 행이 없는 쪽에서 멈춤) · 확인 목록은 솔루션마다 메모리에 든다(잃으면 관제가 다시 주고 Solution 이 이미 든 행으로 거른 뒤 다시 확인 — 유실 · 두 번 셈 없음).
  - **S2 빈칸 너머 값** — 빈칸 너머 자기 사슬 행은 로봇 몫 누적 값(`robot`)을 머리와 비교해 줄면 `decreased` 거절. **부품 셈은 빈칸 너머에서 비교하지 않는다** — 빈칸 안에 교체 행이 있을 수 있다(같은 일련번호로도 0 부터) · 빈칸이 채워지면 이웃 비교가 맡는다.
  - **S3 빈칸은 그 사슬을 쓴 제어기에게만 묻는다** — 지금 연결된 제어기의 사슬 신원이 Solution 이 든 사슬과 다르면(비지 않은 다른 값) 빈칸을 묻지 않는다(대답해도 증거가 아니다 · 복구 대기분 질의는 그대로). 옛 제어기가 다시 붙으면 다시 묻는다.
  - **S4 사유** — Solution 보기 `unverified_reason`: 사슬이 `unverified` 이고 빈칸을 물을 제어기가 없으면(복구된 행 앞의 빈칸 · 지금 다른 제어기) `controller_replaced` · 아니면 null. 화면 문구 = Lux(알람 문구와 함께).
- **진행 (Forge #568 · 12-18)** — 구현 = 계약 `33afbbbc` · 관제 `d7aa52f0` · Solution `3d9283ac` · `93440171` → develop `8fa4a087` · Lux 문구 `f89aeebd` · Pulse 드릴 장면(D9 수집 전 행 · 새 D12 끊긴 채 만든 행) `5a22f6f0` · **Sage 리뷰 2026-12-18 004(REQ-198) 11 건 모두 고침**(관제 `5f502fcb` = 마이그레이션 0023 단조 도착 번호 · 전체 도착 순서 목록 · tick 에서만 집계 · 대기열 중복 · 원장이 없을 때 알람 / Solution `2a282897` = 채울 수 있는 사슬만 정산 · 뒤 쪽 실패 때 확인 목록 보존 · 이웃 값 검사 · 64 MiB) → develop `3de02996`. 게이트 = WSL 전체 · Windows 서버 게이트 카운터 쪽 통과(Solution 시험 격리 흔들림 1 = 별도 고침 중). **드릴 `--run all`(22:33 – 22:55) = 9 ok · D9 · D12 FAIL** — D9 = **로봇 결함**: 멈출 때 행이 링크가 닫힌 뒤 보고되어(`servers/robot/src/main.rs` `serve_counted`) 같은 제어기가 다시 붙기 전에 교체되면 표시 없이 사라짐 → Pulse 고침 · D12 = 판정 결함(링크가 붙을 때 다시 보내는 최신 행) → Pulse 고침 → 다음 드릴 창.
- **진행 (Forge #570 · 12-19)** — 드릴 2 차(develop `690a96dc`) = 10 ok · **D9 FAIL = Solution 결함**: 새 제어기가 복구 전에 자기 사슬로 쓴 행이 복구 적용 뒤 들어오면 `chain_restarted` 로 거절되어 사슬이 `mismatch`. 고침 = 복구 행은 사본 값 + 그 제어기가 센 값이므로 늦은 행의 로봇 값이 모두 「복구 행 − 사본」 이하면 그 복구가 센 행 → 행은 재시작으로 남기고 사슬은 그대로(넘으면 여전히 재시작 · 시계는 쓰지 않음 = 관제 · Solution 시계가 다르고 `taken_ms` 는 기록용) · 리뷰 005 7 건(R6 = 운영 원장 없음 · 수용) · 교차 검토가 찾은 R1 의 남은 갈래 함께 → `35ee04ee` · `587c70be` · `ade6ab15` · Lux 리뷰 007 `ad441452` · 확인 리뷰 = REQ-202 · REQ-203. **드릴 3 차(Pulse #572 · develop `f463a96d` · 07:43 – 08:02) = PASS 11/11** — D9 의 늦은 행이 실제로 일어남(복구 07:56:50 뒤 새 제어기 행 2 · 3 이 07:57:18 · `chain_restarted` 로 남고 사슬은 복구 상태 · Solution DB 로 확인) · 리뷰 006 R1 확인(정상 정지에 거짓 경고 없음). 그 확인 리뷰 2026-12-19 001(Forge 2 · 시험 주소 주장 · 알람 수치 `stale`) · 002(Lux 2 · 문구 · 추출 시험) 처리 → develop `8384c508` · 다음 확인 리뷰 = REQ-204 · REQ-205. **S25 = 구현 · 드릴 끝 · 확인 리뷰만 남음.**

### 13.4 시험 — 사례가 아니라 성질로

- 지적 22 건의 재현 순서는 그대로 시험으로 남긴다(지금 42 · 003 의 여덟을 더함).
- **순서 무작위 시험(새 · S22)** — 장면(옛 사슬 X · 제어기 Y 교체 · 복구 요청 · 답 잃음 · 다시 Z 로 교체 · 늦은 X · Y 행 · 신원 없는 옛 판 하나)의 사건을 시드별로 섞어 수백 판 돌리고, 판마다 **성질**을 단언한다: ① 머리는 X 계보의 행만 ② 복구는 그 대상 제어기만 적용(시험 로봇이 D1 관문을 흉내) ③ 같은 값을 두 번 더하지 않음(복구된 사본이 하나) ④ 쓰기 답이 성공이면 그 행이 사슬에 있음 ⑤ 지금 제어기가 복구 전이고 증거가 있으면 `restorable` ⑥ 끝난 기록이 다시 열리지 않음. 실패한 시드는 시험 이름과 함께 출력 · 고정 시드로 재현. 리뷰가 순서 하나를 찾는 대신 이 시험이 순서 가족을 훑는다.
- 드릴 **D11(새)** — 실제 로봇 둘(Y · Z 데이터 폴더)로 「Y 교체 → 복구 답 잃음 → Z 교체 → Y 요청 재시도」 = Z 가 거절하는지(실물 D1). Pulse 가 도구에 장면을 더한다.

### 13.5 한계(설계로 남는 것)

- **하드웨어 값으로 가르지 못하는 복제** — 두 PC 가 모두 하드웨어 값을 못 읽거나(없음, 없음) 같은 가상 SMBIOS 값을 가진 가상 머신끼리 디스크를 복제하면 로봇 쪽 대조는 사슬 신원만으로 남는다. 둘이 함께 살아 있으면 같은 신원의 번호 겹침(`forked`)으로 감지된다(13.8 E1 · E2).
- **대상을 모르는 옛 판의 교체 · 기준점 재시도** — 대상 복구는 새 태그라 옛 판이 적용할 수 없지만(13.8 E4), 교체 · 기준점은 옛 태그 그대로라 관제의 기능 확인으로만 막는다(13.8 E8). 첫 출시 = S21 판 이상.
- **같은 부팅 재연결 · 관제 전환 직후의 낡은 알림** — 새 요청이 `WRONG_CONTROLLER` 한 번을 받을 수 있다(적용은 E1 이 막고, 결과는 F1 로 흐려지지 않는다 · 13.9 F5).
- (13.5 의 옛 문장 「옛 판끼리의 교체에서는 D1 이 서지 않는다」는 13.8 E4 로 복구에서는 사라졌다.)

### 13.6 순서 · 시간(예상)

S20(오늘 밤: 계획 · Am.4 · 계약 초안 · REQ-189) → S21 Pulse · S22 Forge 나란히(설계 리뷰 처리 뒤) → S23 Lux → S24. 300 대 판(TASK-220)은 S24 뒤.

### 13.11 S24 드릴 결과 (Forge #565 · 2026-12-18 · develop `b5d6b48e`)

- **D1 – D11 PASS.** D2 = RT PC(Pulse #566 · develop `86883931` · Master 재부팅 17:50): `os_boots` 1 → 2 · `server_starts` 1 → 2 · `pc_on_s` 2,000.95 → 2,188.94(새 부팅 기준 = 재부팅 전 값) · 사슬 2 → 4 행 · 문제 0. 메인 PC(평문 스택 · `-FirstRobotId` · 깨끗한 상태 · 18:03 – 18:19) = restart · versions · promotion · move · replace · baseline · retry · restore · controllers(D11) · clone 모두 ok.
- **첫 실행에서 D3 실패 → 고침 둘** (첫 실행 = 17:47 – 17:56 · D4 까지 오염되어 멈춤 · 증거 = 메인 checkout `storages/counters-drill-1218-tainted/`):
  - 드릴 기대값이 낡음 — D3 의 옛 빌드가 S10 전 판이라 행에 신원이 없어 §13.10 G1 대로 `identity_missing` 거절. 현장에 없는 경우(첫 출시 = S21 판 이상)이므로 **D3 옛 빌드 = 출시 하한 S21 merge `ad02cbc3`** · 기대 = 교체가 실제로 되고 셈이 이어지고 단계마다 `verified`(Pulse `387a2179` · `76deb29a`).
  - Solution 답이 틀림 — 연결됐지만 사슬 신원을 내지 않는 로봇에 쓰기를 요청하면 「안 들림 · 5 초 재시도」(`robot_counters_not_connected`)로 답했다. 업데이트 전에는 영영 성공하지 않는 재시도 = 무언정지 쪽. 복구 경로(`waiting()`)는 이미 `needs_update` 로 가르고 있었다 → 공용 판정 `restores::unnamed` · 쓰기 = `robot_counters_unsupported` · 재시도 0 · 기록 안 함(Forge `92e760db` · 빨간 시험 `a_write_to_a_robot_too_old_to_name_its_controller_says_update_it_first` · Solution 774/0 · clippy 0). 신원 없는 옛 판의 거절은 드릴이 아니라 이 시험이 맡는다.
- 리뷰 = B172(Sage) 범위에 `92e760db` 를 넣는다.
- **B172 리뷰 처리 뒤 다시(#565 저녁)** — 보고서 2026-12-18 001 – 003 처리(Forge `84ca4e2a` · Pulse `27de51e2` · Lux `3ddccfb5`) 뒤 드릴이 판정의 시점 문제 둘을 드러냄: ① D3 · D6 새 브레이크 셈을 그 기동의 브레이크 시험 전에 읽음(`9aefb7e7`) ② D7 · D9 가 Solution 의 빈칸 채우기 회차를 기다리지 않음(`12b2bf7a`). 둘 다 드릴 쪽 고침(Pulse). **최종 = develop `12b2bf7a` 메인 PC 열 장면 PASS(20:29 – 20:46)** · D2 = 오늘 오후 PASS(그 뒤 부팅 셈 코드 변경 없음).
- **드릴이 드러낸 결함(열림)** — 로봇 PC 가 Solution 이 아직 못 가져간 행을 든 채 교체되면 그 행은 영영 사라진다: 관제 원장이 로봇마다 한 행만 덮어써 든다(`servers/fleet/src/ledger.rs:901-903` · 이유 주석 `servers/fleet/src/robot_counters.rs:52`) · Solution 은 빈칸을 지금 연결된 로봇에게서만 채운다. 처음엔 「설계 한계」로 두었다가 철회(Master #565 「소프트웨어로 못하는게 세상에 어딨어?」) → 고침안 = 관제가 Solution 이 가져갈 때까지 모든 행을 든다 + 빈칸 너머 값 감소 검사 · 근거 = `members/lim8603/workspace/report_2026-12-18_unfillable_gap.md` · 조각 등재는 Master 승인 대기.

## 닫음 (#578 · 2026-12-19)

- Forge #578 대조: 조각 표의 S0 – S25 가 모두 끝 · S25 확인 리뷰 003(REQ-204 · 중간 1 · 낮음 1 → Forge `e129e3a8`) · 004(REQ-205 · 낮음 2 → Lux #571) · 005 · 006(REQ-206 · 207 · 지적 0) · 상태 줄 끝의 「남음 = S9 – S11 · S12 실기 드릴」은 옛 문장(S9 #545 · S10 · S11 #549 · S12 = D1 – D11 드릴) · S11 의 「콘솔 복구 단추 Lux」 = `client/src/features/master/RobotCountersDialog.tsx:256` 에 있음.
- 닫기 전 상태 줄 원문:

> **In Progress (#565)** — **S21 · S22 · S23 develop merge · S24 리뷰 002 – 004 처리 끝(`b3639e66` · `ab463602` · `4e137be8` · #563) · S24 드릴 D1 – D11 PASS(#565 · §13.11 · D3 = 출시 하한 S21 판 · 쓰기 사전 검사 고침 `92e760db`) · B172 리뷰 셋 처리 · 드릴 다시 PASS(`12b2bf7a`) · 남음 = **S25 관제가 Solution 이 가져갈 때까지 모든 사슬 행을 든다**(ADR-091 Am.5 · §13.12 · 드릴이 드러낸 행 유실)** · **S20 설계 리뷰 3 차까지 처리(§13.8 · §13.9 · 설계 리뷰 닫음) · S21 Pulse · S22 Forge 진행** · **S19 Done(로봇 `3f9ca9e6` · Solution `77e77d4c` · 리뷰 001 `b87c441c` · 002 `089dfa89` · 콘솔 `029bc311` · 드릴 D1 · D3 – D10 PASS) · 다음 = S20 – S24 복구 계약 리팩토링(ADR-091 Am.4 · §13 · 리뷰 003 여덟) · S12 D6 · D7 원인 = JSON 소수 읽기(고침 `77e77d4c`)** · **S10 Done #549**(로봇 `819e7fb7` · 관제 · Solution `5f010929` · 리뷰 002 고침 `446f8304` · `daae718f` · 콘솔 Lux `88248232`) · **S11 Done #549**(로봇 `f863dd6d` · 관제 · Solution `18a2b051` · ADR-091 Am.2 · 남은 = 콘솔 복구 단추 Lux) · **S9 Done #545 `9d383ce7`**(관제 rpc `RobotCountersAfter` · Solution 빈 구간 채움 · 로봇 쪽 = **S9 로봇 쪽 Done #546 merge `df12a374`**(conduit `counters_cmd` · `counters_reply` 잎 · `RobotAnnounce.software_features` · 로봇 처리기 = 빈 구간 요청 `chain_after` · 관제 쪽 관문 · `ServerCommand` · rpc · Solution pull = Forge 몫 남음 · TASK-207 §8) · S0 · S1 · S2(a – e) Done(merge `57778cdf` · `a5a0649b` · `25f5373f`) · S3 Done #349(merge `fad42d55`) · **S4 관제 사본 Done #435 `b692a297`**(원장 `robot_counters`) · **S18 읽기 경로 Done #535 `f8b01826`** · **S6 콘솔 누적 기록 창 Done #540 merge `9efe6e8a`**(로봇 개체 행 → 읽기 전용 창 · 보고 없음 ≠ 0 · 사슬 대조 상태 · 실제 로봇 보고로는 미확인) · 남음 = S9 – S11(§7) · S12 실기 드릴
