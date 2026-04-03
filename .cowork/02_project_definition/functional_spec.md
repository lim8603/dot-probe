# Functional Specification

> 기능 명세서 — 각 서버가 실제로 어떻게 동작하는지 시나리오, 비즈니스 규칙, 상태 모델로 정의한다

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 관련 Intent | INT-001 ~ INT-007 |
| 버전 | 1.0 |
| 상태 | Draft |
| 작성일 | 2026-03-31 |

### 작성 기준

- 서버 단위(FUNC-*)로 기능 영역을 묶어 기술한다.
- 각 FUNC-* 안에서 핵심 시나리오, 비즈니스 규칙, 상태 모델을 기술한다.
- requirement_spec.md의 FR이 **무엇을(WHAT)** 정의한다면, 이 문서는 **어떻게(HOW)** 동작하는지를 정의한다.
- CRUD 패턴은 공통 규칙으로 정의하고, 도메인별 차이점만 추가 기술한다.
- 상세 입력/출력 타입, API 시그니처, 에러 코드는 Design Phase에서 확정한다.

### CRUD 공통 패턴

모든 기준정보 도메인(사용자, 로봇, 장비, 페이로드, 레이아웃, SW, 작업지시서)은 아래 공통 패턴을 따른다:

| 연산 | 동작 | 공통 규칙 |
|------|------|----------|
| 추가(Create) | 유효성 검사 → 중복 확인 → 저장 → 감사 로그 | 필수 필드 미입력 시 거부 |
| 조회(Read) | 단건 조회(ID) / 목록 조회(페이지네이션) | 역할 기반 필드 필터링 |
| 검색(Search) | 다중 조건 필터 + 정렬 + 페이지네이션 | 빈 결과 허용 |
| 수정(Update) | 유효성 검사 → 변경 감지 → 저장 → 감사 로그 | 동시 수정 충돌 감지 (optimistic locking) |
| 삭제(Delete) | 참조 무결성 확인 → 논리 삭제 → 감사 로그 | 참조 중인 엔티티 삭제 거부 |
| 내보내기/가져오기 | JSON 직렬화/역직렬화 → 버전 호환성 확인 | 가져오기 시 ID 충돌 처리 정책 필요 |

---

## FUNC-SOL: 솔루션 관리 서버 기능 명세 (INT-001)

### 핵심 시나리오: 기준정보 관리

#### S-SOL-REF-01: 레이아웃 등록 및 World Pack 생성

```
1. 사용자가 CAD(DXF/DWG) 파일을 업로드한다
2. 솔루션 관리 서버가 DXF/DWG를 파싱하여 레이어 구조를 추출한다
3. 사용자가 클라이언트 레이아웃 편집기에서 Semantic 매핑을 수행한다
   (DXF/DWG 레이어 → Zone / Equipment / Anchor)
4. 사용자가 Route Graph를 편집한다 (노드/링크/제약)
5. 사용자가 기준 좌표계를 설정한다 (원점, 축 방향, 단위)
6. 저장 요청 시 솔루션 관리 서버가 World Pack(IR)을 생성한다:
   - manifest.json + world.ir.json + meta_mapping.json
   - world_pack_hash 자동 산출 (버전·재현성 관리)
7. 레이아웃과 World Pack을 DB에 저장한다
8. 이후 레이아웃 수정 시 → 새 world_pack_hash 발급 (기존 버전 보존)
```

**핵심:** World Pack은 시뮬레이션과 실환경이 참조하는 단일 세계 진실(SSOT)의 원본이다. 레이아웃 변경 = World Pack 새 버전 = 관련 솔루션 재검증 필요.

#### S-SOL-REF-02: 로봇 모델 및 Capability 관리

```
1. 사용자가 로봇 모델 기준정보를 등록한다
   - 모델명, 타입(AGV/AMR/Mobile-Manipulator/Humanoid/Quadruped/Fixed Robot)
   - Capability 선언: Well-Known 상수 선택 + 커스텀 추가
   - 부가 파라미터(attachment 목록, 최대 적재량 등)
2. Capability는 동적 HashSet<CapabilityId> 구조로 저장된다 (ADR-002)
   - Well-Known: NAVIGATION, DOCKING, MANIPULATION, WORK_INSTRUCTION_EXECUTION 등
   - 커스텀: CapabilityId("custom:<vendor_specific>") 네임스페이스
3. 로봇 인스턴스 생성 시 모델의 Capability를 상속한다
   - 인스턴스별 Capability 오버라이드 가능 (특정 로봇만 추가/제거)
4. Capability 변경 시:
   - 해당 로봇이 할당된 솔루션에 영향 분석을 표시한다
   - 실행 중인 솔루션의 TaskAllocation은 변경된 Capability를 즉시 반영한다
```

