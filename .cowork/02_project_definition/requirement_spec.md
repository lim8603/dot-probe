# Requirement Specification

> 기능적 · 비기능적 요구사항 명세 — Intent를 구체적 요구사항으로 분해

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 관련 Intent | INT-001 ~ INT-007 |
| 버전 | 1.0 |
| 상태 | Draft |
| 출처 | 개념설계 V1.5 §13~14 + 요구사항 보강(아래) |
| 이관일 | 2026-03-31 |

### ID 체계

- 기능 요구사항: 개념설계의 도메인 ID를 그대로 사용 (`SOL-*`, `CLI-*`, `FLT-*`, `ROB-*`, `SIM-*`, `AGT-*`, `OSIM-*`)
- 비기능 요구사항: 카테고리 접두사 (`NFR-PERF-*`, `NFR-REL-*`, `NFR-SEC-*`, `NFR-USE-*`, `NFR-MNT-*`, `NFR-CMP-*`, `NFR-DET-*`)
- 제약 사항: `CON-*`
- 개념설계 대비 변경이 있는 항목은 비고에 `[변경]`으로 표기

### 개념설계 대비 변경 요약

| 항목 | 변경 내용 | 근거 |
|------|----------|------|
| FLT-TRF-002 | "VDA5050 Path Sharing 기반" → TrafficManagement Plugin 경유 | INT-004 결정, Protocol-Agnostic 원칙 |
| SOL-ROB-004 | Capability Registry → 동적 HashSet + Well-Known 상수 모델 기반 | ADR-002 |
| NFR-DET-002 | "RSOS Core" → "Probe Core" | RSOS 약어 폐기 |
| RobotAdapter Trait 관련 | dispatch/interrupt 이원 구조 반영 | ADR-001 |

### 요구사항 보강 요약

개념설계가 추상화하면서 약하게 다루거나 누락한 항목을 보강한다.

| 카테고리 | 추가 건수 | 대상 섹션 |
|----------|----------|----------|
| 안전 감지 상세 | 3건 (ROB-SAF) | §1.5 주행 서버 |
| 교착 상태 예측/해소 | 2건 (FLT-TRF) | §1.4 관제 서버 |
| 운영 복원력 | 3건 (NFR-REL) | §2.2 신뢰성 |
| 반사판 위치 인식 | 3건 (ROB-LOC) | §1.5 주행 서버 |
| 이상 감지/리포트 | 2건 (FLT-ANA) | §1.4 관제 서버 |

---

## 1. 기능적 요구사항 (Functional Requirements)

### 1.1 기능 분류 개요

```
[1] 솔루션 관리 서버      기준 정보, 솔루션, OTA, 사용자, 레이아웃 편집  → INT-001
[2] 솔루션 통합 클라이언트 솔루션·관제·주행·분석 통합 UI                → INT-005
[3] 관제 서버             Probe Core, Orchestrator, Event Log, Replay    → INT-002, INT-004
[4] 주행 서버             경로 계획, 주행 제어, 센서 처리, 이송 모듈     → INT-003
[5] 주행 시뮬레이션 서버  가상 로봇 실행 (주행 서버와 동일 Rust 코드)    → INT-003
[6] SW 에이전트           장치별 SW 설치·업데이트·실행 관리              → INT-006
[7] 상위 시뮬레이션 서버  Order 발생 패턴 시뮬레이션                    → INT-007
```

---

### 1.2 솔루션 관리 서버 (INT-001)

#### 1.2.1 사용자 관리

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| SOL-USR-001 | 사용자 등록 (아이디, 비밀번호, 이름, 역할, 이메일, 연락처) | Must | |
| SOL-USR-002 | 사용자 조회 (목록, 개별, 본인 정보) | Must | |
| SOL-USR-003 | 사용자 수정 (정보 변경, 역할 변경) | Must | |
| SOL-USR-004 | 사용자 삭제 (논리 삭제, 복구 가능) | Should | |
| SOL-USR-005 | 사용자 검색 (이름, 아이디, 역할 필터) | Should | |
| SOL-USR-006 | 인증 (로그인/로그아웃, JWT 기반, OAuth2.0/SSO 지원) | Must | |
| SOL-USR-007 | 역할 기반 접근 제어 (Developer / Administrator / Manager / Operator) | Must | |

**제약:** 비밀번호 bcrypt 해싱, 모든 사용자 관리 작업 감사 로그 기록, 로그인 실패 N회 시 일시 잠금

#### 1.2.2 레이아웃 관리

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| SOL-LAY-001 | CAD(DXF/DWG) 파일 업로드 및 레이어 인식 | Must | DXF 우선 지원, DWG는 선택적 지원 |
| SOL-LAY-002 | World Pack(IR) 생성 및 저장 | Must | |
| SOL-LAY-003 | 레이아웃 버전 관리 (`world_pack_hash` 기반) | Must | |
| SOL-LAY-004 | 레이아웃 편집 API (Zone / Constraint / Anchor / Equipment) | Must | |
| SOL-LAY-005 | Route Graph 편집 API (노드/링크/제약 추가·수정·삭제) | Must | |
| SOL-LAY-006 | 레이아웃 목록 조회 / 검색 | Must | |
| SOL-LAY-007 | 레이아웃 복제 / 내보내기 / 불러오기 | Should | |
| SOL-LAY-008 | 관제 서버로 레이아웃 자동 배포 (솔루션 시작 시) | Must | |

