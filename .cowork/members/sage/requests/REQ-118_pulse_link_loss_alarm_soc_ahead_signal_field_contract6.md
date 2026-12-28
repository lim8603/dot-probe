# REQ-118 Pulse — 브로커 끊김 알람 · 계약 6 · 무선 필드 · 끊김 드릴 · 충전 SoC 앞섬

| 항목 | 내용 |
| --- | --- |
| 요청자 | Pulse #462 (요청 파일 = 메인 #463) |
| 범위 | Pulse 커밋 11 개: `477645b0`(#453 명단의 로봇별 시작 배터리) · #459 `8ee2bd1a` · `715aa999` · `c3642899` · `43436965` · `0efa3a9f` · `8836a77f` · `4242c9c5` · #462 `76e8d01a` · `2de1f8af` · `4b6590d5`. 경로 = `core/probe-robot/src/{alarm,charge_progress,health}.rs` · `core/probe-runtime/src/process.rs` · `servers/robot/**` · `servers/robot-sim/**` · `plugins/devices/bms/probe-device-bms-virtual/**` · `proto/` 계약 6 · `deploy/drills/{link_loss_drill,signal_field}.py` · `deploy/robot-sim/signal-dev.toml` · `deploy/seed-protocol-port.ps1` |
| 렌즈 | 정확성 · 무언정지(끊김 · 충전 감시가 알람 없이 서는 자리) · 안전(끊긴 로봇 · 충전 중 판정) · 계약 호환(계약 6 의 옛 로봇 · 옛 관제) |
| 배경 | 보고서는 요청 하나에 하나 — 같은 회차의 REQ-117(Forge) · REQ-119(Lux)와 따로 쓴다. Pulse 가 적은 의심: ① 가상 BMS 가 읽기 간격의 SoC 변화로 낸 전류와 안전 스레드가 표본 간격으로 적분한 전하가 어긋나, `capacity_ah` 를 준 모델에서 `CHARGE_SOC_AHEAD` 오탐이 나는가(용량을 준 판은 아직 없다) ② `ServiceDemand` 에서 SocAhead 를 `CalibrationInvalid` 로 바꾼 것이 진행 fault 를 기대하는 소비처를 놓쳤나 ③ E 끊김 드릴의 무언정지 판정(정지 뒤 마지막 알람부터 조용한 시간)이 오탐 · 누락 없이 맞는가. 메인이 덧붙임: ④ `4b6590d5` 한 창 유지가 진짜 튐이 끝난 뒤 알람을 한 창 더 세워 두는 것이 의도와 맞는가 ⑤ 브로커 끊김 3 s(`8ee2bd1a`)와 상태 프레임을 쌓지 않음(`715aa999`)이 다시 붙을 때 마지막 작업 보고(계약 6)를 잃지 않는가. 확인 = Pulse clippy `-D warnings`(probe-robot · probe-runtime · bms-virtual · robot · robot-sim) · fmt · 단위(probe-robot 713 · probe-runtime 361 · bms-virtual 14 · robot lib 352) · E 드릴 장면 1 PASS(장면 2 – 5 는 드릴 준비 결함으로 무효) · 메인 WSL 전체 게이트(#463). |
| 기준점 | `01adc6b7` |