**핵심:** Capability 모델은 Task 할당의 기반. "이 로봇이 무엇을 할 수 있는가"를 선언하면, Orchestrator가 그 선언을 기반으로 Task를 배정한다.

#### S-SOL-REF-03: 장비 관리 및 World Model 연동

```
1. 사용자가 장비 기준정보를 등록한다
   - 타입: 충전기 / 셔터 / 도어 / 컨베이어 / 엘리베이터 / 워크스테이션
   - 속성: 타입별 속성 (JSON 유연 스키마)
2. 장비를 World Model의 Semantic Layer equipment에 매핑한다
   - 레이아웃 편집기에서 배치 후 → equipment.id와 장비 기준정보 ID를 연결
3. 솔루션 실행 시:
   - 관제 서버가 World Pack의 equipment 목록과 장비 기준정보를 대조하여
     장비 상태를 Operational Layer에 반영한다
   - 상호배타 자원(충전기, 엘리베이터, 협로)은 lease 기반 예약 대상으로 자동 등록
```

#### S-SOL-REF-04: 작업지시서(Work Instruction Pack) 관리

```
1. 사용자가 작업지시서 패키지를 등록한다
   - 구조화된 Step 정의 (이동 → 인식 → 조작 → 확인 등 순차 흐름)
   - 참조 자료: 문서, 이미지/비디오
2. Zone/Equipment와 작업지시서를 매핑한다
   - 특정 Zone 진입 시 해당 지시서가 참조됨
   - 하나의 Zone에 여러 지시서 버전이 존재 가능 (승인된 버전만 활성)
3. 버전 관리 및 승인 워크플로:
   - Draft → Review → Approved 상태 전이
   - Approved 상태만 솔루션에서 사용 가능
   - 새 버전 Approved 시 이전 버전은 자동 비활성
4. Pack 해시 검증:
   - 등록 시 SHA-256 해시 산출 및 저장
   - 로봇이 다운로드 후 해시 검증 → 불일치 시 실행 거부 (안전 중단)
5. 시뮬레이션/Live 공용:
   - 동일 Pack을 시뮬레이션과 Live 양쪽에서 사용
   - world_pack_hash + Capability 조건과의 호환성 검증
```

**핵심:** 작업지시서는 로봇이 Zone에서 "무엇을 어떻게 해야 하는지"를 정의하는 실행 가능한 문서. 해시 검증으로 무결성을 보장하고, 시뮬레이션에서 검증된 지시서가 그대로 Live에서 사용된다.

#### S-SOL-REF-05: 페이로드 기준정보 관리

```
1. 사용자가 페이로드 기준정보를 등록한다 (명칭, 무게, 부피, 재질)
2. 페이로드 인스턴스를 생성한다 (시리얼 번호, 사용 이력)
3. Task 생성 시 페이로드 인스턴스를 참조하여:
   - 무게 기반 로봇 선택 (적재량 Capability 파라미터와 대조)
   - 재질 기반 취급 주의사항 적용
```

#### S-SOL-REF-06: SW 패키지 등록 및 검증

```
1. 사용자가 SW 패키지를 업로드한다 (ZIP 형식)
   - 기준정보: 이름, 버전, 대상 디바이스 타입
2. 솔루션 관리 서버가 패키지를 검증한다:
   - Ed25519 서명 검증
   - SHA-256 해시 산출 및 저장
   - 대상 디바이스 타입과 등록된 에이전트 타입의 호환성 확인
3. 검증 통과 시 패키지를 저장소에 보관한다
4. 에이전트별 현재 SW 버전과 비교하여 업데이트 가능 목록을 자동 생성한다
   - 서버 최신 버전 > 에이전트 현재 버전 → 업데이트 후보
5. 업데이트 배포는 S-SOL-05 흐름으로 진행한다
```

### 핵심 시나리오: 솔루션 라이프사이클

#### S-SOL-01: 솔루션 생성 및 시뮬레이션 실행

```
1. 사용자가 레이아웃을 선택하고 솔루션 구성 정보를 입력한다
   (레이아웃, 로봇 구성, 관제 정책, SW 선택, Environment Profile)
2. 솔루션 관리 서버가 구성 유효성을 검증한다
   - 레이아웃에 유효한 World Pack(IR)이 존재하는가
   - 선택된 로봇 모델에 필요한 Capability가 정의되어 있는가
   - SW 패키지가 대상 디바이스 타입과 호환되는가
3. 솔루션이 Created 상태로 저장된다
4. 사용자가 시뮬레이션 모드로 시작을 요청한다
5. 솔루션 관리 서버 → 관제 서버: World Pack + 솔루션 구성 전달, 기동 요청
6. 솔루션 관리 서버 → 시뮬레이션 서버: 가상 로봇 구성 + 파라미터 전달, 기동 요청
7. 관제 서버가 시뮬레이션 서버의 가상 로봇 Adapter와 VDA5050(MQTT)으로 연결
8. 양측 기동 완료 응답 수신 → 솔루션 상태를 Running(Simulation)으로 전환
9. 클라이언트에 상태 보고
```