#### 1.2.3 로봇 관리

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| SOL-ROB-001 | 로봇 모델 기준 정보 등록 (모델명, 타입, Capability, 스펙) | Must | |
| SOL-ROB-002 | 로봇 인스턴스 생성 / 조회 / 수정 / 삭제 (시리얼 번호 등) | Must | |
| SOL-ROB-003 | 로봇 데이터 내보내기 / 불러오기 | Should | |
| SOL-ROB-004 | Capability Registry 관리 | Must | [변경] ADR-002: 동적 HashSet + Well-Known 상수 모델 |

**지원 로봇 타입:** AGV, AMR, Mobile-Manipulator, Humanoid, Quadruped, Fixed Robot

#### 1.2.4 설비 관리

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| SOL-EQP-001 | 설비 기준 정보 등록 (충전기, 셔터, 도어, 컨베이어 연동 장치 등) | Must | |
| SOL-EQP-002 | 설비 조회 / 검색 / 수정 / 삭제 | Must | |
| SOL-EQP-003 | World Model과 설비 연동 (Semantic Layer의 equipment 매핑) | Must | |

#### 1.2.5 운반물 관리

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| SOL-LOAD-001 | 운반물 기준 정보 등록 (이름, 무게, 부피, 재질) | Should | |
| SOL-LOAD-002 | 운반물 인스턴스 관리 (시리얼 번호, 사용 이력) | Should | |
| SOL-LOAD-003 | 운반물 검색 및 조회 | Should | |

#### 1.2.6 소프트웨어 관리 (OTA)

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| SOL-SW-001 | SW 기준 정보 등록 (이름, 버전, 대상 장치 타입) | Must | |
| SOL-SW-002 | 소프트웨어 업로드 (ZIP 형식) | Must | |
| SOL-SW-003 | 연결된 에이전트별 현재 SW 버전 조회 | Must | |
| SOL-SW-004 | 업데이트 가능 목록 생성 (서버 최신 vs 에이전트 현재 비교) | Must | |
| SOL-SW-005 | SW 업데이트 배포 (즉시 / 예약 스케줄) | Must | |
| SOL-SW-006 | 업데이트 진행 상태 모니터링 | Must | |

#### 1.2.7 솔루션 관리

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| SOL-SLN-001 | 솔루션 생성 (이름, 레이아웃, 로봇 구성, SW, 관제 정책) | Must | |
| SOL-SLN-002 | 솔루션 조회 / 검색 / 수정 / 삭제 | Must | |
| SOL-SLN-003 | 솔루션 시작 (시뮬레이션 모드 / Live 모드 선택) | Must | |
| SOL-SLN-004 | 솔루션 정지 | Must | |
| SOL-SLN-005 | 솔루션 실행 상태 모니터링 (서버들 연결 상태 포함) | Must | |
| SOL-SLN-006 | 솔루션 복제 | Should | |
| SOL-SLN-007 | Environment Profile 관리 (Simulation / Shadow / Canary / Live) | Must | |
| SOL-SLN-008 | 승인된 Run Bundle/호환성 검사 기반 Promotion Gate 관리 | Should | |

**SOL-SLN-003 상세 (시뮬레이션 모드):**
1. 솔루션 관리 서버 → 관제 서버: World Pack + 솔루션 구성 전달 및 기동 요청
2. 솔루션 관리 서버 → 주행 시뮬레이션 서버: 가상 로봇 구성·파라미터 전달 및 기동 요청
3. 관제 서버가 시뮬레이션 서버 가상 로봇 Adapter와 VDA5050으로 연결
4. 기동 완료 시 클라이언트에 상태 보고

**SOL-SLN-003 상세 (Live 모드):**
1. 솔루션 관리 서버 → 관제 서버: World Pack + 솔루션 구성 전달 및 기동 요청
2. 관제 서버가 실로봇 Adapter와 VDA5050으로 연결 (로봇 자동 감지)
3. 기동 완료 시 클라이언트에 상태 보고

**Environment Profile / Promotion Gate 원칙:**
- `shadow`: 실환경 입력 미러링, 실제 제어 권한 없음
- `canary`: 일부 로봇·Zone에만 새 정책/Plugin/SW 적용
- Live 승격 전: Replay, Benchmark, Contract Test, Compatibility Manifest 검사 결과를 Promotion Gate로 저장

#### 1.2.8 작업지시서 관리

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| SOL-WI-001 | 작업지시서 패키지 등록 (문서, 이미지/비디오, 구조화 Step 정의) | Must | |
| SOL-WI-002 | Zone/Equipment와 작업지시서 매핑 | Must | |
| SOL-WI-003 | 작업지시서 버전/승인 상태 관리 | Must | |
| SOL-WI-004 | Work Instruction Pack 해시 검증 및 시뮬레이션/Live 공용 배포 지원 | Must | |

