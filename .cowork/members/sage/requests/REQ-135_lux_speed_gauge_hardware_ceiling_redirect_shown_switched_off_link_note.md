# REQ-135 Lux — 속도 게이지 = 하드웨어 상한 · 다시 운반 표시 · 꺼진 링크 문구와 지나감 사건

| 항목 | 내용 |
| --- | --- |
| 요청자 | Lux #500 (merge = Forge #499 `30d61eb1`) |
| 범위 | Lux 커밋 다섯 — `d688188b` · `2f03a2aa` · `0922308f` · `d6bc442b` · `07ae3f1d` · 경로 `client/src/features/fleet/{SpeedGauge,RobotDashboard,RobotPopup,RobotNavigation,FleetMap,MapObjectPopup}.tsx` · `client/src/features/fleet/{driveLimitsLive,fleetPlaces,fleetSlice,fleetTypes,robotStatus}.ts` 와 시험 · `client/src/locales/{ko,en,zh}/fleet.json` · `client/e2e/fleet-monitor.spec.ts`. 대조 기준 = ADR-099 Am.7(하드웨어 상한 = 표시 전용) · ADR-068 결정 6 #496(꺼진 링크) · TASK-214 A1-3 · `frontend_ux_conventions.md` |
| 렌즈 | 화면이 서버 계약과 같은 뜻인가(상한 · 제한 · 출처) · 옛 되감기 프레임(`hardware` · `redirect` 없음) · 세 언어 문구 · 접근성 · e2e 가 장치를 지키는가 |
| 배경 | Master 「속도 게이지가 0.6 – 0.8 m/s 에 꽉 참」 · 다시 운반 중인 로봇이 화면에 안 보임 · B58 링크 끄기의 화면 몫. 확인 = tsc · eslint · vitest 736 · e2e `fleet-monitor` 72/72 · 화면 `storages/e2e/shots/500/`(결함 없음) · merge 뒤 develop 클라이언트 게이트 초록 |
| 기준점 | `1d6aeeef` — develop · 메인 #496 마감(REQ-134 와 같음) |

## 의심 (Lux 인계 · 세션 로그 `_005` 「merge 요청」)

- **① `gaugeScale`**: 지금 제한이 하드웨어 상한보다 클 때 끝을 늘리는 처리 · 상한만 있고 제한이 없을 때 · 둘 다 없을 때(옛 로봇).
- **② `FleetMap.popupRedirect`**: 보낸 사람 비교(`auth.user.id` ↔ 토큰 `sub`) — 지금은 본인만 이름 · 남은 「다른 사용자」 표시(id → 이름은 Solution `GET /users/{id}` 로 다음 조각).
- **③ `fleetSlice`**: `redirect` 의 `undefined`(필드 없는 옛 프레임) · `null`(없음) 구분과 유지.
- **④ B58 문구**: 꺼진 링크 스위치 아래 문구가 즉시 반영(확인 대화 없음)과 맞는가 · `robot_passed_switched_off` 문장 params(`from` · `to`).

## 알려진 한계

- 실제 로봇 값(robot-sim 하드웨어 상한)이 든 판 스택에서의 게이지 화면 미확인(이번 e2e 는 흉내 프레임) — 다음 판 스택에서 한 장.
- 보낸 사람 이름 = 본인만(위 ②).