**예외:**
- 5~6에서 기동 실패 시: 이미 기동된 서버에 정지 요청 → 솔루션 상태를 Error로 전환 → 사용자에게 실패 사유 보고
- 7에서 Adapter 연결 실패 시: 타임아웃 후 재시도 → N회 실패 시 Error

#### S-SOL-02: 시뮬레이션 → Live 전환 (Promotion)

```
1. 시뮬레이션 실행 결과로 Run Bundle이 생성되어 있다
2. 사용자가 Promotion Gate 점검을 요청한다
3. 솔루션 관리 서버가 Promotion Gate 조건을 자동 점검한다:
   - Replay 재현성 통과 여부
   - Benchmark KPI 임계치 충족 여부
   - Contract Test 통과 여부
   - Compatibility Manifest 검증 통과 여부
4. 자동 점검 결과를 사용자에게 표시한다
5. 사용자가 결과를 확인하고 Live 승격을 승인한다
6. 솔루션 관리 서버가 Environment Profile을 Live로 전환한다
7. S-SOL-03 (Live 시작) 흐름으로 진입한다
```

**비즈니스 규칙:** 자동 점검 결과가 Fail이어도 사용자가 강제 승인 가능 (감사 로그에 강제 승인 사유 기록)

#### S-SOL-03: Live 모드 시작

```
1. 사용자가 Live 모드로 시작을 요청한다
2. 솔루션 관리 서버 → 관제 서버: World Pack + 솔루션 구성 전달, 기동 요청
3. 관제 서버가 실로봇 Adapter와 VDA5050(MQTT)으로 연결 (로봇 자동 감지)
4. 기동 완료 응답 수신 → 솔루션 상태를 Running(Live)으로 전환
5. 클라이언트에 상태 보고
```

#### S-SOL-04: 솔루션 정지

```
1. 사용자가 솔루션 정지를 요청한다
2. 솔루션 관리 서버 → 관제 서버: 정지 요청 (진행 중 Task graceful 완료 또는 즉시 중단 선택)
3. 시뮬레이션 모드인 경우 → 시뮬레이션 서버에도 정지 요청
4. 정지 완료 응답 수신 → 솔루션 상태를 Stopped으로 전환
5. 클라이언트에 상태 보고
```

#### S-SOL-05: OTA SW 배포

```
1. 사용자가 대상 SW 패키지와 대상 에이전트를 선택한다
2. 솔루션 관리 서버가 호환성을 확인한다:
   - SW 패키지의 대상 디바이스 타입과 에이전트의 디바이스 타입 일치
   - 패키지 서명 검증 (Ed25519)
   - 패키지 해시(SHA-256) 무결성
3. 배포 방식 선택: 즉시 / 예약 스케줄
4. 에이전트에 업데이트 명령 전송 (패키지 다운로드 URL + 서명 정보)
5. 에이전트가 안전 조건 확인 후 설치 진행 (→ FUNC-AGT 참조)
6. 진행 상태를 실시간 모니터링 (다운로드 중 / 설치 중 / 검증 중 / 완료 / 실패)
7. 완료 또는 실패 시 결과를 감사 로그에 기록
```

### 비즈니스 규칙

| 규칙 ID | 규칙 | 관련 요구사항 |
|---------|------|-------------|
| BR-SOL-01 | 솔루션 삭제 시 Running 상태면 거부. 먼저 정지해야 함 | SOL-SLN-002 |
| BR-SOL-02 | Environment Profile 전환은 Stopped 상태에서만 가능 | SOL-SLN-007 |
| BR-SOL-03 | Promotion Gate 강제 승인 시 사유 필수 입력 + 감사 로그 기록 | SOL-SLN-008 |
| BR-SOL-04 | OTA 서명 검증 실패 시 배포 즉시 거부 (예외 없음) | SOL-SW-002, CON-010 |
| BR-SOL-05 | 사용자 삭제는 논리 삭제. 동일 ID 재등록 불가 | SOL-USR-004 |
| BR-SOL-06 | 로그인 실패 연속 N회 시 계정 일시 잠금 (N은 설정 가능) | SOL-USR-006 |
| BR-SOL-07 | World Pack 생성 시 world_pack_hash 자동 부여. 이후 수정 시 새 hash 발급 | SOL-LAY-003 |
| BR-SOL-08 | 작업지시서 Pack은 해시 검증 통과 후에만 배포 가능 | SOL-WI-004 |