---

### 1.3 솔루션 통합 클라이언트 (INT-005)

단일 웹 애플리케이션. 4개 뷰를 통합 제공하며 각 뷰는 해당 서버와 직접 통신한다.

#### 1.3.1 솔루션 관리 뷰

기능 범위: 로그인/로그아웃/프로필, 기준 정보 관리 UI, 레이아웃 편집기, 솔루션 CRUD, SW 관리

**레이아웃 편집기:**

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| CLI-LAY-001 | CAD(DXF/DWG) 파일 불러오기 (레이어 자동 인식 및 시각화) | Must | DXF 우선 지원 |
| CLI-LAY-002 | DXF/DWG 레이어 → Zone / Equipment / Anchor Semantic 매핑 UI | Must | |
| CLI-LAY-003 | Zone 추가/편집/삭제 (Polygon 그리기) | Must | |
| CLI-LAY-004 | Route Graph 편집 (노드 클릭 생성, 링크 연결, 속성 편집) | Must | |
| CLI-LAY-005 | Anchor / Equipment 배치 및 속성 편집 | Must | |
| CLI-LAY-006 | 기준 좌표계 설정 (원점, 축 방향, 단위) | Must | |
| CLI-LAY-007 | 저장 및 World Pack 생성 | Must | |
| CLI-LAY-008 | 실로봇 연결 기반 실시간 맵 편집 | Should | |
| CLI-LAY-009 | Zone별 작업지시서 매핑 및 승인 버전 미리보기 | Should | |

#### 1.3.2 관제 뷰

솔루션 실행 후 "보기" 버튼으로 진입. 관제 서버와 직접 통신.

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| CLI-FLT-001 | World 기반 실시간 2D 맵 (로봇·설비 위치, 상태 시각화) | Must | |
| CLI-FLT-002 | 로봇 목록 및 개별 상태 표시 (배터리, 모드, 현재 Task) | Must | |
| CLI-FLT-003 | 작업(Task/Order) 현황 조회 (진행 중, 완료, 실패) | Must | |
| CLI-FLT-004 | KPI 실시간 대시보드 (Makespan, Utilization, Autonomy) | Must | |
| CLI-FLT-005 | 알람 목록 및 처리 | Must | |
| CLI-FLT-006 | 충전 관리 (배터리 현황, 충전소 가용성) | Must | |
| CLI-FLT-007 | 수동 Task 생성 및 로봇 할당 | Should | |
| CLI-FLT-008 | 트래픽 규칙 설정 UI | Should | |
| CLI-FLT-009 | 특정 로봇 선택 → 주행 뷰로 전환 | Must | |
| CLI-FLT-010 | 되돌아가기 (솔루션 관리 뷰로 복귀) | Must | |

#### 1.3.3 주행 뷰

관제 뷰에서 특정 로봇 선택 후 진입. 해당 주행 서버 또는 시뮬레이션 서버와 직접 통신.

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| CLI-ROB-001 | 로봇 실시간 상태 표시 (위치, 속도, 배터리, 모드, 센서) | Must | |
| CLI-ROB-002 | 현재 진행 중인 Task 및 Execution Plan 표시 | Must | |
| CLI-ROB-003 | 로컬 맵 시각화 (LiDAR 데이터, 장애물, 경로) | Should | |
| CLI-ROB-004 | 수동 제어 UI (조이스틱/방향키 기반 원격 제어) | Must | |
| CLI-ROB-005 | E-Stop (긴급 정지) 버튼 | Must | |
| CLI-ROB-006 | 알람 목록 및 처리 | Must | |
| CLI-ROB-007 | 되돌아가기 (관제 뷰로 복귀) | Must | |

#### 1.3.4 분석 뷰 (Replay / Benchmark / 리포트)

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| CLI-ANA-001 | Run Bundle 목록 조회 및 선택 | Must | |
| CLI-ANA-002 | Replay 실행 (Play/Pause/Step/Fast-forward) | Must | |
| CLI-ANA-003 | Replay 중 맵 위에서 로봇 이동 재생 | Must | |
| CLI-ANA-004 | KPI 리포트 조회 (Makespan, Utilization, Autonomy, 상세 지표) | Must | |
| CLI-ANA-005 | Benchmark: Plugin 조합별 KPI 비교 차트 | Should | |
| CLI-ANA-006 | 알람 트렌드 분석 | Should | |
| CLI-ANA-007 | 작업 트렌드 분석 | Should | |
| CLI-ANA-008 | KPI 리포트 파일 저장 / 인쇄 | Should | |
| CLI-ANA-009 | Event Log 검색 (이벤트 타입, 로봇, 시간 범위 필터) | Should | |

---

### 1.4 관제 서버 (INT-002, INT-004)

