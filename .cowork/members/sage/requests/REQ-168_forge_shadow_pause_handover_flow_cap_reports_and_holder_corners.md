# REQ-168 Forge — 인계의 그림자 일시정지 · 교통 hold 번호 · 흐름 상한 보고 가름 · holder 모퉁이 시간

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #535 (처리 = Forge) |
| 범위 | **인계 · hold 대기열** = `4b5de604`(그림자가 세운 로봇을 인계가 일시정지로 넘김 · 교통 hold 번호와 「꺼내면 앞 hold 모두 지움」 · 보내기 실패 때 이미 꺼낸 Pause 를 되돌리지 않음 · 래치 전에 넣은 Resume 의 반환 · 관제 자기 이동의 재전송을 한 틱 비었을 때만 · `servers/fleet/src/fleet_core.rs` · `runtime.rs`). **보고 가름 · Solution** = `1b15eb46`(흐름 상한 감시가 보고를 벽시계 ms 대신 세션의 프레임 수 · 단조 시계로 가름 · 이중화 쌍 DB URL 의 가림 저장이 그 사이 바뀐 설정을 되돌리지 않음 = 409 · `speed_cap.rs` · `session.rs` · `robot_handover.rs` · `readiness.rs` · `entities/fleet_pairs.rs` · `openapi.json` · `generated.ts`). **T8 S6 ②** = `ec08973e`(t_pass 에 holder 의 모퉁이 시간 · 제자리 회전 중인 holder 를 곧 비움으로 · `RouteGraph::corners_along` · `time_to_set_off` · `client/src/wasm/probe-world/SOURCE_HASH`) |
| 렌즈 | ① **안전** = `4b5de604` 뒤에 그림자 · 교통 일시정지가 인계 · 재기동 · 보내기 실패 · 래치와 겹칠 때 해제가 일시정지를 추월하거나 일시정지를 잃는 순서가 남았는가(번호 비교 · 꺼낸 hold 지움 · 래치 아래 Resume 반환) ② `4b5de604` 의 「한 틱 동안 경로를 주지 못했을 때만 재전송」이 재기동 직후 첫 보고와 겹쳐 이동을 두 번 보내거나 영영 안 보내는가 ③ `1b15eb46` 의 프레임 수 · 단조 시계 가름이 끊겼다 몰려 온 보고 · 세션 교체(재접속)에서 불이행을 놓치거나 잘못 세우는가 ④ `1b15eb46` 의 409 판정이 동시 저장 · 가림 문자열을 실제 값으로 오인하는가(계약 = 가림은 설정할 수 있는 비밀번호가 아님) ⑤ `ec08973e` 의 모퉁이 · 회전 시간이 상한을 낮추는 쪽으로만 틀리는가(높여 위험해지는 길이 있는가 · 최솟값 합침 · P19) |
| 배경 | REQ-167 보고서(`review_2026-12-06_001`)의 지적을 고친 것과, 그 회차에 드러난 인계 결함 고침, T8 S6 ② 를 아직 독립 리뷰가 보지 않았다. T8 은 #535 에 S6 ② 에서 닫았다(기본값 꺼짐 · 설계 §7.6). **보고서도 요청 하나에 하나** — 같은 때의 REQ-169(Pulse) · REQ-170(Lux) 와 한 회차에서 보되 보고서는 요청마다 따로 쓴다. 근거 = ADR-088 · ADR-103 D4 · D12 · `design_notes/TASK-134_T8_speed_cap.md` §3.2 · §7.5 · `TASK-134_T1c_drive_shadow.md` · `interface_contract.md` §4.8 |
| 기준점 | `e282d65a` — REQ-167 기준점 `e033dfcf` 뒤의 코드 커밋은 REQ-168 – 170 으로 빠짐없다 |

## 알려진 한계

- 메인 확인(Windows): `ec08973e` = fmt · clippy 둘 · test-fleet 1,438 / 0 · `wasmSource.test.ts` 통과. `4b5de604` 는 Pulse 의 handover 드릴 장면 3 을 실제 스택에서 다시 돌려 PASS(#531).
- 흐름 상한은 정책 기본값이 꺼짐이라 현장 기본 동작에는 닿지 않는다. 켬 판은 robot-sim 로봇으로만 쟀다(계약 7 실물 미확인).