### 상태 모델

#### 솔루션 라이프사이클

```
Created → Running(Simulation) → Stopped
Created → Running(Live)       → Stopped
Running(*) → Error            → Stopped
Stopped → Running(*)          (재시작 가능)
```

- `Created`: 구성 완료, 미실행
- `Running(Simulation)`: 시뮬레이션 서버 + 관제 서버 기동 중
- `Running(Live)`: 실로봇 연결 + 관제 서버 기동 중
- `Stopped`: 정상 종료
- `Error`: 비정상 종료 (서버 연결 실패, 내부 오류 등)

#### Environment Profile 전환

```
Simulation → Shadow → Canary → Live
```

각 단계에서 Promotion Gate 점검 가능. 역방향 전환도 허용 (Live → Simulation으로 되돌리기).

---

## FUNC-CLI: 솔루션 통합 클라이언트 기능 명세 (INT-005)

### 핵심 시나리오

#### S-CLI-01: 뷰 전환 흐름

```
[로그인] → [솔루션 관리 뷰]
                ↓ 솔루션 실행 후 "보기"
           [관제 뷰] (관제 서버와 직접 통신)
                ↓ 특정 로봇 선택
           [주행 뷰] (주행/시뮬레이션 서버와 직접 통신)
                ↓ "되돌아가기"
           [관제 뷰]
                ↓ "되돌아가기"
           [솔루션 관리 뷰]

[분석 뷰] ← 솔루션 관리 뷰 또는 관제 뷰에서 진입
```

**핵심 원칙:** 각 뷰는 해당 서버와 **직접 통신**한다. 솔루션 관리 서버를 경유하지 않는다.

#### S-CLI-02: 레이아웃 편집

```
1. 사용자가 CAD(DXF/DWG) 파일을 업로드한다
2. 클라이언트가 DXF/DWG 레이어를 자동 인식하고 시각화한다
3. 사용자가 DXF/DWG 레이어 → Semantic 매핑을 수행한다 (Zone / Equipment / Anchor)
4. 사용자가 기준 좌표계를 설정한다 (원점, 축 방향, 단위)
5. Zone 편집: Polygon 그리기로 Zone 추가/편집/삭제, Zone Taxonomy 태그 부여
6. Route Graph 편집: 노드 클릭 생성, 링크 연결, 속성(방향/속도제한/비용) 편집
7. Anchor / Equipment 배치 및 속성 편집
8. Zone별 작업지시서 매핑 (선택)
9. 저장 → 솔루션 관리 서버 API 호출 → World Pack(IR) 생성
```

#### S-CLI-03: Replay 실행

```
1. 분석 뷰에서 Run Bundle 목록을 조회한다
2. Run Bundle을 선택한다
3. Play 시작 → 관제 서버가 Event Log + Snapshot 기반으로 상태를 재현한다
4. 클라이언트가 맵 위에서 로봇 이동을 시간순으로 재생한다
5. Pause / Step / Fast-forward 제어 가능
6. KPI 리포트를 함께 표시한다
```

### 비즈니스 규칙

| 규칙 ID | 규칙 | 관련 요구사항 |
|---------|------|-------------|
| BR-CLI-01 | 관제 뷰는 솔루션이 Running 상태일 때만 진입 가능 | CLI-FLT-001 |
| BR-CLI-02 | 주행 뷰는 관제 뷰에서 특정 로봇을 선택해야 진입 가능 | CLI-ROB-001 |
| BR-CLI-03 | E-Stop 버튼은 주행 뷰에서 항상 최상위에 노출 | CLI-ROB-005 |
| BR-CLI-04 | 역할에 따라 접근 가능한 뷰와 기능이 제한됨 (Operator는 설정 변경 불가 등) | SOL-USR-007 |

---

## FUNC-FLT: 관제 서버 기능 명세 (INT-002, INT-004)

### 핵심 시나리오

#### S-FLT-01: Order 수신 → Task 실행 전체 흐름