#### 1.4.1 World 관리 (INT-002)

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| FLT-WLD-001 | World Pack(IR) 로딩 및 버전 관리 | Must | |
| FLT-WLD-002 | Zone / Constraint / Anchor / Equipment 질의 API | Must | |
| FLT-WLD-003 | Nav Mesh 자동 생성 / Route Graph 로딩 | Must | |
| FLT-WLD-004 | 동적 World 상태 변화 처리 (Event-Sourced) | Must | |

#### 1.4.2 주문 관리 (INT-004)

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| FLT-ORD-001 | Order 수신 (상위 시스템 MES/WMS 또는 상위 시뮬레이션 서버) | Must | |
| FLT-ORD-002 | Order 조회 / 검색 (상태별, 기간별) | Must | |
| FLT-ORD-003 | Order 수동 생성 (API 기반) | Should | |
| FLT-ORD-004 | Order 상태 보고 (상위 시스템으로 결과 전송) | Must | |

#### 1.4.3 작업 관리 (INT-004)

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| FLT-TSK-001 | Mission → Task 자동 변환 및 Orchestrator 실행 | Must | |
| FLT-TSK-002 | Task 할당 (TaskAllocation Plugin) | Must | |
| FLT-TSK-003 | Task 진행 상황 모니터링 | Must | |
| FLT-TSK-004 | Task 취소 / 재할당 | Should | ADR-001: interrupt(Interrupt::CancelTask) 경유 |
| FLT-TSK-005 | 동적 재계획 (장애물/교통 변화 대응) | Must | |
| FLT-TSK-006 | 작업 존 진입 시 Zone에 매핑된 Work Instruction Pack 참조 결정 | Must | |
| FLT-TSK-007 | Humanoid/Mobile-Manipulator의 지시서 다운로드 상태 및 실행 진행률 추적 | Must | |

#### 1.4.4 트래픽 제어 (INT-004)

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| FLT-TRF-001 | Zone 진입/진출 허가 관리 (TrafficManagement Plugin) | Must | |
| FLT-TRF-002 | 충돌 방지 (TrafficManagement Plugin 경유, 사전 예측 기반) | Must | [변경] VDA5050 직접 참조 제거, Plugin 경유로 수정 |
| FLT-TRF-003 | 교통 체증 해소 | Should | |
| FLT-TRF-004 | 엘리베이터/충전기/협소 구간 등 상호배타 자원 예약 및 lease timeout 관리 | Must | |
| FLT-TRF-005 | 교착 상태(Deadlock) 예측: 로봇 간 경로·자원 점유 그래프 분석으로 교착 가능성 사전 탐지 | Must | 교통 체증(FLT-TRF-003)과 별도 문제 |
| FLT-TRF-006 | 교착 상태 해소: 탐지된 교착 상태에 대해 우선순위 기반 양보/우회/재할당으로 자동 해소 | Must | |

#### 1.4.5 충전 관리 (INT-004)

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| FLT-CHG-001 | 배터리 SOC 실시간 모니터링 | Must | |
| FLT-CHG-002 | 자동 충전 스케줄링 (지정 시간 / 자동 / 수시) | Must | |
| FLT-CHG-003 | 충전소 가용성 관리 | Must | |

#### 1.4.6 Replay / Benchmark (INT-002)

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| FLT-ANA-001 | Event Log Append-only 저장 | Must | |
| FLT-ANA-002 | Run Bundle 생성 및 Export | Must | |
| FLT-ANA-003 | Replay 실행 (Event Log + Snapshot 기반 재현) | Must | |
| FLT-ANA-004 | KPI 계산 (Makespan, Utilization, Autonomy) | Must | |
| FLT-ANA-005 | Benchmark: 동일 조건 다른 Plugin 조합 비교 | Should | |
| FLT-ANA-006 | State Time-series 저장 (1Hz 기본, 이벤트 주변 10Hz) | Should | |
| FLT-ANA-007 | 로그 기반 이상 감지: Event Log·State Time-series 분석으로 비정상 패턴(반복 장애, 성능 저하 추세, 경로 이탈 빈도) 자동 탐지 | Should | 규칙 기반 우선, ML 확장 가능 |
| FLT-ANA-008 | 이상 증상 리포트: 탐지된 이상에 대해 발생 조건·영향 범위·권장 조치를 포함한 리포트 자동 생성 | Should | |

---

### 1.5 주행 서버 (INT-003)

#### 1.5.1 위치 인식 (Localization)

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| ROB-LOC-001 | 2D LiDAR 기반 위치 추적 (2D SLAM) | Must | |
| ROB-LOC-002 | IMU + 엔코더 센서 퓨전 | Must | |
| ROB-LOC-003 | 위치 불확실성 처리 및 재추정 | Must | |
| ROB-LOC-004 | 3D LiDAR 기반 위치 추적 (3D SLAM) | Should | Capability 연동: terrain_adaptation 등 |
| ROB-LOC-005 | Visual SLAM (카메라 기반, 조명 불안정·GPS 불가 환경) | Should | Capability 연동: bipedal/quadrupedal_locomotion 등 |
| ROB-LOC-006 | 센서 퓨전 확장 (3D LiDAR + IMU + 카메라 복합) | Should | Capability 연동 |
| ROB-LOC-007 | 반사판(Reflector) 기반 위치 인식: 원통형/평판형 반사판 검출 및 삼각측량 방식 위치 추정 | Must | AGV 산업 현장 표준 방식 |
| ROB-LOC-008 | 반사판 간섭 필터링: 비반사판 물체(금속 구조물 등)에 의한 오검출 필터링 | Must | 현장 필수 |
| ROB-LOC-009 | 반사판+SLAM 융합 위치 인식: 반사판 기반과 SLAM 기반 알고리즘의 병행·전환·융합 | Should | 정확도 향상, 반사판 불충분 영역 보완 |

