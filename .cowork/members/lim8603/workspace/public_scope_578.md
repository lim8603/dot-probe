# 공개 전 최소선 (Forge #578 · 2026-12-19 · Master 결정 · task_registry.md 에서 뽑음)

**결정(Master #578 「그렇게 하자. 공개까지 가장 빠른 길을 선택하겠지만, 최소한 해야할껀 다 하고 공개하자」)** — 계약을 깨는 변경은 공개 전(정리 기준 「출시 전 호환 경로는 지운다」가 출시 전에만 성립 · Master 「계약을 바꾸는 큰 일은 공개 전에」) · 큰 기능은 **계약 모양(proto 칸 · 계약 판 · 저장 키 · 칸의 뜻)만 공개 전에 확정**하고 동작 구현은 공개 뒤 · 계약 판은 공개 전에 한 판으로 접는다.

분류 근거 = 계약 변경 조사(서브에이전트 Sonnet · Task 문서 · ADR · 원장 근거 · 코드 · proto 는 열지 않음 · 착수 때 코드로 다시 확인): 깨는 변경 3 · 확장 28 · 무관 26 · 판단 불가 36(대부분 설계 없는 장기 MS).

분류 = 공개 전환 자체 · 공개 전 · 구현(끝까지) · 공개 전 · 계약 모양(모양만 · 구현은 뒤) · 공개 전 · 점검(거취만 정함) · 공개 뒤.

| Task | 상태 | MS | 제목 | 분류 | 근거 |
|---|---|---|---|---|---|
| TASK-262 | In Progress | MS-005 | 코드 다이어트 2 차 (죽은 코드 · 중복 · 출시 전 호환 경로 · 드문 순서 처리 정리 · 동작 불변) | 공개 전 · 구현 | S3 합치기 → S4 결정 실행(F14 계약 판 사다리 접기 = 깨는 변경 · A8) → S5 Sage 리뷰 |
| TASK-207 | In Progress | MS-010 · MS-005 | 로봇 누적 데이터 (라이프타임 카운터) | 공개 전 · 구현 | S25 리뷰 005 처리 · D9 Solution 결함 · 카운터 행 유실(데이터)에 닿는 반쯤 된 일 |
| TASK-261 | Planned | MS-005 | 재시작 때 관제가 로봇이 받은 경로를 되찾는다 (로봇이 남은 허가의 노드를 보고) | 공개 전 · 구현 | 로봇 상태에 남은 허가 노드(확장 · 모르면 지금 동작) · 계약 판을 올리면 F14 접기와 한 판으로 |
| TASK-233 | Planned | MS-005 · MS-008 | 관제가 로봇을 불변 id 로 페어링한다 (시리얼은 표시) | 공개 전 · 구현 | 깨는 변경 = 로봇 열쇠 시리얼 → 불변 id · 저장 행 이동(TASK-233.md:22-26) |
| TASK-192 | Planned | MS-007 · MS-005 | 서버 발 문구 다국어화 (ADR-076) | 공개 전 · 구현 | 있던 칸의 뜻 변경 = 서버 오류 문장 한국어 → 영문 · 시드 라벨 |
| TASK-215 | In Progress | MS-005 | 배정 대기 주문의 우선순위 · aging · 충전 조기 종료 | 공개 전 · 계약 모양 | 무시되던 `priority` 가 효력을 가짐 · 칸의 뜻을 문서 · 판으로 고정 · 구현은 공개 뒤(순서 = TASK-212 S1 뒤) |
| TASK-134 | In Progress | MS-015 | 교통 정책 구현 — 창 갱신 · 노드 · 링크 자원 · 교차로 · 주행 그림자 · 양보 · 링크 회피 (ADR-103) | 공개 전 · 계약 모양 | T7 거리 기준 해제 = 옛 로봇이 모르면 위험한 확장 · 계약 모양(칸 · 판)만 공개 전 · 나머지 T 조각과 구현은 공개 뒤 |
| TASK-143 | Planned | MS-005 | Capability 정량 매칭 (Capacity/Attribute) | 공개 전 · 계약 모양 | 무시되던 `parameters` 가 정량 매칭 입력이 됨(ADR-002 #083) · 칸의 뜻 고정 · 구현은 공개 뒤 |
| TASK-144 | Planned | MS-005 | 크로스맵 미션 디스패치 결선 (ResourceLease{Elevator}·Pose.z/map_id) | 공개 전 · 계약 모양 | `Pose.z` · `map_id` = 옛 쪽이 모르면 다른 맵 좌표로 오해 · 계약 모양만 공개 전 |
| TASK-219 | Planned | MS-005 | 다중 적재 (한 로봇에 짐 둘 이상 · 슬롯별 적재 현황) | 공개 전 · 계약 모양 | 깨는 변경 = 짐 기억 · 주문 · 완료 보고를 짐마다로(설계 전) · 계약 모양만 공개 전 · 구현은 공개 뒤 |
| TASK-146 | Planned | MS-005 | 스텝 모델 그래프 확장 (분기·동기·보상) | 공개 전 · 점검 | 새 `StepKind` 를 모르는 옛 쪽이 조용히 오동작할 위험 → 모르는 값 거절 규칙만 공개 전에 확인 |
| TASK-223 | Planned | MS-005 · MS-007 | 충전 규격으로 충전기와 로봇 모델을 맞추기 | 공개 전 · 점검 | 필수 칸 `connector_type` · `supported_voltage_v` 거취 미정 · 지우면 깨는 변경 → 공개 전에 거취만 정함 |
| TASK-229 | Planned | MS-006 · MS-007 | 모델별 접근 · 게이트 정밀화 | 공개 전 · 점검 | 이미 나간 `wait_models` 꼴을 다시 볼 수 있음 → 공개 전에 바꿀지만 정함 |
| TASK-251 | In Progress | MS-005 | 무선 끊김 결함 고침 · 신호강도 보고와 음영 지역 지도 (ADR-110) | 공개 뒤 | 무선 끊김 · 계약(판 6)은 이미 들어감 · 남은 것은 알람 · REST · 화면 |
| TASK-210 | In Progress | MS-006 | 주행 시뮬레이션 서버 (가상 로봇 N대 · ADR-070 단계 C) | 공개 뒤 | 주행 시뮬 서버 S2 기동 · S3 규모 |
| TASK-213 | In Progress | MS-006 | 가상 장치 원인 주입 · 고침 (ADR-093 B) | 공개 뒤 | 장치 원인 주입 · S2 시나리오 연결(TASK-211 필요) |
| TASK-220 | In Progress | MS-006 | 규모별 리허설 현장 (50 · 100 · 200 · 300 대 합성 현장) | 공개 뒤 | 규모별 리허설 · 300 대 기준선은 다이어트 뒤 · 배속 판정 → TASK-255 |
| TASK-242 | In Progress | MS-007 | 관제 콘솔 실시간 화면 300 대 규모 대응 — 300 대 현장 · 녹화 재생 시험대 · 페이지 수명 누적 · 렌더 범위 | 공개 뒤 | 300 대 콘솔 · S3 변경분 프레임은 필요할 때만(계약 변경이 되면 그때 판) |
| TASK-258 | In Progress | MS-007 | 되감기 메모리 방식 옵션 (최근 H 시간 = Redis · 오래된 구간 = 파일 · ADR-111) | 공개 뒤 | 되감기 메모리 방식 옵션 · S1 콘솔 몫 남음 · 기능 추가 |
| TASK-201 | In Progress | MS-008 · MS-007 | 로봇 ↔ 운반물 참조 (ADR-086) | 공개 뒤 | 운반물 참조 · S4 – S7 = 선택 칸 + 검사 + 화면(확장) |
| TASK-259 | In Progress | MS-010 · MS-005 | dot-logger 반입 (로봇 쪽 기록 · 블랙박스) | 공개 뒤 | dot-logger 반입 · 착수 조건 = dot-logger TASK-026 |
| TASK-236 | In Progress | MS-015 | 교통 케이스 카탈로그 — 케이스 번호 · 이름 · 그림 · 처리 층 · 재현 시험 · 빈도 | 공개 뒤 | 교통 케이스 카탈로그 · 장기 |
| TASK-237 | In Progress | MS-015 | 빠른 교통 시험대 — 시드 그래프 위 가상 로봇 · 시뮬레이션 시계 · 고리 자동 판정 | 공개 뒤 | 교통 시험대 · 장기 |
| TASK-239 | In Progress | MS-015 | 작업을 마친 로봇의 대기 노드 이동 · 기종별 대기 자리 (ADR-104) | 공개 뒤 | 대기 노드 이동 · S5 확인만 남음(시험대 장면 필요) |
| TASK-238 | In Progress | MS-016 | 시간 기반 경로 비용 · 예상 완료 시간 배정 · 실측 보정 | 공개 뒤 | 시간 기반 경로 비용 · 실측 보정 남음 |
| TASK-040 | Planned | MS-004 | Hybrid A* Planner (Dubins/RS 모션 모델, 비홀로노믹 글로벌 플래너) | 공개 뒤 | 로드맵 |
| TASK-041 | Planned | MS-004 | 드라이브 타입별 PathPlanner | 공개 뒤 | 로드맵 |
| TASK-099 | Planned | MS-004 | AlgorithmThread → tokio task 전환 확인/리팩터링 | 공개 뒤 | 로드맵 |
| TASK-145 | Planned | MS-005 | PayloadInstance task-completion 이벤트 갱신 | 공개 뒤 | 로드맵 |
| TASK-217 | Planned | MS-005 | 운반물 판정 사다리 배선 (ADR-035 L1 · L2) | 공개 뒤 | 로드맵 |
| TASK-248 | Planned | MS-005 | Cargo 피처 정리 (줄이기 · 이름 · 숨은 피처) | 공개 뒤 | 로드맵 |
| TASK-228 | Planned | MS-005 · MS-006 | 구역 속성 · 포트 점유 (정책) | 공개 뒤 | 로드맵 |
| TASK-216 | Planned | MS-005 · MS-008 | 설비 규약 실행 후속 (ADR-085) | 공개 뒤 | 로드맵 |
| TASK-218 | Planned | MS-005 · MS-008 | 운반물 신원 추적 (개체 id · 스캔) | 공개 뒤 | 로드맵 |
| TASK-052 | Planned | MS-006 | Three-Tier 시뮬레이션 엔진 (SimulationFidelity Low/Medium/High) | 공개 뒤 | 로드맵 |
| TASK-053 | Planned | MS-006 | Event Log 이벤트 인덱스 (TimescaleDB · 구 「3계층 파이프라인」) | 공개 뒤 | 로드맵 |
| TASK-054 | Planned | MS-006 | Run Reproduction (RunBundle 재실행 · 구 「Replay 엔진」) | 공개 뒤 | 로드맵 |
| TASK-055 | Planned | MS-006 | Benchmark 비교 (Plugin 조합별 KPI) | 공개 뒤 | 로드맵 |
| TASK-142 | Planned | MS-006 | VDA5050 3.0 어댑터 실기능 (factsheet·zones·supportedZones·loads·battery-rich) | 공개 뒤 | 로드맵 |
| TASK-163 | Planned | MS-006 | 가상 로봇 화면 | 공개 뒤 | 로드맵 |
| TASK-164 | Planned | MS-006 | 가상 환경 화면 — 세계 결함 주입 (B21) | 공개 뒤 | 로드맵 |
| TASK-211 | Planned | MS-006 | 현장 시뮬레이션 시나리오 실행기 + 합격 시나리오 (ADR-093) | 공개 뒤 | 로드맵 |
| TASK-255 | Planned | MS-006 | 생산 계획에서 최적 로봇 대수를 찾는 시뮬레이션 (대수 산정 판) | 공개 뒤 | 로드맵 |
| TASK-212 | Planned | MS-006 · MS-008 | 주문 시뮬레이터 — 피크 · 수요 변화 · 상위 오동작 주입 (ADR-093 A · G) | 공개 뒤 | 로드맵 |
| TASK-061 | Planned | MS-007 | 주행 뷰 (로봇 상태, 수동 제어, E-Stop) | 공개 뒤 | 로드맵 |
| TASK-062 | Planned | MS-007 | 분석 뷰 (Replay, Benchmark, Event Log 검색) | 공개 뒤 | 로드맵 |
| TASK-063 | Planned | MS-007 | WASM 통합 (probe-world, probe-event) | 공개 뒤 | 로드맵 |
| TASK-105 | Planned | MS-007 | 키오스크 뷰 (구역별 대형 스크린, 전체화면, 자동 새로고침) | 공개 뒤 | 로드맵 |
| TASK-106 | Planned | MS-007 | 관제 라이브 뷰 (WebRTC 플레이어 컴포넌트, 온디맨드 영상) | 공개 뒤 | 로드맵 |
| TASK-122 | Planned | MS-007 | 반사판 맵핑 도구 (Initial Mapping + Manual Mapping 워크플로우) | 공개 뒤 | 로드맵 |
| TASK-191 | Planned | MS-007 | 자가 등록 + 관리자 활성화 | 공개 뒤 | 로드맵 |
| TASK-150 | Parked | MS-008 | 배포 개방성 설계 | 공개 뒤 | 보류 · B · C 안은 내장 서명 키를 바꿈 → 재개 때 판단 |
| TASK-198 | Planned | MS-008 | 에이전트 파일 채널 (배포 · 수집 · 자리 선언) | 공개 뒤 | 로드맵 |
| TASK-197 | Parked | MS-008 · MS-005 | 에이전트 = 수행자 (표준 동작 · 얼림) | 공개 뒤 | 보류 중 |
| TASK-068 | Planned | MS-009 | FourWheelSteer IK/FK | 공개 뒤 | 로드맵 |
| TASK-069 | Planned | MS-009 | WheelVelocities::FourWheelSteer (4×steering + 4×drive = 8채널) | 공개 뒤 | 로드맵 |
| TASK-070 | Planned | MS-009 | EccentricLift 기구학 | 공개 뒤 | 로드맵 |
| TASK-071 | Planned | MS-009 | PostureController | 공개 뒤 | 로드맵 |
| TASK-072 | Planned | MS-009 | 가변 휠베이스 + 장애물 극복 시퀀스 | 공개 뒤 | 로드맵 |
| TASK-073 | Planned | MS-009 | Quadruped 보행 모델 | 공개 뒤 | 로드맵 |
| TASK-074 | Planned | MS-009 | 보행 패턴 생성기 (Gait Generator) | 공개 뒤 | 로드맵 |
| TASK-075 | Planned | MS-009 | 지형 적응 발끝 궤적 (Foot Trajectory Planning) | 공개 뒤 | 로드맵 |
| TASK-076 | Planned | MS-009 | Quadruped 자세 안정화 (Balance Controller) | 공개 뒤 | 로드맵 |
| TASK-077 | Planned | MS-009 | Humanoid 상체+하체 관절 기구학 (20+ DOF) | 공개 뒤 | 로드맵 |
| TASK-078 | Planned | MS-009 | Bipedal 보행 (ZMP / Capture Point 기반) | 공개 뒤 | 로드맵 |
| TASK-079 | Planned | MS-009 | Manipulation 기구학 (양팔 작업 공간) | 공개 뒤 | 로드맵 |
| TASK-080 | Planned | MS-009 | MS-009 통합 테스트 + FleetInterfacePort 연동 | 공개 뒤 | 로드맵 |
| TASK-090 | Planned | MS-011 | FleetInterfacePort 확장 (양방향 전체) | 공개 뒤 | 로드맵 |
| TASK-091 | Planned | MS-011 | HmiRemotePort (주행 UI 통신, 현장 엔지니어용) | 공개 뒤 | 로드맵 |
| TASK-092 | Planned | MS-011 | HmiPanelPort (물리 패널 / 터치 LCD / 더미) + 우선순위 규칙 | 공개 뒤 | 로드맵 |
| TASK-093 | Planned | MS-011 | ServicePort 정의 + probe-service-opcua 참조 구현 | 공개 뒤 | 로드맵 |
| TASK-094 | Planned | MS-011 | FacilityPort 정의 + probe-facility-door-plc 참조 구현 | 공개 뒤 | 로드맵 |
| TASK-095 | Planned | MS-011 | 간이 상위 시스템: probe-mcs-builtin-simple + probe-wms-builtin-simple | 공개 뒤 | 로드맵 |
| TASK-096 | Planned | MS-011 | 알고리즘 외부 제공 SDK (4 Tier: Rust / DynLib / WASM / gRPC) | 공개 뒤 | 로드맵 |
| TASK-097 | Planned | MS-011 | VideoStreamPort (RTSP + WebRTC 온디맨드) | 공개 뒤 | 로드맵 |
| TASK-098 | Planned | MS-011 | MS-011 통합 테스트 (통신/서비스/시설/영상 전체 플로우) | 공개 뒤 | 로드맵 |
| TASK-111 | Planned | MS-011 | MotorControlUnitPort (MCU CANOpen 다채널) | 공개 뒤 | 로드맵 |
| TASK-112 | Planned | MS-011 | CctvPort PTZ 제어 (Pan/Tilt/Zoom, Modbus TCP 서보) | 공개 뒤 | 로드맵 |
| TASK-042 | Planned | MS-012 | 2D LIO (라인 피처 + IMU 사전적분 + 비선형 최적화) | 공개 뒤 | 로드맵 |
| TASK-043 | Planned | MS-012 | 3D LIO (2D LIO + 3D 포인트 클라우드 확장) | 공개 뒤 | 로드맵 |
| TASK-113 | Planned | MS-012 | FAST-LIO2 Plugin 통합 (ikd-tree, 실시간 포인트 맵) | 공개 뒤 | 로드맵 |
| TASK-114 | Planned | MS-012 | Voxel-SLAM Plugin 평가 (완전 SLAM — 루프클로저 + relocalization 내장) | 공개 뒤 | 로드맵 |
| TASK-115 | Planned | MS-012 | Relocalization 서비스 (맵 전환 + 퇴화 환경 복구) | 공개 뒤 | 로드맵 |
| TASK-116 | Planned | MS-012 | MS-012 통합 테스트 | 공개 뒤 | 로드맵 |
| TASK-156 | Planned | MS-012 | 로봇↔CAD 프레임 정합 (N-점 대응 SE(2) 강체변환) | 공개 뒤 | 로드맵 |
| TASK-117 | Planned | MS-013 | SensorSimPlugin trait 정의 + IdealLiDARSimPlugin | 공개 뒤 | 로드맵 |
| TASK-118 | Planned | MS-013 | 레이캐스팅 엔진 (World Model IR → 이상적 포인트 클라우드) | 공개 뒤 | 로드맵 |
| TASK-119 | Planned | MS-013 | 데이터 수집 프로토콜 + 학습 파이프라인 구조 | 공개 뒤 | 로드맵 |
| TASK-120 | Planned | MS-013 | LivoxMID360SimPlugin (학습 기반 raydrop/intensity/noise) | 공개 뒤 | 로드맵 |
| TASK-121 | Planned | MS-013 | MS-013 통합 테스트 (Tier 3 → FAST-LIO2 입력 검증) | 공개 뒤 | 로드맵 |
| TASK-135 | Planned | MS-015 | 이동 중 재계획 + route progress 추적 (re-plan on block/world change) | 공개 뒤 | 이동 중 재계획 · 교통 정책 뒤 |
| TASK-254 | Planned | MS-015 · MS-006 | 사람 개입으로 끝나는 상황 줄이기 (정책 빈틈 · 배치 규칙 · 기계 검사) | 공개 뒤 | 로드맵 |