```
1. Order 수신 (상위 시스템 MES/WMS 또는 상위 시뮬레이션 서버)
2. Orchestrator가 Order를 Mission으로 변환한다
   - Mission = "운영자의 의도"를 표현하는 Task DAG
3. Mission의 각 Task에 대해:
   a. TaskAllocation Plugin 호출 → Capability 기반 로봇 선택
      - 로봇의 capabilities.entries에 Task가 요구하는 Capability가 포함되어야 함
   b. PathPlanning Plugin 호출 → 경로 생성
   c. TrafficManagement Plugin 호출 → Zone 진입 허가 확인
   d. RobotAdapter.dispatch(TaskSpec) 호출 → 로봇에 Task 전달 (ADR-001)
4. 로봇이 subscribe_state/subscribe_events 스트림으로 진행 상태를 보고한다
5. Task 완료 시 Event Log에 TaskCompleted 이벤트 기록
6. Mission의 모든 Task 완료 시 MissionCompleted 이벤트 기록
7. Order 결과를 상위 시스템에 보고한다
```

**예외:**
- Task 실패 시: Orchestrator가 재할당 또는 Mission 실패 처리
- 로봇 Fault 시: Circuit Breaker로 격리 → 해당 Task를 다른 로봇에 재할당

#### S-FLT-02: 트래픽 제어 및 교착 상태 관리

```
1. 로봇이 Zone 진입을 요청한다
2. TrafficManagement Plugin이 Zone 점유 상태를 확인한다
   - 상호배타 자원(엘리베이터, 충전기, 협로): lease 기반 예약, timeout 관리
   - 일반 Zone: 동시 진입 허용 (최대 수 제한 가능)
3. 진입 허가 → ZoneEntryGranted 이벤트 / 거부 → ZoneEntryDenied 이벤트
4. 교착 상태 예측 엔진이 주기적으로 경로·자원 점유 그래프를 분석한다
5. 교착 가능성 탐지 시 → 우선순위 기반 양보/우회/재할당으로 사전 해소
6. 교착 상태 발생 시 → 관련 로봇 중 우선순위가 낮은 로봇에 interrupt(Pause) → 경로 재계획 → Resume
```

#### S-FLT-03: 충전 스케줄링

```
1. 배터리 SOC를 실시간 모니터링한다 (RobotStateUpdated 이벤트의 배터리 필드)
2. SOC가 임계치 이하로 하락하면 자동 충전 트리거
3. 충전 스케줄링 정책 적용:
   - 지정 시간 충전: 운영 일정에 따라 특정 시간대에 충전
   - 자동 충전: SOC 임계치 기반 자동 충전소 배정
   - 수시 충전: 대기 시간에 가용 충전소로 이동
4. 충전소 가용성 확인 → 가용 충전소에 로봇 배정
5. 로봇에 충전소 이동 Task dispatch
6. 충전 완료 후 로봇을 대기 상태로 복귀
```

#### S-FLT-04: Event Log 이중 저장

```
1. 이벤트 발생 (모든 ProbeEvent)
2. 1차 저장: Append-only 파일에 즉시 기록 (fdatasync, crash-safe) — SSOT 원본
3. 2차 저장: bounded channel 경유 비동기로 TimescaleDB에 기록 (인덱스 검색용)
4. 불일치 발생 시: 파일이 항상 우선, DB는 파일에서 재구축 가능
5. 데이터 수명 정책: 90일 활성 보관 → zstd 압축 아카이브 → 1년 후 삭제
```

#### S-FLT-05: Run Bundle 생성 및 Benchmark

```
1. 시뮬레이션 또는 Live 실행이 완료된다
2. Run Bundle 자동 생성:
   입력: seed + world_pack_hash + mission_spec + plugin_set + instruction_pack_set
         + determinism_level + fidelity_level + external_inputs
   출력: event_log + kpi_report + optional snapshot
3. Benchmark 실행 시: 동일 입력에 다른 Plugin 조합으로 다수 Run Bundle 생성
4. KPI 3축 비교: Makespan, Utilization, Autonomy
```

**불변식:** 동일 입력 집합 → 동일 Event Log + 동일 KPI 결과. 항상. (Determinism Level 0 기준)

### 비즈니스 규칙

| 규칙 ID | 규칙 | 관련 요구사항 |
|---------|------|-------------|
| BR-FLT-01 | Mission = 운영자의 의도. Task DAG의 구조는 Orchestrator가 결정하지만, 의도는 Mission 정의에서 온다 | FLT-TSK-001 |
| BR-FLT-02 | TaskAllocation은 반드시 Capability 기반. 로봇이 선언하지 않은 Capability가 필요한 Task는 할당 불가 | FLT-TSK-002, ADR-002 |
| BR-FLT-03 | Task 취소는 dispatch가 아닌 interrupt(Interrupt::CancelTask) 경유 | FLT-TSK-004, ADR-001 |
| BR-FLT-04 | Circuit Breaker: 연속 N회 실패 로봇은 자동 격리. 수동 해제 또는 헬스체크 통과 후 복귀 | NFR-REL-005 |
| BR-FLT-05 | Event Log 파일이 SSOT. DB는 캐시/인덱스 역할. 불일치 시 파일 우선 | FLT-ANA-001 |
| BR-FLT-06 | 모든 이벤트·상태는 sim_time 기준 기록. wall-time 미의존 | NFR-DET-004 |
| BR-FLT-07 | Plugin/Adapter는 Core 제공 RNG만 사용. wall-time 기반 랜덤 금지 | NFR-DET-002 |
| BR-FLT-08 | lease timeout 만료된 상호배타 자원은 자동 해제. 점유 로봇에 경고 발송 | FLT-TRF-004 |