**우선순위 기준:**
- **Must**: AGV, AMR 등 평면 실내 환경 운용 로봇에 필수
- **Must (반사판)**: AGV 산업 현장에서 반사판 기반 위치 인식은 사실상 표준. SLAM과 병행 지원 필수
- **Should (Capability 연동)**: `quadrupedal_locomotion`, `bipedal_locomotion`, `terrain_adaptation` Capability 보유 로봇에 필수. 비정형 지형, 다층 공간, 조명 불안정 환경

#### 1.5.2 경로 계획

- **AGV**: 관제 서버로부터 Route Graph 기반 경로 수신 → 정밀 경로 추종
- **AMR / Mobile-Manipulator / Humanoid / Quadruped**: 관제로부터 목적지 수신 → 내부 PathPlanning 자율 실행

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| ROB-PLN-001 | 글로벌 경로 계획 (A* 기반 기본 제공) | Must | |
| ROB-PLN-002 | 로컬 경로 계획 (장애물 회피, 근거리 궤적) | Must | |
| ROB-PLN-003 | 동적 경로 재계획 | Must | |
| ROB-PLN-004 | Humanoid / Quadruped: 비정형 지형 적응 경로 계획 | Should | |

#### 1.5.3 안전 감지 (Safety Monitoring)

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| ROB-SAF-001 | 알람 등급 체계: 위험등급(Critical/Warning/Info) 분류, 등급별 대응 정책(정지/감속/알림) 정의 | Must | 개념설계 ROB-CTL-004 보강 |
| ROB-SAF-002 | 모드별 감지 항목 분류: 수동 모드 상시 감지(시스템/통신/온도/배터리/MCU/비상스위치/리소스) + 자동 모드 추가 감지(장애물/범퍼/Fault/도어/네트워크). 감지 항목 목록은 설정 테이블로 관리 | Must | |
| ROB-SAF-003 | 안전 스캐너 영역 동적 제어: 명령 타입/경로/속도/방향/ODS 조건에 따라 안전 스캐너 감지 영역을 런타임에 변경 | Must | AGV/AMR Safety Scanner 필수 |

#### 1.5.4 주행 제어

> 기존 §1.5.3에서 이동. 안전 감지 섹션(§1.5.3) 신설로 번호 변경.

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| ROB-CTL-001 | 키네마틱스 모델 기반 모터 제어 (Single-Steer, Differential, Mecanum) | Must | |
| ROB-CTL-002 | 속도 프로파일 제어 (가속/감속) | Must | |
| ROB-CTL-003 | 긴급 정지 (E-Stop) | Must | ADR-001: Interrupt::EmergencyStop |
| ROB-CTL-004 | 안전 상태 모니터링 (배터리, 센서, 장치) | Must | |
| ROB-CTL-005 | 수동 제어 모드 | Must | |
| ROB-CTL-006 | VDA5050 Order 실행 | Must | |

#### 1.5.5 이송 모듈 제어

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| ROB-ATT-001 | 컨베이어 유닛 제어 | Should | |
| ROB-ATT-002 | 리프트 유닛 제어 | Should | |
| ROB-ATT-003 | 포크리프트 유닛 제어 | Should | |
| ROB-ATT-004 | 로봇 팔 (Manipulation) 제어 인터페이스 | Should | |
| ROB-ATT-005 | Attachment 상태 보고 | Must | |

#### 1.5.6 작업지시서 기반 복합 작업

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| ROB-WI-001 | Task 수신 시 Work Instruction Pack 다운로드 및 해시 검증 | Must | ADR-001: dispatch(TaskSpec) 경유 |
| ROB-WI-002 | 지시서 Step 실행 (이동/인식/조작/확인) | Must | |
| ROB-WI-003 | 진행률, 증빙 데이터, 결과 보고 | Must | |
| ROB-WI-004 | 다운로드 실패/버전 불일치 시 안전 중단 및 재시도 | Must | |

---

