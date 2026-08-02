# 프로젝트 상태 (Project State)

> 공유 상태 인덱스 — 다음 세션의 AI가 가장 먼저 읽는 프로젝트 현재 상태 요약

---

## 현재 상태 요약

### 핵심 필드

| 항목 | 내용 |
|------|------|
| 프로젝트 | Probe |
| 프로젝트 유형 | Greenfield(신규) |
| 팀 구성 | 확정팀 |
| 팀 규모 | 소규모(1인 + AI 3역할) |
| 협업 모드 | Active(Task 할당 완료) |
| 협업 실행 모드 | **solo** (Master 1인이 Forge/Lux/Sage 좌석 겸임 — 좌석 정의 유지, 역할별 부기 생략. F-06) |
| 현재 Phase | Build |
| 활성 Intent | INT-001 ~ INT-008 (Approved) |
| 활성 Milestone | **MS-008 TASK-066 오더 축 — In Progress** (MS-007 Solution Client 병행) — 슬라이스 ①(#123) → **②-a(#124: IA 4섹션 + order-sim 읽기 표면 + 오더 시뮬 뷰 골격)**. 〔MS-007〕 **MS-007 Solution Client — In Progress (#076)** — React 웹 클라이언트. **Slice 0(Fleet WS 실시간 로봇 뷰 + 초기 위치 지정) + Foundation Sprint(P1~P4) 완료.** MS-005 Fleet Server MVP Done(9/9, #073)이 dep 충족. |
| 활성 Task | **#127(진행 중) = 플릿 정합이 라이프사이클에서 갈라졌다(ADR-039).** Master 발의 = *"SyncFleet 이 되어야 하는 거 아닌가. 아니면 둘 다 있어야 하거나."* 실사 결과 `InitFleet` 이 **카디널리티가 다른 두 일**(라이프사이클 1회 + 데이터 복제 N회)을 한 RPC 에 얹고 있었고, 그래서 기준정보 반영 경로가 **stop→start 하나**였다. **현장 답변이 초안을 한 번 고쳤다** — 고장 로봇은 **전원을 꺼 두므로 "연결 안 됨"이지 제거가 아니고**, 엘리베이터 층간 위임(*"소속은 1층, 일은 2층"*)까지 있어 *"목록에 없으면 삭제"* 가 둘을 은퇴로 오인한다. → **스냅샷은 소속을 말하고 가용성은 런타임이 정한다**(ADR-038 과 같은 규율). 결정 8건 = 축 분리 · scope 스냅샷 + 해시 no-op · 소속/가용성 분리 · 회수 · push 유지 · 역방향은 보고 · 승인 규칙이 시점을 정함 · drain. 신규 이월 **B28**(층간 위임 + 가용성 어휘). 코드 변경 0 — 구현은 **B12**. 〔#126 후반〕 **능력이 상수에서 관통하는 속성이 됐다(ADR-038) + 가변 길이 작업 시퀀스(ADR-037).** Master 지시 = *"capability 가 완전히 정의돼 있지 않다고 가정하고, 없으면 추가하면서 (…) 전체를 관통하게 만들고 mission planner 를 짜야지."* 실사 결과 **끊긴 곳이 둘** — 로봇 능력은 DB·DTO·UI 까지 이어져 있는데 **Fleet 이 안 읽었고**(배정용 `Capabilities` 는 전부 러너·테스트 하드코딩), **설비는 능력 개념 자체가 없었다.** 검증을 붙이자 **이미 갈라져 있던 것이 드러났다**(픽스처 `NAVIGATION` ↔ Fleet `navigation`). 지금 = 카탈로그 하나(`x-` 벤더 확장으로 오타와 확장을 가른다) · `equipments.capabilities`(0027) · 신규 2종(`load_handling` · **`payload_presence_detection` = 로봇·설비 양쪽**) · **`InitFleet` 이행**(이미 계약에 있던 `RobotConfig.capabilities` 를 이어감 — **선언이 어댑터 보고를 이긴다**) · **Solution `start` 가 커미셔닝**(호출 시점은 계약이 이미 정하고 있었다) · `GET /capabilities` 로 폼이 제안 · 가변 길이 시퀀스(연속 적재 = 두 번 받되 두 번 안 간다). **proto 7번 회수**(ADR-036 Amendment — `reserved` 는 배포된 리더를 지키는 장치인데 그런 리더가 없다). 검증 = clippy 0 · workspace 전량 · fleet **129** · solution **80** · vitest 182 · tsc 0. **⚠ 실환경 미검증**(§다음 시작점 상단). 상세 = session_2026-08-02_001.md. 〔#126 전반〕 **②-b2 항목 0 완료 — 상위가 보낸 것이 버려지지 않는다(ADR-036).** proto `extra_params` 는 **계약에 있으면서 아무도 안 읽던 필드**였다. 이제 `string extra_json` 한 덩어리가 gRPC → `HostOrder` → `OrderSpec` → **모든 태스크** → 로봇까지 간다(예약 단일 키 `host_extra` — 평탄 병합이면 상위의 `target_x` 가 주행 목표를 조용히 덮는다). **`Struct` 기각이 결정의 핵심** = 모든 수가 `double` 이라 lot id 급 정수가 손상된다. **실사가 셋을 드러냈다** — `Value` 는 `Eq` 가 아니라 세 타입이 **`Eq` 를 잃었고**(#125 의 `Copy` 건과 달리 사실), 키 충돌은 "드물게"가 아니라 **불가능**해야 하며, **VDA5050 순수 이송에는 운반체가 없다**(액션이 없으면 액션 파라미터도 없다 — 발행 모드 B/C 가 만든다, 핀 테스트로 고정). 필드명은 리포 선례(`policy_json`)대로 **`extra_json` 을 층을 건너 유지**. 검증 = clippy 0 · workspace 전량 그린 · fleet **125**+16 · order-sim 35 · host-interface 10 · probe-tests 59 · **실환경 관통**(두 구간이 각각 중첩 JSON 무손실 수신). 클라 변경 0. 상세 = session_2026-08-02_001.md. 〔직전 #125〕 **TASK-066 슬라이스 ②-b1 완료 — 발행한 오더가 조용히 사라지지 않는다(ADR-034).** 거부 7종을 **Fleet 이 수용 시점에 판정**하고 사유를 상위에 보고(그전엔 `warn!` 한 줄이 전부였다) · 취소는 **폴링으로 들어오고**(`poll_cancellations`) 종류는 **로봇이 가져갔는지**로 판정 · 대조표 `*` 두 칸이 실데이터로 · 사유별 분포 신설. **실행이 ADR 을 한 번 고쳤다** — `CancelKind` 원안(상태 기반)은 `Received` 가 한 틱도 지속되지 않아 상수가 됐고, **Master 확인**(*"이송작업에서 운반물의 위치가 중요한 판단기준"*)대로 `mission_robot` 바인딩 기준으로 바꿨다 → `OrderCancelled` 가 **운반 로봇을 지목**한다. **E2E 가 배포 스큐 결함 적발**(`by_reason` 부재가 뷰를 통째로 백지로). 검증 = clippy 0 · fleet 117+16 · order-sim 37 · vitest **182** · E2E **64** · 실환경(거부 106건 원인 상관 · 취소 두 종류 실측). 상세 = session_2026-08-01_005.md. 〔직전 #124〕 **TASK-066 슬라이스 ②-a 완료 — 시뮬레이션이 IA 의 네 번째 섹션이 됐다.** IA 4섹션 셸(`simulation:read` = Developer/Administrator, 권한 없으면 섹션 부재) · **order-sim `GET /state`**(직접 HTTP + 공유 HS256, `JWT_SECRET` 없으면 기동 거부) · 오더 시뮬 뷰 골격(예약·최근 발행·대조, 거부/취소만 `*`). **경계 있는 창 교훈 2회** — 카운터를 링에서 세면 줄어드는 역사를 사실로 보고하고, **자체 리뷰가 반쪽을 잡았다**(재조정 대상 집합이 여전히 링에 묶여 밀려난 오더를 영영 못 셌다). **실환경이 굶주림 결함 적발**(가장 오래된 50건만 폴링 → 회전 커서). **E2E 가 잠복 공허 적발**(`.MuiDrawer-permanent` 미존재 → `toHaveCount(0)` 이 항상 참). 검증 = order-sim 30 · clippy 0 · vitest **176** · E2E **64** · 실환경 브라우저. 상세 = session_2026-08-01_004.md. 〔#123 이하〕 → [state_archive.md](state_archive.md) `#126 마무리 하베스트 이관분` (R1). 〔#122 이하〕 → [state_archive.md](state_archive.md) `#125 마무리 하베스트 이관분` (R1). |
| 상태 | **Green** — **#126 = ②-b2 항목 0 완료.** 미해결·블로커 없음(게이트 전량 그린, 실환경 관통 확인). 세션 안 해소 2건 = 경계에서 통째로 버려지던 `extra_params` · 상위 키가 주행 파라미터를 덮을 수 있던 이름 공간. **의도적으로 남긴 것 1건** = VDA5050 순수 이송 미전달(모드의 성질, 핀 테스트로 가시화 + ADR §범위 밖 등재). 〔#125〕 **슬라이스 ②-b1 완료.** 미해결·블로커 없음(게이트 전량 그린, 실환경 두 형태 확인). 세션 안 해소 3건 = ADR 원안의 `CancelKind` 판정 기준(상수가 될 뻔) · 상위가 안 읽던 `cancel_kind` 반쪽 계약 · `by_reason` 부재가 뷰를 백지로 만들던 배포 스큐 결함. 〔#124〕 **슬라이스 ②-a 완료.** 미해결·블로커 없음(게이트 전량 그린, 실환경 확인, 커밋 9건 푸시 완료). 결함 3건은 세션 안에서 전건 해소(재조정 굶주림 · 밀려난 오더 계수 누락 · E2E 공허 단언). 〔#122〕 **B11 KPI 스트립 슬라이스 완료.** 미해결·블로커 없음(게이트 전량 그린, 실환경 확인). 〔#121〕 관제 화면 실사형 세션: 마커·미니맵·stats·헤더를 시안 기준으로 교정하고, 세부는 여기까지로 끊었다. **Master 판단(#121 종료) = 세세한 화면 손질은 전체 기능 구현 후로, 다음 세션부터 큰 기능 구현 복귀.** 미해결·블로커 없음(작업 트리 clean, 게이트 전량 그린). |
| 대화 언어 | 한국어 |
| 작업 문서 언어 | 한국어 |
| 공식 산출물 문서 언어 | 한국어 |
| 마지막 갱신일 | 2026-08-02 (#127 진행 중 — ADR-039) |
| 마지막 갱신자 | AI |
| 참조 세션 로그 | session_2026-08-02_002.md (#127) · session_2026-08-02_001.md (#126) |
| 팀 구성 | Master(lim8603) + Forge(Backend) + Lux(Frontend) + Sage(Reviewer) |

- `프로젝트 유형`: `Greenfield(신규)` / `Brownfield(기존)`
- `팀 구성`: `1인` / `확정팀` / `사전배분`
- `팀 규모`: `1인` / `소규모(2~5)` / `중규모(6~15)` / `대규모(16+)`
- `협업 모드`: `Inactive(준비 중)` / `Active(Task 할당 완료)`
- `협업 실행 모드`: `solo`(좌석 정의 유지 + 역할별 부기 생략) / `team`(역할별 부기 전부 운영) — 상세는 `decision_authority_matrix.md` §협업 실행 모드 (F-06)
- `현재 Phase`: `Define` / `Design` / `Build` / `Verify` / `Evolve` / `Deliver`
- `상태`: `Green` / `Yellow` / `Red`
- `활성 Intent`, `활성 Milestone`, `활성 Task`는 현재 실제 ID를 적고, 없으면 `없음`으로 적는다.
- `마지막 갱신자`: `Human` / `AI`
- `참조 세션 로그`: 최신 `session_YYYY-MM-DD_NNN.md`

### 한 줄 상태
> 현재 프로젝트 상태를 한두 문장으로만 요약한다.

**Build Phase — MS-008 TASK-066 ②-b2 항목 0 + 능력 관통 + 가변 시퀀스 (Green, ⚠ 실환경 미검증).** **#126 후반 = 능력이 상수에서 관통하는 속성이 됐다.** Master 지시가 방향을 바꿨다 — AI 는 `capability::LOAD_HANDLING` **상수 하나 + 러너 하드코딩**으로 가려던 참이었고, 그건 관통이 아니라 **끊긴 상태를 한 칸 더 늘리는 것**이었다. 실사가 끊긴 곳 둘을 특정했다: 로봇 능력은 DB·DTO·UI 까지 이어져 있는데 **Fleet 이 안 읽었고**(배정용 `Capabilities` 가 전부 러너·테스트 하드코딩), **설비는 능력 개념 자체가 없었다.** 그리고 **검증을 붙이자마자 이미 갈라져 있던 것이 드러났다** — 픽스처 `NAVIGATION` ↔ Fleet `navigation`. 아무도 소비하지 않아 아무도 몰랐던 드리프트다. ADR-038 이 넷을 박았다 — **카탈로그 하나**(`Capabilities` 타입 옆, Solution 이 그 포트를 의존) · **`x-` 벤더 확장**(표식이 없으면 오타와 확장이 같은 "모르는 문자열"이라 검증이 둘 다 받거나 둘 다 막는다) · **설비도 로봇과 같은 모양**(`properties` 안이면 (로봇×설비) 쌍 판정이 표현 안 된다) · **`InitFleet` 이행**(이미 계약에 있던 `RobotConfig.capabilities` 를 이어감, **선언이 어댑터 보고를 이긴다** — 반대로도 작용해서 잘못 커미셔닝된 로봇은 못 하는 일을 받는다). 호출 시점은 **계약이 이미 정하고 있었다**(Master: *"솔루션에서 Fleet 을 시작할 때"*) → `POST /solutions/{id}/start`. ADR-037 이 시퀀스를 가변 길이로 풀었다 — 모드 A 는 분기가 아니라 **기본값**이고, **같은 노드 연속이면 이동을 만들지 않아** 연속 적재가 *두 번 받되 두 번 가지 않는다*. **Master 정정 3건이 전부 AI 프레임을 고쳤다**: ⓐ *"안 읽는 계약 필드는 나쁜 게 아니라 이어갈지 확인하면 되는 것"* — 한 세션에 **두 번 값을 받았다**(`extra_params` · `RobotConfig.capability_params`) → KB 함정 #32 재작성 + **패턴 #9 신설** ⓑ **주석은 계약과 사유만 짧게**(#121 지적 재발 → 세션분 전량 축소) ⓒ **proto 7번은 지금 공짜로 회수 가능**(`reserved` 는 배포된 리더를 지키는 장치인데 그런 리더가 없다) → ADR-036 Amendment. 검증 = clippy 0 · workspace 전량 · fleet **129** · solution **80** · vitest 182 · tsc 0. **⚠ 실환경 미검증** — 3프로세스 관통·`NoCapableRobot` 거부·연속 적재 전개는 다음 세션 첫 항목. 〔#126 전반〕 **상위가 보낸 것이 버려지지 않는다(ADR-036).** 자리는 **계약에 이미 있었다** — proto `SubmitOrderRequest.extra_params` 는 처음부터 있었고 **아무도 읽지 않았다**. 그래서 상위가 무언가를 넣어 보냈다면 조용히 사라졌을 것이고, 그것이 Master 가 지목한 *"높이값이 안 왔다"* 의 실물이다. 결정 셋(ADR-036): **형태는 JSON 문서 한 덩어리**(`reserved 7` + `string extra_json = 8`) — `map<string,string>` 은 중첩·타입이 눌리고 `google.protobuf.Struct` 는 **모든 수를 `double` 로** 만들어 lot id·wafer id 급 정수를 조용히 손상시킨다. **불투명하게 나르겠다고 해 놓고 값을 왜곡하는 표현을 고르면 약속이 성립하지 않는다** — 이 한 문장이 세 옵션을 갈랐다 · **거처는 `OrderSpec`**(`rejection`·`cancellation` 은 *우리가 판정한 것*이라 애그리거트에 살고, 엑스트라는 *받은 것*이다) · **깨진 JSON 은 `invalid_argument`**(ADR-034 의 거부 7종은 **세계에 대한 판정**이라 문법 오류를 섞으면 사유별 분포가 두 종류를 합산한다). **실사가 셋을 드러냈다** — ⓐ **`Eq` 가 진짜로 깨진다**(`Value` 는 `Eq` 가 아니다. #125 의 *"enum 이면 `Copy` 가 깨진다"* 는 부정확했지만 이번엔 사실이고, `Task`·`MissionSpec` 이 이미 같은 이유로 `PartialEq` 만 파생하고 있었다) ⓑ **키 충돌은 드물어선 안 되고 불가능해야 한다** — `Task.parameters` 에는 우리 키가 이미 살고(`target_x`·`route_points`), **상위는 우리 키 목록을 알 의무가 없다** → 예약 단일 키 `host_extra` ⓒ **순수 이송에는 VDA5050 상 운반체가 없다**(액션이 없으면 액션 파라미터도 없다) — 우리 결함이 아니라 모드 A 의 성질이라 **핀 테스트로 가시화**하고 발행 모드 B/C 로 넘겼다. 필드명은 Master 재판단 지시로 리포 선례를 확인해 **`extra_json`** — `policy_json` 이 이미 `string`→`Value`→`jsonb` 를 **같은 이름으로 건너고 있어서**, *"타입이 바뀌면 이름이 거짓말이 된다"* 는 내 우려가 선례로 반증됐다. 실환경이 관통을 보여 줬다: 두 프로세스로 굴려 **같은 오더의 두 구간이 각각** 중첩 JSON 을 무손실 수신(`{"lift":{"height_mm":350,"slow":true},"lot_id":"…"}`). 관측 함정 1건 — 데모 3예약 + rate 20× 로는 **큐가 발산해 엑스트라 예약의 오더가 창 안에 배차되지 않는다**(#123 이 기록한 발산이 관측을 가린다). 검증 = clippy 0 · workspace 전량 · fleet **125**+16 · order-sim 35 · host-interface 10 · probe-tests 59 · 클라 변경 0. 〔직전 #125〕 **발행한 오더가 조용히 사라지지 않는다.** 그전까지 인테이크는 실패를 `tracing::warn!` 한 줄로 삼켰고, **그 침묵이 계약이었다.** ADR-034 가 세 가지를 박았다 — 거부 사유는 **애그리거트에 살고 이벤트로도 흐른다**(상태에 안기면 wire·proto·클라가 각자 "사유를 잃는 평탄화"를 해야 하고, 이벤트에만 두면 **경계 있는 링에서 분포를 세게 된다** — #124 가 두 번 걸린 그 함정) · **판정자는 Fleet 이다**(실 MES 는 자기가 거부당할 확률을 정하지 않고 받는다 — 오더 시뮬의 "거부 8 %" 다이얼은 그래서 없다) · **취소는 폴링으로 들어온다**(취소가 우리 세계에 들어오는 순간도 틱이 정한다). 계획서가 선결 과제로 적어 둔 *"enum 이면 `Copy` 가 깨진다"* 는 **부정확했고**(무필드 enum 은 `Copy` 다), 진짜 갈림길은 평탄화 경로의 수였다. **실행이 ADR 을 한 번 고쳤다** — `CancelKind` 원안은 상태 기반이었는데 **`Received` 가 한 틱도 지속되지 않아**(인테이크가 계획·링크를 한 호출에 끝낸다) 두 값짜리 필드가 상수가 될 참이었다. Master 가 기준을 확인해 줬다: *"이송작업에서 운반물의 위치가 중요한 판단기준이 되지."* 그래서 판정은 **`mission_robot` 바인딩**으로 가고, `OrderCancelled` 가 **운반 로봇을 지목**하며, 상위도 `cancel_kind` 를 읽는다(만들어 놓고 아무도 안 읽던 반쪽 계약이 그 지적으로 드러났다). 실환경이 두 형태를 다 보여 줬다 — 큐가 발산한 런에서는 취소가 전부 `before_start`, 속도를 맞춘 런에서는 전부 `in_flight` 였고, **그 차이가 곧 그 필드의 뜻**이다. 없는 노드를 가리킨 예약 하나가 발행분 전량을 `DestinationUnavailable` 로 되돌려받아 **확률 없이 상관된 거부**(B21 의 그림)가 절반 성립했고, order-sim 재기동이 id 를 재사용해 **`DuplicateOrder` 가드가 실충돌에서 동작**했다. **E2E 가 배포 스큐 결함을 잡았다** — 픽스처에 `by_reason` 이 없자 파생 하나가 던져 **화면 전체가 백지**가 됐다(구버전 order-sim 이 붙으면 실배포에서 같은 일). 검증 = clippy 0 · fleet 117+16 · order-sim 37 · vitest **182** · E2E **64/64** · 실환경 2형태. 〔직전 #124〕 **#124 = 시뮬레이션이 IA 의 네 번째 섹션이 됐고, 오더 시뮬레이터가 처음으로 화면에 보인다.** 착수 실사가 계획을 한 번 뒤집었다 — 브리프는 예약 목록·최근 발행·대조를 *"슬라이스 ① 실데이터"* 라고 적어 뒀지만, `order-sim` 은 **헤드리스 CLI** 였다(예약은 프로세스 메모리, 발행 기록은 stdout, 조회 표면 0). ①이 만든 것은 **발행 경로이지 조회 경로가 아니었다.** #122·#123 이 두 번 본 *"타입은 있는데 만드는 사람이 없다"* 의 **거울상**이고, 규칙에 한 줄이 붙었다: 새 화면 전에 그 축의 **발행자와 소비 경로를 함께 센다**. `GET /state` 는 관제가 fleet 을 직접 읽는 것과 같은 관용구로 냈고(Solution 프록시는 외부 시스템을 우리가 대리하는, 실 MES 에 없는 경로다), 인증도 같은 규칙이라 **`JWT_SECRET` 없이는 뜨지 않는다** — 로컬 바인딩은 대안이 아니었다(콘솔이 읽게 하는 CORS 헤더가 운영자가 방문한 아무 페이지나 127.0.0.1 에 닿게 한다). **이 세션의 반복되는 발견은 "경계 있는 창에 무엇을 묶으면 안 되는가"였고, 같은 함정에 두 번 걸렸다** — 대조 카운터는 착수 시 링에서 분리했는데 **재조정 대상 집합은 그대로 뒀고**, 자체 리뷰가 반쪽을 잡았다(밀려난 오더는 완료돼도 영영 못 센다). 실환경이 그것을 증명했다: 링(200)을 넘긴 뒤 **완료 10건인데 링에 보이는 완료 행은 0건** — 수정 전이라면 대조가 `수용 269 / 완료 0` 을 보여 줬을 것이고, 그건 **거짓말을 잡는 것이 존재 이유인 화면**에서의 거짓말이다(KB #49). 실환경은 결함을 하나 더 잡았다 — 재조정이 항상 가장 오래된 50건만 물어 **큐가 발산하면 뒤쪽이 영영 조회되지 않았다.** 하필 그 상태가 화면이 가장 최신이어야 할 때다(KB #50). 그리고 **E2E 가 자기 자신의 공허를 드러냈다**: 접기 테스트가 존재하지 않는 클래스를 스코프로 `toHaveCount(0)` 을 단언해 와서 **실패할 수 없는 테스트**였다(함정 #30 — 함정 #27 과 같은 뿌리). 시안은 요구보다 앞서 있어(4섹션·`role` 프롭 이미 구현) 브리프를 실측에 맞춰 **좁히는** 편이 정확했다. 검증 = order-sim 30 · clippy 0 · vitest 176 · **E2E 64/64** · 실환경 브라우저. 〔#123 이하 완료 서사〕 → [state_archive.md](state_archive.md) `#126 마무리 하베스트 이관분` (R1). 〔#122 이하 완료 서사〕 → [state_archive.md](state_archive.md) `#125 마무리 하베스트 이관분` (R1).

**(이전) #113** = **이월 A3 · A8 · A4-b 해소 + ADR-031 신설**(커밋 9건 푸시). 세션의 방향을 세 번 바꾼 것은 전부 Master 쪽이었다 — A3 의 해법(강제 삭제 API), 함정 제거 방식(바이너리 이름 분리), 그리고 ADR-027 의 저장 키 결함. 공통점은 **AI 가 문제를 다루려 한 자리에서 Master 는 문제를 없앴다**는 것이다. 〔A3〕 해법은 AI 원안(DB 격리)도 두 번째 안(고정 시드)도 아닌 **테스트 전용 강제 삭제 API**(Master 제안)였다. 누적은 게으름이 아니라 **구조**였기 때문이다 — 논리삭제·단일 라이브 보호·라벨 `RESTRICT`·승인 팩 불변, 네 규칙 다 운영에서 옳고 공개 API 로는 우회할 수 없다. 그래서 제품 규칙은 그대로 두고 **테스트에만 뒷문**을 냈다. 그 뒷문이 출하되지 않는다는 보장은 주석이 아니라 **cargo feature** 다 — 꺼지면 코드가 바이너리에 없고, 기본 빌드에서 404 를 단언하는 테스트가 그걸 지킨다. 폭발 반경은 **소유 경계**에서 끊었다(형제 행 불가침, 막히면 409 로 이름을 댄다). 판정은 문서가 아니라 숫자였다 — **전체 E2E 전후 16개 테이블 delta 0**. 그 숫자가 내 범위 산정을 세 번 고쳤다(3개인 줄 알았던 누수 spec 이 7개). **다음(#114) = A8 / A4 / A6 / A9 — Master 지시 대기.**

**(이전) #112** = **이월 A2 + A7 해소**. 〔A7 — ADR-030〕 조직을 **라벨로 확정**하고 현장 데이터 8종에 스레딩했다. #094 가 "소비처 없음"으로 미뤘던 판단은 그때 옳았고, 아홉 화면이 조직별 조회를 요구하면서 트리거가 도래했다. 스레딩 대상은 목록이 아니라 **원칙**으로 갈랐다 — *현장·고객의 것인가, 벤더 카탈로그인가* — 그래서 로봇·페이로드는 **개체에만** 붙는다. 지울 수 없는 라벨에는 갈 곳(비활성)을 주고, 삭제 거부는 **무엇이 몇 건 막고 있는지**를 화면에 적는다. `domain_model` 이 홀로 어긋난 채 남아 있던 스레딩 서술도 실제 형상에 맞췄다. 〔A2 — ADR-029〕 브라우저 WS 는 헤더를 못 실으니 토큰을 **서브프로토콜**에 태웠고(쿼리스트링은 액세스 로그에 영구 보존된다), Fleet 은 발급자가 아니라 Solution 의 HS256 토큰을 **검증만** 하며, 검증할 수 없으면 **아예 기동하지 않는다**. 인증은 핸드셰이크에서 끝나지 않는다 — 서버가 `exp` 에 **4401** 로 닫고 클라가 재발급·재연결해야, 15분 토큰 위에서 몇 시간 켜 두는 관제 화면이 스스로 복구된다. **콘솔 E2E 가 `/ws` 를 가로채므로 브라우저 테스트는 이 경로에 닿지 않는다** — 그래서 실 TCP + 실 WS 클라 테스트를 서버 쪽에 세우고, 그 위에 **실서버 5경로**와 **TTL 30초 만료 재연결**을 눈으로 굴렸다. **다음(#113) = A7 org 도메인 / A3 테스트 DB 격리 / A8 계약 갭 — Master 지시 대기.**

**(이전) #111** = **A1 종결** — 기준정보 **9뷰 전부** 2단 마스터-디테일 + 솔루션·편집기 세부 대조. 시안이 답을 갖고 있었다: 아홉 장 모두 좌 452 px 2단이라 **A/B 아키타입은 배치가 아니라 인스턴스 tier 유무**였다. 우측 본문에서 실제로 값을 하는 것들(RBAC 격자·버전 계열·스텝 체인·핀한 솔루션)은 **전부 기존 계약의 파생으로 채워졌다** — 서버 변경 0. 반대로 시안이 계약보다 앞선 자리는 **빈칸 대신 사유를 적었다**. 대조가 실결함 6건과 **시안 오류 2건**(Live 배경 업데이트 = ADR-020 위반 · org 참조 스레딩 = #094 결정 위반)을 드러냈다. org 는 Master 지시로 **도메인 재정의와 함께 뒤로**(신규 A7). 검증 = vitest 123 · **E2E 40/40**(+7 — 배치를 기하로 고정하는 `master-layout.spec.ts`). **다음(#112) = A2 `/ws` 인증 판단 대기.**

**(이전) #110** = **A1 시안↔실화면 동기화 착수**(공통 프레임 · 관제 · 기준정보 Pattern B 2뷰). 대조를 **문서가 아니라 실행**으로 했더니 #109 가 남긴 미구현 목록부터 틀렸고(미니맵 드래그는 이미 동작), 목록에 없던 **실결함 3건**이 드러났다 — Fleet WS 가 클라 Close 를 안 읽어 소켓이 안 닫히고, 초기 뷰가 현장을 못 담아 원점 로봇이 화면 밖이며, **맵 재생성 시 스타일·피처가 유실돼 존·경로·로봇이 통째로 안 그려지고 있었다**. 셋 다 지도는 멀쩡히 그려져 증상이 조용했다. 다음(#111) = **3택**(기준정보 7뷰 확산 / 솔루션·편집기 세부 대조 / A2 `/ws` 인증).

**(이전) #109** = **TASK-060 관제 상세 tracer**. Fleet WS 가 **위치만 나르던 계약을 상태·이벤트·미션까지** 싣도록 확장(로스터 판정은 서버 단일 권위) · **B3 해소**(serial 조인) · 관제 맵을 **편집기 캔버스 공용**으로 돌려 실배경·오버레이 위에 로봇을 얹음(구 2D 렌더러 폐지) · 운영현황 통합 패널 · **공통 빈 상태 표면**(Master 지시, 기준정보 11뷰 일괄). **클라 타입체크 게이트가 증분 캐시로 통과 중이던 것을 적발**해 사전 결함 2건 수정. 다음(#110) = **`/ws` 인증**(Master 확정 지시).

**(이전) #108** = **갭 청산 + 스트림 B 심화 전건(D1~D4)**. 프레임워크 **v1.3.0 발행**(F-11·F-12 — 이번 세션이 F-11 을 자기 자신에게 먼저 적용해 소비자 목록을 착수 전 선언하고 종단으로 확인) · 발행이 **202 + 작업 리소스**로(판정 가능한 것은 요청 안, 비싼 것만 작업) · **자산 위생**(janitor·회수·삭제 가드) · **Layout Integrity = 강한 연결성 실검사 + 실패 사유 기록** · **PNG 래스터 소스** 편입. 다음(#109) = **2택(솔루션 그룹 / 관제 상세)**.

**(이전) #107** = **TASK-059B 스트림 B 배경 파이프라인 tracer** — DXF 업로드→레이어 매핑→CRS→타일 발행→편집기 실배경까지 종단 관통. **ADR-028**(파싱·렌더·해시 전부 서버 / 파일시스템 자산 / `MapVersion` 실체화)로 **OQ-UI-001 Closed** + 문서 간 상충(tech_stack WASM vs ui_spec 서버) 종결. 클라 `DEFAULT_SITE_EXTENT` 800×600m 고정 해소(임포트 전 폴백으로만 잔존). **실행이 적발한 결함 2건**(해시 유일성 범위·clone 오버레이 미복사) 수정. **다음(#108) = 2택(솔루션 그룹 / 관제 상세) + 스트림 B 심화 중 지시.**

**(이전) #106** = **이월 백로그 A1~A4 전건 청산 + Docker 방침 교정 + 프레임 정합 설계 확정** — A1 fusion 랭킹 하이브리드(동결 소스 격파 해소) · A2 plugins 인벤토리 fail-closed 트립와이어 · A3 Layout Integrity 오버레이 재검증 · A4 기록 문구 정리(추적 33건→0) · **ADR-027+TASK-156** 로봇↔CAD 프레임 정합(SE(2) 강체변환, MS-012) 신설. Docker/DB는 이제 AI 직접 실행(VSCode 확장·#104 교정). **잔여 이월 = §이월 백로그 표(상시 휴대) 참조** — 트리거 대기 B1~B6 · 저심각 C1~C3 · 신규 TASK-156. **#107 = 스트림 B / 솔루션 그룹 / 관제 상세 3택 — 셋 다 게이트 없음**.

**(이력) #091 = Fable 5 아키텍트 종합 리뷰 세션**(Master 지시, 코드 변경 0). 평가 축 = SDK 확장성·알고리즘/로봇 모델 제작·진행 적절성, **기준 = "계획 등재분은 OK"**(Master). 판정: 미완성분 대부분이 등재된 마일스톤의 미도래분 — 계획과 코드가 정합. **계획 밖 갭 2건만 잔존 → 등재**: ① TASK-152 ports API 표면 경화(#[non_exhaustive] 부재·에러 6갈래·알고리즘 포트 무오류 설계·subscribe 계약 — ADR-019 "ports=semver 안정" 이행 장치, 트리거=첫 실어댑터 전) ② TASK-153 Fleet 실시간 계약화(`FleetUpdate` openapi 밖+WS 무검증 캐스트+proto 미소비+`/fleet?robot=` 죽은 딥링크, 트리거=관제 상세 전). **문서 정정 4건**: domain_model v1.3(§1 구 트리 잔재→ADR-016 실측) · ADR-019/가이드 Profile B·D stale · tech_stack MQTT 미도입 표기 · MS-002 범위 주기. KB #13(YAGNI 예외=API 형태 속성). **트리거 알림**: TASK-138·139 착수 시점 도래 중(신규 결정 불요). 직전 #090 = TASK-058D Done(Pattern B 2종, Sage 9건 반영, 클라 67·E2E 8/8). **다음 = TASK-151 → 058E**(변동 없음). 과거 서사는 [state_archive.md](state_archive.md).

### 현재 작업 스트림
> 핵심 작업 스트림만 3~5줄 이내로 유지한다.

- **현재:** **MS-008 TASK-066 — ②-b2 항목 0 + 능력 관통 + 가변 시퀀스(#126)**. 기준정보 능력 선언이 처음으로 배정에 도달한다(ADR-038: 카탈로그 · 설비 축 · `InitFleet` 양쪽 이행 · Solution `start` 커미셔닝). 작업 시퀀스가 가변 길이가 됐다(ADR-037). 게이트 = clippy 0 · workspace 전량 · fleet **129** · solution **80** · vitest 182 · tsc 0. **⚠ 실환경 미검증 1건** = §다음 시작점 상단(3프로세스 관통 + `NoCapableRobot` 거부 + 연속 적재 전개). 〔직전〕 **②-b2 항목 0 완료(#126 전반)**. 상위의 엑스트라가 gRPC → 오더 → 미션 → **모든 태스크** → 로봇까지 무손실로 간다(ADR-036, `host_extra` 예약 키). 게이트 = clippy 0 · workspace 전량 · fleet **125**+16 · order-sim 35 · probe-tests 59 · 실환경 관통. **다음(#127) = ②-b2 잔여** — 발행 모드 B/C(가변 길이 「작업양식」, VDA5050 엑스트라 운반체도 여기서 생긴다) · `StreamOrderStatus`(+B25) · 제어 API(→ IA-Q9). 〔#125〕 **슬라이스 ②-b1 완료**. 거부 7종·취소 2종이 계약으로 서고(ADR-034), 대조표 여섯 칸이 전부 실데이터가 됐다(`*` 두 칸 제거). 게이트 = clippy 0 · fleet 117+16 · order-sim 37 · vitest **182** · E2E **64**. **다음(#126) = 슬라이스 ②-b2**(발행 모드 B/C + B24 어휘 선결 · `StreamOrderStatus` · 제어 API → IA-Q9 도래). 〔#124〕 **슬라이스 ②-a 완료**. 시뮬레이션이 IA 의 네 번째 섹션으로 서고(운영/솔루션/**시뮬레이션**/기준정보), order-sim 이 `GET /state` 로 읽히며, 오더 시뮬 뷰가 예약·최근 발행·대조를 **실데이터**로 그린다. 게이트 = order-sim 30 · clippy 0 · vitest **176** · E2E **64**. **다음(#125) = 슬라이스 ②-b**(OrderState 확장 + 거부/취소 + 발행 모드 B/C + StreamOrderStatus + 제어 API). 〔#123〕 **슬라이스 ① 완료(ADR-033)**. 오더 축이 종단으로 선다: 오더 시뮬레이터(별도 프로세스) → gRPC `OrderService` → `HostInterfacePort` 폴링 → 미션 2구간(로봇 결속) → `OrderCompleted` → 관제 오더 탭 실집계. 게이트 = clippy 0 · vitest **166** · E2E **57**. **다음(#124) = 슬라이스 ② — 시안 v2 도착이 선행**(브리프·프롬프트 전달 완료, Master 재제작 중). 〔#122〕 MS-007 관제 헤더 KPI/알람 스트립 완료. 헤더 빈 자리 = KPI 4칸(가동률·최저 배터리·정지 중·미션 진척) + 알람 발생 시 점유·순환. 운영현황 패널 접기 · "실시간" 표기 제거 · 휴지통→⋯ 메뉴. 클라 게이트 = tsc · eslint · vitest(**163**) · E2E(**56**). **다음(#123) = Master 지시 대기** — 유력 후보는 **시뮬레이터 축 재논의**(Master 예고: 전체 구현 내용·향후 방향). 〔#121〕 관제 화면 시안 정합 라운드. 마커(원판+`navArrow`)·미니맵(현장 전체 고정 + 클릭 이동)·운영현황 stats(오더 2칸 + `*`)·헤더(중복 제거)가 시안 기준으로 맞았다. **다음(#122) = 큰 기능 구현 복귀** — 세부 조정은 전체 기능 구현 후(§다음 시작점 ②). 클라 게이트 = tsc · eslint · vitest(**133**) · E2E(**52**). 〔#118〕 B11 슬라이스 1(맵 표현 심화, TASK-060) 구현 완료. 관제 맵 4표현(라우트 그래프·계획 경로/궤적·존 점유·장비 상태) + 네비형 마커 + 범례가 실서버 종단으로 동작. 데모 무대 = `demo-1층-레이아웃` v1 + `demo-1층-운영`(live·Running) + `demo-world.ir.json` 단일 SSOT + fleet 런너(`WORLD_IR_PATH`/`DEMO_PATROL`, `deploy/README.md` §Demo world). **다음(#119) = Master 지시 대기** — B11 후속 슬라이스(Live Rewind·오더/미션 다이얼로그·복수 라이브·KPI) or 트리거 표. 〔#117〕 **저심각 C1~C3 전량 청산** — 이월 표에는 이제 트리거 대기(B1~B17)만 남았다. 클라 게이트 = tsc · eslint · vitest(**119**) · E2E(**50**). 〔직전 #116〕 Storybook 은퇴(ADR-032). 〔직전 #115〕 A10·A9 해소 — 전용 테스트 DB · 네임스페이스 회수 · E2E 화면 결정론. 기준정보 **9/9 완결**(#096) · 솔루션 라이프사이클(#092) · 편집기 골격+오버레이(#099·#100) · Fleet 채널 계약화(#101·#102) · 결정론 CI+ports 경화(#104) · RBAC E2E(#105). 잔여 이월 전체 = **§이월 백로그 표(상시 휴대)** 단일 SSOT.
- **직전 완료 스트림:** MS-005(TASK-044~051+104, Fleet Server) · MS-003(TASK-014~019, Solution Server) · MS-010(TASK-081~089+107~110, Device/Attachment) · MS-004 Infra(TASK-123A~H clippy drift 종결).
- **상세 이력은** [state_archive.md](state_archive.md) + 각 세션 로그 / `04_implementation/task_registry.md` / `milestones/MS-*.md` **로 이관.**

---

## 활성 Task 요약
> 현재 바로 재개할 Task만 1~3개 남기고, 상세 배경은 목록 문서 / Task 문서 / 세션 로그에 둔다.

| Task ID | 제목 | 담당 | 상태 | 마지막 갱신일 | 다음 액션 |
|---------|------|------|------|---------------|-----------|
| **TASK-141** | **design_decisions §1~13 캐노니컬 반영 (ia_map/ui_spec/domain_model)** | Master + Lux | **Done (#087)** | 2026-07-14 | 완료 — ia_map v1.0 신설(3섹션 IA+RBAC+데이터소스+패턴 매핑) · ui_spec v2.0(§2 IA·§3.1 기준정보 패턴+배포 하이브리드·§3.1.5 비교 이동·§3.2 관제 개편·§3.5 규칙 신설·§4 편집기) · domain_model v1.2(Map/Overlay/RunBundle 핀 통일·Organization·JobTemplate·OrderPattern 소유 이관·StepKind·MissionGroup) · adr_registry 020/021/022 반영 표기. 데이터모델 상세 이월(OQ-DM-008/009) |
| **TASK-058A** | **공통 CRUD 프레임 + 기준정보 셸** | Lux | **Review — #087 구현 완료, Sage 리뷰 대기** | 2026-07-14 | 완료 범위 = ⓪ JIT 시안 2장 리뷰 클린 ① 서버 페이지네이션 계약(11종)+ETag/If-Match(412)+**스키마 우선 코드젠**(openapi.json→generated.ts) ② `useCrudResource` ③ `CrudFormDialog`+`ConfirmDeleteDialog`(+스토리) ④ CrudTable 서버 정렬/페이징 ⑤ 3섹션 셸+`/master/*` 확정(IA-Q4)+`solution` i18n+**장비 레퍼런스 뷰**. 검증 = 실DB 47 tests·클라 build/lint/vitest 50 그린. 이월 = 브라우저 E2E(058B에서)·계보 패널 구현·JSON 동적 폼(058C) |
| **TASK-058B** | **사용자 관리 뷰 + 실서버 E2E** | Lux | **Done (#088, Sage Review 반영)** | 2026-07-15 | UsersView + `users:manage`(IA-Q1 해소) + useCrudEditDialog 추출 + Playwright E2E 3종 신설 + 부트스트랩 admin/admin·예약 사용자명(Master 지시). 리뷰 10건 전건 반영. 서버 56·클라 52·E2E 3/3 그린 |
| **TASK-058C** | **장비 확장·SW 패키지 뷰** | Lux | **Done (#089, Sage Review 반영)** | 2026-07-15 | 시안 J3/J4 리뷰 클린 → 장비 동적 폼(schemaSpec+SchemaFields, 서버 스키마 유래) + SW 업로드(multipart+Ed25519 검증 표시) + patchFilter/그리드/디바운스 훅 추출 + E2E 3종 신설(픽스처 키 실서명 포함). Sage 10건 확정·8건 반영(스키마 레이스·타입 원문 유지·422 구분 등). 서버 58·클라 59·E2E 6/6 그린 |
| **TASK-058D** | **로봇·페이로드 뷰 (Pattern B)** | Lux | **Done (#090, Sage Review 반영)** | 2026-07-15 | Pattern B 마스터-디테일 2종 신설(순수 클라·서버 변경 0) — RobotsView/RobotInstancePanel · PayloadsView/PayloadInstancePanel · CrudTable 행선택 확장 · InstanceRuntimeLink. JIT=스펙+토큰. **Sage 9건 전건 반영**(능력 비문자열 보존·max_usage int32·stopPropagation·중복제거·추적off 경고 등). 클라 67·E2E 8/8 그린. 이월=seed_pose 서버필드(Forge)·override 동적폼·레이아웃 공통화 |
| TASK-058E | 솔루션 라이프사이클 | Lux | **Planned — 058E가 #091 후보** | 2026-07-15 | 솔루션 목록/상세(구성·로봇배정·정책·실행이력 탭)·Promotion Gate(Layout Integrity)·복사(clone). VersionLineagePanel=J2 시안 구현. ADR-020 핀 통일. 상세 = `task_registry.md` |
| **TASK-136** | **Solution 서버 users + auth (MS-003 갭 클로저)** | Forge | **Done (#077, Sage Review Pass)** | 2026-07-02 | users CRUD + JWT auth 구현 + 클라 실 로그인 교체. Sage /code-review high(9 findings) 반영. 실 DB 34 tests·클라 그린·스모크 통과. commit `0f751a6`/`76f16ae`/`98f6a01` pushed. WI packs=TASK-137 후속 |
| **TASK-051** | **Fleet Server E2E 테스트** | Sage | **Done (#073, Review Pass)** | 2026-06-30 | `servers/fleet/tests/e2e.rs` 10종(sync 5 + async 5) 양 런타임 검증 — 충전 사이클·미션·zone 경합·취소. **→ MS-005 MVP 9/9 종결.** |
| **TASK-104** | **ChargerPort + 충전 스케줄링 (Fleet 배정→충전→복귀)** | Forge | **Done (Part A/B/C/D, #072)** | 2026-06-30 | 종결 — Part D FleetCore 전용 에너지 정책(charger 레지스트리+ChargeAssignment 상태머신, sim charge, 커널 ChargingStarted/Completed). RSK-010·012 Closed. 실드라이버(FINETECH/In2Power)는 후속 |
| **TASK-128** | **Architecture Refactoring (Probe Variant Hexagonal 룰북 정합화)** | Master + Forge + Sage | **Done (#062, Review Pass)** | 2026-06-15 | 종결 — ADR-016 룰북 + robot 슬라이스 검증 + ADR-001/004/006/013 hard reset + 6 ports 이주 + plugins 3종 + fleet-interface rename + 보류 milestone 문서 정합화. 잔여 22 크레이트 이주는 E2 Strangler Fig per-MS |
| TASK-127A | 긴급 스프린트 — Deferred Decision Audit | Forge + Sage | Done (2026-04-25 #058) | 2026-04-25 | 산출물 보존 (`deferred_decisions_inventory.md`, 6 entries). TASK-128 룰북 결정 시 재참고 |
| TASK-127B | 긴급 스프린트 — Deferred Decision Resolution | Forge | **Cancelled (2026-04-25 #060)** — TASK-128 산하 흡수 | 2026-04-25 | B0/B1/B4 산출물 보존 (Rule 1+2, TASK-081D stale 정리, slot_common 메모리). B2/B3/B5 미실행. 룰북 확정 후 재흡수 |
| TASK-127C | 긴급 스프린트 — Device Crate Architecture Hard Reset | Forge + Sage | **Cancelled (2026-04-25 #060)** — TASK-128 산하 흡수 | 2026-04-25 | 4단 동치 예외 정책 (probe-device 12 port) 자체가 룰북 결정 항목 |
| TASK-127D | 긴급 스프린트 마무리 — TASK-086 DeviceFactory | Forge | **Cancelled (2026-04-25 #060)** — TASK-128 산하 흡수 | 2026-04-25 | 룰북 확정 후 MS-010 Phase 3 재계획 시 본 작업 재정의 |

- `상태` 값은 `Planned` / `In Progress` / `Review` / `Done`을 사용한다.
- `담당`, `상태`, `마지막 갱신일`, `다음 액션`은 `task_registry.md` / `tasks/TASK-*.md`와 같은 의미로 유지한다.

---

## 다음 시작점
> 다음 세션이 바로 시작할 수 있도록 1~3개 우선 행동만 남긴다.

**✅ #127 결정 — ADR-039 플릿 정합(`SyncFleet`).** `InitFleet` 은 라이프사이클로 남고 정합은 `SyncFleet` 이 맡는다 · **`InitFleet` = 시작 + 최초 스냅샷**(적용 코드는 한 벌) · scope 4종 전체 스냅샷 + **해시 no-op**(재동기화가 공짜) · **스냅샷은 소속이지 가용성이 아니다**(전원 꺼진 로봇·위임 중 로봇은 남는다 — 현장 답변이 초안을 고쳤다) · 사라진 것은 회수 · push 유지(pull 은 Fleet→Solution 의존 신설) · **역방향은 쓰기가 아니라 보고** · 시점은 그 scope 의 승인 규칙이 정함(world = 승격 게이트) · 적용 모드는 **요청이 고른다**(`DRAIN` 기본 | `QUIESCE` — Master 보충: 무정지와 "세우되 짧게"는 **배타가 아니라 옵션**, `IMMEDIATE` 만 기각). 코드 변경 0, **구현 = B12**. 신규 이월 **B28**(층간 위임 + 가용성 어휘).

**✅ #126 이 남긴 미검증 1건 — 종결(#127).** 3프로세스로 굴렸다. **ⓐ 확인** = `InitFleet declared robots applied=2`, 그리고 선언 `["navigation"]` 이 런너 `nav_caps()`(navigation + load_handling)를 **덮어썼다** — *선언이 어댑터 보고를 이긴다* 가 실환경에서 성립. **ⓒ 확인** = 전 미션 `total_tasks=5`(이동·적재·적재·이동·이재) — **6이 아니다**, 두 적재 사이에 이동이 생기지 않았다(ADR-037). **ⓑ 는 결함으로 종결** — 아래 F1.

**#127 이 발견한 결함 2건 — F1 해소 · F2 잔존**

- ~~**F1**~~ **해소(#127, Master 지시 "1번 먼저")** — 원인은 능력 판정이 **두 군데에 따로 하드코딩**돼 있던 것(플래너는 액션에 `LOAD_HANDLING`, 인테이크는 `NAVIGATION`). **ADR-038 이 `NAVIGATION`/`navigation` 에서 잡은 드리프트와 같은 클래스**라 값을 하나 더 박는 대신 **출처를 하나로** 만들었다 → **`StepKind::action_capability()`** 단일 출처를 플래너와 인테이크가 함께 읽는다(`match` 라 새 스텝 종류가 생기면 컴파일러가 결정을 강제). 판정은 **"한 로봇이 전부"** — `mission_robot` 이 *"legs cannot be split across robots"* 라 *"누구는 몰고 누구는 든다"* 는 답이 아니다. **모드 A 는 글자 그대로 그대로**(첫 스텝이 언제나 주행을 만들고 액션이 없어 파생 결과가 `[NAVIGATION]`, 핀 테스트 고정). **양성 대조 실시**(수정을 끄면 음성 2건이 실제로 실패). **실환경 양방향** — 선언을 좁히면 `no_capable_robot` 0→6 + 사유 보고, 되돌리면 거부 멈추고 `processing` 복귀. 거부는 제출이 아니라 **틱**에서 난다(ADR-033). 검증 = clippy **0**(workspace) · **workspace 1991 passed** · fleet **133**(이전 129).
- **F1 원문 —** **인테이크가 스텝을 보지 않는다.** 수용 검사(`fleet_core.rs:732`)가 **`NAVIGATION` 고정**이라, `load_handling` 을 아무도 선언하지 않은 플릿에 `pick` 오더를 넣으면 **거부도 실패도 없이 수용된 뒤 배차되지 않는다**(실측: 수용 28→33 증가하는 동안 완료 6 고정 · 거부 0 · 실패 0. 능력을 되돌리자 즉시 재개). **#125 가 닫으려던 침묵의 변종** — 그때는 거부를 삼켰고 지금은 **거부할 줄 몰라서 방치한다**. 기한 축(슬라이스 ③)이 없어 아무것도 이 오더를 실패시키지 않는다. 고칠 자리 = 수용 검사가 **요구 능력을 스텝에서 파생**(모드 A 는 지금과 동일하게 `NAVIGATION` 만 나온다). **작은 수정.**〔해소됨 — 위 참조〕
- **F2 원문 — 커미셔닝 폭발 반경 + 재시도 경로 부재.** `commission_robots` 가 `robot_instances` **전 행**을 밀어, 이 솔루션에 배정되지도 않은 로봇 한 대의 카탈로그 밖 능력이 **start 를 409 로 막았다**(실측: `AMR-500-0001 declares unknown capability 'navigate'`). 게다가 그때 **솔루션 상태는 이미 `Running(Live)`** 이고 재호출은 *already running* 409라 **스톱→스타트 말고 재커미셔닝 경로가 없다** — 정확히 **ADR-039 `SyncFleet` 이 존재할 자리**(첫 실환경 런이 그 필요를 스스로 만들었다). 부수 관측 = `fleet_client.rs` 가 전량 푸시를 택한 근거인 *"`robot_assignments` 는 모양이 안 정해졌다"* 는 **실데이터로 반증**된다(`[{"instances":["SIM-01","SIM-02"],"model_id":"…"}]`). 레거시 어휘(dev DB `navigate`/`lift`/`tow`)는 카탈로그 어휘로 정리했다(`tow` → 벤더 확장 `x-probe-tow`).

**환경 메모(#127 신설)**: `fleet-serve` 는 기본이 조용하다 — 판정 증거(`InitFleet applied=N`)를 보려면 **`RUST_LOG=info`**. `/rewind` 는 `REDIS_URL` 이 있어야 하고, 없으면 미션 관측은 **WS 직접 접속**(`probe.fleet.v1` + `bearer.<jwt>`, node 24 내장 `WebSocket`).

**⭐ 다음 시작점(#127). TASK-066 슬라이스 ②-b2 — 발행 모드와 제어.** ②-b1 완료(#125: 거부 7종·취소 2종, ADR-034) · **항목 0 완료(#126: 엑스트라 관통, ADR-036)**. 남은 것:

0. ~~**오더 엑스트라 데이터**~~ **완료(#126, ADR-036)** — `reserved 7` + **`string extra_json = 8`** 한 덩어리로 받아 `OrderSpec` 에 살고, **모든 태스크**의 `parameters["host_extra"]`(예약 단일 키 — 평탄 병합이면 상위의 `target_x` 가 주행 목표를 덮는다)로 로봇까지 간다. `Struct` 기각 이유가 결정의 핵심 = **모든 수가 `double`** 이라 lot id 급 정수가 손상된다(*불투명하게 나르겠다면서 값을 왜곡하는 표현*은 약속이 성립하지 않는다). **`Eq` 를 잃었다**(`Value` 는 `Eq` 아님 — #125 의 `Copy` 건과 달리 이번엔 사실). 실환경 관통 확인. **남은 한 홉 = VDA5050 순수 이송**(액션이 없어 파라미터를 걸 자리가 없다 — 아래 1번이 만든다, 핀 테스트로 고정).
1. ~~**발행 모드 B/C**~~ **절반 완료(#126, ADR-037)** — **가변 길이 시퀀스가 섰다**: `OrderSpec.steps`(비면 모드 A = `[Move(origin), Move(destination)]` 기본값, 분기 아님) · 한 스텝 = **이동(필요할 때) + 행위(있을 때)** · **같은 노드 연속이면 이동 생략**(연속 적재 = 두 번 받되 두 번 가지 않는다) · 어휘 = VDA5050 액션명 `navigate`/`pick`/`drop` · proto `steps` + gRPC + order-sim 예약 `steps` 관통. **남은 것 = 작업양식 id 참조**(기준정보 조회 — `job_templates` 는 Solution DB 이고 Fleet 은 Solution 의존이 0이라 **B12 라이프사이클 뒤에 있다**) · `PackRef` 스텝(모드 C 나머지 절반). 〔원문〕 `JobTemplate` 실행계 배선 신설. **어휘는 「작업양식」으로 확정**(B24 해소, #125). ⚠ **2구간 고정이 실패 패턴을 못 담는다** — 반도체 라인은 **다중 집하**(A 에서 하나, B 에서 하나)에 **연속 적재**(설비가 한 번에 둘을 준다)까지 오고, 그 구성을 **상위가 내려줄 수도** 있다(Master #125). 시퀀스는 **가변 길이 + 임의 순서**여야 한다.
2. **`StreamOrderStatus`** — 지금은 `GetOrderStatus` 폴링(회전 커서). 밀어 주면 커서가 필요 없어진다. **이월 B25 도 같은 자리** — `linked_mission_ids` 가 빈 벡터로 나가고 있다.
3. **제어 API**(시작/정지·예약 편집·**지목형 취소**) — 생기는 순간 **IA-Q9**(order-sim 이 역할을 안 본다)가 즉시 도래한다. 확률 취소(배경 소음)는 ②-b1 에 섰으므로, 남은 것은 *"그 순간 그 오더"* 를 재현 가능하게 누르는 쪽이다.

**〔완료됨 — ②-b1(#125)〕** ~~`OrderState{Rejected, Cancelled}` + ADR~~ → **ADR-034**(사유는 `Order` 필드 + 전용 이벤트. 계획서의 *"enum 이면 `Copy` 가 깨진다"* 전제는 부정확했고, 실제 기준은 평탄화 경로 수와 **누적 집계를 링에 묶지 않는 것**) · ~~거부 7종·취소 2종 + 대조 행 + 사유별 분포~~ → 전부 실데이터.

**〔완료됨 — 아래는 #124 착수 시점의 계획〕 ~~TASK-066 슬라이스 ② — 시뮬레이션 IA 4섹션 + 오더 시뮬레이션 뷰~~** **시안 확정 완료(#123, Master)** — `OrderSimulation.dc.html` 최종본이 브리프 요구를 전건 반영했고, 구현은 시안 원문 기준(브리프는 *왜*의 기록). 범위 = IA 4섹션(운영 / 솔루션 / **시뮬레이션** / 기준정보) · 발행 모드 B(`JobTemplate`)·C(지시서) · `OrderState{Rejected, Cancelled}` + 거부 7종·취소 2종 옵션 · 대조 모니터링(`StreamOrderStatus`) · **예약 목록·최근 발행 목록**(v1 에 없던 두 표면).

**착수 시 확인 2건**: ⓐ `RejectionReason` 을 enum 으로 두면 `OrderState` 의 `Copy` 가 깨진다 → 사유를 `Order` 필드나 이벤트로 나를지 결정 ⓑ `JobTemplate` 은 기준정보엔 있고 실행계가 소비하지 않는다 — 모드 B 가 그 배선을 신설한다.

**〔완료됨 — 아래는 #123 이 수행한 원래 계획〕 ~~host-sim 슬라이스 ① — 서버 관통~~** #122 후반 시뮬레이터 재논의에서 **계획이 확정**됐다(Master: *"추천대로 할 거고, 착수는 다음 세션에서"*). 논의 전문 = session_2026-08-01_002.md §시뮬레이터 재논의.

**⚠️ 정정(#122 후반)**: 이 문서가 직전까지 *"시뮬레이터 축이 열리면 오더 축이 자동으로 열린다"* 고 적었으나 **틀렸다**. 오더를 만드는 것은 로봇 시뮬이 아니라 **host-sim(TASK-066 · MS-008 · `HostInterfacePort`)** 이다(`OrderSource` 가 `Mes/Wms/HostSimulator` 인 이유). #121·#122 의 `*` 두 건은 원인이 **하나가 아니라 둘**이다 — 오더 축은 MS-008, 알람 발행자(B20)는 MS-006. ADR-017 이 *"서로 다른 두 관심사를 'sim' 한 단어로 뭉뚱그린 것"* 을 근본 원인으로 지목했는데 같은 함정에 빠졌던 것.

**〔확정된 계획〕**

**① 오더가 흐른다 (서버 관통) — 시안 없이 착수 가능, 다음 세션은 여기부터**
`HostInterfacePort`(발행 + 상태 보고, ADR-006 §1.7 이 표로만 적어 둔 것을 코드로) · **Order Manager → `Vec<Mission>`**(발행 모드 A 순수 이송만) · `FleetUpdate.orders` · **관제 화면 `*` 제거** · host-sim 최소(주기 발행) · `OrderReceived`/`OrderCompleted` 실발행. **ADR 1건 동반** — `OrderState` 상태머신 변경은 나중에 반드시 "왜"를 묻는 종류. 기존 화면이라 IA 불요.

**② 시뮬레이션 섹션 + 옵션 — 시안 도착 후**
**IA 4섹션**(운영 / 솔루션 / **시뮬레이션** / 기준정보, 하위 호스트·로봇, RBAC = Engineer/Developer 축) · 호스트 시뮬 뷰(발행 모드 A/B/C · 거부 7종 · 취소 2종 주입) · **대조 모니터링** · `OrderState` 확장(`Rejected`+사유 / `Cancelled`).

**③ 기한과 실패**
페이로드 기준정보에 **최대 노출 시간**(냉동식품·웨이퍼 — Master 예시) · `DeadlineExceeded` · 실패 보고에 **페이로드 위치 + 초과량**(폐기 판단 재료, 판단 자체는 host 몫) · `OrderFailed` → Alarm → 관제 → **사람 개입**. **B20 의 첫 실발행자가 여기서 나오고 #122 알람 스트립이 실데이터를 받는다.**

**④ 재연결 동기화** (Master 요구 ④)
`InitFleet` 식별 연속성 → 최소 영속(오더↔미션↔로봇 매핑) → **로봇 state 기반 복구**(죽은 건 Fleet 뿐, 로봇이 진실을 들고 있다 — VDA5050 모델) → host 재조정. **복수 라이브가 딸려 열린다.** ADR 후보: *"Fleet 은 어디까지 기억하고 무엇을 로봇에게 되묻는가"*.

**〔다른 후보〕** **B15**(고급 traffic + 재계획 — 도래 신호 기록됨, 포트 계약 확장 = ADR 후보, 착수 전 결정 4건. **오더 축이 서면 경합 부하가 생겨 전제가 충족된다**) · 로봇 시뮬(MS-006 — stub 이 아직 굴러가므로 급하지 않고 첫 실어댑터 B2 와 묶는 편이 낭비가 적다) · B11 잔여(WebRTC).

② **#121 이 드러냈으나 손대지 않은 세부 3건**(트리거 없이 대기, 전체 기능 구현 후): **로봇 상태색 정합**(시안 대비 2건 — 충전중 시안 틸↔구현 주황이며 **예약 존 `#F57C00` 과 겹친다** · 대기 시안 회색↔구현 초록. 마커·범례·로스터 칩·stats 가 한 몸이라 묶어서 판단) · **미션 탭 stats 클릭 필터**(시안엔 있으나 `FleetEvent` 에 대상 상태가 없어 계약 확장 동반) · 로봇 탭 5칸(시안 4칸 + `Offline` — 계약이 시안보다 넓은 **의도적 확장**으로 유지).

③ ~~**Master 사후 확인 잔여 1건**(#118 ③ 밀크런 링 구조)~~ **종결(#125, Master)** — *"창고 양문 링이 괜찮니 아니니 신경 안 써도 된다"*. 관제 테스트용 **레퍼런스 맵은 제품이 완성도를 갖춘 뒤 Master 가 직접 작성**한다. 데모 월드의 기하는 그때까지 임시물이므로 확인 대상이 아니다.

**환경 메모(#120 신설 — 개발환경 정책·재현 체계)**: 서드파티 인프라는 **compose 유일 경로 + 태그 패치 고정**(`deploy/README.md` §Dev-infra policy — redis `7.4.10-alpine` · influxdb `2.7.12`). 새 머신 구축 = `.cowork/04_implementation/dev_environment_guide.md`(protoc 4551 함정 포함) · 환경 점검 = `powershell -ExecutionPolicy Bypass -File deploy/doctor.ps1`. `rust-toolchain.toml` 이 **1.96.0** 을 고정(CI 도 rustup shim 경유 적용 — stable 이 올라도 리포는 핀 유지, 승격은 게이트 후 단독 커밋). vitest 는 **반드시 `client/` 에서 실행**(리포 루트 실행이 루트에 가짜 `node_modules/.vite` 를 만든다 — #119 잔재를 #120 에서 청소).

**환경 메모(#118 신설 — 데모 무대 상시 기동)**: 관제 데모를 눈으로 보려면 fleet 을 데모 월드로 띄운다(`deploy/README.md` §Demo world):

```bash
JWT_SECRET=<Solution 과 동일> WORLD_IR_PATH=deploy/examples/demo-world.ir.json \
DEMO_PATROL="N-C3,N-WH-N,N-SHIP,N-WH-S" \
cargo run -p probe-fleet-server --features serve --bin fleet-serve
```

`demo-world.ir.json` 은 e2e 시드와 런너가 공유하는 단일 SSOT — 레이아웃을 바꾸려면 이 파일을 바꾸고 핀 테스트(`servers/fleet/tests/demo_world.rs`)와 시드 재실행으로 양쪽을 함께 옮긴다.

**클라 게이트(#125 갱신)**: `npx tsc -b --force` · `npm run lint` · `npx vitest run`(**182**) · `npm run e2e`(**64**). Redis 필요 시 `docker compose up -d redis`(되감기 — 없으면 /rewind 503, 나머지 정상).

**환경 메모(#123 신설 — 오더 시뮬레이터)**: 관제 오더 레인에 실데이터를 채우려면 fleet 옆에 **별도 프로세스**를 하나 더 띄운다(`deploy/README.md` §Order Simulation server):

```bash
ORDER_SIM_SCHEDULE=deploy/examples/demo-order-schedule.json \
JWT_SECRET=<Solution·Fleet 과 동일> \
FLEET_GRPC_URL=http://127.0.0.1:51061 ORDER_SIM_RATE=1 \
cargo run -p probe-order-sim-server --features serve --bin order-sim-serve
```

**#124 갱신**: `JWT_SECRET` 이 **필수**가 됐다(없으면 기동 거부 — 콘솔이 `GET /state` 를 자기 액세스 토큰으로 읽는다). 읽기 표면은 `ORDER_SIM_HTTP_ADDR`(기본 `0.0.0.0:51071`), 클라는 `VITE_ORDER_SIM_URL`(기본 `http://127.0.0.1:51071`).

**#125 신설 — 거부·취소 실환경 확인법**: 거부는 **원인으로 만든다** — 예약의 `destination` 을 월드에 없는 노드(예: `PLATFORM-9`)로 두면 그 예약 발행분이 전량 `DestinationUnavailable` 로 돌아온다(확률 다이얼 없음, ADR-034). 취소는 `ORDER_SIM_CANCEL_RATE=0.4`(배경 소음, 발행 후 30 s sim 안 임의 시점). **함정 2건(#125 실측)**: ⓐ 큐가 발산한 상태에서는 취소가 **전부 `before_start`** 로 잡힌다(아무도 안 가져갔으니 당연) — `in_flight` 를 보려면 처리량에 맞춘 예약으로 굴려야 한다 ⓑ order-sim 을 재기동하면 외부 id 가 `OSIM-000001` 부터 다시 매겨져 **Fleet 이 `DuplicateOrder` 로 거부**한다(가드는 정상 동작, 시뮬 인공물). 깨끗한 관측을 원하면 fleet 도 함께 재기동한다.

단위는 **예약**(출발 설비마다 그 설비의 작업 주기)이고 `ORDER_SIM_RATE` 가 시간을 압축한다. **함정(#123 실측)**: 데모 주기를 처리량보다 빠르게 두면 **큐가 발산한다**(2대에 미션 12건 — 45/60/90초 @ 3배속). `demo-order-schedule.json` 은 2대 기준 150/180/300초로 맞춰 뒀다. 또 하나 — **`/rewind?limit=N` 은 오래된 쪽부터 자른다**: 최근 상태를 보려면 `from_ms` 를 올려야지, limit 만 키우면 앞 구간만 더 읽는다(이번 세션에 "인테이크 실패"로 오독할 뻔했다).

**#114 가 남긴 관측(등재 아님, 참고)**: 시뮬 플릿은 접지 진실을 알아 **항상 `localized: true`** 를 보낸다. 즉 A4-a 가 연 경로는 **실 VDA5050 어댑터가 붙기 전에는 제품에서 자연 발생하지 않는다**(이번 검증은 sim 을 일시적으로 뒤집어 실서버로 굴린 뒤 되돌렸다). 첫 실어댑터 착수 시 B2 묶음과 함께 재확인 대상.

**환경 메모(#114 갱신 — 바이너리 이름이 전부 바뀌었다)**: `<서버>-<동사>` 로 통일됐다(이월 A11).

```bash
cargo run -p probe-solution-server --bin solution-serve                                # 출하 (8080)
cargo run -p probe-solution-server --bin solution-serve-test --features test-support   # E2E (8080)
cargo run -p probe-solution-server --bin solution-migrate
cargo run -p probe-solution-server --bin solution-openapi > servers/solution/openapi.json
cargo run -p probe-fleet-server --features serve --bin fleet-serve                     # 8081
cargo run -p probe-fleet-server --bin fleet-openapi > servers/fleet/openapi.json
```

구 이름(`serve`·`migrate`·`openapi`·`serve-test`·`probe-robot-server`)은 더 이상 없고 `target/debug/` 의 잔여 산출물도 지웠다 — 그 이름으로 실행하면 그냥 실패한다(조용히 옛 바이너리가 뜨는 것보다 낫다). 규칙은 `coding_convention.md` §Rust.

**환경 메모(#113 유지)**: 관제 시드 흐름을 실서버로 보려면 **시뮬 플릿의 serial(`SIM-01`/`SIM-02`)과 같은 이름의 로봇 개체가 기준정보에 있어야** 한다 — 없으면 저장이 "미등록 로봇" 으로 거부된다(설계대로).

**함정(#114 실측)**: `npm run dev` 는 5173 이 물려 있으면 **말없이 5174·5175 로 올라간다**. Playwright 는 5173 만 보므로, 이전 세션의 죽지 않은 vite 가 남아 있으면 **E2E 가 옛 코드를 테스트한다**. 기동 전 `netstat -ano | grep :517` 로 확인하고 남은 것을 죽인다(이번 세션에 실제로 4:23·6:06 자 vite 두 개가 살아 있었다).

**A7 후속(ADR-030 §Consequences)**: 조직 계층(상위 조직 + 재귀 필터) · 인가(역할별 팬아웃/목록 스코프) · 실제 멀티테넌시(격리·RBAC·과금, 여전히 별도 ADR).

**A2 후속(ADR-029 §Consequences)**: 비대칭 키 전환(Fleet 이 별도 신뢰 도메인에 배포될 때) · 역할별 팬아웃 스코프(인가) · 로그아웃 즉시 소켓 폐기(Solution JWT 폐기 목록과 같은 문제).

**환경 메모(#112 갱신)**: `fleet-serve.exe` 는 이제 **`JWT_SECRET` 없이 뜨지 않는다** — Solution 과 **같은 값**을 줘야 한다(다르면 관제가 401 로 계속 재연결한다). `AUTH_ACCESS_TTL_SECS` 를 낮춰(예: 30) 띄우면 만료→재발급→재연결 경로를 분 단위로 관측할 수 있다. 〔이전〕 **환경 메모(#111)**: 실환경 기동 = `docker compose -f deploy/docker-compose.yml up -d postgres`(#110 컨테이너가 살아 있으면 재사용) → `serve.exe`(8080, `DATABASE_URL`·`JWT_SECRET`·`OTA_PUBLIC_KEY`·`MAP_STORAGE_ROOT`) → `fleet-serve.exe`(8081) → `npm run dev`(5173). 캡처·조작 스크립트는 `client/node_modules/.probe-*.mjs`(모듈 해석 + gitignore), git bash 인자 보호는 `MSYS_NO_PATHCONV=1`.
**신규 함정 3건**: ① **vite 는 IPv6(`::1`)에 바인딩한다** — `curl 127.0.0.1:5173` 은 연결 거부이고 `localhost:5173` 이라야 200. IPv4 로만 확인하면 "안 떴다"고 오판한다. ② **목록 API 페이지는 0-based** — `page=1` 은 `total` 은 맞게 주면서 `items` 만 비워 보내 "데이터 없음"으로 읽힌다. ③ **로그인 응답 토큰 필드는 `access_token`**(`token` 아님). ④ git bash 로 한글이 든 JSON 을 `curl -d` 하면 인코딩이 깨져 400 — node `fetch` 로 보낸다.
**로그인 셀렉터**는 `e2e/helpers.ts` `loginAsAdmin` 과 같은 출처를 쓴다(`이메일 또는 사번` / `비밀번호` / `로그인`).

**푸시 상태 — #124 전량 푸시 완료**(`4d4c3a0..1012803`, 커밋 9건, 작업 트리 clean). 〔이전〕 **#119 전량 푸시 완료**(커밋 14건: `1092e44` #118 소급 마감 … `758d0b4` Redis 재접속 + 마감 docs). 〔이전〕 **#112 전량 푸시 완료**(#113 세션 시작 시 실측 정정: 작업 트리 clean, `origin/develop` HEAD = `96e21ed`). 이전 표기("A7 분 미푸시")는 마감 직후 기준이라 stale 이었다.

**환경 메모(#113 갱신 — 중요)**: **E2E 는 `serve` 가 아니라 `serve-test` 로 띄운다.**

```bash
cargo run -p probe-solution-server --bin serve-test --features test-support
```

서버 바이너리가 **둘**이다 — `serve`(출하) / `serve-test`(E2E, 강제 삭제 경로 포함). `serve-test` 는 `required-features` 라 **기본 빌드·`cargo test` 가 아예 건너뛴다**. 하나였을 때는 `cargo test` 가 feature 없이 덮어써서, 다시 띄우면 멀쩡해 보이는데 경로만 없는 상태가 됐다(이 세션에서 한 번 당했고, Master 지적으로 **경고 문서 대신 이름 분리**로 구조를 고쳤다). 잘못 띄우면 `auth.setup.ts` 가 셋업에서 실패해 **40건이 아예 안 돈다**(조용한 DB 오염보다 낫다는 의도). `serve-test` 는 기동 로그에 `THIS BUILD MUST NOT BE DEPLOYED` 를 찍는다 — **`serve` 에서 이 줄이 보이면 배포 사고다**. 릴리즈 빌드는 `--all-features` 금지(그러면 `serve` 에도 딸려 들어간다).
서버 통합 테스트는 `TEST_DATABASE_URL` 과 함께 **`PROBE_REQUIRE_DB=1`** 을 준다 — 변수를 잊은 실행이 skip 하고 그린을 보고하는 것을 막는다(#109·#112 2회 발생).

**환경 메모(#115 갱신 — 통합 스위트는 전용 DB 를 쓴다, 이월 A10)**: `TEST_DATABASE_URL` 은 이제 **`probe_solution_test`** 를 가리킨다(개발 DB 아님).

```bash
export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
export PROBE_REQUIRE_DB=1
cargo test -p probe-solution-server --tests            # 139 (default)
cargo test -p probe-solution-server --features test-support --tests   # 146
```

DB 가 없으면 `CREATE DATABASE probe_solution_test OWNER probe;` 한 번(마이그레이션은 접속 시 자동). 개발 DB 를 가리켜도 **동작은 한다** — 회수가 네임스페이스 기준이라 delta 0 은 그대로 성립하고, 차이는 브라우저로 보는 DB 에 한 실행분이 상주하느냐뿐이다. 테스트가 만드는 모든 행의 이름은 `common::name` / `common::stable_name` 을 거쳐 **`t-<suite>-…`** 로 찍히고, 픽스처가 **시작 시** 그 네임스페이스만 회수한다(종료 시가 아닌 이유 = Rust 에 async Drop 이 없어 패닉한 테스트가 후행 정리에 도달하지 못한다).

**환경 메모(#115 — 자산 루트 이동)**: `map-storage/` · `ota-storage/` → **`storages/map/` · `storages/ota/`**. 환경변수 이름(`MAP_STORAGE_ROOT`·`OTA_STORAGE_ROOT`)은 그대로고 기본값만 바뀌었다. ⚠ `storage_path` 는 DB 에 **루트를 포함해** 저장되므로 루트를 옮기면 DB 포인터도 함께 고쳐야 한다(#115 에서 7행 재작성 — 상세는 이월 B10).

### 이월 백로그 표 (상시 휴대 — #105 신설, Master 지시)

> **이월의 단일 SSOT.** 매 세션 브리핑에 포함하고, 항목 추가/해소 시(및 `마무리` 시) 이 표를 갱신한다. Master 가 보고 그때그때 착수를 지시한다. 상세 배경은 출처 세션 로그.

**지금 지시만 하면 착수 가능 (트리거 없음)**

| # | 항목 | 내용 | 출처 |
|---|------|------|------|
| ~~A1~~ | ~~시안 ↔ 실화면 동기화~~ **해소(#111)** — 기준정보 **9/9 전건 2단** + 솔루션·편집기 세부 대조 완료. 편집기는 시안과 정합(오히려 구현이 앞섬: 시안이 "후속 제공"으로 둔 노드·링크·앵커·장비 레이어가 이미 동작). 잔여 미구현은 전부 **계약 부재**라 아래 개별 행(A7·A8)과 트리거 대기(B5·B13)로 분해 등재 | #109 → #111 |
| ~~A7~~ | ~~조직 도메인 재정의 (org 참조 스레딩)~~ **해소(#112, ADR-030)** — 조직 = **순수 라벨**(격리·권한·과금 경계 아님, 어떤 쿼리도 조직으로 행을 숨기지 않는다). 스레딩 **8종**(현장·고객 데이터) / **제외 3종**(벤더 카탈로그) · 전부 nullable + `RESTRICT` · 사용자만 **폼에서** 필수 · 상태 `Active`/`Inactive` · 삭제는 **사전 참조 검사 후 사유 + 대안**. 시안 3장 수정 완료(담당자 컷·데이터셋 컬럼 컷·통계 8종·삭제 거부 다이얼로그). **계층(상위 조직)은 후속** — 재귀 필터가 조직 필터의 전 목록 쿼리를 바꾼다 | #111 → #112 |
| ~~A8~~ | ~~기준정보 계약 갭 묶음~~ **해소(#113)** — Master 아이디어대로 **서버 확장 없이 `*` 표기**로 처리(릴리즈 1.0.0 전까지). `DetailAttribute.pending` 을 켜면 셸이 라벨에 `*`(장식, `aria-hidden`) + 값 자리에 **"계약 준비 중"** + 격자당 범례 한 줄을 낸다 — 별표만으로는 낭독기가 어느 항목인지 모르므로 **뜻은 글이 진다**. **대상 목록이 실사로 줄었다**: 조직 상태는 #112 에서 이미 구현, 사용자 계정 잠금도 구현, **조직 담당자는 ADR-030 이 의도적으로 기각**한 것이라 표시하면 안 된다(없는 계획을 만든다). 최종 8칸 = 사용자 3(표시명·이메일·최근 로그인) · 배경 1(층) · SW 4(설명·호환성·MES/WMS 엔드포인트·인증). **속성이 아닌 것**(미리보기 캔버스·버전 비교·비밀번호 리셋)은 기존 사유 문구 관용구 유지. 규칙 = `ui_spec` §3.1.1, 가드 = `e2e/users.spec.ts` | #111 → #113 |
| ~~A8-원안~~ | ~~서버 확장 판단~~ **보류 유지** | 2단 전환은 끝났고 **계약에 없어 못 채운 칸**들의 목록이다. 조직: 상태·담당자 / 사용자: 표시명·이메일·최근 로그인·비밀번호 리셋·계정 잠금 / 배경: 층·미리보기 캔버스·버전 비교 / SW 패키지: 설명·호환성·MES/WMS 엔드포인트·인증. 각 화면은 현재 **빈칸 대신 사유를 표시**하거나 항목을 뺀 상태. **Master 아이디어(#113)**: 릴리즈 1.0.0 전까지는 서버 확장을 미루고, 시안↔구현이 불일치하는 자리에 **애스터리스크(`*`) 표식**을 달아 "시안에 있으나 아직 없음"을 화면에서 일관되게 알린다 — 착수 시 이 방향으로 설계 | #111 → #113 |
| ~~A2~~ | ~~Fleet WS `/ws` 인증~~ **해소(#112, ADR-029)** — 서브프로토콜 Bearer + 공유 HS256 검증 + `exp` 도달 시 close 4401(클라 재발급 재연결) + `JWT_SECRET` 없으면 기동 거부. 후속 3건은 ADR-029 §Consequences(비대칭 키 · 역할별 스코프 = 인가 · 로그아웃 즉시 폐기) | #109 → #112 |
| ~~A3~~ | ~~테스트 DB 격리 or 라이브 회수 경로~~ **해소(#113)** — 해법은 격리도 고정 시드도 아닌 **테스트 전용 강제 삭제 API**(Master 제안). 누적은 게으름이 아니라 **구조**였다: 논리삭제(사용자) · 단일 라이브 보호(승격 솔루션) · 라벨 `RESTRICT`(조직·배경) · 승인 팩 불변 — 네 규칙 다 운영에서 옳고 공개 API 로 우회 불가. `test-support` **cargo feature**(런타임 플래그 아님 — 꺼지면 바이너리에 코드가 없다)로만 컴파일되는 `DELETE /test-support/{entity}/{id}` + E2E `cleanup` 픽스처. 폭발 반경 = **소유한 것만**(형제 행 불가침, 막히면 409 로 이름 제시). feature 없이 띄우면 셋업이 **스위트를 세운다**. `PROBE_REQUIRE_DB=1` 로 skip-그린도 동봉 해소. **판정 = 전체 E2E 전후 16개 테이블 delta 0**. ⚠ **범위 한정**: 닫힌 것은 E2E 뿐이고 **Rust 통합 스위트는 여전히 쌓인다** → 신규 **A10** | #109 → #113 |
| ~~A10~~ | ~~Rust 통합 스위트 뒷정리~~ **해소(#115)** — Master 승인(권장안 ①+③). **격리 + 회수 두 축을 같이** 걸었다. 〔①격리〕 `TEST_DATABASE_URL` 은 이미 독립 변수였고 가리키는 곳만 개발 DB 였다 → **`probe_solution_test` 전용 DB**(`connect_and_migrate` 가 마이그레이션을 스스로 적용해 코드 변경 0). 개발 DB 는 이제 Rust 스위트가 **건드리지 않는다**(실측 확인). 〔③회수〕 정리를 종료가 아니라 **픽스처 시작 시**에 한다 — Rust 엔 async Drop 이 없어 `#[tokio::test]` 가 패닉하면 후행 정리 호출에 도달하지 못하고, 그러면 **실패한 실행에서만 정확히 누수**한다(잔재가 가장 헷갈리는 순간). 진입 시 회수는 멱등이고 패닉을 견딘다. 〔구조〕 이름을 테스트가 못 고르게 했다 — `common::name(tag)` / `stable_name(tag)` 가 **`t-<suite>-…`** 를 찍고(`SUITE = env!("CARGO_CRATE_NAME")` 이라 바이너리마다 자동으로 갈린다), 픽스처는 **딱 그 네임스페이스만** 회수한다. 바이너리는 한 DB 를 공유하며 동시 실행되므로 더 넓게 지우면 **형제 스위트의 살아 있는 픽스처를 지운다**. 새 테스트가 실수로 누수를 되살릴 수 없다 — 이름을 얻는 편한 길이 이미 소유된 것뿐이다. 〔범위〕 cascade 는 `test_support.rs` 의 형제 구현(그쪽은 out-of-process E2E 용이라 HTTP, 이쪽은 `fx.pool` 을 직접 들고 있어 SQL — 그래서 `test-support` feature 없이도 산다). **audit_log 가 최대 누수(+29/run)였고 그 행들은 고정 시드 사용자 소유**라, 시드(`test-admin`·`test-gov-*`·`test-sweep-*`)도 `stable_name` 으로 네임스페이스에 넣어야 회수됐다. 〔실행이 잡은 것 2건〕 ⓐ 전 테이블이 `name` 을 가진 줄 알았으나 **인스턴스는 `serial_number`** — 첫 회수가 42703 으로 터졌다(옳은 방식으로 드러남) ⓑ **깨끗한 DB 가 잠복 순서 의존을 드러냈다** — `admin_user_id` 가 시드를 보장하지 않고 조회만 했는데, 지금까지 **이전 실행이 남긴 `test-admin` 행**이 그 구멍을 메우고 있었다(누적이 결함을 가리고 있었다). 〔판정〕 **default 3회 연속 · feature 2회 연속, 19개 테이블 delta 0**. 정상상태는 **평평한 것이지 빈 것이 아니다**(한 실행분을 계속 보유). 개발 DB 잔재 36건은 강제 삭제 API 로 청소해 세션 시작 스냅샷과 동일 복원 | #113 → #115 |
| ~~A10-원안~~ | ~~범위 정정 배경~~ | A3 가 닫은 것은 **E2E 뿐**이다. `servers/solution/tests/*` 는 라우터로 직접 행을 만들고 대부분 지우지 않는다 — #113 에서 스위트 3회 실행에 **사용자 +30**(`op-*`·`rsv-*`·`test-ipwire-*`·`gov-*`), 배경·작업지시서도 함께. E2E 와 같은 클래스이고 같은 강제 삭제 경로를 쓸 수 있다(테스트가 `fx.pool` 을 직접 들고 있어 더 쉽다). 현재 임시 대응 = `purge-test-data-api.mjs` 가 해당 접두사를 받아 냄. **"delta 0" 은 E2E 한정이라는 점을 기록해 둔다** | #113 |
| ~~A11~~ | ~~서버 바이너리 이름 정규화~~ **해소(#114)** — 전 서버를 **`<서버>-<동사>`** 로 통일: solution `serve`→`solution-serve` · `serve-test`→`solution-serve-test` · `migrate`→`solution-migrate` · `openapi`→`solution-openapi`, robot 은 패키지 이름 기본값 대신 **`robot-serve`** 를 명시(`[[bin]]` 신설), fleet 은 이미 정합이라 무변경. 실사용 9곳 + 산문 언급 전량 갱신, **당시 기록(세션 로그·archive·Done Task 셀)은 손대지 않았다**. `target/debug/` 에 남아 있던 구 이름 산출물(`serve.exe`·`migrate.exe`·`openapi.exe`·`serve-test.exe`·`probe-robot-server.exe`)도 제거 — 남겨 두면 그게 정확히 A11 이 없애려던 혼동이다. 규칙은 `coding_convention.md` §Rust 표에 등재해 드리프트를 막았다 | #113 → #114 |
| ~~A11-원안~~ | ~~이름 정규화 배경~~ | 워크스페이스에 명명 방식이 **셋**이다: solution = 맨 동사(`serve` · `migrate` · `openapi`) / fleet = 접두사+동사(`fleet-serve` · `fleet-openapi`) / robot = 패키지 이름(`probe-robot-server`, `[[bin]]` 미선언 기본값). **지금 충돌하지는 않는다**(fleet 이 접두사로 이미 피했다). 문제는 두 가지 — ① `serve.exe`·`migrate.exe`·`openapi.exe` 는 **주인이 안 적힌 일반명사**라 프로세스 리스트·`target/debug/` 에서 무엇인지 알 수 없다 ② 누가 다른 크레이트에 같은 이름 bin 을 선언하면 **`target/debug/` 같은 경로에 떨어진다** — #113 의 `serve`↔`serve-test` 덮어쓰기와 **정확히 같은 클래스**이고, 지금은 안전장치 없이 관례에만 기대고 있다. 방향 = fleet 방식(접두사+동사)으로 통일. **비용**: `--bin serve|migrate|openapi` 참조 13파일 중 **실사용 9곳**(`Cargo.toml` · `deploy/{README.md,purge-test-data-api.mjs}` · `client/{playwright.config.ts,e2e/auth.setup.ts}` · `servers/solution/src/{openapi.rs,bin/*.rs}` doc comment · `coding_convention.md`). 나머지 4곳은 세션 로그·아카이브라 **당시 기록이므로 손대지 않는다** | #113 |
| ~~A9~~ | ~~E2E 화면 결정론~~ **해소(#115)** — Master 지시로 A(고정 시드) + B(쓰기 spec 이름 고정)를 **둘 다**. 〔A〕 `e2e/seed.setup.ts` 를 setup 프로젝트로 신설(auth → seed → chromium) — 아홉 뷰가 각각 대표 상태를 갖는 **타임스탬프 없는 고정 데이터셋**을 멱등 생성(이름으로 조회하고 없을 때만 만든다. 갱신까지 하면 사람이 만져 둔 상태를 매번 되돌린다). 접두사는 **`demo-`** — `e2e-` 를 쓰면 `cleanup` 픽스처와 purge 스크립트가 시드를 지우므로 **정리가 곧 시드 파괴**다. 이름 상수는 `seed-data.ts` 로 분리(Playwright 는 테스트 파일끼리 import 를 거부한다). **실사가 실결함 1건**: `master-layout.spec.ts` 가 여섯 뷰에서 그리드 **첫 행**을 잡고 있었다 — 통과하던 이유는 이 머신 개발 DB 에 마침 행이 있었기 때문이고, 뷰가 비면 조용히 skip 되어 회귀를 놓치며 다른 머신에서는 아예 다른 행을 잰다. 시드 행을 이름으로 겨냥하게 바꿨다(로봇은 Pattern B 라 목록이 **모델**이라는 것도 실행이 알려 줬다). 〔B〕 `Date.now()` **전건 제거**(12 spec · 29곳 → 0). 고정 이름이 이전 실행 잔재에 409 로 막히는 문제는 **`Cleanup.reclaim()`** 신설로 해소 — teardown 은 테스트 실패엔 돌지만 **프로세스가 죽으면 못 돈다**, 그게 타임스탬프의 존재 이유였다. 이름은 **spec 마다 유일**하게 줬다(A10 의 네임스페이스와 같은 교훈 — `solutions` 와 `backgrounds` 가 둘 다 `e2e-bg` 를 쓸 뻔했다). 픽스처를 안 쓰던 4개 spec 은 `./fixtures` 의 `test` 로 이전했고, `layout-editor` 는 자체 강제 삭제 기구가 있어 같은 경로의 `reclaimByName` 을 붙였다. **결과 = 화면이 실행마다 문자 단위로 같다** → 스크린샷 비교의 전제가 처음으로 성립(후속). 〔검증〕 E2E **48**(47 + seed) 그린 · 시드 2회차에도 10행 그대로(멱등, 정리가 먹지 않음) · tsc · eslint 0 error · vitest 131. 〔관측〕 실행 간 개발 DB delta 는 **`audit_log` +17 하나만** 남는다 — `admin` 이 한 행위의 감사 기록이라 사용자 삭제로 회수되지 않는다(#113 의 "16개 테이블 delta 0" 이 19개 중 16개였던 이유). A9 범위 밖이라 손대지 않았고, 필요해지면 별도 항목 | #113 → #115 |
| ~~A9-원안~~ | ~~배경~~ | spec 12개가 `Date.now()` 로 매 실행 새 세계를 만든다(순수 읽기는 `app-shell`·`master-layout` 둘뿐). 잔재는 A3 가 닫았지만 **볼 때마다 데이터가 다른 것**은 그대로다 — #110·#111·#112 가 전부 브라우저 육안으로 결함을 잡았으므로 시안 대조 비용에 직접 붙는다. 해법 = 고정 시드(멱등) + 읽기 spec 을 그 위로. **급하지 않다**(잔재가 없으니 손해는 대조 편의뿐) | #113 |
| ~~A4-a~~ | ~~측위 미수렴(`localized`) 계약 관통~~ **해소(#114) — A4 전건 종결** | 좌표를 `Option` 으로 바꾸지 않고 **VDA5050 이 스스로 쓰는 모양**(`agvPosition.localized`)을 그대로 나른다 — 플래그는 좌표 옆에 붙어 다니고, 클라 런타임 프레임 가드가 `x/y/theta` 를 필수 숫자로 요구하는 것도 그대로 산다. 관통 = 어댑터(`mapper.rs`, **`agv_position` 부재도 `localized:false` 로 접는다**) → ports `RobotStateUpdated.localized`(serde default `true` — 필드 이전에 쓰인 페이로드는 전부 "이 pose 는 의미가 있다"는 뜻이었다) → `RobotSnapshot`(`initial` = **false**, 한 번도 보고 안 한 로봇은 원점에 서 있는 게 아니다) → `RobotLive` → openapi 재생성 → 클라 `livePose = localized ? pose : null`. **딸려 온 회귀를 함께 막았다**: 팝업이 마커에 앵커돼 있어 측위 전 로봇은 **초기 위치 지정에 닿지 못하게 됐다**(시드가 가장 필요한 로봇이 그 로봇이다) → 앵커를 현장 중앙으로 두고 팝업이 **"위치 미상"**을 직접 말한다. 부수 정정 = `interface_contract` §6.3.1 예시가 구현에 없는 `map_id`·`driving`·`battery_soc` 를 적고 있었다 → 실 `RobotLive` 로 교체 + SSOT 표기 | #109 → #114 |
| ~~A4-b~~ | ~~초기 위치 지정 UI 위치·정체성~~ **해소(#113)** — Master 지적("관제 맵 아래 긴 폼은 자리가 아니다"). 실사에서 더 큰 문제가 드러났다: **초기 위치 지정이 두 벌**이었고 양쪽 다 반쪽이었다(기준정보 `seed_pose` = 저장되지만 **소비처 없음** / 관제 폼 = 화면엔 반영되나 **새로고침에 소멸**, 게다가 로봇 ID 를 손으로 타이핑). 좌표 입력 폼을 없애고 **로봇 팝업 → 지도 2클릭**(위치·방향)으로 옮긴 뒤 `robot_instances.seed_pose` 로 영속·하이드레이트. 0021 마이그레이션이 "소비처 = 관제 맵"이라 적어 둔 자리가 이제 실제로 채워졌다 | #113 |
| ~~A5~~ | ~~초기 뷰가 현장 범위를 다 담게~~ **해소(#110)** — `fitResolution`(담기는 계단 중 최대 확대) + `paddedExtent` + `showFullExtent`. 원인은 줌 상수뿐 아니라 OL `View({extent})` 가 해상도 상한을 짧은 변에 맞춰 자른 것 | | #109 → #110 |
| ~~A6~~ | ~~미니맵이 좌하단 대상과 겹친다~~ **해소(#114)** | Master 방침대로 지도 도구의 표준 관용구(접기/펼치기 토글 + 접힌 상태 기억)를 그대로 적용. OL `OverviewMap` 이 토글을 내장하지만 **접힘을 이벤트로 알리지 않아**(`handleToggle_` 은 사설 필드만 뒤집는다) 버튼 클릭을 직접 듣는다 — OL 자신의 리스너가 생성자에서 먼저 등록되므로 우리 핸들러가 볼 때는 이미 새 상태다. 지속은 `probe.minimapCollapsed`(localStorage). **`uiSlice` 에 두지 않은 이유**: `LayoutCanvas` 는 스토어를 모르는 leaf 캔버스이고 Storybook 에 Provider 가 없다 — 읽는 곳이 하나뿐인 값에 그 결합을 만들지 않는다(소비처가 늘면 그때 승격). 화살표 `«`/`»` 는 **접근성 이름이 될 수 없어**(낭독기가 "왼쪽 이중 꺾쇠"를 읽는다) `aria-hidden` 장식으로 두고 이름은 글로 준다(`미니맵 접기`/`펼치기` + `aria-expanded`) | #110 → #114 |

**트리거 대기 (도래 시 해당 세션이 흡수)**

| # | 항목 | 트리거 | 출처 |
|---|------|--------|------|
| B1 | TASK-152 ⑤ — `advance` 거취 + async-native 전환 ADR | TASK-142(첫 실어댑터) 전 | #104 |
| B2 | **실드라이버 전 묶음** — TASK-140 clippy unwrap 게이트(RSK-014 ③) · ports 생성자 동반 non_exhaustive ~15곳 · 센서 출력 struct 생성자 선제 제공 · IoSignalValue 등 enum 비대칭 · **TASK-104 실드라이버 후속(#117 C2 에서 병합)**: FINETECH/In2Power 실충전 드라이버 · Releasing 타임아웃 워치독 · opportunity charging | 첫 실드라이버/실어댑터 착수 전 — **A2 인벤토리 트립와이어(#106)가 새 plugin 크레이트 추가 시 자동 발화해 이 묶음으로 안내**(`core/probe-tests/src/plugin_inventory.rs`) | #104·#105 감사 → #117 |
| ~~B3~~ | ~~robot_id↔serial 런타임 매핑~~ **해소(#109)** — `FleetUpdate.robots[].serial_number` + 클라 `matchRobot`(id·serial 양쪽). 후속은 B12 | ~~관제 상세 세션 내~~ | #101 → #109 |
| B4 | ZoneTaxonomy 구 저장 태그(alias/변환/드롭 결정) | `load_world_model` 배선 시 | #102 |
| **B5** | TASK-146 모델 상세화(시각 DAG 등) + PackRef Approved 서버 검증 | 모델 상세화 착수 시 — **#111 이 트리거 근처까지 왔다**: 작업 템플릿 상세에 **순차 스텝 체인**(`mission_skeleton` 파생)을 붙였고, 시안이 그린 **분기·동기 DAG + 파라미터 슬롯 + 미션 프리뷰 + 버전 계열**은 모델이 순차 배열인 동안 그릴 것이 없어 미착수. 모델을 넓히는 순간 이 묶음이 걸린다 | #096 → #111 |
| **B13** | **장비 설치 유닛 · SW 배포 인스턴스 2-tier** | ui_spec §3.1.1 이 각각 *서버 확장 시점* / *MS-008 Agent 연계* 로 명시 이월. #111 이 두 상세 패널에 **왜 없는지를 표시**해 두었으므로, 계약이 생기면 그 자리를 목록으로 바꾸면 된다 | #089 → #111 |
| B6 | TASK-139 async 결정론 하네스 | MS-006 본격 착수 시 | #104 |
| B7 | **TASK-156 로봇↔CAD 프레임 정합**(ADR-027) + 후속(무효 정합 pose 품질 강등 A1 연결 · 동적 드리프트 보정 · 3D) | MS-012 착수 시 | #106 |
| B8 | **PDF 배경 임포트** — 도면을 PDF 로 받은 현장용(리포트 PDF export 와 무관). PNG 경로는 #108 완료 | Rust 네이티브 렌더러 부재 → **네이티브 라이브러리(pdfium 계열) 동봉 = 배포 형상 결정**이 선행 | #107 → #108 |
| B9 | **벽 통과 링크 검출**(Layout Integrity 잔여) — ADR-020 §6 이 함께 적은 항목. 배경 기하 × 오버레이 교차 판정이라 그래프 도달성과 별개 작업 | 배경 구조 기하를 서버가 소비하게 될 때(현재 타일은 렌더 산출물뿐) | #100 → #108 |
| B10 | **배경 자산 오브젝트 스토리지 이관**(S3/MinIO) — janitor·삭제 회수는 #108 완료. **#115 관측 추가**: `storage_path` 가 DB 에 **루트를 포함한 전체 경로**로 저장된다(`./storages/map\maps\…`). `config.rs` 주석은 "루트를 바꿔도 로컬 변경"이라 적었지만 **실제로는 DB 전량 UPDATE 가 따라온다** — #115 의 `storages/` 재편에서 7행을 재작성했다. 이관 시 청구되는 비용이므로, 그때 **루트 상대 경로 저장으로 전환**할지 함께 판단 | 배포 형상 확정 시(ADR-028 B-3 기각·후속 여지) | #107 → #108 → #115 |
| **B11** | **관제 심화 묶음** — ~~장비 오버레이·선택 로봇 경로/궤적·Zone 점유 색상~~ **슬라이스 1 완료(#118)**. 잔여: Live Rewind(Redis XRANGE 경로) · 오더/미션 추가 다이얼로그(버튼은 비활성으로 자리 유지) · 복수 라이브 동시 표시+검색('전체' 뷰 = **IA-Q6 여전히 열림**) · 실시간 KPI 스트립 · WebRTC(TASK-106) | 관제 심화 후속 슬라이스 착수 시 | #109 → #118 |
| **B12** | ~~robot_id↔serial 매핑(구 B3)~~ **해소(#109)** — 다만 실 플릿의 serial 공급원은 `InitFleet`. **#127 갱신 — 계약이 섰다(ADR-039)**: `SyncFleet` 신설 + `InitFleet` = 시작 + 최초 스냅샷 + scope 4종(robots/world/policy/equipments) + 소속·가용성 분리 + drain. **남은 것은 구현뿐**이고, ②-b2 잔여 1번(작업양식 id 참조)과 복수 라이브(B11)가 같은 문 뒤에 있다 | Solution↔Fleet 라이프사이클(MS-003/008) 착수 시 — **ADR-039 로 설계 게이트는 해소** | #109 → #127 |
| **B14** | **측위 프로파일 구현 (ADR-031)** — #115 논의로 "지시만 하면 착수"에서 이동. **결정은 끝났고(ADR-031 Accepted, ADR-027 §5 정정 동반) 남은 것은 착수 시점뿐이다.** 〔전체 분해 8덩어리〕 ① 프로파일 엔티티 + 기준정보 10번째 화면 ② 로봇 **개체**의 프로파일 참조(nullable) ③ SE(2) 추정 도메인(TASK-156 ①, 순수 sans-IO) ④ 정합 아티팩트 저장 `(프로파일, CAD 배경)` ⑤ 제어점 8점 수집 UX ⑥ 측위 맵 아티팩트 저장·배포(**MS-008 Agent/OTA 가 통째로 Planned**) ⑦ 배포→재정합 stale 자동 결선 ⑧ 파이프라인 적용(LocalizationPort 출력 후 변환). 〔#115 실사로 확인된 것〕 **core 도메인은 이미 있다** — `RouteNode`·`RouteLink`·`Anchor`·`Zone`·`Equipment`·`RouteGraph` 전부 `core/probe-world/src/entity.rs`(제어점 후보 = `RouteNode` 또는 `Anchor`, 후자는 주석부터 *"fixed reference point for robots"*). 정합 아티팩트의 실체 = **제어점별 (CAD 좌표 ↔ 로봇 보고 좌표 M샘플 평균)** 대응 표이고 ADR-027 §2 와 일치한다. **없는 것은 센서 카탈로그** — `equipments` 는 현장 설비(충전기·컨베이어)지 로봇 탑재 센서가 아니다(자유 텍스트 vs 신규 카탈로그가 첫 설계 갈림길, ADR-031 §2 근거로는 전자면 족하다). 〔미루는 이유〕 지금 만들면 **아무것도 읽지 않는 화면 1개 + 채울 일 없는 FK 1개**가 생기고, 실제 프로파일 두세 개를 보기 전에는 스키마가 다시 정해질 공산이 크다. "빈 struct 선점"은 더 나쁘다 — ADR-031 이 이미 산문으로 모양을 기록했고, 소비처 없는 타입은 검증을 늘리지 않으면서 관성만 만든다 | **둘 중 먼저 오는 쪽** — ⓐ **시뮬레이터 측위 오차·누적 드리프트 모델 도입**(Master 지적, #115): sim 이 접지 진실을 아는 것은 **도메인의 제약이 아니라 현재 sim 구현의 성질**이다. 오차 모델을 넣으면 정합이 항등이 아니게 되어 8점 대응→SE(2) 추정→적용 전 구간이 **실로봇 없이** 검증 가능해진다(#114 가 `localized` 를 sim 에서 뒤집어 검증한 것의 일반화) ⓑ 첫 실로봇/실어댑터 착수(B2 묶음 동반). ⑥ 배포 축만은 별도로 **MS-008 개시**에 걸린다 | #113 → #115 |

| **B15** | **TASK-134 고급 traffic + TASK-135 재계획** — priority grant · 예약 lookahead(N-hop) · head-on 데드락 회피 · 이동 중 재계획. #117 실사로 C 줄에서 이동: **청산이 아니라 기능 개발이다**(포트 계약 확장 = ADR 후보 포함) | Basic traffic 한계(head-on 데드락·우선순위 부재)가 운영/시뮬에서 실제로 도래하거나 MS-005 post-MVP 착수 지시 시 | #070 → #117 |
| **B16** | **DTO 스키마 명명 통일**(#097 D2) — 입력 DTO 하나에 6가지 규칙 공존(`Upsert*` 9종 / `Create*`·`Update*` / 동사형 / `*Request` / `*Input` / bare 예외). 서버 utoipa 스키마 개명 + `gen:api` 재생성 + 클라 임포트 일괄이라 **클라 단독 불가** | 릴리즈 1.0.0 전 계약 정리 시(A8-원안 서버 확장 판단과 같은 자리) | #097 → #117 |
| **B19** | **관제 헤더 빈 자리 활용 — KPI 스트립 or 긴급 알람 전광판** — #121 에서 헤더의 로봇 수·sim_time·WS 주소를 **하단 상태표시줄과 중복**이라 제거해 자리가 비었다. Master 구상 = 실시간 KPI, 또는 **현재 긴급 알람 전광판**(내용이 여럿이면 일정 시간마다 위로 흐르듯 전환). B11 잔여의 "실시간 KPI 스트립"과 같은 자리를 다툰다 — 착수 시 **둘 중 무엇을 놓을지 먼저 결정**하고 시안 선행 | 알람 축이 실데이터를 갖거나 KPI 정의가 서면 | #121 |
| **B18** | **관제 설정(기어) 다이얼로그** — 표시 옵션(눈) 아래 기어 버튼 + 관제 설정창. #121 Master 발의, **자리만 예약**으로 결정. 지금 넣을 진짜 항목이 마커 형태 하나뿐이고 그것은 취향이 아니라 설계 결정이라(시안 원문으로 확정) 지금 만들면 **항목 1개짜리 빈 다이얼로그**가 된다. 신규 아키타입이므로 착수 시 **시안 선행**(§13 JIT, Claude Design — Master 작업) | **레이어 토글이 아닌 표시 설정이 3개 이상 쌓일 때.** 후보 = 라벨 표시 on/off · 시간 표기(로컬/sim) · 되감기 기본 배속·창 길이 · 좌표 표시 · 마커 크기 | #121 |
| **B21** | **거부 5종은 세계·로봇 조작으로 만든다** — #123 Master 질의로 확정(KB #47). **#125 갱신 — 판정자 쪽은 섰다**(ADR-034): Fleet 이 수용 시점에 7종을 판정하고 사유를 상위에 보고한다. 남은 것은 **원인을 만드는 쪽**(설비 사용 불가 토글 등) 뿐이고, 그것이 붙는 순간 *"한 포트가 막히면 그리로 가는 예약들이 **동시에** 거부된다"* 는 상관성이 확률 없이 저절로 생긴다. 실환경 실측(#125): 없는 노드를 가리킨 예약 하나가 발행분 전량을 `DestinationUnavailable` 로 되돌려받았다(확률 다이얼 없이, 원인 하나로). 오더 시뮬의 "거부 8 %" 다이얼은 상위가 하위의 답을 스크립팅하는 것이라 기각했고, `목적지 사용 불가` · `경로 없음` · `능력 맞는 로봇 없음` · `위치 미상` · `플릿 미준비` 는 **확률이 아니라 원인**으로 만들어야 한다(포트를 막으면 그 포트로 가는 예약들이 **동시에** 거부된다 — 확률로 뿌리면 상관성이 잡음이 된다). 자리 = **시뮬레이션 › 환경 / 로봇** 뷰(관제 아님 — 운영 화면에 결함 주입을 두면 실사이트에서 눌린다). 사유 어휘 enum 7종은 계약으로 유지 | IA 4섹션(슬라이스 ②) 이후 · 로봇 시뮬(MS-006)과 같은 자리 | #123 |
| **B22** | **관제 되감기 배속 라벨** — 화면에 `1× 2× 4×` 만 있어 시뮬 배속(sim clock)과 같은 것으로 읽힌다. `aria-label` 은 이미 "재생 배속" 이므로 **화면 라벨만** 붙이면 되는 작은 작업 | 관제 화면 손질 라운드(#121 세부 3건과 같은 자리) | #123 |
| **B20** | **알람 발행자 부재 — `AlarmRaised` / `AlarmCleared` / `EmergencyTriggered`** — #122 실사. 세 이벤트 다 `ProbeEvent` 에 정의돼 있고 `wire.rs` 가 Alarm 레인으로 평탄화까지 하지만 **런타임 발행자가 없다**(#121 오더 축과 같은 상태). 실제로 발행되는 Alarm 레인 이벤트는 `TaskFailed`(severity `Critical`) 하나뿐. 귀결 = **"현재 활성 알람"이 성립하지 않는다** — raise→clear 지속 상태도 해제 경로도 없어, 화면이 말할 수 있는 것은 "최근 발생"까지다. KPI/알람 스트립(#122)이 이 한계를 `*` 관용구로 표시하고 간다 | 시뮬레이터 심화(고장·비상정지 시나리오) 또는 첫 실어댑터 — **B2·B14 와 같은 자리** | #122 |
| **B23** | **JWT 검증 3중복 → 공용 크레이트 추출** — Solution 이 발급하고(`auth.rs`), Fleet 이 검증하고(`ws_auth.rs`), #124 에서 order-sim 이 **세 번째로** 검증한다(`http.rs`). 셋 다 같은 HS256 대칭키 계약(`token_type=access` · `exp`)이고 철자가 어긋나면 조용히 갈라진다. 추출 대상은 **검증기 코어**뿐 — fleet 의 서브프로토콜 파싱은 그쪽 고유 | **네 번째 소비자**가 생기거나 **비대칭 키 전환**(ADR-029 §Consequences)이 올 때 — 셋일 때 추출하면 이득보다 이주 비용이 크다는 판단으로 #124 는 복제를 택했고, 그 사실을 여기 적어 둔다 | #124 |
| ~~B24~~ | ~~**「작업 템플릿」 ↔ 「작업양식」 어휘 드리프트**~~ **해소(#125, Master 답변)** — **작업양식으로 확정**. 현장에 실재하는 말은 **「작업지시서」 하나뿐**이고, 「작업양식」은 영어 template 을 한국어로 옮긴 **우리 어휘**(Master 명명). 작업지시서 = 종이 작업지시서의 디지털화(설명·이미지·동영상, 우리 아이디어) / 작업양식 = **단위작업 흐름 연속의 골격**(이동-적재-이동-이재 …). ko 로케일·E2E 문구 즉시 반영(영어는 `Job Templates` 유지 — 원 단어가 그것이다). **모델 함의**: 작업양식은 **가변 길이 시퀀스**이고 모드 A 의 2구간은 그 최단 사례일 뿐이다 | ~~②-b2 착수 전~~ | #124 → #125 |
| **B24-원안** | **「작업 템플릿」 ↔ 「작업양식」 어휘 드리프트** — 구현 nav 는 `작업 템플릿`(`nav.jobTemplates`), 시안 `AppShell.dc.html` 과 오더 시뮬 브리프는 `작업양식`. #094 가 *"리치=작업지시서 / 구조 스텝=작업양식"* 으로 정리한 이후 한쪽만 옮겨졌다. 발행 모드 B 가 `JobTemplate` 배선을 신설하면서 이 단어가 **화면 두 곳에 동시에** 서므로, 그 전에 하나로 고른다. **#125 미도래** — ②-b1 은 계약(거부·취소)만 다뤄 발행 모드 B 를 건드리지 않았다 | 슬라이스 **②-b2** 발행 모드 B 착수 시 | #124 |
| **B27** | **현장 발원 오더와 사람 게이트 인계 (Master #125 현장 지식)** — 오더가 항상 상위 시스템에서 오지 않는다: **현장 태블릿으로 호출하고 가라고 하는** 운용이 있고, 로봇 **자체 UI·물리 버튼**으로 *"짐 실었으니 이제 가"* 를 누르기도 한다. 두 축이 열린다 — ⓐ **`OrderSource` 재설계**(현재 `Mes`/`Wms`/`OrderSimulator` 뿐 — 상위 종류도 모자라고(**MCS·WCS** 도 있다, Master) 관제 UI·로봇 UI·현장 태블릿이 전부 없다). **브랜드를 enum 에 나열하지 않는다** — 동작을 가르는 축은 **계층**(상위 시스템 / 관제·사람 / 현장 단말·로봇 UI / 시뮬레이터)이고 어느 시스템인지는 **레이블**로 나른다(`host_id` 가 이미 그 자리) + 호출형 오더 형태(*이리 와 → 사람이 실음 → 출발 지시 → 목적지*) ⓑ **인계 게이트가 사람인 미션** — 구간 사이에 사람의 출발 지시를 기다리는 상태가 필요하다(지금 태스크는 도착하면 바로 다음으로 간다). 소재 판정 쪽 반영은 ADR-035 **L2h** 로 이미 등재(익명 버튼 vs 로그인 태블릿의 주체 기록 차이 포함) | 발행 모드 축(②-b2) 착수 시 또는 현장 단말 요구가 실제로 올 때 | #125 |
| **B28** | **제어 가능 로봇 집합 — 층간 위임 · 가용성 어휘 · 개체 발견 (ADR-039 §범위 밖, #127 Master 현장 지식)** — **Master 모델**: 배정은 *소유*가 아니라 **제어 가능 목록에서 먼저 찾는다**. 2층→1층 작업이 2층 관제로 내려올 때 소유만 보면 **일할 로봇이 없다**; 없으면 내 소유 중 제어 가능한 것을 쓰고, 그 로봇이 1층에 닿으면 **1층 관제의 제어 가능 목록에 오른다**. 목록은 **별도 스레드가 자동 갱신**하고 **다른 모듈은 이 목록만 본다** — 판정 기준 = 여기 있음 · **Auto 상태** · 배터리가 작업 가능 수준. 그 위에서 배정이 현재 작업 유무 · capability 로 고른다. ADR-039 는 *"제어 가능은 소속의 부분집합이 아니다"* 까지만 박았다(③ 네 번째 행). 남은 것 넷: ⓐ **집합의 유지·판정 구현**(자동 갱신 스레드 · 단일 저자) ⓑ **통제권 배타성** — 두 관제가 한 로봇에 동시에 명령할 수 없다. *목록에 오르는 것*과 *지금 명령권을 쥐는 것*은 다른 축이고, 후자는 한 순간에 한 곳이어야 VDA5050 오더가 충돌하지 않는다 ⓒ **가용성 어휘** — *연결 안 됨* / *위임 중* / *정비 중*. 고장 로봇은 **전원을 꺼 두는 것이 관례**라 관제 입장에선 *연결 안 됨*이고, *위임 중*과는 배정을 안 받는다는 결과만 같고 뜻이 정반대다(전자는 사람이 고치러 가야 하고 후자는 정상 운영) ⓓ **개체 발견** — 인스턴스 목록을 손으로 만들지 않는다. 솔루션이 브로드캐스트로 묻고(SSDP 식) **각 PC 에 설치된 `probe-agent`** 가 응답, 목록에 없는 응답자가 **미소속 신규 로봇**으로 뜬다. **`agent.proto` 에 `RegisterAgent` 가 이미 있다** — 계약 조각이 선재하는 축(패턴 #9). 배포 전략과 한 몸이다(*"agent 만 설치된 상황에서 우리 소프트웨어를 배포·구축해 나간다"* = MS-008). **UI 함의**: 「로봇 추가」에 소유/제어 모드를 다는 것보다 **목록을 둘로 나누는 편**(소유 = 편집 가능 · 제어 가능 = 읽기 전용 자동)이 맞다 — 사람이 제어 가능 목록에 손으로 넣으면 **갱신 스레드와 사람이 같은 목록의 두 저자**가 되고, 그건 ADR-039 ⑥ 이 양방향 쓰기를 기각한 이유와 같은 함정이다. 사람이 정말 정하는 것은 *"우리 로봇을 어느 관제에 빌려줄 수 있는가"* 라는 **허용 관계**다 | 복수 라이브(B11)·다층 현장 요구가 오거나, `SyncFleet` 구현(B12)이 제어 가능 축을 요구할 때. **ⓓ 는 MS-008 Agent 축과 같은 자리** | #127 |
| **B26** | **운반물 소재 판정 구현 (ADR-035 Accepted, #125 Master 승인)** — 계약에 이 축이 통째로 없다: 로봇 적재 보고(VDA5050 `loads` 미매핑) · 감지 능력 선언(로봇·설비 양쪽) · 판정 자리(`RobotSnapshot`·`RobotLive`) 전부 부재. 설계는 #125 에 서고 **승인까지 끝났다**(증거 사다리 L1→L2→L3 · 3값 + 근거 등급 · (로봇×설비) 단위 pin · 정책 축 하나 = 사실로 인정할 최저 등급 **기본 L2** + **설비** 단위 덮어쓰기 · 미달은 확인 큐 + 감사 · `CancelKind::Unknown` 동반 · 불일치율은 분해 7 후속) — **남은 것은 착수 시점뿐**. ⚠ 그 전까지 **`CancelKind::InFlight` 는 "배차됨"의 뜻**이지 "운반 중"이 아니다(집하 전 취소도 `InFlight` 로 나간다) | **둘 중 먼저** — 슬라이스 ③(기한과 실패)이 짐의 소재를 요구할 때 · 첫 실어댑터(B2)가 `loads` 를 들고 올 때 | #125 |
| **B25** | **`StatusUpdate` 왕복이 반쪽이다 — 상위가 `linked_mission_ids` 를 안 본다** — #125 실사. `OrderStatus.linked_mission_ids` 는 proto 에 있고 Fleet 이 **빈 벡터로 채운다**(`serve.rs` `get_order_status`). 오더 시뮬은 그것을 읽지 않고, 관제는 `OrderLive.mission_ids` 로 따로 받는다. 즉 상위 시스템은 자기 오더가 **몇 개의 작업으로 갈라졌는지** 물어볼 길이 없다 — 부분 완료(`PartiallyCompleted`)를 받았을 때 *"어느 구간이 남았나"* 를 되물을 수단이 정확히 이것이다 | `PartiallyCompleted` 가 실제로 발생하는 축이 서거나(협력 이송 UC-D2 · 다구간 오더), 상위가 미션 단위 조회를 요구할 때 | #125 |
| **B17** | **2차 뎁스 시안 백로그 트리**(34건·★14) — #117 실사로 C 줄에서 이동: §13 구현 전략(JIT — 신규 패턴만 착수 직전 제작)상 **미리 소진하면 안 되는 목록**이라 청산 대상이 아니다 | 해당 화면 착수 직전(JIT) | #086 → #117 |

**저심각·기록 (지시 시에만)**

| # | 항목 | 출처 |
|---|------|------|
| ~~C1~~ | ~~#105 리뷰 기록 묶음~~ **해소(#117)** — ⓐ governance 테스트 사용자 누적은 **A10(#115)이 이미 해소**(default 스위트 delta 0 판정이 governance 포함, 토큰 헬퍼도 `common::role_token` 네임스페이스 경유 — 확인만 하고 종결) ⓑ determinism in-process 한계는 `determinism.rs` 독 코멘트에 기록(프로세스 전역 상태 클래스는 in-process N-run 이 못 잡는다 — **CI/타 머신 전용 diff 는 flake 가 아니라 이 게이트의 블라인드스팟으로 읽을 것**) ⓒ VDA5050 instant action 고정 `action_id`(`IA-pause` 등)는 **실재 확인 후 발행마다 유일화**(+유일성 테스트; order 경로 `ACT-*` 는 "오더 갱신 시 동일 액션 = ID 유지" 규칙이라 불변) ⓓ 삭제 다이얼로그 닫힘 잔상 = `ConfirmDeleteDialog` 가 마지막 이름을 유지(단일 관통점이라 호출부 전체 일괄 해소) ⓔ RBAC E2E = **Operator·Manager 파라미터화 + 캔버스 Modify 프로브**(DEV 전용 훅 `__probeLayoutTest` 로 월드→화면 좌표 변환·기하 비교, **쓰기 모드 양성 대조 테스트 동반** — 프로브가 빗나가도 통과하는 공허를 막는다) | #105 → #117 |
| ~~C2~~ | ~~장기 이월 묶음~~ **해소(#117) + 큰 작업 2건 트리거 이동(Master 승인)** — ⓐ TASK-049 리뷰 노트 3건: **트립 로봇 in-flight 태스크 스윕**(begin_tick, 에너지 경로의 트립 포기와 패리티 — task_robot 핀·미션이 영구 정체하지 않는다, 단위 테스트 동반) · interrupt `send().await` → **`send_timeout` 1s**(포화 Actor 가 호출 루프를 물고 늘어지지 않는다) · 고배율 rate 1ms hot-loop → **틱 배치**(슬립 바닥 10ms, 가속은 "덜 자기"가 아니라 **한 번 깨서 여러 틱**) ⓑ fleet e2e 헬퍼 추출(`scripted_robot`·`PortHandles::{started,completed,first_dispatched,pause_count}`·`sim_cfg`/`register_sim` — determinism.rs 는 #115 의 의도적 독립 유지) ⓒ TASK-130 struct de-sim: **`SimAdapter`→`StubAdapter` · `SimRobot`→`StubRobot`** 전소비처 10파일(당시 기록 보존), 거취 재결정만 TASK-052+ 트리거 잔존. **TASK-134 고급 traffic → B15 · TASK-104 실드라이버 후속 → B2 병합** | my_state → #117 |
| ~~C3~~ | ~~#097 리뷰 백로그 잔존~~ **해소(#117) + 2건 트리거 이동** — 실사부터 다시 했다(#097 이후 2단 개편·공통화로 지형이 변해 있었다): ⓐ MasterFormDialog 래퍼는 **9/11 이미 흡수돼 있었고** 잔여 `SolutionsView` 1건 교체로 완결 ⓑ CrudTable **제네릭화**(`rows: readonly T[]` — 이중캐스트 **12곳 → 0**, 캐스트는 컴포넌트 내부 1곳으로) ⓒ EditStep 동명 인터페이스 분리(`SkeletonStep` ↔ `InstructionEditStep`) ⓓ chip 공용화(`components/chips.ts` 신설 — `normalizeChips` 이주 + `booleanStateChip`; i18n 키·`isJsonObjectString` 중복은 이미 해소돼 있었음) ⓔ 경로 타입 **부분 조치**: `CrudResource` 유니온(12 세그먼트) — #097 A1(오타 경로가 런타임 404 로만 드러남) 재발 클래스를 `useCrudResource` 에서 컴파일 차단. **임시 경로 20여 곳의 전면 paths 코드젠 전환은 미착수로 기록** ⓕ **서버 CRUD 스캐폴드 = no-action 종결**: 공용 기계(페이지네이션·ETag·TOCTOU 술어)는 이미 `page.rs`, 잔여 반복은 엔티티 고유 SQL·타입 선언뿐이고 순수 CRUD 형태는 ~4개(나머지는 가드·논리삭제·검증으로 분화) — 매크로화는 가치보다 비용(디버깅·opt-out 드리프트)이 크다 ⓖ **DTO 접미사(D2) → B16 이동**(서버 utoipa 스키마 개명 + 재코드젠 동반이라 클라 단독 불가) ⓗ 2차 시안 트리는 **소진 대상이 아니었다**(§13 JIT 원칙 — 착수 직전에만 제작) **→ B17 이동** | #097 → #117 |

**✅ 완료(#116)** — Storybook 은퇴(ADR-032) — `vitest 131`=118+13 적발 · 절단+113 패키지 제거 · "ignore 는 없음을 뜻하지 않는다". 원문 = [state_archive.md](state_archive.md) `#119 마무리 하베스트 이관분`.

**✅ 완료(#124) — TASK-066 슬라이스 ②-a: IA 4섹션 셸 + order-sim 읽기 표면 + 오더 시뮬레이션 뷰 골격.**
- **실사 발견 — 뷰에 데이터 원천이 없었다.** `servers/order-sim` 은 헤드리스 CLI 였다(예약은 프로세스 메모리, 발행 기록은 `println!`, 조회 표면 0). 시안이 그린 세 표면 중 밖에서 읽을 수 있는 것이 **하나도 없었다.** #122·#123 이 두 번 본 *"타입은 있는데 만드는 사람이 없다"* 의 **거울상** — 만드는 사람은 있는데 **읽을 길이 없다.** 규칙에 한 줄 붙는다: 새 화면을 붙이기 전에 그 축의 **발행자**와 **소비 경로**를 함께 센다.
- **`GET /state` 신설(order-sim 직접 HTTP, Master 승인).** 관제가 fleet `/ws`·`/rewind` 를 직접 읽는 것과 같은 관용구 — Solution 프록시는 **외부 시스템을 우리가 대리하는 경로**라 실 MES 에 없다. 인증은 fleet 과 같은 규칙(ADR-029): `JWT_SECRET` 없으면 **기동 거부**. 로컬 바인딩은 대안이 아니다 — 콘솔이 읽게 하는 CORS 헤더가 운영자가 방문한 아무 페이지나 127.0.0.1 에 닿게 한다.
- **엔드포인트는 하나다** — 대조는 **같은 순간에 표집된** 숫자를 비교한다. 따로 받은 반쪽들은 자기들 간의 시차를 불일치로 보고한다.
- **경계 있는 창에 무엇을 묶으면 안 되는가 — 두 번 배웠다.** ⓐ 대조 **카운터**를 링에서 세면 오래된 행이 밀린 뒤 **줄어드는 역사**를 사실로 보고한다(선반영, 테스트로 고정) ⓑ **자체 리뷰가 반쪽을 잡았다** — 카운터는 분리했으면서 **재조정 대상 집합은 여전히 링에 묶여** 있었다. 밀려난 오더가 나중에 완료되면 **영영 못 센다**(실측이 이미 `published 221 / recent 200`). → `pending` 집합을 링과 독립으로 분리. **실환경 증명**: rate 60 으로 링(200)을 넘긴 뒤 `완료 10건` 인데 **링에 보이는 완료 행은 0건** — 전량이 화면에서 사라진 뒤 세어졌다(수정 전이라면 `수용 269 / 완료 0`).
- **실환경이 결함 하나를 잡았다 — 재조정 굶주림.** 패스가 항상 **가장 오래된 50건**만 집는데 큐가 발산해 그 50건이 끝나지 않으니 **그 뒤는 영영 조회되지 않았다**(화면이 전부 `접수됨` 으로 굳음). 그리고 그 상태가 정확히 **화면이 가장 최신이어야 할 때**다. → 회전 커서 + 굶주림 방지 테스트. 재확인: 전부 `진행 중` 갱신.
- **IA 4섹션 셸** — 시안이 요구 3건(어휘 「오더 시뮬레이션」 · 「환경」 추가 · sticky 헤더)을 전건 반영. `simulation:read` 는 **Developer/Administrator**(시안의 `Engineer` 축은 우리 역할 4종에 없다 → IA-Q8). 권한 없으면 **섹션 자체가 부재**.
- **E2E 가 잠복 구멍을 드러냈다** — 새 테스트가 실패했는데 화면은 맞았다. 스코프 `.MuiDrawer-permanent` 가 **존재하지 않는 클래스**였고(MUI 는 `MuiDrawer-docked`), 기존 접기 테스트가 통과해 온 이유는 단언이 `toHaveCount(0)` 이라 **빈 스코프에서도 항상 참**이었기 때문이다. → `data-nav="desktop"` 안정 훅 + **양성 대조** 추가.
- **뷰는 읽기 전용으로 한정.** 제어(시작/정지·예약 편집·주입)는 계약이 없어 **그리지 않았다** — 비활성 버튼도 약속이다. 거부·취소만 `*`(실패는 `OrderFailed` 실발행이라 **진짜 0**). 사유별 분포는 ②-b.
- 이월 등재 = **B23**(JWT 검증 3중복 → 추출) · **B24**(작업 템플릿↔작업양식 어휘) · **IA-Q8**(Engineer 역할) · **IA-Q9**(order-sim 이 역할을 안 본다 — 제어 API 시 즉시 도래).
- 검증 = order-sim **30**(12 → 30) · clippy **0** · tsc 0 · eslint 0 error · vitest **176**(+10) · **E2E 64/64**(+7) · **실환경 브라우저**(콘솔 실토큰으로 200, 4섹션 네비, 예약 3건 카운트다운, 대조 6칸). 상세 = session_2026-08-01_004.md.

**✅ 완료(#123) — TASK-066 슬라이스 ① 오더가 흐른다(서버 관통, ADR-033) + 오더 시뮬레이션 시안 확정.**
- **`ports/probe-host-interface` 신설 — 폴링 계약.** 어댑터는 비동기로 받아도 되지만 **오더가 우리 세계에 들어오는 순간은 틱이 정한다**(#122 Master "시간의 권위" 정정이 그대로 계약이 됐다). 구독 채널은 도착 시각 권위가 송신자로 새고, 핸들러 직결은 실 MES 프로토콜마다 같은 로직을 다시 쓴다.
- **`order_manager` — 발행 모드 A = 2구간 이송**(집하 → 하역). `Order → Vec<Mission>`(모드 A 는 1건이지만 카디널리티는 인터페이스 성질, KB #13).
- **계획 밖 갭 1건 — 미션-로봇 결속.** `GreedyScheduler` 가 first-fit 이라 **하역이 다른 로봇에게 갈 수 있었다**(페이로드를 두고 가는 것). 코어가 결속하고 결속 로봇이 바쁘면 **기다린다** — 충전 사이클과 같은 선례·같은 이유(BR-008). `AllocationContext` 확장은 기각(모든 스케줄러가 지켜야 하는 규약이 되고, 안 지키는 구현이 조용히 페이로드를 흘린다). **양성 대조 실시** — 핀을 끄면 두 단위 테스트가 실제로 실패함을 확인하고 복원.
- **잠복 결함 동반 해소** — 실패 태스크는 재배정되지 않으므로 `is_completable` 이 영영 거짓이고, 미션이 **영영 `Running`** 이라 그 위의 오더가 종결에 도달할 수 없었다.
- **`servers/order-sim` — 별도 프로세스.** 외부다움이 곧 기능. 단위는 전역 주기가 아니라 **예약**(Master: *"1번 포트→4번 포트 10분 · 2번 포트→4번 포트 12분 · 3번 포트→4번 포트 10분, 벌써 3개잖아?"* — 주기는 오더가 아니라 **출발 설비**의 성질).
- **시안 확정** — 라운드에서 바뀐 것 중 **셋은 화면 문제가 아니라 도메인 문제**였다: ① 예약이라는 **단위**가 없었다 ② **실패 주입의 절반이 남의 것**이었다(거부 7종은 전부 Fleet 판정 — 상위가 자기 거부율을 정하면 하위의 답을 스크립팅, KB #47) ③ **배속이 두 가지를 한 단어로** 부르고 있었다(관제 = 되감기 재생, 시뮬 = sim clock — ADR-017 함정의 세 번째 사례).
- **AI 제안 3회 접힘**(주입 스코프 셀렉터 · 예약별 오버라이드 · 화면 설명 문구) — 셋 다 **설정 축을 늘리는 쪽**이었고 Master 가 줄인 쪽이 맞았다(KB 함정 #28).
- 검증 = fleet **87 + e2e 14** · order-sim 12 · host-interface 5 · clippy **0** · tsc 0 · eslint 0 error · vitest **166** · **E2E 57** · **실환경 관통**(다른 프로세스가 발행한 오더가 `Completed` 로 돌아옴). 상세 = session_2026-08-01_003.md.

**✅ 완료(#122) — 관제 헤더 KPI/알람 스트립 (B19 + B11 KPI).** Master 선택 = ⓒ(B11 잔여), 시뮬레이터 축은 재논의 세션으로 예약.
- **ⓒ 세 항목 실측 → 자립적인 것은 하나뿐**: **복수 라이브**의 블로커는 IA-Q6 가 아니라 **계약**이었다 — `FLEET_WS_URL` 은 환경변수 고정 상수 1개이고 fleet 서버는 **솔루션 개념이 없다**(`WORLD_IR_PATH` = 1프로세스 1플릿). 라이브를 바꿔도 배경·오버레이만 바뀌고 로봇은 같은 플릿이다(라이브가 하나뿐이라 아직 안 드러났다). 잇는 계약 `InitFleet` 은 `unimplemented` 이고 주석이 소관을 **MS-003/MS-008** 로 적어 뒀다 → **화면 작업이 아니라 라이프사이클 작업**(B12 와 같은 자리). **WebRTC** 는 영상 소스 부재. **KPI 스트립**만 서버 변경 0.
- **알람 축 = #121 오더 축과 같은 상태 → 이월 B20**: Alarm 레인 4종 중 **런타임 발행자가 있는 것은 `TaskFailed`(Critical) 하나**. `EmergencyTriggered`·`AlarmRaised`·`AlarmCleared` 는 타입·평탄화만 있다. 귀결 = **"현재 활성 알람"이 성립하지 않는다**(raise→clear 지속 상태도 해제 경로도 없다) → 문구 축을 **"최근 알람"**으로 두고, 발행자 없는 종류가 뜨면 계약 부재를 함께 적는다. 스트립이 알람을 **시간 창(60 s)으로** 접는 이유도 이것이다 — 확인 여부로 접으면 아무도 안 누른 알람이 화면을 영구 점유한다.
- **미소비 신호 실사 — 하나는 가짜였다**: `velocity`·`health` 둘 다 매 프레임 도착하는데 소비처가 테스트 픽스처뿐이었다. 그런데 `health` 는 `snapshot.rs` `grade_for` 가 **mode+battery 로 계산**한 파생이라(`EmergencyStop`/`Fault`→Critical · `battery<0.1`→Degraded), KPI 로 놓으면 로봇 상태·최저 배터리의 재포장이다 — **내가 쓴 브리프의 중복 금지에 내가 걸려** 후보에서 자체 기각했다. 진짜 미소비 신호는 **`velocity`** 하나(스톨 감지 — #118 SIM-02 관측을 화면이 처음 센다, B15 트리거 신호).
- **시안 검증**(DesignSync `AppShell.dc.html` 임포트): Master 지시 3건(운영현황 접기 · "실시간" 제거 · 휴지통→메뉴 아이콘) **전부 반영**돼 있었고 잔재 2건만 남아 있었다 — `panelModeText` 의 "실시간" **죽은 문자열**, 아이콘은 바뀌었으나 **변수명이 `trashIcon`** 그대로. 둘 다 구현에 안 가져갔다. **KPI 는 시안이 4종을 골랐고 선행해 둔 6종과 계산식까지 일치**했다(존 경합·충전기 점유는 Master 지시로 유지).
- **메뉴 15항목 계약 대조 → 되는 것만**(Master 결정): 지금 됨 2 · 문구가 거짓말 4(내보내기 — 최근 창만) · **B18 과 충돌 1**("표시 항목 설정") · gRPC 에만 있음 1 · **계약 자체 없음 7**. 최종 = 모두 읽음 · 보이는 범위 내보내기 · 피드 비우기.
- **공용화 2건**(복제 정리): `robotLabel`(3곳→1) · `batteryTone`(2곳→1). **i18n 죽은 키 4개 제거**(`ops.live`·`control.deleteSelected/deleteAll/clear`).
- **교훈 2건**: **E2E 가 또 화면 변경이 옮긴 계약을 잡았다**(#121 에 이어 2세션 연속) — 알람이 피드·스트립 **양쪽**에 뜨며 전역 선택자가 strict 위반 · `ops.locator('button').first()` 가 **새로 넣은 접기 버튼**을 집었다. 후자에서 **위치로 고르는 선택자는 버튼 하나만 늘어도 조용히 다른 것을 잰다** → `data-primary-action` 전용 훅.
- 검증 = tsc 0 · eslint 0 error · vitest **163**(+30) · **E2E 56/56**(+4) · **실환경 브라우저**(가동률 50 % 1/2대 · 최저 배터리 94 % SIM-02 · 정지 중 0대 · 미션 진척 0 % · 패널 338→42 px · 메뉴 2항목). **알람 점유 상태는 데모에 알람이 없어 실화면으로 못 봤다 — E2E 가 덮는다.** 상세 = session_2026-08-01_002.md.

**✅ 완료(#121)** — Master "고쳐야 할 것" 목록 접수·처리(관제 실사형) — 마커 시안 원문 복원 · 미니맵 조망 복귀 · 오더 stats 2칸 선행(+A8 별표) · 헤더 중복 제거 · B18·B19 등재 · 주석 정책. 원문 = [state_archive.md](state_archive.md) `#124 마무리 하베스트 이관분`.

**✅ 완료(#120)** — AppShell 210건 종결 + 개발환경 도커 필수 정책 + 재현 체계(dev_environment_guide·doctor 14/14). 원문 = [state_archive.md](state_archive.md) `#123 마무리 하베스트 이관분`.

**✅ 완료(#119)** — B11 슬라이스 2(Live Rewind) — 서버 프레임 적재·`/rewind`·이벤트 보강 + 클라 되감기 바·과거 모드 3중 신호 + 구조 결함 2건(앱 셸 100vh · OL 제약이 fit 을 덮어씀) + Redis ConnectionManager + KB #26(시각은 증거다). 원문 = [state_archive.md](state_archive.md) `#122 마무리 하베스트 이관분`.

**✅ 완료(#118)** — B11 슬라이스 1(맵 표현 심화) — 예제 DXF 실서버 발행 · 밀크런 링 승격 · demo-world.ir.json 단일 SSOT · WS route/존/충전기 + 스텁 웨이포인트 주행 · 클라 4표현+네비 마커. 원문 = [state_archive.md](state_archive.md) `#121 마무리 하베스트 이관분`.

**✅ 완료(#115)** — 이월 A10 · A9 해소 + 측위 프로파일 B14 이관 + `storages/` 재편("지시만 하면 착수" 0). 원문 = [state_archive.md](state_archive.md) `#118 마무리 하베스트 이관분`.

<!-- (#115 상세 서사는 state_archive 로 이관 — R1 최근 3세션 = #118·#117·#116) -->

**✅ 완료(#117)** — 저심각 C1~C3 전량 청산 + B11 슬라이스 1 준비(B15·B16·B17 트리거 이동 · 해소 12건 + no-action 1 · 시안 브리프·예제 DXF 생성기+파서 고정 테스트). 원문 = [state_archive.md](state_archive.md) `#120 마무리 하베스트 이관분`.

**✅ 완료(#114)** — 이월 A6 · A11 · A4-a 해소(미니맵 접기 · 바이너리 `<서버>-<동사>` · `localized` 5홉 관통). 원문 = [state_archive.md](state_archive.md) `#117 이관분`.

**✅ 완료(#113)** — 이월 A3 · A8 · A4-b 해소 + ADR-031 신설(테스트 전용 강제 삭제 API · `serve`/`serve-test` 분리 · 계약 부재 `*` 표기 · 초기 위치 지정 지도 제스처). 원문 = [state_archive.md](state_archive.md) `#116 이관분`.

**✅ 완료(#112-B)** — 이월 A7 해소: 조직 도메인 확정 + 라벨 스레딩(ADR-030). 원문 = [state_archive.md](state_archive.md) `#115 이관분`.

**✅ 완료(#112-A)** — 이월 A2 해소: Fleet WS `/ws` 인증(ADR-029). 원문 = [state_archive.md](state_archive.md) `#115 이관분`.

**✅ 완료(#111)** — A1 종결: 기준정보 9/9 2단 + 솔루션·편집기 세부 대조. 원문 = [state_archive.md](state_archive.md) `#115 이관분`.

**✅ 완료(#110)** — A1 시안↔실화면 동기화 착수(공통 프레임·관제·기준정보 Pattern B 2뷰) + 실결함 3건. 원문 = [state_archive.md](state_archive.md) `#113 이관분`.

**✅ 완료(#109)** — TASK-060 관제 상세 tracer + 공통 빈 상태 표면. 원문 = [state_archive.md](state_archive.md) `#112 이관분`.

**✅ 완료(#108)** — 갭 2건 청산 + 프레임워크 v1.3.0 발행 + 스트림 B 심화 D1~D4 전건. 원문 = [state_archive.md](state_archive.md) `#111 이관분`.


**✅ 완료(#107)** — TASK-059B 스트림 B 배경 파이프라인 tracer + ADR-028. 원문 = [state_archive.md](state_archive.md) `#110 이관분`.

**✅ 완료(#106)** — 이월 백로그 A1~A4 청산 + Docker 방침 교정 + ADR-027 프레임 정합 신설. 원문 = [state_archive.md](state_archive.md) `#109 이관분`.

**✅ 완료(#105)** — 소규모 이월 2건(RBAC 읽기전용 E2E · ports non_exhaustive 무료 9) + 4앵글 리뷰(HIGH 0·반영 7). 원문 = [state_archive.md](state_archive.md) `#108 이관분`.

**✅ 완료(#104)** — 지속 이월 일괄 청산 스위프(5묶음: TASK-139 결정론 CI·TASK-152 ①~④·클라 공통화·실소켓 스모크·소급 기록). 원문 = [state_archive.md](state_archive.md) `#107 이관분`.

**🆕 이전 완료 서사 / 열린 백로그:** #104 = [state_archive.md](state_archive.md) `#107 이관분`. #102 = `#105 이관분`. #101 = `#104 이관분`. #099~#073 완료 서사·#097 리뷰 백로그(11건)·부트스트랩/후속 이월 메모 = `#103 이관분` + 각 세션 로그. 현재 활성분은 위 §다음 시작점(#108)·§활성 Task 요약.

---

## AI 핸드오프 메모
> 다음 세션이 바로 이어받는 데 필요한 핵심만 2~5줄로 남긴다.

- **세션 #114 (2026-07-26, A6·A11·A4-a 해소)**: 상세는 위 ✅완료(#114). **핵심 교훈**: ① **겹침은 위치로 못 푼다** — 지도는 어디나 대상이 있어 어느 자리로 옮겨도 다른 것과 겹친다. 답은 자리가 아니라 **치울 수 있게 하고 그 선택을 기억하는 것**이다. ② **라이브러리가 토글은 줘도 이벤트는 안 줄 수 있다** — OL `OverviewMap` 은 버튼까지 만들어 주면서 `change:collapsed` 를 발화하지 않는다(사설 필드). 내장 위젯의 상태를 밖에서 지속해야 할 땐 *알림이 있는가*부터 확인한다. ③ **원점은 실재하는 자리다** — 측위 전 로봇은 (0,0) 을 보고하므로, 플래그가 없으면 "모른다"와 "원점에 있다"가 같은 값이 되고 사람이 찍은 값이 아무도 재지 않은 값에 진다. 부재를 나타내려면 **좌표 밖에** 자리를 만들어야 한다. ④ **원천 프로토콜의 모양을 이기려 하지 않는다** — 좌표를 `Option` 으로 바꾸는 대신 VDA5050 자신이 쓰는 플래그 동행 형태를 그대로 날랐고, 그 덕에 어댑터에 번역이 없고 클라 프레임 가드의 필수 필드 규율도 그대로 살았다. ⑤ **의미가 바뀐 필드는 그 필드로 판정하던 곳을 전부 깨뜨린다** — `livePose` 가 "실측 있음"에서 "측위된 실측 있음"으로 좁아지는 순간, 그것으로 "서버가 아는 로봇"을 판정하던 두 곳이 조용히 틀려졌다(유령·시드 해제). 계약을 좁힐 때는 **그 값을 프록시로 쓰던 자리**를 찾는 것이 본 작업이다. ⑥ **접근성 이름은 글이어야 한다** — 화살표 `«` 를 낭독기가 읽어도 무엇이 접히는지 알 수 없다(#113 A8 별표와 같은 규칙). ⑦ **개선이 낳은 회귀는 개선과 같은 커밋에서 막는다** — A4-a 는 팝업 접근을 끊어 A4-b 를 무력화할 뻔했다. "가장 필요한 대상이 가장 먼저 막힌다"는 형태를 의심한다. ⑧ **제품에서 자연 발생하지 않는 경로는 뒤집어서 굴린다** — 시뮬은 항상 측위돼 있으므로 sim 을 일시적으로 반전해 실서버로 확인하고 되돌린 뒤 `git diff` 로 되돌림을 증명했다. ⑨ **죽지 않은 dev 서버는 조용히 옛 코드를 테스트한다** — vite 가 말없이 포트를 옮기고 Playwright 는 5173 만 본다. 스위트를 돌리기 전에 포트 주인을 확인한다. ⑩ **당시 기록은 개명 대상이 아니다** — A11 에서 세션 로그·archive 의 옛 바이너리 이름은 그대로 뒀다. 고치면 기록이 아니라 위조다. **다음(#115) = 측위 프로파일 / A10 / A9 — Master 지시 대기**.
- **세션 #113 (2026-07-26, A3·A8·A4-b 해소 + ADR-031 — 커밋 9건)**: 상세는 위 ✅완료(#113). **핵심 교훈**: ① **"테스트가 안 치운다"를 의심하기 전에 *치울 수 있는지*를 본다** — 논리삭제·불변 기록·단일 라이브 보호는 전부 옳은 규칙이고, 그 위에서는 아무리 성실한 teardown 도 행을 남긴다. 누적이 구조일 때 정리 로직 보강은 영원히 안 닫힌다. ② **위험한 기능은 끄는 게 아니라 없애는 것으로 막는다** — 런타임 플래그는 설정 실수로 켜지지만 cargo feature 는 코드가 바이너리에 없다. 언어가 주는 이 선택지를 쓰지 않을 이유가 없었다. ③ **없다는 것을 테스트로 고정한다** — "테스트 전용"이라는 주석은 실패할 수 없다. 기본 빌드에서 404 를 단언하는 테스트는 실패할 수 있다. ④ **정리 도구의 폭발 반경은 소유 경계에서 끊는다** — 공유 개발 DB 에서 "막는 것을 다 지운다"는 한 spec 의 정리가 남의 데이터를 부수는 길이다. 막히면 지우지 말고 **무엇이 막는지 이름을 대라**. ⑤ **판정은 숫자로** — "잔재 남기는 spec 3개"라는 내 목록은 세 번 틀렸고(실제 7개), 매번 **행 수 delta** 가 고쳐 줬다. `layout-editor` 는 **204 를 받고도** 사용자를 남기고 있었다(성공 응답 ≠ 사라짐). ⑥ **인라인 정리는 실패한 테스트를 못 치운다** — 본문 끝의 teardown 은 앞 단언 하나만 깨져도 안 돈다. #112 잔재 2건이 그 경로였고, 픽스처 teardown 은 실패해도 돈다. ⑦ **안전 방향을 뒤집는 리팩터링을 조심한다** — purge 를 "시드에 없으면 쓰레기"로 바꾸면 "모르면 안 지운다"가 "모르면 지운다"가 되고, 사람이 손으로 만든 데이터가 정확히 그 집합이다(자기 제안 철회). ⑧ **"논의하자"는 선택지 요청이 아니다** — 결정 메뉴를 들이밀어 대화를 끊었고, 실제로 그 뒤 논의에서 내 원안보다 나은 답이 두 번 나왔다. ⑨ **문서로 경고하는 대신 구조로 없앤다** — 재빌드 함정을 경고 4곳에 적었으나 Master 지적으로 **바이너리 이름을 분리**해 충돌 자체를 제거했다. 그리고 없어진 함정의 경고는 **같은 커밋에서 되돌린다**(오래된 경고는 없는 위험을 가르친다). ⑩ **성공 응답 ≠ 사라짐** — 정리가 204 를 받고도 논리삭제라 행이 살아 있었다. ⑪ **기각한 것을 "아직 없음"으로 표시하지 않는다** — A8 의 `*` 대상에서 조직 담당자를 뺀 이유. 표시하면 없는 계획을 광고한다. ⑫ **setState 업데이터는 순수해야 한다** — 안에서 저장을 부르면 StrictMode 이중 호출이 요청을 두 번 보내고 늦은 쪽이 412 를 받는다. 브라우저에서만 드러난다. ⑬ **비용이 사람의 물리적 작업인 결정은 "몇 번 해야 하나"를 세어 본다** — ADR-027 의 저장 키가 8점 방문을 로봇 수에 비례시키고 있었다. ⑭ **관측이 어려우면 소유를 검토한다** — 로봇에게 맵을 묻는 대신 우리가 배포하니 알 수 있게 됐고, 재정합 트리거까지 딸려 왔다. **다음(#114) = 측위 프로파일 구현 / A4-a / A6 / A10 / A9 — Master 지시 대기**.
- **세션 #112-B (2026-07-26, 이월 A7 해소 — 조직 라벨 스레딩 + ADR-030)**: 상세는 위 ✅완료(#112-B). **핵심 교훈**: ① **YAGNI 판단은 뒤집는 것이 아니라 트리거를 기록하는 것이다** — #094 가 "소비처 없음"으로 스레딩을 미뤘고 그건 옳았다. 이번에 한 일은 그 판단을 부정하는 것이 아니라 **소비처가 생겼음을 적는 것**이다. ② **대상 목록이 아니라 판별 원칙을 세운다** — *"현장·고객의 것인가, 벤더 카탈로그인가"* 하나로 열한 엔티티가 자동으로 갈렸고, 로봇·페이로드가 **개체에만** 붙는다는 비직관적 결론까지 원칙이 끌어냈다. 목록으로 정했으면 다음 엔티티마다 다시 물어야 한다. ③ **되돌리기 쉬운 방향을 고른다** — 선택→필수는 백필로 올라가지만 필수→선택은 sentinel 오염 뒤다. 필수는 **폼(운영 정책)** 에 두고 스키마는 열어 둔다. ④ **제약 위반을 사용자 메시지로 쓰지 않는다** — FK 는 테이블 하나만 지목하고 멈춰서, 운영자가 치우고 재시도하기를 반복하게 만든다. 막을 것이면 **미리 전부 세어 그 숫자를 화면 문구로** 쓴다. ⑤ **지울 수 없게 만들면 은퇴시킬 자리를 함께 준다** — `RESTRICT` 와 비활성 상태는 한 쌍이다. 그리고 은퇴는 **기존 참조를 다시 쓰지 않는다**. ⑥ **선택기에서 현재 값을 빼면 저장이 곧 삭제다** — 비활성 조직이 붙은 데이터를 편집할 때 그 항목이 사라지면, 사용자가 건드리지 않은 라벨이 조용히 날아간다. ⑦ **PUT 전체 교체 계약에서는 필드를 빼는 것이 지우는 것이다** — E2E 의 동시 수정 PUT 이 정확히 그렇게 라벨을 지웠다. 테스트만의 문제가 아니라 **모든 API 소비자의 성질**이다. ⑧ **게이트 환경변수를 확인하지 않으면 "그린"이 거짓이다** — `TEST_DATABASE_URL` 없이 돌린 첫 실행에서 통합 스위트가 통째로 skip 됐다(#109 와 같은 클래스, 두 번째 발생). ⑨ **컬럼 하나를 더하면 그 줄의 기하가 바뀐다** — 상태 칩이 행 액션을 452 px 패널 밖으로 밀어냈고, 테스트는 전부 통과했다(Playwright 는 스크롤해서 클릭한다). 브라우저에서 좌표를 재서야 드러났다. **다음(#113) = A3 / A8 2택**.
- **세션 #112-A (2026-07-26, 이월 A2 해소 — Fleet WS `/ws` 인증 + ADR-029)**: 상세는 위 ✅완료(#112-A). **핵심 교훈**: ① **매체가 인증 방식을 정한다** — REST 의 `Authorization` 관용구를 WS 로 옮기려 하면 막힌다(브라우저는 커스텀 헤더를 못 싣는다). 남는 통로가 무엇인지부터 보면 선택지는 셋뿐이고, 그중 **로그에 남지 않는 것**이 답이었다. ② **에코는 장식이 아니라 계약이다** — 서브프로토콜을 제시한 클라는 서버가 아무것도 선택하지 않으면 **스스로** 연결을 실패시킨다. 서버 코드는 완벽해 보이는데 모든 브라우저가 붙지 못하는 상태가 성립한다. ③ **인증은 핸드셰이크에서 끝나지 않는다** — 15분 자격 위에 몇 시간 사는 소켓을 얹으면, 만료·로그아웃·역할 강등이 열린 연결에 영원히 반영되지 않는다. 소켓 수명을 자격 수명에 묶고, **왜 닫혔는지**를 코드로 말해 줘야 클라가 "재발급"과 "재접속"을 가른다. ④ **복구 경로는 하나여야 한다** — refresh 회전을 두 경로(REST·WS)가 나눠 가지면 늦게 도착한 쪽이 폐기된 토큰으로 실패해 **멀쩡한 세션이 로그아웃된다**. 단일 비행을 공유하는 것이 핵심이고, 이건 테스트로 잡기 어려운 종류의 경합이다. ⑤ **자격은 값이 아니라 공급자로 넘긴다** — 연결 시점 값을 붙잡은 재연결은 방금 만료된 그 토큰을 다시 들고 간다. ⑥ **가로채는 테스트는 가로채는 경로를 못 지킨다** — E2E 가 `routeWebSocket` 으로 `/ws` 를 대신 응답하므로 인증 경로는 브라우저 테스트에 영원히 안 잡힌다. 커버리지의 빈 자리를 **다른 층**(실 TCP + 실 WS 클라)에 세워야 한다. ⑦ **검증할 수 없으면 뜨지 않는다** — 인증 컴포넌트에 "설정이 없으면 통과"라는 폴백을 두면, 그 폴백이 정확히 이 작업이 막으려던 상태다. ⑧ **계약 문서가 서로 다른 말을 하고 있으면 실행 가능한 쪽이 맞다** — 같은 문서 §2.4 는 서브프로토콜, §6.1 은 `Authorization` 헤더(브라우저가 못 하는 일)를 적고 있었다. **다음(#113) = A7 / A3 / A8 3택, Master 지시 대기**.
- **세션 #111 (2026-07-26, A1 종결 — 기준정보 9/9 2단 + 솔루션·편집기 세부 대조)**: 상세는 위 ✅완료(#111). **핵심 교훈**: ① **분류 축을 배치로 착각하지 않는다** — ui_spec 의 Pattern A/B 를 화면 배치로 읽어 "A 는 2단이 아니다"라고 판단했는데, 시안을 한 장 열어 보니 A 도 2단이었다. A/B 가 가르는 것은 **우측 본문에 인스턴스 목록이 오느냐**뿐이다. 문서의 분류어를 만나면 *무엇을 가르는 축인지*를 먼저 확인한다. ② **시안은 계약보다 앞서 그려져 있고, 그 격차가 곧 결정 목록이다** — 일곱 장을 계약과 한 줄씩 대조하니 "파생으로 되는 것" / "서버가 없어 못 하는 것" / "이미 내린 결정과 충돌하는 것"(org 스레딩 · Live 배경 업데이트) 세 갈래로 갈렸다. 뷰마다 묻지 않고 **일곱 장치를 모아 한 번에** 올린 것이 결정을 한 번으로 줄였다. ③ **못 채우는 칸에는 사유를 적는다** — 빈 자리는 "아직 없음"과 "고장"을 구분해 주지 않는다. 이월로 못 박힌 항목일수록 화면이 그 이유를 말해야 다음 사람이 다시 조사하지 않는다. ④ **낙관적 잠금 카운터를 버전으로 보여 주지 않는다** — `Map.version` 은 편집 횟수인데 "v2" 로 띄우니 발행 계보 v1 과 정면으로 어긋났다. 같은 단어(version)가 두 층위에 있으면 화면에서 반드시 충돌한다. ⑤ **셀 안의 보조 텍스트는 접근성 이름을 오염시킨다** — 이름 아래 서브라인 한 줄이 gridcell 의 이름을 "이름 + 보조값" 덩어리로 바꿔 이름 기반 조회가 전부 깨졌다(E2E 가 적발). 장식은 `aria-hidden`. ⑥ **크게 보이는 것과 제목인 것은 다르다** — 상세 제목이 스타일만 준 `<p>` 라 접근성 트리에 없었다(→ level 2). ⑦ **배치 회귀는 조용하다** — 세로로 쌓아도 렌더는 정상이고 뷰별 테스트는 전부 통과한다. 그래서 문구가 아니라 **기하**로 고정했다(`master-layout.spec.ts`). ⑧ **안내는 그것이 설명하는 동작 옆에 둔다** — 임포트 안내를 상세로 옮겼더니 아직 아무것도 고르지 않은 사람에게는 보이지 않았다. **다음(#112) = A2 `/ws` 인증 판단(Master 대기)**.
- **세션 #110 (2026-07-26, A1 시안↔실화면 동기화 착수)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#113 이관분`.
- **세션 #109 (2026-07-25, TASK-060 관제 상세 tracer + 공통 빈 상태)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#112 이관분`.
- **세션 #108 (2026-07-25, 갭 청산 + 프레임워크 v1.3.0 + 스트림 B 심화 D1~D4)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#111 이관분`.
- **세션 #107 (2026-07-25, TASK-059B 스트림 B 배경 파이프라인 tracer + ADR-028)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#110 이관분`.
- **세션 #106 (2026-07-23, 이월 백로그 A1~A4 청산 + 프레임 정합 ADR)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#109 이관분`.
- **세션 #105 (2026-07-21, 소규모 이월 2건 + 4앵글 리뷰)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#108 이관분`.
- **세션 #104 (2026-07-21, 지속 이월 일괄 청산 스위프)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#107 이관분`.
- **그 이전(#099, #098, #097, #033~#068) 핸드오프·재개지점 상세는 [state_archive.md](state_archive.md) (`#106 이관분`·`#105 이관분`·`#104 이관분` 포함).**

---

## Human 확인 필요 사항
> 열린 항목만 유지하고, 해결된 이력은 세션 로그나 관련 기준 문서에 남긴다.

| ID | 항목 | 우선순위 | 관련 문서 | 상태 |
|----|------|---------|----------|------|
| HC-2026-04-24-001 | **SafetyZonePort 리네임 논의** — `ProtectiveStopPort` 로 확정 (2026-04-25 #054). IEC 61800-5-2 SS1/SS2 + ISO 13849 Protective Stop 매핑. ADR-012 Amendment 2026-04-25 + 12 파일 doc/doc-comment 치환 완료 | Medium | ADR-012 Amendment 2026-04-25, 세션 로그 #054 | **Resolved (2026-04-25 #054)** |

- `우선순위`: `High` / `Medium` / `Low`
- `상태`: `Open` / `Resolved` / `Deferred`

---

## 주요 리스크 / 주의사항
> 현재 영향이 있는 리스크 위주로 유지하고, 닫힌 리스크의 상세 이력은 별도 기준 문서에 남긴다.

| ID | 내용 | 대응 상태 | 비고 |
|----|------|-----------|------|
| ~~RSK-010~~ | ~~충전 세션 중 contactor Closed → 항상 Emergency alarm 표면화~~ | **Closed (2026-06-30 #071, TASK-104 Part B)** | `is_expected_charging_interlock` presentation contract — UI 소비는 MS-007 |
| RSK-011 | Fleet-facing 로봇 health snapshot 의 multi-mutex race 가능성 | Open | `risk_register.md` / TASK-103 RV-103-05 / MS-005 설계 input |
| ~~RSK-012~~ | ~~`MotionEnvelope` 회생 제동 CCL 제약 미표현~~ | **Closed (2026-06-30 #071, TASK-104 Part C, ADR-005 Amendment #4)** | `max_regen_accel` 분리 필드 + CCL 결선 |
| RSK-014 | **Depth-first 진행 순서 리스크 (트리거 3종)** — ~~① TASK-059 전 맵 스파이크(TASK-138)~~ **① 해소(#098, ADR-023)** · ~~② 플러그인 누적 전 결정론 회귀 CI(TASK-139)~~ **② 해소(#104, determinism.rs CI 게이트 + ADR-026 sans-IO)** · ③ 실드라이버 전 clippy unwrap 게이트(TASK-140)만 잔여 | Mitigating (②/3 잔여 1) | `risk_register.md` / #079 Fable 5 리뷰 / TASK-140 |
| ~~RSK-009~~ | ~~Thermal safety grade 가 BMS flag 에만 의존~~ | **Closed (2026-04-23 #048)** | ADR-005 Amendment #3 + TASK-125 Done |

- `대응 상태`: `Open` / `Mitigating` / `Closed`

---

## 최근 승인된 결정

> ADR 전체 목록·상태·번복(hard-reset/supersede) 이력은 **[adr_registry.md](../03_design_artifacts/adr_registry.md)** 단일 소스에서 관리한다. 현재 등록: **ADR-001~039** (ADR-013 = Superseded by ADR-016). **최신: ADR-039(#127) 플릿 정합 — `SyncFleet` 신설, 스냅샷은 소속이지 가용성이 아니다.** **최근: ADR-031(#113) 측위 프로파일 도메인 — 프레임 정합의 소유 단위를 **로봇 → 측위 구성 집단**으로 이관하며 **ADR-027 §5 저장 키를 정정**(`(robot, frame, map)` → `(측위 프로파일, CAD 배경)`; robot 키는 8점 방문을 로봇 수에 비례시켜 현장 절차를 실행 불가능하게 만든다). 프로파일 = 센서 + 알고리즘 + 버전(센서는 프레임이 아니라 **품질**을 정한다 · 버전은 정체성이 아니라 **staleness 트리거**) · 로봇 **개체**가 참조(모델 아님) · **측위 맵 배포는 우리 책임이고 그것이 곧 재정합 트리거**(배포하면 그 집단 정합 전부 stale — ADR-027 §6 이 처음으로 판정 가능해진다) · 층위(ADR-030 원칙) = 프로파일 카탈로그 / 맵 아티팩트·정합 현장 · 배포는 SW패키지·OTA 축 재사용 검토 · **CAD 맵 ≠ 측위 맵**. 범위 밖: 정합 알고리즘(ADR-027 유지) · 동적 드리프트 · 3D · 자기보고 · 품질 모델.** 직전: **ADR-030(#112) 조직 도메인 확정 — 순수 라벨(격리·권한·과금 경계 아님, 어떤 쿼리도 조직으로 행을 숨기지 않음) · 스레딩 8종(현장·고객)/제외 3종(벤더 카탈로그, 로봇·페이로드는 개체에만) · 전부 nullable + RESTRICT · 사용자만 폼 필수 · 상태 Active/Inactive(새 참조 거부, 기존 유지) · 삭제는 사전 참조 검사 후 사유+대안 · 참조 수는 상세 전용 · 계층은 후속. 범위 밖: 인가·멀티테넌시.** 직전: **ADR-029(#112) Fleet `/ws` 인증 — 서브프로토콜 Bearer(쿼리스트링·단명 티켓 기각) · 공유 HS256 검증(Fleet 은 발급자가 아님, 비대칭 전환은 별도 신뢰 도메인 배포 시) · `token_type=access` 만 통과 · 실패는 종류 불문 업그레이드 전 401 · `JWT_SECRET` 없으면 기동 거부 · `exp` 도달 시 close 4401 + 클라 단일 비행 재발급 재연결. 범위 밖: 인가(역할별 스코프) · 로그아웃 즉시 폐기.** 직전: **ADR-028(#107) 배경 임포트 파이프라인 — 파싱·타일 렌더·해시 산출 전부 서버(클라 WASM 기각) · `MapVersion` 실체화(발행 후 불변) · 자산 = 파일시스템 + DB 메타 · 타일 = 256px z0~z9 희소 사전 렌더 · CRS 는 배경 버전에 고정, extent 는 산출값. OQ-UI-001 Closed, tech_stack·ui_spec "WASM" 표기 정정. 구현 = TASK-059B 스트림 B.** 직전: **ADR-027(#106) 로봇→CAD 프레임 정적 정합 — N-점 대응 SE(2) 강체변환(스케일 1 고정)·점별 평균·폐형 최소제곱·순수 변환 적용(fusion 전 단계, A1과 직교). 구현=TASK-156(MS-012). 동적 드리프트·3D는 후속.** 직전: **ADR-026(#104) sans-IO 도메인 전이 규율 — 신규 전이 코드=순수 `step(state,input)→(state',events)` 기본값, 소급 없음, TASK-139 게이트가 최후 방어선.** 직전: **ADR-025(#101) Fleet 실시간 채널 utoipa 편입 · ADR-024(#099) 배경/`Map`/레이아웃 3층 명명 — `layouts` 식별자 폐기, #097 백로그 D1 해소, 서버·클라 리네임 동반(별칭 없음).** 직전: **ADR-023(#098) 맵 렌더링 엔진 = OpenLayers 단일(MapLibre 대체) — 개념설계 OL 선정을 ADR 없이 뒤집은 2026-03-31 반전 정정, TASK-138 스파이크 실측 근거, 결정범위=실내 비지리 CAD.** 이 표는 stale 중복이라 제거(#074) — 상세는 registry → `adrs/ADR-*.md`. **최근: ADR-021·ADR-022 + ADR-002 Amendment(#083, 작업 명령 도메인) — ADR-021(Order/Mission/Task 3-tier + L0~L4 + VDA5050 3.0 경계 + StepKind 고정/지시 + 신규 JobTemplate·MissionGroup) · ADR-022(크로스맵 미션, "CAD당 단일 라이브"→"관제 연결" 정정) · ADR-002 Amendment(능력 원천=factsheet + Capacity 정량 층). 캐노니컬 domain_model/ui_spec/ia_map 편입은 TASK-141. 직전 ADR-020(#080) Layout/Solution/Bundle.**

---

## 최근 변경 파일 / 산출물
> 최근 핵심 변경만 짧게 남기고, 장기 이력은 세션 로그에 누적한다.

| 파일 | 변경 요약 | 관련 작업 |
|------|----------|----------|
| — | 최근 변경 파일 / 산출물 상세 이력(TASK-020 ~ TASK-123D)은 세션 로그 및 [state_archive.md](state_archive.md)로 이관 (MS-005/003/010/004 누적) | 이관됨(#074) |

---

## 활성 산출물
> Intent/Milestone 의 전체 목록·상태·비고는 registry 단일 소스에서 관리한다. 이 섹션은 중복 표를 두지 않고 현재 스냅샷 + 포인터만 유지한다(#075, 상태 drift 표면 제거).

- **Intent:** INT-001~008 전부 **Approved**. 목록/상세 = [intent_registry.md](../02_project_definition/intent_registry.md) → `intents/INT-*.md`.
- **Milestone:** 전체 목록·상태·의존·Task 범위 = [milestone_registry.md](../04_implementation/milestone_registry.md) → `milestones/MS-*.md` (SSOT). 현재 스냅샷:
  - **Done:** MS-001, MS-002, MS-003(#068), MS-005(9/9 #073), MS-010(#065)
  - **In Progress:** MS-007 Solution Client(#076 착수 — Slice 0 + Foundation Sprint P1~P4), MS-004 (Phase 6 잔여 — TASK-040/041, TASK-099)
  - **Planned:** MS-006, MS-008, MS-009, MS-011, MS-012, MS-013
- 상태값 범례(`Planned`/`In Progress`/`Review`/`Done` 등)는 각 registry 하단 정의를 따른다.

---

## 컨텍스트 로딩 가이드 (Context Loading Guide)

### 핵심 규칙

- 항상 로드: 이 문서(`project_state.md`), `02_project_definition/deliverable_plan.md`, `members/<이름>/workspace/my_state.md` (1인 프로젝트도 동일 경로), 최신 세션 로그
- 팀 프로젝트에서는 `members/team_board.md`도 함께 로드한다.
- 현재 Phase 관련 목록 문서를 먼저 읽고, 필요한 기준 본문과 상세 문서를 추가한다.
- `templates/`, `imported_context/`, `06_evolution/state_archive.md`, 오래된 세션 로그는 기본적으로 로드하지 않는다.
- **`06_evolution/state_archive.md`** = 과거 세션 서사·이력 아카이브(Log 역할). project_state 의 요약이 포인터로 가리키며, 특정 과거 세션(#0NN) 맥락이 필요할 때만 해당 섹션을 연다. 매 세션 로드 대상 아님.
- `cowork.md`, `session_protocol.md` 등 규칙 문서는 첫 세션 숙지 후 필요할 때만 관련 섹션을 참조한다.
- imported context는 필요한 사실을 추출해 기준 문서에 반영한 뒤 보조 근거로만 활용한다.

### 권장 로딩 순서

1. `project_state.md` -> `deliverable_plan.md`
2. `members/<이름>/workspace/my_state.md` + 최신 세션 로그
3. 현재 Phase 관련 목록 문서 / 기준 본문
4. 필요한 상세 문서 (`INT-*`, `MS-*`, `TASK-*`, `ADR-*`)

### 역방향 인덱스 (필요한 데이터 → 어디를 보나)

> project_state 는 "현재 + 포인터"만 유지한다. 상세가 필요하면 아래 표대로 한 단계씩 따라간다.

| 필요한 것 | 먼저 | 상세 |
|-----------|------|------|
| 과거 세션 맥락 / 완료 서사 | `06_evolution/state_archive.md` | 해당 `members/*/workspace/session_logs/session_*.md` |
| ADR 결정·상태·번복 이력 | `03_design_artifacts/adr_registry.md` | `adrs/ADR-*.md` (본문 = 현 결정만, Rule 1; 이력은 registry 비고 + commit + 세션 로그) |
| Task 상세·수락기준 | `04_implementation/task_registry.md` | `tasks/TASK-*.md` (있으면) — 없으면 registry 비고 + 세션 로그 |
| Milestone 범위·진척 | `04_implementation/milestone_registry.md` | `milestones/MS-*.md` |
| 리스크 상세 | project_state `주요 리스크` | `02_project_definition/risk_register.md` |
| 재사용 인사이트/패턴 | `06_evolution/knowledge_base.md` | 관련 세션 로그 |

- 개별 `tasks/TASK-*.md` 는 전 Task 에 존재하지 않는다(예: TASK-051/104 없음). 없으면 `task_registry.md` 비고 + 세션 로그가 SSOT.

### 단계별 로딩 맵 (Phase Map)

| Phase | 즉시 로드 | 필요 시 참조 |
|-------|----------|-------------|
| **Define** | `02_project_definition/intent_registry.md`, `02_project_definition/user_story_registry.md`, `02_project_definition/requirement_spec.md`, `02_project_definition/functional_spec.md`, `02_project_definition/risk_register.md`, `02_project_definition/deliverable_plan.md` | `02_project_definition/intents/INT-*.md`, `02_project_definition/user_stories/US-*.md`, `02_project_definition/domain_glossary.md` |
| **Design** | `03_design_artifacts/adr_registry.md`, `03_design_artifacts/domain_model.md`, `03_design_artifacts/interface_contract.md`, `03_design_artifacts/data_model.md`, `03_design_artifacts/tech_stack.md` | `03_design_artifacts/adrs/ADR-*.md`, `02_project_definition/requirement_spec.md`, `02_project_definition/functional_spec.md`, `03_design_artifacts/ui_spec.md` |
| **Build** | `04_implementation/milestone_registry.md`, `04_implementation/task_registry.md`, `04_implementation/coding_convention.md`, `04_implementation/review_checklist.md` | `04_implementation/milestones/MS-*.md`, `04_implementation/tasks/TASK-*.md`, `03_design_artifacts/interface_contract.md`, `03_design_artifacts/data_model.md` |
| **Verify** | `05_verification/test_strategy.md`, `05_verification/test_case.md`, `05_verification/verification_evidence.md`, `04_implementation/task_registry.md`, `05_verification/quality_gate.md` | `04_implementation/tasks/TASK-*.md`, `02_project_definition/requirement_spec.md`, `03_design_artifacts/*` |
| **Evolve** | `06_evolution/*` | 필요에 따라 전체 프로젝트 문서 |
| **Deliver** | `07_delivery/*`, `05_verification/quality_gate.md`, `05_verification/verification_evidence.md` | `02_project_definition/deliverable_plan.md`, 전체 프로젝트 문서 |

---

## 작성 / 유지 규칙

- 이 문서는 세션 로그를 대체하지 않는 공유 재개 인덱스다.
- 표와 요약 섹션에는 현재 실제 값만 적고, 값이 없으면 `없음`으로 적는다.
- `INT-*`, `MS-*`, `TASK-*` 표기는 형식 안내일 뿐이며, 실제 값이 생기면 바로 교체한다.
- **완료 서사 하베스트 규칙 (R1 — #103 신설, 재발방지):** 구 규칙("길어지면 압축")은 트리거가 없어 `다음 시작점`·`AI 핸드오프 메모`가 #073까지 append-only로 쌓였다(#074 다이어트 후 재증식, #103 진단 67 KB). → **`다음 시작점`·`AI 핸드오프 메모`는 최근 3세션만 본문 유지.** `마무리` 선언 시 그보다 오래된 완료 서사(✅완료/핸드오프 블록)는 [state_archive.md](state_archive.md) `이관분` 섹션으로 **원문 이관(append-only)** 하고 본문엔 1줄 포인터만 남긴다.
- `한 줄 상태`·`현재 작업 스트림`은 3~5줄 이내로 유지한다.
- 같은 사실을 여러 섹션에 반복하지 말고, 요약 1회 + 관련 ID/문서 경로로 연결한다.
- 세션 로그의 raw 메모, 미확정 가설, 1회성 디버깅 흔적은 그대로 복사하지 않는다.
- `최근 변경 파일 / 산출물`, `Human 확인 필요 사항`, `주요 리스크`는 항목이 없더라도 `없음` 상태를 명시한다.