### 상태 모델

#### Task 상태 전이

```
Pending → Assigned → Dispatched → InProgress → Completed
                                             → Failed → Reassigned → Dispatched
Assigned → Cancelled (interrupt 경유)
InProgress → Cancelled (interrupt 경유)
```

#### Order 상태 전이

```
Received → Processing → Completed
                     → PartiallyCompleted (일부 Task 실패)
                     → Failed
```

#### 로봇 상태 (Core 관점)

```
Idle → Busy (dispatch 수신)
Busy → Idle (Task 완료)
Busy → Fault (장애 발생)
Fault → Idle (장애 복구 + 헬스체크 통과)
* → EmergencyStop (E-Stop 수신) → Idle (해제)
```

---

## FUNC-ROB: 주행 서버 기능 명세 (INT-003)

### 핵심 시나리오

#### S-ROB-01: Task 수신 및 실행

```
1. 관제 서버로부터 dispatch(TaskSpec)을 수신한다 (ADR-001)
2. TaskSpec에 Work Instruction Pack 참조가 있으면:
   a. Pack 다운로드 및 해시 검증
   b. 검증 실패 시 → 안전 중단 + 재시도 → N회 실패 시 TaskFailed 보고
3. 경로 계획 실행:
   - AGV: 관제 서버에서 받은 Route Graph 기반 경로 추종
   - AMR/Humanoid/Quadruped: 내부 PathPlanning으로 자율 경로 생성
4. 주행 제어: 키네마틱스 모델 기반 모터 제어 실행
5. 이송 모듈 작업이 있으면 Attachment 제어 수행
6. 작업지시서 Step이 있으면 순차 실행 (이동/인식/조작/확인)
7. 진행률, 센서 데이터, 상태를 subscribe_state/subscribe_events로 지속 보고
8. 완료 시 TaskCompleted 이벤트 발행
```

#### S-ROB-02: 긴급 정지 (E-Stop)

```
1. interrupt(Interrupt::EmergencyStop) 수신
2. 모든 모터 즉시 정지 (브레이크 활성화)
3. 로봇 상태를 EmergencyStop으로 전환
4. EmergencyTriggered 이벤트 발행
5. E-Stop 해제 시:
   a. 안전 상태 점검 (센서, 배터리, 장치 상태)
   b. 점검 통과 → Idle로 복귀
   c. 점검 실패 → Fault 상태 유지
```

#### S-ROB-03: 위치 인식 전략

```
로봇 Capability에 따라 위치 인식 알고리즘 선택:

[반사판 기반] ← 대부분의 AGV (산업 현장 표준)
  - 원통형/평판형 반사판 검출 → 삼각측량
  - 간섭 필터링 (금속 구조물 오검출 방지)

[2D SLAM] ← AMR 기본
  - 2D LiDAR 기반 실시간 위치 추적
  - IMU + 엔코더 센서 퓨전

[반사판+SLAM 융합] ← 하이브리드
  - 반사판 충분 영역: 반사판 기반 (정확도 우선)
  - 반사판 불충분 영역: SLAM 자동 전환

[3D SLAM / Visual SLAM] ← Humanoid, Quadruped
  - terrain_adaptation, bipedal/quadrupedal_locomotion Capability 보유 로봇
  - 비정형 지형, 다층 공간, 조명 불안정 환경
```

### 비즈니스 규칙

| 규칙 ID | 규칙 | 관련 요구사항 |
|---------|------|-------------|
| BR-ROB-01 | RobotAdapter Trait 계약: dispatch = 정방향(작업 부여), interrupt = 역방향(진행 중 개입). Core/Plugin은 Adapter가 Sim인지 Real인지 알 수 없다 | ADR-001 |
| BR-ROB-02 | Capability는 동적 HashSet. Well-Known 상수 + custom: 네임스페이스 확장 | ADR-002 |
| BR-ROB-03 | Protocol Abstraction: Core는 Level 1(Probe 내부 모델)만 다룸. Level 2(VDA5050/ROS2/Custom)는 Adapter 내부에 캡슐화 | INT-003 §3 |
| BR-ROB-04 | 알람 등급 Critical 발생 시 즉시 정지. Warning은 감속. Info는 알림만 | ROB-SAF-001 |
| BR-ROB-05 | 안전 스캐너 영역은 명령타입/경로/속도/방향에 따라 동적으로 변경 | ROB-SAF-003 |
| BR-ROB-06 | Work Instruction Pack 해시 불일치 시 절대 실행하지 않음 (안전 중단) | ROB-WI-004 |