### 1.6 주행 시뮬레이션 서버 (INT-003)

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| SIM-001 | 가상 로봇 인스턴스 생성 (주행 서버와 동일 Rust 코드) | Must | |
| SIM-002 | 다수 가상 로봇 동시 실행 (N개) | Must | |
| SIM-003 | Determinism Level 0/1 기반 결정론적 실행 | Must | |
| SIM-004 | Simulation Fidelity 선택 (Low/Medium/High) | Should | |
| SIM-005 | 관제 서버와 VDA5050(MQTT) 프로토콜로 통신 | Must | |
| SIM-006 | 가상 로봇 상태 보고 (RobotStateUpdated) | Must | |
| SIM-007 | 가상 센서 데이터 생성 (LiDAR 포인트 클라우드 등) | Should | |
| SIM-008 | Humanoid / Quadruped 가상 보행 모델 | Should | |
| SIM-009 | Zone 작업지시서 다운로드/실행 시뮬레이션 | Should | |

---

### 1.7 SW 에이전트 (INT-006)

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| AGT-001 | 솔루션 관리 서버와 연결 및 등록 | Must | |
| AGT-002 | 관리 대상 SW 목록·버전 보고 | Must | |
| AGT-003 | 소프트웨어(ZIP) 수신 및 설치 | Must | |
| AGT-004 | 안전 조건 확인 후 업데이트 실행 | Must | |
| AGT-005 | 업데이트 진행 상태 보고 | Must | |
| AGT-006 | SW 실행/정지/재시작 관리 | Must | |
| AGT-007 | 장치 상태 헬스체크 보고 | Should | |
| AGT-008 | 롤아웃 채널(canary / live) 기반 업데이트 대상 그룹 관리 | Should | |
| AGT-009 | 업데이트 후 헬스체크 실패 시 자동 롤백 또는 배포 중단 신호 보고 | Should | |

---

### 1.8 상위 시뮬레이션 서버 (INT-007)

| ID | 요구사항 | 우선순위 | 비고 |
|----|---------|---------|------|
| OSIM-001 | 설정 파일 기반 Order 발생 패턴 정의 | Must | |
| OSIM-002 | 관제 서버 Order Adapter로 Order 발생 및 전송 | Must | |
| OSIM-003 | Order 발생 시나리오 (균일/랜덤/피크 패턴) | Should | |
| OSIM-004 | 물동량 변화 시뮬레이션 (수요 증감) | Should | |
| OSIM-005 | 관제 서버로부터 Order 완료 결과 수신 | Should | |

---

## 2. 비기능적 요구사항 (Non-Functional Requirements)

### 2.1 성능 요구사항

**로봇 규모 정책:**

| 단계 | 동시 관제 대수 | 설명 |
|------|---------------|------|
| MVP 검증 목표 | **100대** | MVP 단계 성능 테스트 및 병목 측정 대상 |
| 단일 인스턴스 설계 목표 | **300대** | 성능 테스트로 검증, 단일 관제 서버 인스턴스 기준 |
| 300대 초과 | **수평 확장** | 관제 서버 다중 인스턴스 + Load Balancer 구성 |

> 아키텍처는 설계 초기부터 수평 확장을 고려하여, 단일 인스턴스 한계 도달 시 구조 변경 없이 스케일 아웃 가능하도록 한다.

**세부 성능 지표:**

| ID | 항목 | MVP 목표 (100대) | 단일 인스턴스 목표 (300대) | 비고 |
|----|------|-----------------|--------------------------|------|
| NFR-PERF-001 | 사용자 요청 응답 시간 | 1초 이내 | 1초 이내 | UI → 서버 Adapter ACK |
| NFR-PERF-002 | 관제 실시간 업데이트 지연 | 100ms 이하 | 100ms 이하 | RobotStateUpdated 이벤트 |
| NFR-PERF-003 | 작업 명령 처리량 | 분당 10,000건 | 분당 30,000건 이상 | TaskAllocation + PathPlanning 합산 |
| NFR-PERF-004 | Event Log 쓰기 처리량 | 미측정 | 초당 10,000 이벤트 이상 | Append-only 쓰기 |
| NFR-PERF-005 | State Time-series 저장 | 100대 × 1Hz | 300대 × 1Hz 기본 | 피크 시 버퍼 전략 병행 |
| NFR-PERF-006 | 시뮬레이션 배속 | 최대 10x | 최대 10x | Low Fidelity 기준 |
| NFR-PERF-007 | 클라이언트 초기 로딩 | 3초 이내 | 3초 이내 | 웹 앱 최초 로드 |

> **MVP 우선 과제:** 100대 시뮬레이션 성능 테스트에서 MQTT 브로커, Event Log I/O, TaskAllocation Plugin 실행 시간의 실제 병목 지점을 측정하고, 이를 근거로 300대 목표의 현실성을 검증한다.

### 2.2 신뢰성 요구사항

