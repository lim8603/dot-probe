# REQ-081 기동 때 주 컨택터 시험(`open_request`)

| 항목 | 내용 |
| --- | --- |
| 요청자 | 주 세션 #315 |
| 범위 | 아직 어느 요청에도 들지 않은 코드 커밋 전부(`2b6e365e..38ca7e48`, 문서 커밋 제외) = **Pulse** `8ac1d029`(TASK-206 S3 — `main_contactor = "open_request"` 의 기동 거절을 걷음 · `main_contactor_reclose` 필수 · 판정 사슬 `MainOpenCheck`(장치 → 자체 시험 → 주 컨택터 → 브레이크 체결 → 해제 시험) · 처음 열림 = 합격 · 처음 도통 = 차단 요청 `boot_cut` → 열림을 보면 거둠 · 요청 뒤 2 s 도통 = `CONTACTOR_WELD_DETECTED` + 기동 불합격 · 주 컨택터 뒤 장치의 첫 응답 시한을 마지막으로 붙은 때부터 · 가상 컨택터 `main_welded` · 가상 모델 `open_request` + `plc_auto`) — merge `565c1b32`(S4 커밋 둘은 REQ-080 범위) |
| 렌즈 | (Pulse 렌즈) ① 「열림 = `Open` · `PreCharging`」 · 「도통 = `Closed` · `Welded`」 · 그 밖(`Opening` · `Fault`)은 기다림만 — `Fault` 가 오래 서면 기동이 기다린다(그 원인 코드는 선다) ② 뱅크 끊김 때 시한 다시 ③ `boot_cut` 이 `main_cut_wanted` 의 해제 세대 규칙보다 먼저 ④ 시한 2 s 잠정 ⑤ 웜 재기동에서 주 컨택터 뒤 장치가 응답한 뒤 끊기면 그 장치의 통신 끊김 코드가 잠깐 선다(전체 정지 차단과 같은 기존 동작). (메인 렌즈) ⑥ `boot_cut` 은 ADR-079 Am.5 의 「전체 정지일 때만 차단 요청」에 대한 유일한 예외 — 기동 시험 밖에서 켜질 길이 없는가 · 프로세스 종료 · 패닉 때 거두지도 요청하지도 않는다는 Am.5 규칙과 맞는가 ⑦ `manual_reset` 모델에서 원격 재기동 뒤 사람이 오기 전까지 `CONTACTOR_MAIN_OPEN`(Danger)로 서는 것 ⑧ 「한 번이라도 열림을 보면 합격」이 콜드 부팅의 열림(전원 인가 전)과 차단 요청 뒤의 열림을 같은 것으로 읽는 것(Master #316 「일부러 리셋 두번은 하지 않았어」 — 결정 그대로인가) |
| 배경 | ADR-090 D3-1 「구현한다 · 모델 옵션」(Master #316) · 구현 기록 #315 · D6-1 문구 「마지막으로 붙은 때부터」 · ADR-079 Am.5 예외 한 줄(#315). Pulse 게이트 = Windows clippy 0 · 로봇 쪽 1,798 · RT PC `8ac1d029` fmt · clippy 셋 0 · 1,784 · 실패 0. Pulse 미확인 = `fleet_port_work.rs` `a_host_short_of_memory_is_reported_to_the_fleet_and_its_danger_refuses_work` 한 번 실패(재현 안 됨). 메인 게이트 = WSL 범위 게이트 `565c1b32`(세션 로그 #315). 판정 근거 = ADR-090 D3-1 · D6-1 · ADR-079 Am.5 · `04_implementation/tasks/TASK-206.md` §2 S3 |
| 기준점 | `38ca7e48` — develop · S3 merge 뒤 #315 문서 |