### 상태 모델

#### 로봇 내부 상태 (주행 서버 관점)

```
Initializing → Idle
Idle → Navigating (dispatch 수신, 이동 Task)
Idle → Working (dispatch 수신, 작업지시서 Task)
Navigating → Idle (목적지 도착)
Navigating → Avoiding (장애물 감지, 동적 회피)
Avoiding → Navigating (회피 완료)
Working → Idle (작업 완료)
* → ManualControl (수동 모드 전환)
ManualControl → Idle (자동 모드 복귀)
* → EmergencyStop → Idle (해제 + 점검 통과)
* → Fault (장애) → Idle (복구)
```

---

## FUNC-SIM: 주행 시뮬레이션 서버 기능 명세 (INT-003)

### 핵심 시나리오

#### S-SIM-01: 시뮬레이션 세션 기동

```
1. 솔루션 관리 서버로부터 가상 로봇 구성 + 파라미터를 수신한다
   (로봇 수, 모델별 Capability, 초기 위치, Determinism Level, Fidelity Level)
2. N개 가상 로봇 인스턴스를 생성한다 (SimAdapter로 구현)
3. 각 SimAdapter는 RobotAdapter Trait을 구현 — 관제 서버 관점에서 실로봇과 동일
4. 관제 서버와 VDA5050(MQTT) 프로토콜로 연결한다
5. Simulation Clock 시작 (sim_time 기반)
6. 기동 완료를 솔루션 관리 서버에 보고한다
```

#### S-SIM-02: 결정론적 실행

```
1. Determinism Level 0: 모든 입력이 seed + sim_time 기반
   - Plugin/Adapter는 Core 제공 RNG만 사용
   - wall-time 참조 금지
   - 동일 입력 → 동일 Event Log 재현 보장
2. Determinism Level 1: External Events(사용자 개입, 장애 주입) 허용
   - External Events는 Event Log에 기록
   - 기록된 External Events를 포함한 Replay 시 동일 결과 재현
```

### 비즈니스 규칙

| 규칙 ID | 규칙 | 관련 요구사항 |
|---------|------|-------------|
| BR-SIM-01 | 코드 공유 원칙: 주행 서버의 핵심 로직을 그대로 사용. SimAdapter만 다름 | SIM-001 |
| BR-SIM-02 | 가상 로봇은 관제 서버와 실로봇 동일 프로토콜(VDA5050/MQTT)로 통신 | SIM-005 |
| BR-SIM-03 | Fidelity Low = 순수 논리 시뮬레이션 (빠름), Medium = 키네마틱스, High = 동역학 | SIM-004 |

### 상태 모델

#### 시뮬레이션 세션

```
Idle → Configuring (구성 수신)
Configuring → Running (기동 완료)
Running → Paused (pause)
Paused → Running (resume)
Running → Stopped (정지 요청 또는 완료)
```

---

## FUNC-AGT: SW 에이전트 기능 명세 (INT-006)

### 핵심 시나리오

#### S-AGT-01: 에이전트 등록

```
1. 에이전트가 디바이스에서 시작된다 (부팅 후 자동 시작)
2. 브로드캐스팅으로 솔루션 관리 서버를 탐색한다
3. 서버 발견 시 연결 및 등록 요청:
   - 디바이스 식별 정보 (디바이스 타입, 시리얼 번호)
   - 관리 대상 SW 목록 및 현재 버전
   - 롤아웃 채널 (canary / live)
4. 솔루션 관리 서버가 에이전트를 등록하고 관리 목록에 추가한다
5. 이후 주기적으로 헬스체크 보고를 수행한다
```

#### S-AGT-02: SW 업데이트 실행

