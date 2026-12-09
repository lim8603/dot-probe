# TASK-213 — 가상 장치 원인 주입 · 고침 (ADR-093 B)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#352)** — Master 「권고대로」 MS-006 은 213 먼저 · S4 Done(#353 `5c541454`) · S0 계약 Done(#352 · `TASK-213_S0_contract.md` · ADR-101) · **S1 Done #354**(Pulse ⑪ – ⑬ merge `fef5e804` · `9855e3a4` · `cd7c9662` — 가상 장치 원인 · 입구 · 용착 감시 · `fleet_link_lost` 루프백) · 다음 = S2 시나리오 연결(TASK-211 시간표) · 〔#290〕 이월 B99 승격 |
| 담당 | 계약 = Forge + Sage(메인) · 가상 장치 입력 = Pulse · 화면 = Lux(TASK-163) |
| Milestone | MS-006 |
| Intent | INT-003 |
| 의존 | 가상 장치(`plugins/devices/*-virtual` · 있음) · 시간표 주입 = TASK-211 · 여러 대 = TASK-210 |
| 근거 | 이월 B99(Master 「시뮬레이션에서는 이런 걸 실험 기능으로 만들어야 하고, 물리적 원인이라면 고쳐 줘야 함」 · Pulse #251) · [ADR-093](../../03_design_artifacts/adrs/ADR-093_Site_Simulation_Stands_In_For_A_Field_Pilot.md) D2 · D3 B · ADR-079(알람 해제 조건) · ADR-090(기동 관문) · PROP-007 |


> **#545 번호 다시 매김 — 끝난 조각까지(Master 「이미 지나간것도 고쳐놓고」)** — 옛 S1a = **S4**. 커밋 메시지 · 세션 로그 · 리뷰 · 요청서는 옛 이름 그대로다(기록).

## 1. 목표

- 운전 중 가상 장치에 **원인**을 넣고, 「고치는」 조작으로 원인을 걷는다. 판정 = 로봇이 정의된 안전 상태로 멈춤 · 알람 원천 ·
  해제 조건대로 · 고친 뒤 리셋으로 복귀 · 주문은 예외 대기로.
- 주입은 **가상 장치의 입력**으로만 한다(ADR-093 D2). 관제 · Solution 안에 「고장 흉내」 경로를 두지 않는다.

## 2. 주입 대상 (#352 ADR-101 — 로봇 몸 안의 원인만)

E-Stop 누름 · 센서 자체 고장(장애물 없이 필드 침범 · 인지 대상) · 브레이크 고장 · BMS 이상 · 접촉기 · 통신 끊김 · 장치 무응답 · 로봇의 리셋 버튼.
**세계의 원인은 TASK-164(가상 환경)로 옮겼다** — 이재 중 설비 실패(PIO 무응답 · 신호 끊김 — 이월 B106) · 늦은 설비 응답(B105 이웃) · 장애물 · 사람 ·
문(ADR-101 D1 · D2). 입구 = `robot-sim-serve` 의 HTTP(관제 전용 토큰 · Developer/Administrator · `robot-serve` 엔 두지 않음 — D5). 고침 ≠ 리셋(D6).
사전 조사(#352): 운전 중 입구 없음 · `factory.rs` 가 `PanelButton`(:784) · `Tilt`(:792) 핸들을 버려 가상 로봇은 E-Stop 뒤 돌아올 길이 없다 → S1 에서.

## 3. 계획 초안 (조각)

- **S0 계약** — 시뮬레이터 조작 포트(메인 몫 · ADR-101 D5): 대상(로봇 id · 장치) · 원인 어휘 · 고침 · 리셋 · 시나리오 시간표에서의 표기.
  로봇 한 대 = `robot-sim-serve --robots 1` — TASK-210 S2 를 기다리지 않는다.
- **S1 가상 장치 입력** — ✅ Done #354(Pulse ⑪ – ⑬ merge `fef5e804` · `9855e3a4` · `cd7c9662`) — Pulse 몫(장치마다 원인 입력 · 고침). #291 받음 = 인지 대상 주입 → 로봇 **Caution**(감속 · 경광 · 소리 — ADR-079 Am.2) · 지금 `control_thread.rs` 가 인지 출력을 읽고 버린다 → 출력 구현도 Pulse.
  - **#353 Pulse 구현** — ① `2e769cdf` `PERCEPTION_UNRESPONSIVE`(Warning · 인지 주기 5 번 · 최소 1 s 완료 없음 · 계속 주행) ② `7c9d65c5` 장치 작업 Error = 느린 재접속(ADR-006 Am.2 · 메인 판정) — ①② merge `31e248fb` ③ `5a2acebb` 가상 장치 원인 핸들(새 크레이트 `probe-device-link-virtual` = 무응답 · 끊김 · 장치별 = 스캐너 E-Stop · 필드 / 브레이크 고착 / 접촉기 용착 / BMS 결함 / 스위치 레버 / 패널 버튼 · 기울기) · 조립이 `Causes` 를 내줌 · `CauseBoard`(이름별 · 다시 걸면 바꿈 · 고침 · 리셋 = 패널 버튼 300 ms) · 원인별 시험(조립된 로봇) ④ `5b9d6a0b` `robot-sim-serve` 입구(계약 §1 · §2).
  - **계약과 다른 점 · 남김** — `device` = 모델 파일의 장치 **id**(`GET /robots` 의 `devices` 가 목록) · `ROBOT_SIM_HTTP_ADDR=off` = 입구 없이(측정 · 입구가 필요 없는 시험 — 인증 없는 경로가 아니라 입구가 없음) · TLS = `PROBE_TLS_CERT` · `KEY`(평문은 `insecure-plaintext` 빌드만 · 스택이 넘김) · ~~`fleet_link_lost` 미구현~~ → **⑬ #353**: `robot-sim-serve` 가 루프백 브로커마다 TCP 중계(같은 호스트 · 다른 포트 — 로봇 TLS 가 다이얼한 호스트 이름으로 인증서를 검증) · 원인이 서면 이어진 연결을 끊고 새 연결은 받자마자 닫음 · 원격 브로커 로봇 = 409(메인 받음) · `tilt` = 운전 중 판정 없음(기동 브레이크 시험만 읽음) · ~~접촉기 용착은 운전 중 아무도 모른다~~ → **⑫ #353 merge `9855e3a4`**: `open_request` 모델은 전체 정지의 차단을 지켜봐 2 s 넘게 닫히면 `CONTACTOR_WELD_DETECTED`(ADR-079 Am.5 예외 둘) · 브레이크 고착 = Critical 래치(고침 뒤에도 재기동만 · 한 대 재시작 = ADR-070 결정 16 · 뒤로).
- **S2 시나리오 연결** — TASK-211 시간표로 주입 · 판정.
- **S3 화면** — 가상 로봇 화면(TASK-163)에서 주입 · 고침.