| ID | 항목 | 요구사항 |
|----|------|---------|
| NFR-REL-001 | 시스템 가용성 | 연간 99.9% 이상 (24/7) |
| NFR-REL-002 | 관제 서버 이중화 | DB 이중화 구성 권장 |
| NFR-REL-003 | 장애 복구 | 예상 가능한 장애 시 자동 복구 |
| NFR-REL-004 | Graceful Degradation | 로봇 일부 장애 시 나머지로 운영 계속 |
| NFR-REL-005 | Circuit Breaker | 연속 실패 로봇 자동 격리 |
| NFR-REL-006 | Snapshot & Recovery | Snapshot 기반 빠른 상태 복구 |
| NFR-REL-007 | 데이터 백업/복원 | 관제 서버 설정·World Pack·Event Log 아카이브의 백업 및 복원 지원. |
| NFR-REL-008 | 설정 핫리로드 | 관제 서버 운영 중 주요 설정(트래픽 규칙, 충전 정책, Plugin 파라미터) 무중단 반영. |
| NFR-REL-009 | 무정지 운영 | 관제 서버는 계획된 설정 변경·Plugin 교체 시 서비스 중단 없이 운영 가능해야 함. |

### 2.3 보안 요구사항

| ID | 항목 | 요구사항 |
|----|------|---------|
| NFR-SEC-001 | 사용자 인증 | JWT 기반 (OAuth 2.0 / SSO 지원) |
| NFR-SEC-002 | 데이터 전송 암호화 | TLS (모든 네트워크 통신) |
| NFR-SEC-003 | 중요 데이터 저장 | bcrypt (비밀번호), AES-256 (민감 설정) |
| NFR-SEC-004 | 감사 로그 보관 | 최소 6개월 |
| NFR-SEC-005 | 권한 기반 접근 제어 | 역할별 API 엔드포인트 분리 |

### 2.4 사용성 요구사항

| ID | 항목 | 요구사항 |
|----|------|---------|
| NFR-USE-001 | 주요 작업 접근 | 3단계 이내 |
| NFR-USE-002 | 다국어 지원 | 한국어, 영어, 중국어 (실시간 전환) |
| NFR-USE-003 | 크로스 플랫폼 | 태블릿, PC, 최신 웹 브라우저 (Chrome, Edge, Firefox) |
| NFR-USE-004 | 반응형 UI | 태블릿 / 데스크탑 화면 대응 |

### 2.5 유지보수성 요구사항

| ID | 항목 | 요구사항 |
|----|------|---------|
| NFR-MNT-001 | 서버 코드 품질 | Rust clippy 기준 통과, rustdoc 기반 API 문서 자동 생성 |
| NFR-MNT-002 | 버전 관리 | SemVer, 주요 릴리즈 변경 이력 유지 |
| NFR-MNT-003 | Plugin 교체 | Required/Optional Plugin 모두 Core 수정 없이 교체 가능 |
| NFR-MNT-004 | Protocol 교체 | 신규 Protocol Adapter 추가 시 Core 수정 불필요 |

### 2.6 호환성 요구사항

| ID | 항목 | 요구사항 |
|----|------|---------|
| NFR-CMP-001 | 로봇 프로토콜 | VDA5050 3.0, ROS2, Custom |
| NFR-CMP-002 | 하드웨어 센서 | LiDAR (2D/3D), IMU, 엔코더, 초음파 |
| NFR-CMP-003 | 서버 OS | Windows Server 2019 이상, Ubuntu 22.04 이상 |
| NFR-CMP-004 | 로봇 OS | Windows 10 IoT Enterprise LTSC 2021 이상, Ubuntu 22.04 이상 |
| NFR-CMP-005 | 상위 시스템 연동 | 표준 HTTP REST / gRPC 기반 |
| NFR-CMP-006 | Observability | OpenTelemetry 호환, Prometheus 호환 Metrics |
| NFR-CMP-007 | 조합 호환성 | Solution 시작 전 Core / Plugin / Adapter / World Pack 조합의 Compatibility Manifest 검증 필수 |
| NFR-CMP-008 | 작업지시서 호환성 | Work Instruction Pack은 Zone 바인딩, world_pack_hash, Capability 조건과 호환되어야 함 |

### 2.7 결정론 및 재현성 요구사항

| ID | 항목 | 요구사항 |
|----|------|---------|
| NFR-DET-001 | Run Bundle 재현 | 동일 입력 집합 → 동일 Event Log + KPI 결과 |
| NFR-DET-002 | Seed 관리 | Probe Core가 단일 소유, Plugin/Adapter는 Core 제공 RNG만 사용 | [변경] RSOS → Probe |
| NFR-DET-003 | 파생물 비포함 | Nav Mesh 캐시, Viewer 캐시는 world_pack_hash 계산 제외 |
| NFR-DET-004 | sim_time 연속성 | 배속 변경 시에도 sim_time 연속성 유지, wall-time 미의존 |

---

## 3. 제약 사항 (Constraints)