```
1. 솔루션 관리 서버로부터 업데이트 명령 수신
   (패키지 다운로드 URL, 대상 SW 이름, 새 버전, 서명 정보)
2. 안전 조건 확인:
   - 로봇이 작업 중이 아닌가 (Idle 상태)
   - 배터리 SOC가 충분한가
   - 에이전트↔관리 대상 SW 간 통신이 정상인가
3. 안전 조건 충족 시:
   a. 패키지 다운로드 + Ed25519 서명 검증 + SHA-256 해시 무결성 확인
   b. 대상 SW 안전 종료 요청 → 종료 확인
   c. 패키지 설치
   d. 대상 SW 재시작
   e. 헬스체크 수행
   f. 헬스체크 통과 → 업데이트 성공 보고
   g. 헬스체크 실패 → 자동 롤백 (이전 버전 복원) → 실패 보고
4. 안전 조건 미충족 시:
   - 대기 → 조건 충족 시 재시도 (예약 배포의 경우)
   - 또는 즉시 실패 보고 (즉시 배포의 경우)
```

### 비즈니스 규칙

| 규칙 ID | 규칙 | 관련 요구사항 |
|---------|------|-------------|
| BR-AGT-01 | 안전 조건 미충족 시 업데이트 절대 진행하지 않음 | AGT-004 |
| BR-AGT-02 | 헬스체크 실패 시 자동 롤백. 롤백도 실패하면 배포 중단 신호 보고 | AGT-009 |
| BR-AGT-03 | canary 채널 에이전트가 먼저 업데이트, live 채널은 canary 성공 후 진행 | AGT-008 |
| BR-AGT-04 | 에이전트↔관리 대상 SW 통신은 양방향. SW가 에이전트에 헬스 상태를 능동 보고 | INT-006 |

### 상태 모델

#### 업데이트 프로세스

```
Idle → SafetyCheck → Downloading → Installing → HealthCheck → Completed
                                                            → RollingBack → RollbackCompleted
                                                                         → RollbackFailed (수동 개입 필요)
SafetyCheck → Rejected (안전 조건 미충족)
Downloading → Failed (다운로드/검증 실패)
Installing → Failed (설치 실패) → RollingBack
```

---

## FUNC-OSIM: 상위 시뮬레이션 서버 기능 명세 (INT-007)

### 핵심 시나리오

#### S-OSIM-01: Order 시뮬레이션 실행

```
1. 사용자가 Order 발생 시나리오를 설정한다 (설정 파일 또는 통합 클라이언트 UI)
   - 패턴: 균일(일정 간격) / 랜덤(포아송 분포) / 피크(시간대별 가변)
   - 물동량: 총 발생 건수, 시간당 건수
   - Order 속성: 출발지/목적지 Zone, 페이로드 타입, 우선순위
2. 시뮬레이션 시작 → sim_time 기반으로 Order를 생성한다
3. 생성된 Order를 관제 서버의 Order Adapter로 전송한다
4. 관제 서버가 Order를 처리하고 결과를 반환한다
5. Order 완료 결과를 수신하고 통계를 집계한다
```

### 비즈니스 규칙

| 규칙 ID | 규칙 | 관련 요구사항 |
|---------|------|-------------|
| BR-OSIM-01 | 설정 UI는 별도 클라이언트가 아닌 솔루션 통합 클라이언트에 통합 | INT-007 |
| BR-OSIM-02 | Order 발생은 sim_time 기반. wall-time 기반 타이머 사용 금지 | NFR-DET-004 |
| BR-OSIM-03 | 상위 시뮬레이션 서버는 MVP에서도 필수 (시뮬레이션 시나리오 구동에 필요) | INT-007 |

---

## 서버 간 상호작용 요약

```
                          [솔루션 관리 서버]
                         /        |        \
                   기동/정지   OTA 배포   기준정보
                      /          |          \
              [관제 서버]   [SW 에이전트]   [클라이언트]
              /    |    \                    (4개 뷰, 각 서버 직접 통신)
      World  Task  Traffic
      /      |       \
[주행 서버] ←── VDA5050(MQTT) ──→ [관제 서버]
[시뮬레이션 서버] ←── VDA5050(MQTT) ──→ [관제 서버]

[상위 시뮬레이션 서버] ──── Order ────→ [관제 서버]
```

| 통신 경로 | 프로토콜 | 방향 | 내용 |
|----------|---------|------|------|
| 솔루션 관리 → 관제 | Design Phase 확정 | 요청/응답 | World Pack 전달, 기동/정지 |
| 솔루션 관리 → 시뮬레이션 | Design Phase 확정 | 요청/응답 | 가상 로봇 구성, 기동/정지 |
| 솔루션 관리 ↔ SW 에이전트 | Design Phase 확정 | 양방향 | 등록, 버전 보고, 업데이트 명령 |
| 관제 ↔ 주행/시뮬레이션 | VDA5050 (MQTT) | 양방향 | Order/State/Command |
| 상위 시뮬레이션 → 관제 | Order Adapter | 단방향 | Order 발생 |
| 클라이언트 → 각 서버 | Design Phase 확정 | 직접 통신 | 뷰별 서버 직접 연결 |