| ID | 제약 사항 | 근거 |
|----|---------|------|
| CON-001 | 언어: Rust 전체 통일 (변경 불가) | 프로젝트 원칙 |
| CON-002 | 관제 서버 DB: PostgreSQL 15+ | INT-001 |
| CON-003 | 로봇 측 RDBMS: SQLite 3 | INT-003 |
| CON-004 | 로봇 측 기록: dot-logger 에 위임한다. **운영 로봇은 로컬 MCAP 블랙박스를 켠다 — Probe 가 요구하는 최소선이며 끌 수 없다.** InfluxDB · 네트워크 전송 같은 추가 출력은 로봇 모델 설정으로 고르며, 그에 드는 자원(CPU · 메모리 · SSD · 망)은 로봇을 만드는 쪽의 책임이다. Probe 는 특정 시계열 DB 를 요구하지 않는다(#543 개정 · 옛 = 로봇 측 시계열 DB: InfluxDB 2.x OSS) | INT-003 · ADR-006 Am.3 |
| CON-005 | Event Log 1차 저장: Append-only 파일 (fdatasync, crash-safe) | INT-002 |
| CON-006 | Event Log 2차 저장: Design Phase에서 확정 (개념설계 기준 TimescaleDB) | INT-002, ADR-003 예정 |
| CON-007 | 로봇 프로토콜: MQTT (VDA5050 3.0) 기본, ROS2/Custom 확장 | INT-003 |
| CON-008 | 인증: JWT 기반, OAuth2.0/SSO 확장 | INT-001 |
| CON-009 | 비밀번호 해싱: bcrypt | INT-001 |
| CON-010 | OTA 서명: Ed25519 (`ed25519-dalek` 크레이트) | INT-001 |
| CON-011 | Observability: OpenTelemetry 호환, Metrics: Prometheus 호환 | INT-002 |
| CON-012 | 배포: 오픈소스, 온프레미스 | 프로젝트 원칙 |

---

## 4. 의존성 (Dependencies)

| ID | 의존 대상 | 영향 | 상태 |
|----|---------|------|------|
| DEP-001 | VDA5050 3.0 스펙 | 로봇 프로토콜 Adapter 구현 기준 | 확정 |
| DEP-002 | MQTT 브로커 (rumqttd 내장 기본 / 외부 옵션) | 관제↔로봇 통신 인프라 | 확정 |
| DEP-003 | OpenTelemetry 생태계 | Observability 구현 기준 | 확정 |
| DEP-004 | Prometheus | Metrics 수집·조회 | 확정 |
| DEP-005 | CAD(DXF/DWG) 파서 | 레이아웃 관리 (SOL-LAY-001) | DXF: Rust 오픈소스 라이브러리 우선. DWG: 독점 포맷, Rust 라이브러리 1개뿐 — Design Phase에서 실현 가능성 검토 |

---

## 5. 용어 정의 (Glossary)

> `02_project_definition/domain_glossary.md` 참조 (39개 용어, 10개 약어, 8개 도메인 규칙)

---

## 6. 가정 (Assumptions)

| ID | 가정 | 영향 | 검증 필요 여부 |
|----|------|------|---------------|
| ASM-001 | 현장 네트워크는 로봇↔관제 서버 간 100ms 이하 지연 보장 | NFR-PERF-002 | Yes |
| ASM-002 | CAD(DXF/DWG) 파일은 2D 평면도 기반 (3D 모델 직접 임포트 불가). DXF를 1차 지원 포맷으로, DWG는 2차(선택적) 지원으로 한다 | SOL-LAY-001 | No |
| ASM-003 | MQTT 브로커는 기본 내장(rumqttd), 외부 브로커(EMQX 등)도 옵션으로 지원 | DEP-002 | No |
| ASM-004 | MVP에서 100대 동시 시뮬레이션 성능 검증 후 300대 목표 현실성 판단 | NFR-PERF-* | Yes |

---

## 7. 미확정 사항 (Open Questions)

| ID | 항목 | 질문 | 담당 | 상태 |
|----|------|------|------|------|
| OQ-001 | Event Log 2차 저장소 | TimescaleDB vs 대안 비교 (Design Phase ADR-003) | Joint | Deferred |
| OQ-002 | 서버 프레임워크 | Axum 확정 여부 (Design Phase tech_stack.md) | Joint | Deferred |
| OQ-003 | 맵 렌더링 엔진 | OpenLayers 확정 여부 (Design Phase) | Joint | Deferred |
| OQ-004 | 프론트엔드 스택 | WebAssembly + Web 프레임워크 선정 (Design Phase) | Joint | Deferred |
| OQ-005 | 서버 간 통신 프로토콜 | gRPC vs 대안 (Design Phase) | Joint | Deferred |

---

## 8. 근거 / 출처 (Evidence & Sources)

| ID | 근거 | 출처 문서 | 비고 |
|----|------|----------|------|
| SRC-001 | 기능 요구사항 원문 | 개념설계 V1.5 §13 | 126건 이관 |
| SRC-002 | 비기능 요구사항 원문 | 개념설계 V1.5 §14 | 7개 카테고리 이관 |
| SRC-003 | RobotAdapter Trait 변경 | ADR-001 | dispatch/interrupt 이원 구조 |
| SRC-004 | Capability 모델 변경 | ADR-002 | 동적 HashSet + Well-Known 상수 |
| SRC-005 | VDA5050 직접 참조 제거 | INT-004, session_2026-03-30_002.md | Protocol-Agnostic 원칙 |
| SRC-006 | RSOS → Probe 명칭 변경 | session_2026-03-30_002.md | 약어 폐기 |
