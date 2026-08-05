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
| 활성 Task | **#138 = #137 잔여 종결 + 아이콘 체계 단일화 + ADR-045(라이선스·공개 형상) + CI 정책 개정 + 디자인 채널 전환.** 〔아이콘〕 시안 **11/11 완결** · **`icons.ts` 배럴** 신설(변형 선택 단일 출처, **배럴 밖 직접 임포트 0건**) · 대응표 **19항 전건 적용**(글리프 12건 교체 · 「가상 로봇」=**`Navigation` 채움** — 디자인이 두 SVG path 대조로 `NearMe` 와 다른 도형임을 확인하고 시안 케이스를 맵 `navArrow` path 로 교체 · 18px) · 편집기 3건 정정 · 채움 예외를 **두 갈래**로(ⓐ 지금 도는 것 ⓑ 맵 마커와 같은 도형). 〔ADR-045 Accepted, 실행은 1.0.0〕 **AGPL-3.0-or-later + 상용 이중** · **두 리포**(현행은 Prior IP 증거로 영구 비공개). **전제 교정이 결정을 갈랐다** — AGPL 은 상업 사용에 허락을 요구하지 않고 파는 것은 **공개 의무 면제**다. 실사 5건이 결정을 쉽게 했다(기여자 1인 · **강한 카피레프트 0건** · 첫 커밋이 입사보다 **3.7개월 앞섬** · **Apache-2.0 수령자 0명** · LICENSE 저작권자 미기재 → 기재). 〔CI〕 Master 가 판단을 위임했고 **같은 세션에 소진이 확인됐다** — 사용 지표의 **759 는 실측 분**, 청구는 배수 적용분 **~2,031/2,000**(macOS 는 벽시계 13%인데 **청구의 절반**). 〔채널〕 디자인 질의는 **`design-context.md` 단일**, 내가 만든 브리핑 파일은 삭제. 〔오늘 세 번 나온 것〕 **선언은 효과가 아니다** — 지워진 글리프를 가리킨 주석 · "여유 있다"로 고쳐 쓴 직후의 소진 · *"§7 을 교체했다"* 는 답변과 그대로인 파일. 검증 = tsc 0 · lint 0 error · vitest **195** · **브라우저 육안**(펼침·접힘). 커밋 **24건 푸시 완료**(`e3ee383..e65fc47`, 미푸시 0). 상세 = session_2026-08-05_004.md. 〔#138 1차분〕 **#137 잔여 종결 + 아이콘 체계 단일화.** 〔①〕 **시안 임포트 11/11 완결**(잔여 6종 — 5개는 인라인 수기 이관, `OrderSimulation` 81 KB 만 디스크 경유) · 무결성 6/6. 〔②〕 **가상 로봇 = `NearMe`**(Master 확정) — 근거가 코드에 이미 있었다: `FleetMap.tsx:260` 이 맵 마커를 *시안 `navArrow` 화살촉*으로 적어 뒀고 #121 이 정삼각형을 버리며 옮긴 것. 딸려 **`Sensors` 중복 해소**(되감기 바 실시간 표시등이 이미 쓰던 이름). 〔③〕 **`icon-map.md` 접수**(Claude Design 작성, 시안 글리프 → MUI 컴포넌트) → 19항 전수 대조 = **라벨 19/19 일치 · 글리프 12건 불일치**. 〔④〕 **Outlined 전면 전환 + 배럴 신설**(Master 위임). 실사가 범위를 바꿨다 — 첫 집계가 **서브패스 임포트 9파일을 통째로 놓쳤고**, `ApprovalWorkflowHeader` 는 **한 파일에서** `ContentCopy`+`ContentCopyOutlined` 를 같이 쓰고 있었다(§4 가 경고한 혼용이 이미 실재). 67곳 개명 대신 **`components/icons.ts` 배럴 1개**가 변형을 정한다(호출부 지역 이름 유지 · 30파일 +136/-68 · 개념당 이름 하나 = `DeleteOutline`·`ContentCopy`·`Lock`·`PushPin` · 채움은 `PlayArrow`·`Pause`·`Stop` 뿐 · **배럴 밖 직접 임포트 0건**). 검증 = tsc 0 · lint 0 error · vitest **195** · **브라우저 육안**(펼침·접힘 양쪽 캡처). **잔여 = 글리프 12건 교체(Master 판단 대기, 그중 설비·작업양식 2건은 현 구현이 더 구체적) + §4 크기 지침(18px) 미적용 + 디자인 문의 5건.** 커밋 4건 푸시 완료(`e3ee383..5461edd`, 미푸시 0). 상세 = session_2026-08-05_004.md. 〔직전 #137〕 **한국어 어휘 관통 + 시뮬레이션 라벨 확정(화면 문자열 축, 식별자 0건 변경).** SideNav 시뮬레이션 = **가상 오더 · 가상 로봇 · 가상 환경**(근거 = 접힘 시 섹션 헤더 소멸 → 라벨 자기완결 요구, 아이콘 `Sensors` 로 분리) · 기준정보 = **설비 · 운반물 · 작업양식 · 소프트웨어**. 규칙 = `domain_glossary.md` §한국어 표기 원칙(*현장 말이 있으면 그 말 · 없으면 정착 기술어 · **영문 약어는 풀어 쓴다***) + 예외 목록(패키지 2-tier · MQTT/WS 페이로드 · 하위 장비). 딸려 **B11 stale 정정 · B24 완결(세 갈래 → 작업양식) · ia_map 「라벨 재검토 파킹」(#084~) 해소**. 검증 = tsc 0 · vitest 195 · lint 0 · openapi 가드 3+3 · **E2E 68/68** · 접힌 레일 육안. 시안 최종본 **5/11 임포트**(잔여 6 = 다음 세션). 커밋 12건 미푸시. 상세 = session_2026-08-05_003.md. 〔직전 #136〕 **B36 브랜치 정책 결정 — ADR-044 Accepted · B36 종결.** Master 방침 = **기본 브랜치 `develop` 전환 + `main` 은 1.0.0 예약석으로 비워 둔다**(첫 입주자 = 1.0.0 · 목적지는 *이 리포 main 승격* / *새 리포에 코드만 + 공개 검토* 두 갈래 **유보**). 실행 = 저장소 설정 전환 + 로컬 `origin/HEAD` 재지정뿐(**커밋 0 · Actions 분 0**) — 9/1 쿼터 리셋과 동시에 ADR-040 야간 스캔이 **처음으로** 발화한다. 딸려 = `SECURITY.md` 도 기본 브랜치에서 읽히므로 **B29 창구가 GitHub UI 에 처음 선다**. **실사 2건이 선택지를 갈랐다**: 브랜치 보호·rulesets **403**(Free+Private 잠김 → *main 보호 + PR 강제* 는 강제 수단 자체가 없다) · **CI 가 아는 마지막 판정이 red**(08-03 fmt · `caf0c53` 치료 후 25커밋 전부 `[skip ci]` 라 미확인). AI 원안(develop→main FF + 승격 규칙)은 **Master 교정으로 기각** — 출하 형상의 자리를 *채워서* 만들려 했으나 1.0.0 전의 main 은 출하물이 아닌데 출하물인 척한다; **비워 두는 편이 예약을 더 정확하게 한다**. 상세 = session_2026-08-05_002.md. 〔직전 #135〕 **TASK-158 시뮬레이션 작업 도메인 ⓪~④ 한 세션 완주 — ADR-043 Accepted · B33 ⓐ 종결 · 예약 편집(#132 Master 지적) 해소.** 착수 = 300대 스트레스 + 계약 대조 브리핑 → **Master 4건 승인**(`ORDER_SIM_SCHEDULE` 미소속 폴백 강등 · `FLEET_MAX_LIVE_ORDERS` 승격 · `probe.ordersim` 신설(로봇 시뮬 네임스페이스 분리) · 잡 = 솔루션당 N + 활성 1). **재현성 시간축**: 적용 = 다음 발행 판정부터 + `Publication`/`/state` 에 `snapshot_hash`(재현 = seed + hash). 〔구현〕 ① 도메인+API(0028 2테이블 · 부분 유니크 활성 1 · **읽기까지 Dev/Admin**(IA-Q9) · 전 변이 audit · order-sim 규칙 사상 422 — authz_sweep 이 미등재 8건 적발) ② `SyncSimulation`(order-sim **첫 gRPC 서버**, mTLS · `sync_decision` = 결속 > 해시 · `ScheduleSet::rebase` 무버스트 · 순서 보존 해시) ③ 클라 편집 표면(`/state` 표 + DB 행 **인덱스+이름 매칭** · 결속 시만 · 첫 행 추가 = 잡 생성+활성화 · steps 원본 운반) ④ 마감(README·registry). 〔실환경〕 **mTLS 14단계 + 브라우저 9단계 — 편집→반영 재시작 0회.** 실기동이 결함 1건 적발(`PROBE_TLS_CLIENT_CA` 가 `/state` 까지 클라 인증서 요구 → fleet WS 관용구 스트립). 게이트 = solution 21스위트 · order-sim 43 · fleet 그린 · clippy 0 · vitest **195** · **E2E 68/68**. 커밋 9건(`31e7456..5cfed62`) + 시안 사본 린터 진단 2원 차단(**Master 종결 확인** — *"사본이면 고칠 대상이 아니네"*). 상세 = session_2026-08-05_001.md. 〔직전 #134〕 TASK-157 되감기 재생기 완주 — ADR-042 Accepted · B35 종결 · 진입 114 ms(종전 8,080) · 전송 278 KB(종전 351 MB). 상세 = session_2026-08-04_002.md. 〔직전 #133〕 5건 처리 + CI 정산(쿼터 소진 → 9/1 까지 `[skip ci]`). 상세 = session_2026-08-04_001.md. 〔#132 이하〕 → [state_archive.md](state_archive.md) `#135 마무리 하베스트 이관분` (R1). |
| 상태 | **Green** — **#138 Done.** 게이트 그린(tsc 0 · lint 0 error · vitest **195**) + **브라우저 육안 확인**(사이드바 펼침·접힘). **미푸시 0 · 워킹트리 clean · 블로커 없음 · Master 판단 대기 없음.** ⚠ **E2E 68 은 이번 세션에 안 돌렸다** — 변경이 아이콘 변형(순수 시각)이고 spec 이 아이콘을 assert 하지 않지만 **미실행은 미실행**이다(다음 코드 푸시에 동반). ⚠ **CI 소진 확인** — 리셋 전까지 실행 불가(계정 차단 annotation 실측). 리셋 후 첫 푸시는 마커 없이 태워 밀린 검증 회수. ⚠ 디자인 회신 대기 1건(icon-map §9 이름 확정). 〔직전 #137〕 **어휘 관통 Done.** 게이트 전량 그린(tsc 0 · vitest **195** · lint 0 error · cargo check · openapi 드리프트 가드 3+3 · **E2E 68/68**) + **접힌 레일 육안 확인**. 〔직전 #135〕 **TASK-158 Done, ADR-043 Accepted, B33 ⓐ 종결.** 게이트 전량 그린(clippy 0 workspace `-D warnings` · solution 21스위트 · order-sim 43 · vitest **195** · **E2E 68/68**) + **실환경 2단 검증**(mTLS 14단계 · 브라우저 9단계 — 재시작 0회). **미검증·블로커 없음 · Master 판단 대기 없음**(B36 = #136 결정·종결). **⚠ CI 쿼터 소진 — 9/1 까지 전 푸시 `[skip ci]` + 로컬 게이트 대체.** ⚠ **CI 가 아는 마지막 상태는 red**(08-03 fmt — 로컬 게이트는 그린, 9/1 후 첫 푸시가 판정을 회수한다). |
| 대화 언어 | 한국어 |
| 작업 문서 언어 | 한국어 |
| 공식 산출물 문서 언어 | 한국어 |
| 마지막 갱신일 | 2026-08-05 (#138) |
| 마지막 갱신자 | AI |
| 참조 세션 로그 | session_2026-08-05_004.md (#138) |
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

**Build Phase — 하루에 세 번, 적어 둔 것과 실제가 달랐다 (Green).** **#138 = 아이콘 체계 단일화 + ADR-045(라이선스·공개 형상) + CI 정책 개정 + 디자인 채널 전환.** 착수는 #137 잔여 3건이었는데 **아이콘 변형을 통일하려고 세어 보니 내 첫 집계가 절반이었다** — 67종/29파일로 잡고 시작했으나 **서브패스 임포트 9파일을 통째로 놓쳤고**, `ApprovalWorkflowHeader` 는 **한 파일 안에서** `ContentCopy` 와 `ContentCopyOutlined` 를 같이 쓰고 있었다(대응표 §4 가 경고한 혼용이 이미 실재). 67곳을 개명하는 대신 **`icons.ts` 배럴 하나**가 변형을 정하게 했고(호출부 이름 유지 · **배럴 밖 직접 임포트 0건**), 그 구조가 그 뒤를 전부 싸게 만들었다 — **글리프 12건 교체가 한 커밋**이었고 되돌리기가 한 줄이라 **설비·작업양식에 대한 내 이견을 접는 선택도 저렴했다**(10건 따르고 2건 뒤집으면 이번에 없앤 드리프트를 다시 만든다). 「가상 로봇」은 Master 가 `NearMe` 로 지정 → 디자인이 **두 SVG path 를 직접 대조해 다른 도형임을 확인**하고 시안 케이스를 맵 `navArrow` path 로 교체하며 **`Navigation`(채움)** 으로 재확정했다 — 내가 *"계열은 같되 도형은 다르다"* 고 짚은 것이 근거가 됐다. 〔라이선스〕 **전제 교정이 결정을 갈랐다** — Master 요구 *"상업 사용은 허락받고"* 를 문자 그대로 구현하면 BUSL(=OSI 오픈소스 아님)인데, **AGPL 이 파는 것은 허락이 아니라 공개 의무 면제**다. 물어서 갈랐고 Master 는 오픈소스 쪽을 택했다(ADR-045: **AGPL-3.0-or-later + 상용 이중 · 두 리포**, 실행은 1.0.0). 실사 5건이 결정을 쉽게 했다 — 기여자 1인 · **강한 카피레프트 0건** · 첫 커밋이 입사보다 **3.7개월 앞섬**(Prior IP 증거) · **비공개라 Apache-2.0 수령자 0명**(가장 자유로운 시점) · **LICENSE 저작권자가 미기재**였다. 하드코딩으로 카피레프트를 강제하자는 안은 기각했다(**AGPL 은 수정이 아니라 배포·네트워크 제공에 걸린다**) — 실제 레버는 §13 과 **플러그인이 파생물이 되는 구조**라 **아키텍처가 곧 수익 모델**이다(B41). 〔오늘의 축〕 **선언은 효과가 아니다, 세 번**: ⓐ `NavItem.Icon` 주석이 #137 에서 지운 `BotAmrIcon` 을 가리키고 있었다 ⓑ CI 정책을 *"여유 있다"* 로 고쳐 쓴 **직후** 소진이 확인됐다 — 회수하려 태운 그 run 이 마지막 여유였고, 사용 지표의 **759 는 실측 분**이며 청구는 배수 적용분(**~2,031/2,000** · macOS 는 벽시계 13%인데 **청구의 절반**) ⓒ 디자인이 *"§7 을 교체했다"* 고 답했으나 **파일은 그대로였다** → 답변에 적힌 문구를 구현이 옮겨 적고 **§9 를 신설**했다(실제 임포트 전건 대조 후, 「디자인 확정 대기」 경고 부착). `design-context.md` 에 마감 규칙을 박았다 — **합의 → 산출물 반영 → 그 다음에 `[해결]`**. 검증 = tsc 0 · lint 0 error · vitest **195** · **브라우저 육안**. 커밋 **24건**(`e3ee383..e65fc47`) 푸시 완료 · 미푸시 0.

**(이전) #137 — 화면의 말을 현장의 말로 옮겼고, 어색해 보이던 이름 셋 중 둘은 근거를 우리가 잊은 것이었다 (Green).** **#137 = 어휘 관통 + 시뮬레이션 라벨 확정 + B11 정정 + B24 완결.** 착수는 사이드바 라벨 하나였는데(*"오더 시뮬레이션이 사용자 관점에서 맞나"*) **접힘 상태가 판단을 갈랐다** — 접히면 섹션 헤더가 사라지고 라벨은 툴팁으로만 남으므로 항목 라벨은 **혼자 서야** 한다. 그래서 셸 관용구대로 섹션명을 떼는 안(`오더·로봇·환경`)은 기각됐고(`robotSim`↔기준정보 `robots` 가 아이콘까지 `SmartToy` 로 같아 구별 불가), 종전의 「환경」은 **혼자 한정어가 없어 못 서던 쪽**이었다 → **가상 오더 · 가상 로봇 · 가상 환경**. 「관리」는 기각(CRUD 목록이 아니라 실행 관측 + 조작이고, 「관리」는 기준정보 어휘라 §1 안전 경계를 지운다). 〔어휘 관통〕 Master 확정으로 **페이로드→운반물 · 장비→설비 · 작업양식 · SW 패키지→소프트웨어**. 규칙을 `domain_glossary.md` 에 박았다 — *"현장에서 사람이 실제로 쓰는 말이 따로 있으면 그 말을 쓴다. 없으면 정착된 기술어를 그대로 두되 **영문 약어는 풀어 쓴다**."* 마지막 절은 **SW 패키지가 채웠다**: 나는 *package* 를 번역하려다(꾸러미·묶음) 답이 없다고 닫았는데 **어색한 것은 「SW」라는 약어**였다(ia_map 「라벨 재검토 파킹」이 #084 부터 이 답을 기다렸다). 〔실사가 방법을 정했다〕 일괄 치환 불가 — **오탐 2종이 실재**(「MQTT/WS 페이로드」=메시지 · 「하위 장비(로봇)」=계층). 보호 토큰으로 감싸 치환했고, **경계를 글로 적은 것과 도구가 그 경계를 지키는 것은 다른 일이었다** — `git ls-files '.../*.md'` 의 `*` 가 `/` 를 건너뛰어 **ADR 본문 10개까지** 바꿨고(ADR-035 만 28줄) 커밋 stat 을 읽다 잡아 되돌렸다. 〔사슬〕 한국어 명사가 **utoipa doc comment** 에 살아 `openapi.json` → 클라 타입까지 이어졌다(스키마 2종 + 생성 타입 재생성, **드리프트 가드 3+3 통과**가 끝까지 걸었다는 증거). 〔E2E 는 이번엔 영향받았다〕 `equipments`·`payloads`·`job-templates` spec 이 한글을 **리터럴로** assert — 오전 nav 변경 때 키가 막아 준 것과 정반대라 spec 5개를 함께 옮겼다. 〔정정 2건〕 **B11 행이 stale**(Live Rewind 는 #134 가 은퇴시켰는데 SSOT 만 뒤처짐 — #136 과 **방향이 반대**) · **B24 는 세 갈래**였다(화면 `작업양식` / ia_map `작업 템플릿` / 용어집 `작업 정의`). 〔되짚기〕 「패키지」를 지우자던 내 제안은 **전제가 틀렸다** — `sw_packages` 는 `(name, version)` 2-tier 라 「패키지명」·「패키지가 등록되었습니다」가 정확하고, `SwPackage*` 프리픽스도 규칙과 무관하게 **원래 맞는 이름**이었다. **어색해 보인 이름 셋 중 둘은 잘못 지어진 게 아니라 근거를 잊은 것**이었다(SideNav 반복 = 접힘이 요구 · 패키지 = 2-tier 가 요구). 〔검증〕 tsc 0 · vitest **195** · lint 0 error · cargo check · openapi 가드 3+3 · **E2E 68/68** · **접힌 레일 육안**(`Sensors`↔`SmartToy` 즉시 구별). 시안 최종본 **5/11 임포트**. 커밋 **12건**(`96c1104..b384cdf`) 전부 `[skip ci]` · **미푸시**. 상세 = session_2026-08-05_003.md.

**(이전) #136 — 게이트가 놓인 자리를 옮기고, 원장을 세어 보니 네 줄이 거짓말을 하고 있었다 (Green).** **#136 = B36 종결(ADR-044 Accepted) + 전수 현황판 신설 + registry stale 5종 정정.** 〔B36〕 **Master 방침이 AI 원안을 기각했다** — 나는 출하 형상의 자리를 *채워서*(develop→main FF + 승격 규칙) 만들려 했으나, 1.0.0 전의 main 은 출하물이 아닌데 출하물인 척한다(`security.yml` SBOM 잡이 스스로 적었다: *"the artifact that matters is the one describing what we ship"*). **비워 두는 편이 예약을 더 정확하게 한다** — 기본 브랜치를 `develop` 으로 옮기고 main 은 **1.0.0 의 예약석**으로 남긴다(첫 입주자가 1.0.0 · 목적지는 이 리포 승격 / 코드만 담은 새 리포+공개 두 갈래 유보). 실행은 저장소 설정 전환뿐(**커밋 0 · Actions 분 0**)이고, 9/1 리셋과 동시에 ADR-040 야간 스캔이 **처음으로** 발화한다. 딸려 = `SECURITY.md` 가 기본 브랜치에서 읽혀 B29 창구가 UI 에 처음 선다. **실사 2건이 선택지를 갈랐다** — 브랜치 보호·rulesets 가 **403**(Free+Private 잠김, 메시지가 직접 *"or make this repository public"*)이라 *main 보호 + PR 강제* 는 **수단 자체가 없고**, **CI 가 아는 마지막 판정은 red**(08-03 fmt · `caf0c53` 치료 후 25커밋 전부 `[skip ci]` 라 미확인). 공개 전환은 **카드 한 장으로 제약 셋을 함께 푼다**(보호 무료 · **Actions 무제한 = `[skip ci]` 정책 소멸** · private vulnerability reporting = **B29 잔여 창구**) — 단 `.cowork/` 노출·Prior IP 경계 판단이 선행한다. 〔전수 파악 — Master 지시〕 INT 8 · MS 13 · TASK 184 · 이월 40 을 한 장에 세웠다([work_status_snapshot.md](work_status_snapshot.md)): **남은 작업 69건**(미착수 65 + 진행 4) · 완료율 **61%**(유효 178 중 109). **세는 일이 원장의 거짓말을 드러냈다** — `TASK-103S` 가 **두 행**(Planned 유령 + Done #065) · `TASK-081` umbrella 가 하위 A·B·C Done 후에도 Planned · `intent_registry` 의 Milestone 매핑이 **세 항목 밀림**(INT-005→**MS-007** · INT-006/007→**MS-008**) · 활성 Intent 요약이 *"Draft, 승인 대기"* 에 멈춤 · `milestone_registry` 「관련 Task」 **8건이 실제보다 좁음**. **전부 정정(13/13 정합)**. 파서도 두 번 틀렸고 두 번 다 실물이 교정했다(`잔여` 라는 낱말만 보고 Done 을 In Progress 로 오독 · 진척률 분모에 Cancelled 혼입으로 MS-010 이 100% 아닌 83%) — **완료+잔여=유효 검산 21건 전건 통과**로 닫았다. 남은 69건은 **네 전선**으로 갈린다: ① 열린 전선 MS-007·008 (14) ② 현장 요구 MS-004·005·011 (23) ③ 시뮬 완성 MS-006 (7) ④ 미래 확장 MS-009·012·013 (25). **④가 36% 인데 전량 `Could` Intent 이거나 특수 기구 형상용** — 1.0.0 을 ①+②로 잡으면 **37건**이다. 관측 하나: **MoSCoW 와 실제 진행이 어긋난다**(`Could` 인 INT-007 이 가장 활발하고 `Must` 인 MS-009 는 0%) — 결함이 아니라 **순서를 정하는 기계가 이월 백로그의 「도래 트리거」** 이기 때문이다. **MoSCoW 는 범위를, 트리거는 순서를 말한다.**


### 현재 작업 스트림
> 핵심 작업 스트림만 3~5줄 이내로 유지한다.

- **현재:** **아이콘 체계 단일화 + 라이선스 결정(#138)** — `icons.ts` 배럴이 변형·글리프의
  단일 출처가 됐고(배럴 밖 직접 임포트 0건) 대응표 19항이 전건 적용됐다. ADR-045 로
  **AGPL + 상용 이중 · 두 리포**를 결정했으나 **실행은 1.0.0**(Master). CI 는 소진돼
  리셋 전까지 없다. **다음(#139) = Master 지시 대기** — 열린 전선은 그대로다(B11 관제
  심화 · B21 결함 주입 · B15 고급 traffic · B39 고아 회수), 신규 이월은 B41(플러그인
  경계 = 라이선스 효력, 1.0.0 전) · B42(icon-map §9 이름 확정, 디자인 대기).
  〔직전〕 **한국어 어휘 관통 + 시뮬레이션 라벨 확정(#137)** — 화면 문자열 · 살아있는 캐노니컬 · 소스 주석 · E2E 를 한 번에 옮겼다(식별자·라우트·권한 키·i18n 키 **0건**, `en`·`zh` 유지). 규칙과 **예외 목록**을 `domain_glossary.md` 에 등재해 재논의를 막았다. **다음(#138) = ① 시안 잔여 6개 임포트**(SwPackageMasterDetail · SwPackageUploadDialog · DynamicPropertiesForm · LayoutEditorFrame · OrgMasterDetail · OrderSimulation) **② 가상 로봇 아이콘 재검토**(Master 가 Material 세트 직접 탐색 중 — 현재 `Sensors`, 우려 = MS-013 센서 시뮬 축과 겹칠 여지) **③ 미푸시 12건** **④ Master 지시**(B11 관제 심화 · B21 결함 주입 · B15 고급 traffic · B39 고아 회수). 〔직전〕 **TASK-158 시뮬레이션 작업 도메인 완주(#135)** — ADR-043 Accepted · B33 ⓐ 종결. 예약·실행 설정이 Solution DB 의 1급 도메인(잡 N:1 + 활성 1)이 되고, `SyncSimulation`(ADR-039 동형 · 결속 > 해시 · rebase)이 재시작 없이 반영하며, 오더 시뮬 뷰가 편집 표면이 됐다(결속 시만 · 인덱스+이름 매칭). 재현 = (seed, snapshot_hash). `FLEET_MAX_LIVE_ORDERS` 승격(300대 대비). **다음(#136) = Master 지시** — 후보: B36 결정(9/1 전) · B11 관제 심화(오더/미션 다이얼로그 — 오더 축 선재) · B21 결함 주입(편집 표면 선재) · B15 고급 traffic(경합 부하 전제 충족). CI 는 9/1 까지 없다(전 푸시 `[skip ci]`). 〔직전〕 **TASK-157 되감기 재생기 완주(#134)** — MCAP 녹화 → manifest/window 시킹 → 창 버퍼 재생기, 진입 114 ms · 전송 278 KB · Foxglove ✅. 〔직전〕 **5건 처리 + 계획 2벌(#133)**. 〔#132 이하〕 → [state_archive.md](state_archive.md) `#135 마무리 하베스트 이관분` (R1).
- **직전 완료 스트림:** MS-005(TASK-044~051+104, Fleet Server) · MS-003(TASK-014~019, Solution Server) · MS-010(TASK-081~089+107~110, Device/Attachment) · MS-004 Infra(TASK-123A~H clippy drift 종결).
- **상세 이력은** [state_archive.md](state_archive.md) + 각 세션 로그 / `04_implementation/task_registry.md` / `milestones/MS-*.md` **로 이관.**

---

## 활성 Task 요약
> 현재 바로 재개할 Task만 1~3개 남기고, 상세 배경은 목록 문서 / Task 문서 / 세션 로그에 둔다.

| Task ID | 제목 | 담당 | 상태 | 마지막 갱신일 | 다음 액션 |
|---------|------|------|------|---------------|-----------|
| **TASK-060** | **관제 뷰 (실시간 맵 · KPI 스트립 · 되감기)** | Lux | **In Progress** | 2026-08-04 (#134) | 슬라이스 1~2 + 되감기 재생기(ADR-042) Done. 잔여 = **B11**(오더/미션 추가 다이얼로그 — 오더 축이 섰다 · 복수 라이브+검색 = IA-Q6 · 실시간 KPI · WebRTC = TASK-106) + **B37 맵 내부 시안 요소** |
| **TASK-066** | **servers/order-sim (오더 시뮬레이션)** | Forge | **In Progress** | 2026-08-05 (#135) | 슬라이스 ①~②-b2 + 시뮬레이션 작업 도메인(ADR-043) Done. 잔여 = 발행 모드 B 확산(**B24-원안** 어휘 통일 동반) · **B21 환경 결함 주입**(예약 편집 표면이 전제를 채웠다) |
| **TASK-059** | **레이아웃 편집기 (CAD 임포트 · Zone/Route 편집)** | Lux | **In Progress** | 2026-07-25 (#107) | 059A · 059B-A · 059B-B tracer Done(#099·#100·#107). 잔여 슬라이스는 트리거 대기 |
| **TASK-152** | **ports API 표면 경화 (ADR-019 §4 이행 장치)** | Forge | **In Progress** | 2026-07-21 (#104) | ①~④ Done. **⑤ 분리 이월** — 첫 실어댑터 착수 전 |
| **TASK-058E** | **솔루션 라이프사이클 뷰** | Lux | **Planned** | 2026-07-15 | MS-007 잔여 중 가장 앞. 솔루션 목록/상세(구성·로봇배정·정책·실행이력 탭) · Promotion Gate(Layout Integrity) · clone. VersionLineagePanel = J2 시안. 상세 = `task_registry.md` |

- **이 표는 "바로 재개할 것"만 든다** — Done/Cancelled 행 11건은 #136 정리에서 [state_archive.md](state_archive.md) `#136 정리 이관분` 으로 옮겼다(완료분 SSOT = `task_registry.md`). 전수 현황은 [work_status_snapshot.md](work_status_snapshot.md).
- `상태` 값은 `Planned` / `In Progress` / `Review` / `Done`을 사용한다.
- `담당`, `상태`, `마지막 갱신일`, `다음 액션`은 `task_registry.md` / `tasks/TASK-*.md`와 같은 의미로 유지한다.

---

## 다음 시작점
> 다음 세션이 바로 시작할 수 있도록 1~3개 우선 행동만 남긴다.

**#139 우선 행동**

0. **Master 지시 대기** — #138 잔여는 전부 트리거 대기이거나 1.0.0 예약이다.

   **[1.0.0 예약 — ADR-045]** 실행 6건: LICENSE·메타데이터 **AGPL-3.0-or-later** 전환 ·
   **새 공개 리포**(코드 + 정제 `docs/`, `.cowork/` 제외) · `COMMERCIAL-LICENSE.md`
   (**없으면 이중 라이선스가 화면에 존재하지 않는다**) · `NOTICE`(귀속 3건) ·
   **CLA 세팅**(공개 리포에서만 가능 — Free+Private 은 브랜치 보호 403) · 유래 표기.
   ⚠ **현행 리포는 삭제 금지** — 첫 커밋이 입사보다 3.7개월 앞선 것이 Prior IP 증거다.

   **[1.0.0 전 검토]** ⓐ **플러그인 경계가 라이선스 효력을 정한다** — Rust 정적 링크
   플러그인은 명백한 파생물이고 별도 프로세스 gRPC/MQTT 는 다투기 쉽다. Probe 가
   Plugin·Port 아키텍처라 **아키텍처 결정이 곧 수익 모델**이다. ⓑ **Pretendard 거취** —
   #133 이 *"선언만 있고 로드된 적 없다"* 로 판정. 안 실으면 의존성에서 빼는 게 맞다
   (싣으면 OFL 전문 동봉 의무). ⓒ **직무발명 경계 문서화가 공개보다 먼저**(AI 의견).

   **[대기]** 디자인 회신 1건 — `icon-map.md` §9 네 화면의 MUI 이름 확정(지금은 구현이
   고른 이름이라 **그 구간만 표가 SSOT 가 아니다**). **E2E 68 미실행분** — 다음 코드
   푸시에 동반. **CI 소진** — 리셋 전까지 없다. 줄일 자리를 찾으면 **macOS 레그가 첫
   후보**(벽시계 13%, 청구 50%).

1. ~~**#137 잔여 3건**~~ **종결(#138)** · ~~**글리프 12건 · §4 크기**~~ **종결(#138)** —
   대응표 19항 전건 적용 + 18px. ~~**디자인 문의 5건**~~ **회신 완료(#138)**.

〔#138 이전 원문〕
   - **시안 최종본 6개 임포트** — `SwPackageMasterDetail` · `SwPackageUploadDialog` · `DynamicPropertiesForm` · `LayoutEditorFrame` · `OrgMasterDetail` · `OrderSimulation`. projectId **`84e1f033-ee53-409c-993d-cc364d666311`**(캔버스 「프로브」 — 일반 프로젝트라 `list_projects` 에 안 잡힌다), `DesignSync.get_file` → `.cowork/03_design_artifacts/`. **비용 주의**: 큰 파일은 툴이 디스크로 떨궈 스크립트로 옮기면 되지만 **25 KB 내외는 인라인으로 와서 손으로 옮겨 적어야** 하므로 바이트가 두 번 지난다. 쓴 뒤 **doctype·`</html>`·`<script>` 개수 검증 필수**(조용히 깨진다).
   - **가상 로봇 아이콘** — 현재 `Sensors`. **Master 가 Material 세트를 직접 탐색 중.** ⚠ **MS-013 이 센서 시뮬 축**(TASK-117 `SensorSimPlugin`)이라 그 화면이 서면 `Sensors` 가 그쪽의 자연스러운 아이콘 — 오늘 푼 충돌이 재발할 여지(위험은 낮음: `Could` + 「가상 로봇」 안쪽에 들어갈 가능성).
   - **커밋 12건 미푸시**(`96c1104..b384cdf`) — 전부 `[skip ci]`.

1. **Master 지시 대기** — 후보: **B11 관제 심화 잔여**(오더/미션 다이얼로그 — 오더 축이 섰다 · 복수 라이브 · B37 맵 내부 시안 요소) · **B21 환경 결함 주입**(예약 편집 표면이 섰다 — "원인으로 만드는" 편집의 전제 충족) · **B15 고급 traffic**(오더 축 경합 부하 전제 충족) · **B39 고아 회수 구조화**(#136 에 일회성 정리는 했으나 구조는 그대로).

   **전수 현황 = [work_status_snapshot.md](work_status_snapshot.md)(#136 신설)** — TASK 원장 **184** · 완료율 **61%** · **남은 69건 + 이월 대기 33건**. 네 전선 = ① MS-007·008 (14) ② MS-004·005·011 (23) ③ MS-006 (7) ④ MS-009·012·013 (25, 전량 `Could`·특수 기구). **1.0.0 을 ①+②로 잡으면 37건.** ⚠ **MS-006 은 착수 전 재계획**이 걸려 있다(§6.5).
2. ~~**B36**~~ **종결(#136, ADR-044)** — 기본 브랜치 = `develop`, `main` 은 1.0.0 예약석. 9/1 리셋과 동시에 ADR-040 야간 스캔이 처음 발화한다.
3. CI 쿼터 소진(9/1 리셋) — 전 푸시 head `[skip ci]` · 로컬 게이트 대체 · **리셋 후 첫 푸시는 마커 없이 태워 밀린 검증 회수**(CI 가 아는 마지막 상태 = 08-03 fmt red, `caf0c53` 치료 후 미확인). 〔소〕 lint 전역 off 2건(`html.validate.styles` · webhint)을 `*.dc.html` 범위로 좁히기(#135 세션 로그).

**〔완료 블록 이관〕** #127~#130 완료 서사(✅ 블록·F1/F2 원문) → [state_archive.md](state_archive.md) `#134 마무리 하베스트 이관분` (R1).


**환경 메모(#130 정정 — `fleet-serve` 는 더 이상 조용하지 않다)**: fleet·order-sim 이 `RUST_LOG` 없이도 **info 부터 찍는다**(#130 — 그 전에는 기본이 ERROR 라 TLS 평문 경고·만료 경고가 안 보였다). 판정 증거(`InitFleet applied=N`)도 이제 그냥 보인다. 더 조용히 하려면 `RUST_LOG=warn`. 〔이전 #127 원문〕 `fleet-serve` 는 기본이 조용하다 — 판정 증거를 보려면 **`RUST_LOG=info`**. `/rewind` 는 `REDIS_URL` 이 있어야 하고, 없으면 미션 관측은 **WS 직접 접속**(`probe.fleet.v1` + `bearer.<jwt>`, node 24 내장 `WebSocket`).


② **#121 이 드러냈으나 손대지 않은 세부 3건**(트리거 없이 대기, 전체 기능 구현 후): **로봇 상태색 정합**(시안 대비 2건 — 충전중 시안 틸↔구현 주황이며 **예약 존 `#F57C00` 과 겹친다** · 대기 시안 회색↔구현 초록. 마커·범례·로스터 칩·stats 가 한 몸이라 묶어서 판단) · **미션 탭 stats 클릭 필터**(시안엔 있으나 `FleetEvent` 에 대상 상태가 없어 계약 확장 동반) · 로봇 탭 5칸(시안 4칸 + `Offline` — 계약이 시안보다 넓은 **의도적 확장**으로 유지).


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
| **B5** | TASK-146 모델 상세화(시각 DAG 등) + PackRef Approved 서버 검증 | 모델 상세화 착수 시 — **#111 이 트리거 근처까지 왔다**: 작업양식 상세에 **순차 스텝 체인**(`mission_skeleton` 파생)을 붙였고, 시안이 그린 **분기·동기 DAG + 파라미터 슬롯 + 미션 프리뷰 + 버전 계열**은 모델이 순차 배열인 동안 그릴 것이 없어 미착수. 모델을 넓히는 순간 이 묶음이 걸린다 | #096 → #111 |
| **B13** | **설비 설치 유닛 · SW 배포 인스턴스 2-tier** | ui_spec §3.1.1 이 각각 *서버 확장 시점* / *MS-008 Agent 연계* 로 명시 이월. #111 이 두 상세 패널에 **왜 없는지를 표시**해 두었으므로, 계약이 생기면 그 자리를 목록으로 바꾸면 된다 | #089 → #111 |
| B6 | TASK-139 async 결정론 하네스 | MS-006 본격 착수 시 | #104 |
| B7 | **TASK-156 로봇↔CAD 프레임 정합**(ADR-027) + 후속(무효 정합 pose 품질 강등 A1 연결 · 동적 드리프트 보정 · 3D) | MS-012 착수 시 | #106 |
| B8 | **PDF 배경 임포트** — 도면을 PDF 로 받은 현장용(리포트 PDF export 와 무관). PNG 경로는 #108 완료 | Rust 네이티브 렌더러 부재 → **네이티브 라이브러리(pdfium 계열) 동봉 = 배포 형상 결정**이 선행 | #107 → #108 |
| B9 | **벽 통과 링크 검출**(Layout Integrity 잔여) — ADR-020 §6 이 함께 적은 항목. 배경 기하 × 오버레이 교차 판정이라 그래프 도달성과 별개 작업 | 배경 구조 기하를 서버가 소비하게 될 때(현재 타일은 렌더 산출물뿐) | #100 → #108 |
| B10 | **배경 자산 오브젝트 스토리지 이관**(S3/MinIO) — janitor·삭제 회수는 #108 완료. **#115 관측 추가**: `storage_path` 가 DB 에 **루트를 포함한 전체 경로**로 저장된다(`./storages/map\maps\…`). `config.rs` 주석은 "루트를 바꿔도 로컬 변경"이라 적었지만 **실제로는 DB 전량 UPDATE 가 따라온다** — #115 의 `storages/` 재편에서 7행을 재작성했다. 이관 시 청구되는 비용이므로, 그때 **루트 상대 경로 저장으로 전환**할지 함께 판단. **#134 관측 추가 — 되감기 녹화 디스크(ADR-042)**: `storages/rewind/` 에 MCAP 세그먼트가 시간 기준 보존(기본 24h)으로 회전 — 실측 **~1.3 MB/h**(데모 부하), 적체 만석 가정 ~18 MB/h. 파일시스템 자산의 두 번째 소비자가 생겼다 — 이관 판단 시 함께 | 배포 형상 확정 시(ADR-028 B-3 기각·후속 여지) | #107 → #108 → #115 → #134 |
| **B11** | **관제 심화 묶음** — ~~장비 오버레이·선택 로봇 경로/궤적·Zone 점유 색상~~ **슬라이스 1 완료(#118)** · ~~Live Rewind(Redis XRANGE 경로)~~ **해소(#134 — TASK-157·ADR-042 가 MCAP 재생기로 대체. 구 `/rewind` 는 핸들러째 소거되고 `REWIND_WINDOW_MIN` 은 설정돼 있으면 기동 거부라, 이 경로는 계약에서 표현 불가)**. **잔여 4건 — 귀속이 갈린다(#137 대조)**: ① 오더/미션 추가 다이얼로그(버튼은 비활성으로 자리 유지 · 발행 대상 = TASK-066/TASK-044 계약, **#135 로 전제 충족**) · ② 복수 라이브 동시 표시+검색(전제 = B12 robots scope #128 완료 · **'전체' 뷰 = IA-Q6 여전히 열림**) · ③ 실시간 KPI 스트립(**B19 와 헤더 자리를 다툰다** — 착수 시 *KPI vs 긴급 알람 전광판* 결정 + 시안 선행) — 여기까지 **TASK-060 본체** · ④ WebRTC = **TASK-106**(별도 TASK, dep **TASK-097 VideoStreamPort = MS-011·INT-003**) → **①②③ 과 ④는 축이 다르므로 착수 시 갈라야 한다** | 관제 심화 후속 슬라이스 착수 시 | #109 → #118 → #137 |
| **B12** | ~~robot_id↔serial 매핑(구 B3)~~ **해소(#109)** · ~~`SyncFleet` 계약~~ **해소(#127, ADR-039)** · **robots scope 구현 완료(#128)** — `SyncFleet` RPC + 주인별 전체 스냅샷 + 해시 no-op + 회수 + 저장 시 자동 반영 + `POST /solutions/{id}/sync-fleet` 재시도. **F2 나머지 절반 종결.** **잔여 = 나머지 3 scope**, 각각 소비자가 트리거다: `world`(플릿이 `WORLD_IR_PATH` 파일을 그만 읽을 때 — **streaming 필요, RPC 가 갈릴 수 있다**) · `equipments`(플릿에 설비 개념이 생길 때) · `policy`(`policy_json` 을 읽는 코드가 생길 때). **`APPLY_QUIESCE` 는 `world` 와 한 몸**(지금은 명시 거절). 작업양식 id 참조와 복수 라이브(B11)는 이제 열려 있다 | scope 별 소비자 도래 시 | #109 → #128 |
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
| **B28** | **동적 로봇 편입 경로 하나 + 입구 셋 — 제어 가능 집합 · 층간 위임 · 발견 (ADR-039 §범위 밖, #127 Master 현장 지식)** — **Master 정리(#127 종반)**: *"사용자가 수동으로 로봇을 추가하든, 타 관제가 위임하든 **동적으로 로봇이 추가되는 경로를 타게 된다**."* → 만들 것은 위임 프로토콜이 아니라 **동적 편입 경로 하나**이고, ⓓ발견 · 수동 추가 · 위임 인계는 전부 그 경로의 **입구**다. ⚠ **지금 그 경로가 없다**: 로봇은 `register_robot` 으로만 들어오고 그 호출은 **런너 기동 시 1회**(`bin/serve.rs:303`, 2대 고정)다 — 런타임에 로봇이 느는 길이 제품에 없다. **절반은 이미 서 있다** — ADR-038 ⑦ *"커미셔닝과 접속은 순서가 없다"*(선언이 먼저 와도, 접속이 먼저 와도 적용, 조인 키 = serial)가 동적 편입의 전제 그 자체다. 남은 것은 **세션이 런타임에 생기는 쪽**. **⚠ 열린 질문(Master #127, 미계획)**: *"소유하고 있는 오더와 미션 처리에 관해서는 아직 세부적으로 계획한 적이 없다."* — 위임된 로봇이 **들고 있던 오더·미션**은 원 관제가 계속 소유하는가, 함께 넘어가는가, 아니면 **인계는 작업이 없는 상태에서만** 가능한가. AI 가 제시한 *"목록 이동은 작업 경계에서만"*(VDA5050 `orderId`/`orderUpdateId` 시퀀스가 AGV 당 하나라는 제약에서 유도)은 **후보이지 결정이 아니다** — Master 판단 대기. 〔이하 상세〕 **Master 모델**: 배정은 *소유*가 아니라 **제어 가능 목록에서 먼저 찾는다**. 2층→1층 작업이 2층 관제로 내려올 때 소유만 보면 **일할 로봇이 없다**; 없으면 내 소유 중 제어 가능한 것을 쓰고, 그 로봇이 1층에 닿으면 **1층 관제의 제어 가능 목록에 오른다**. 목록은 **별도 스레드가 자동 갱신**하고 **다른 모듈은 이 목록만 본다** — 판정 기준 = 여기 있음 · **Auto 상태** · 배터리가 작업 가능 수준. 그 위에서 배정이 현재 작업 유무 · capability 로 고른다. ADR-039 는 *"제어 가능은 소속의 부분집합이 아니다"* 까지만 박았다(③ 네 번째 행). 남은 것 넷: ⓐ **집합의 유지·판정 구현**(자동 갱신 스레드 · 단일 저자) ⓑ **통제권 배타성 — 인계에는 "아무도 안 쥔 구간"이 없고 "로봇이 쥐는 구간"이 있다(Master #127 현장)**. 층간 이동은 **네트워크가 끊기거나 망이 바뀌는 구간**을 지난다(엘리베이터·에스컬레이터. 5G/중계가 잘 된 현장이면 무관). 그래서 명령권 보유자는 {관제들}이 아니라 **{관제들 ∪ 로봇 자신}** 이고, 인계는 원자적 이동이 아니라 **3상**이다: ① 1층이 2층에게 *"나 SIM-01 보낼 거야"*(예고 — 2층은 *"오겠네?"* 로 예약만) ② **로봇이 스스로 쥔다**(끊긴 구간, 자기 판단으로 이동) ③ **로봇이 2층 영역 정위치에 도착해 "나 왔어"라고 보고한 시점**부터 2층이 권한을 가져간다(**네트워크 연결이 강제 조건**). 즉 **인계를 완료시키는 것은 받는 쪽이 아니라 로봇**이다 — #126 재연결 동기화가 적은 *"죽은 건 Fleet 뿐, 로봇이 진실을 들고 있다"* 의 층간 판본. 그리고 끊기기 전에 **로봇에게 두 가지를 실어 보낸다**: *다음 제어 관제가 누구인지* + **끊긴 구간에서 수행할 작업 정보**(Master). 배타성은 여전히 성립한다 — 어느 순간에도 쥔 주체가 정확히 하나다. **표준 대비**: VDA5050 은 `released`(base/horizon)로 *"확약된 구간은 통신이 끊겨도 수행한다"* 를 이미 주지만, **master control 간 인계 개념은 없다**(1 AGV = 1 master 전제). 우리 몫이다. ⚠ **현재 매퍼 갭**: 한 태스크 = 한 order · 노드 2개(`ORIGIN`→목적지) · `released: true` **상수** — 즉 로봇이 한 번에 **한 다리만** 확약받는다. 인계 구간을 미리 주려면 **여러 다리를 한 order 로** 실어야 한다(`mapper.rs`) ⓒ **가용성 어휘** — *연결 안 됨* / *위임 중* / *정비 중*. 고장 로봇은 **전원을 꺼 두는 것이 관례**라 관제 입장에선 *연결 안 됨*이고, *위임 중*과는 배정을 안 받는다는 결과만 같고 뜻이 정반대다(전자는 사람이 고치러 가야 하고 후자는 정상 운영) ⓓ **개체 발견** — 인스턴스 목록을 손으로 만들지 않는다. 솔루션이 브로드캐스트로 묻고(SSDP 식) **각 PC 에 설치된 `probe-agent`** 가 응답, 목록에 없는 응답자가 **미소속 신규 로봇**으로 뜬다. **`agent.proto` 에 `RegisterAgent` 가 이미 있다** — 계약 조각이 선재하는 축(패턴 #9). 배포 전략과 한 몸이다(*"agent 만 설치된 상황에서 우리 소프트웨어를 배포·구축해 나간다"* = MS-008). **UI 함의**: 「로봇 추가」에 소유/제어 모드를 다는 것보다 **목록을 둘로 나누는 편**(소유 = 편집 가능 · 제어 가능 = 읽기 전용 자동)이 맞다 — 사람이 제어 가능 목록에 손으로 넣으면 **갱신 스레드와 사람이 같은 목록의 두 저자**가 되고, 그건 ADR-039 ⑥ 이 양방향 쓰기를 기각한 이유와 같은 함정이다. 사람이 정말 정하는 것은 *"우리 로봇을 어느 관제에 빌려줄 수 있는가"* 라는 **허용 관계**다 | 복수 라이브(B11)·다층 현장 요구가 오거나, `SyncFleet` 구현(B12)이 제어 가능 축을 요구할 때. **ⓓ 는 MS-008 Agent 축과 같은 자리** | #127 |
| **B31** | **⚡ ⓐ 해소(#130, ADR-041 Amendment)** — `probe_tls::expiry` 가 기동 시 **서버 인증서 · 클라이언트 CA · 우리가 mTLS 로 내미는 클라 인증서** 세 곳의 남은 일수를 남긴다. **30일 이내 = WARN · 만료 = ERROR · 기동은 막지 않는다**(Master 결정 2건 — 거절은 이미 클라 핸드셰이크에 있고, NTP 없는 현장에서 시계가 틀리면 멀쩡한 인증서로도 서버가 안 뜬다). **딸려 나온 것 = 그 경고가 보이지 않고 있었다** — fleet·order-sim 이 `fmt::init()` 이라 `RUST_LOG` 없으면 기본 ERROR 였고, 그래서 #129 의 *"listening WITHOUT TLS … must not be shipped"* 도 **기본 기동에서 한 번도 안 보였다**. 셋 다 info 로 통일. 검증 = 양성/음성 실기동 대조(5일 → WARN · 397일 → WARN 0). **잔여 = ⓑ**(만료 임박을 관제/헬스 표면에 노출) **· ⓒ**(회전 절차 문서화 + **무중단 재적재** — 지금은 기동 시 1회 적재라 재시작이 필요하고, 이는 `SyncFleet`(ADR-039)이 *"재시작 없이 반영"* 을 요구한 것과 같은 성격이다). 〔원문〕 **인증서 만료 감시·회전 운영 (#129 신설 — ADR-041 이 스스로 가장 약한 고리라 적었다)** — 잎사귀 397일 · CA 3650일로 발급하지만 **만료를 아무도 보고 있지 않다.** 현장망에 인터넷이 없어 ACME 류 자동 갱신이 성립하지 않으므로 회전은 사람 몫이고, 그러면 **알림이 유일한 방어선**인데 그것이 없다. 만료된 인증서는 조용히 실패하지 않는다 — **관제 화면이 통째로 안 뜬다.** 필요한 것 셋: ⓐ 기동 시 남은 일수 로그·경고(가장 싸다) ⓑ 만료 임박을 관제/헬스 표면에 노출 ⓒ 회전 절차 문서화(누가 언제 `--reissue` 를 도는가 · 무중단으로 갈아 끼우려면 서버가 **인증서를 다시 읽어야** 한다 — 지금은 기동 시 1회 적재라 재시작이 필요하다). ⓒ의 무중단 재적재는 `SyncFleet`(ADR-039)이 *"재시작 없이 반영"* 을 요구했던 것과 같은 성격의 요구다 | 첫 고객 사이트 또는 인증서 수명이 실제로 문제가 될 때(가장 이른 신호 = 개발 인증서 397일 만료). **ⓐ는 지금도 거의 공짜** | #129 |
| ~~**B30**~~ | ~~**Fleet gRPC 에 인증이 없다**~~ **해소(#129, ADR-041 ③)** — **mTLS**. `PROBE_TLS_CLIENT_CA` 가 설정되면 Fleet gRPC 가 **클라이언트 인증서를 요구**하고, Solution·order-sim 이 `probe_tls::grpc::endpoint` 한 곳을 공유해 서비스 신원을 제시한다. 서버 간 경계라 **사람 토큰이 아니라 인증서**가 답이었고(규모 판단 = ADR-041 ③), 그래서 **B23(JWT 3중복)은 도래하지 않았다**. 음성 대조 = 인증서 없는 클라이언트가 실제로 거절된다(`handshake.rs`). 〔원문〕 — WS 만 ADR-029 로 JWT 를 요구하고, **`FleetService`·`OrderService` gRPC 표면은 누구나 부를 수 있다**(`SyncFleet`·`SubmitMission`·`CancelMission` 포함 — 이번 세션이 그중 하나를 새로 열었다). 신뢰 경계를 사실상 *"같은 호스트/사설망"* 에 두고 있는데 **그 전제가 어디에도 적혀 있지 않다.** IEC 62443-4-2 의 식별·인증 통제(FR1)가 정확히 이 자리를 본다. **B29 의 TLS·mTLS 결정과 한 몸**이고, 토큰을 쓰기로 하면 **B23**(JWT 검증 3중복)도 같이 도래한다. ⚠ 규모 판단 필요 — Solution→Fleet 은 서버 간이라 사람 토큰이 아니라 **서비스 신원**이 맞을 수 있다(설계 결정) | B29 착수 시 함께 · 또는 첫 고객 사이트/보안 검토가 먼저 올 때 | #128 |
| **B29** | **제품 보안 / 사이버보안 규제 대응 — 기능이 아니라 시장 진입 조건 (Master #128)** · **조사 문서 = [docs/security/](../../docs/security/)** (유럽·미주·아시아 전수, #128) · **절차·판정 SSOT = [vulnerability_management.md](../04_implementation/vulnerability_management.md)** (#129). **✅ 슬라이스 1 완료(#129, ADR-040) — ①(취약점 처리 절차 + SBOM) 종결.** 감시가 0 에서 생겼다: 스케줄 스캔(매일 03:00 UTC, 막는다) + PR 보고(안 막는다) + 출하 단위 부품표 6종 · `SECURITY.md` · 판정 체계 2벌(`.cargo/audit.toml` · `deploy/audit-npm.mjs`). 첫 실행 권고 10건 중 **8건 해소 · 2건 판정**(`rsa` = 락파일에 있고 빌드엔 없다 · `react-router` = RSC 모드 미사용). **⚠ 잔여 1건 = 제품 보안 연락처** — GitHub 비공개 신고는 **비공개 저장소에 없는 기능**이라(API 404) 지금 창구는 비공개 리포 `[SECURITY]` 이슈이고, 출시 전 연락처 지정이 **Master 결정**(HC-2026-08-02-001). **⚡ #136 관측 — 공개 전환이 이 잔여를 통째로 푼다**: private vulnerability reporting 은 공개 저장소 기능이라(`SECURITY.md` 가 직접 그렇게 적어 뒀다) Master 의 *"1.0.0 후 새 리포에 코드만 + 공개 검토"*(ADR-044)가 실현되면 창구 문제가 해소된다. **같은 카드 한 장이 세 제약을 함께 푼다** — ⓐ 브랜치 보호·rulesets 무료 개방(지금 403) ⓑ **Actions 무제한**(= CI 쿼터·`[skip ci]` 정책이 통째로 불필요해진다, CLAUDE.md §CI 실행 정책) ⓒ 이 창구. ⚠ 단 **공개 범위 판단이 선행**한다 — 기본 브랜치가 develop 이라 저장소 첫 화면에 `.cowork/`(협업 기록·세션 로그·ADR)가 그대로 보이고, Prior IP 경계 판단도 같은 자리다(*"코드만"* 안이 이 문제를 함께 푼다). **✅ 슬라이스 2 완료(#129, ADR-041) — ②(TLS) + B30(gRPC 인증) 종결.** 네 표면이 직접 TLS 를 종단하고, 설치 시 만드는 **사이트 CA**(`probe-cert-issue`)가 인증서를 내며, Solution·order-sim → Fleet gRPC 는 **mTLS** 다. 평문 수신은 **`insecure-plaintext` cargo feature 뒤에만** 존재한다(런타임 스위치 기각 — 현장에서 "일단 꺼 보라"로 돌아온다). 조사 §5.1 **C1 해소** · §5.2 **① 해소**. **딸려 나온 것 = CI 가 `serve` feature 를 한 번도 빌드하지 않고 있었다**(미사용 import 1 + clippy 오류 4가 그 뒤에 있었다) → CI 에 서버 엣지 스텝 신설. **남은 순서 = ③ 62443-4-2 제품 인증**(4-1 선행, 준비 기간 길다) · 잔여 갭 = **인증서 만료 감시·자동 갱신 부재**(ADR-041 의 가장 약한 고리) · **C6 기계류 변조 증거 로그**(Fleet 개입 감사 미확인) · C3 보안 업데이트 경로(MS-008 Agent). 〔원문 순서〕 실제 부담 순서 = ① **취약점 처리 절차 + SBOM**(CRA **2026-09-11** 신고 의무가 가장 먼저 도래 · 코드 변경 거의 없음 · **IEC 62443-4-1 결함/패치 관리와 같은 산출물**이라 한 번에 둘을 만족) → ② **TLS**(아래) → ③ **62443-4-2 제품 인증**. **시장 기준선 확인** = AMR 플릿 관리 경쟁 제품이 이미 `62443-4-2 SL-C 3` 정합 표방 → *언젠가의 규제 대비*가 아니라 **지금 RFP 비교 항목**. **미주는 법이 아니라 조달로 들어온다**(NIST IR 8259 · CISA Secure by Design · OMB M-22-18 SBOM 증빙). **아시아** = 일본 JC-STAR(자발적·소비자 IoT 기준선, 직접 대상 아님) · **중국 MLPS 2.0**(운영자 의무이나 **우리 제품이 그 통제를 지원해야** 고객이 통과 — 세분 접근통제·감사로그·전송암호화가 기능 요구로 들어온다) · 한국 미확인. 소비자 라벨링(영국 PSTI·싱가포르 CLS·미국 Cyber Trust Mark)은 **범위 밖**. 〔이하 TLS 축 원문〕 — *"유럽에서 통신보안 관련 검증이 이루어지고 있고, Secure 가 안 된 소프트웨어는 유럽에 팔 수 없게 되어가고 있다. HTTPS 지원은 필수."* 〔규제 실사 — #128 검색, **법률 자문 아님·사내 확인 필요**〕 걸리는 것이 **둘**이고 **TLS 는 그중 가장 작은 조각**이다. ⓐ **CRA (EU) 2024/2847** — 발효 2024-12-10, **취약점 신고 의무(Art. 14) 2026-09-11**(≈6주 뒤), 본 의무 **2027-12-11**. 대상 = EU 시장의 *디지털 요소를 가진 제품*(산업 제어 소프트웨어 명시적 포함). Annex III **Class I/II 는 방화벽·VPN·부트매니저 등**이라 Probe 는 **기본 범주(자체 평가)** 로 보이나 **확인 필요** — 범주가 갈리면 제3자 인증기관이 붙는다. 요구는 TLS 가 아니라 **security by design + 취약점 처리 절차 + 기술문서 + CE 마킹**이고, 지속 의무는 **취약점 처리**다. ⓑ **기계류 규정 (EU) 2023/1230** — **2027-01-20 이후 시장 출시 기계류 전량**, 기계류에 **사이버보안 요구가 처음으로 구속력을 갖는다**. 두 조항이 우리를 직접 가리킨다: *"안전에 영향을 주는 HW/SW 는 우발적·의도적 변조에 견뎌야 하고, **정당한 개입과 부당한 개입 모두를 남기는 변조 증거 로그**를 보유"* · *"AMR 은 감독자에게 실시간 정보를 주고 **정지·재배치·시작으로 개입**할 수 있어야 한다"*. **후자는 관제 화면이 이미 하고 있는 일**이고, **전자는 갭 후보** — `audit_log` 는 Solution 쪽 CRUD 감사이고, **Fleet 의 운영자 개입(취소·E-stop·되감기)이 그 수준으로 남는지는 미확인**. ⚠ 제품 범주·적용 여부·사내 준비 체계와의 정합은 **Master 확인 대상**(AI 검색 결과이지 법률 판단이 아니다). 〔현재 상태 — #128 실사〕 **인바운드 4표면이 전부 평문**이다: Solution HTTP(`serve.rs` axum) · Fleet gRPC(tonic) · Fleet WS(axum) · order-sim HTTP. `rustls` 는 **`tech_stack` 에 적혀 있으나 실사용은 sqlx 아웃바운드 DB 한 곳뿐**이다(선언과 실물이 갈라진 자리). 〔결정거리 = ADR 후보〕 ⓐ **종단 TLS vs 리버스 프록시 위임** — 후자는 배포 형상에 의존하고, 현장 설치형 제품에서 *"프록시를 깔아 두었다"* 를 전제할 수 있는지가 갈림길 ⓑ **인증서 공급·회전** — 현장망은 공인 CA 도 인터넷도 없을 수 있다(사설 CA? 자체 서명 + 핀? 설치 시 발급?). 회전 없는 TLS 는 감사에서 반쪽 ⓒ **서버 간 mTLS 여부** — Solution→Fleet gRPC 는 지금 인증이 **아예 없다**(WS 만 ADR-029 로 JWT). 신뢰 경계를 어디에 그을지 ⓓ **개발·시뮬 환경의 평문 허용 범위**(끄는 스위치가 생기면 그게 곧 출하 사고 경로 — #113 `test-support` 처럼 **feature 로 불가능하게** 만들 것인지) ⓔ MQTT/VDA5050 TLS(도입 시) ⓕ 평문 리다이렉트·HSTS. 〔연결〕 **ADR-029 가 이 축에 직접 걸린다** — WS 액세스 토큰을 서브프로토콜에 실어 보내는데, 평문 위에서는 그 토큰이 그대로 전선에 흐른다. 즉 TLS 는 규제 이전에 **ADR-029 의 전제**다. ADR-029 §Consequences 의 *비대칭 키 전환*(별도 신뢰 도메인 배포 시)과 같은 문 뒤에 있고, **B23**(JWT 검증 3중복 → 공용 크레이트)도 그때 함께 도래한다 | **HTTP 축이 정리되는 대로**(Master #128) — 또는 배포 형상 확정(B10 과 같은 자리) · 첫 고객 사이트 · 인증 준비 착수 중 먼저 오는 쪽 | #128 |
| **B26** | **운반물 소재 판정 구현 (ADR-035 Accepted, #125 Master 승인)** — 계약에 이 축이 통째로 없다: 로봇 적재 보고(VDA5050 `loads` 미매핑) · 감지 능력 선언(로봇·설비 양쪽) · 판정 자리(`RobotSnapshot`·`RobotLive`) 전부 부재. 설계는 #125 에 서고 **승인까지 끝났다**(증거 사다리 L1→L2→L3 · 3값 + 근거 등급 · (로봇×설비) 단위 pin · 정책 축 하나 = 사실로 인정할 최저 등급 **기본 L2** + **설비** 단위 덮어쓰기 · 미달은 확인 큐 + 감사 · `CancelKind::Unknown` 동반 · 불일치율은 분해 7 후속) — **남은 것은 착수 시점뿐**. ⚠ 그 전까지 **`CancelKind::InFlight` 는 "배차됨"의 뜻**이지 "운반 중"이 아니다(집하 전 취소도 `InFlight` 로 나간다) | **둘 중 먼저** — 슬라이스 ③(기한과 실패)이 짐의 소재를 요구할 때 · 첫 실어댑터(B2)가 `loads` 를 들고 올 때 | #125 |
| ~~**B25**~~ | ~~**`StatusUpdate` 왕복이 반쪽이다**~~ **해소(#130, ②-b2 와 한 몸)** — 뿌리가 매퍼가 아니라 **포트 계약**이었다: `OrderStatusReport` 에 미션 자리가 아예 없었고, 링크 자체는 `OrderManager` 에 처음부터 살아 있었다(나갈 길이 없었을 뿐). 관통 = 포트 `mission_ids` → `report_upstream` 이 **보고 시점에 조회**(호출자마다 챙기게 하면 잊은 하나가 다리 없는 오더를 보고한다) → `linked_mission_ids` 실값 → order-sim `StatusUpdate` → `/state` → 화면(**2건 이상일 때만** 표기 — 1건이 대부분이라 늘 적으면 숫자가 정보가 아니라 배경이 된다). **개수가 아니라 id 인 이유** = `PartiallyCompleted` 에서 상위가 묻는 것은 *"몇 개였나"* 가 아니라 *"어느 구간이 남았나"* 다. **`OrderStatus.external_id` 신설이 딸려 나왔다** — `GetOrderStatus` 는 요청이 짝을 지어 주지만 **푸시된 메시지엔 짝지을 요청이 없어**, Probe id 만 적힌 보고는 상위가 주소를 못 찾는다(`CancelOrderRequest` 가 external_id 를 쓰는 이유와 같다). 실환경 확인 = 오더마다 미션 id 1건이 `/state` 까지 도달. **⚠ 화면 분기는 아직 안 켜진다**(모드 A = 오더당 미션 1건 — 다구간·협력 이송이 서야 켜진다) | ~~`PartiallyCompleted` 축~~ | #125 → #130 |
| **B25-원안** | **`StatusUpdate` 왕복이 반쪽이다 — 상위가 `linked_mission_ids` 를 안 본다** — #125 실사. `OrderStatus.linked_mission_ids` 는 proto 에 있고 Fleet 이 **빈 벡터로 채운다**(`serve.rs` `get_order_status`). 오더 시뮬은 그것을 읽지 않고, 관제는 `OrderLive.mission_ids` 로 따로 받는다. 즉 상위 시스템은 자기 오더가 **몇 개의 작업으로 갈라졌는지** 물어볼 길이 없다 — 부분 완료(`PartiallyCompleted`)를 받았을 때 *"어느 구간이 남았나"* 를 되물을 수단이 정확히 이것이다 | `PartiallyCompleted` 가 실제로 발생하는 축이 서거나(협력 이송 UC-D2 · 다구간 오더), 상위가 미션 단위 조회를 요구할 때 | #125 |
| **B33** | **한 솔루션에서 시뮬레이션과 라이브는 양립하지 않는다 (Master #131 지시)** — *"라이브 = 현장 실제. 애초에 발생할 위험을 차단시켜야 된다."* **라이브 솔루션에서는 시뮬레이션을 쓸 수 없다(오더·로봇 둘 다)** 이고, 대신 **오더 수동 발행은 관제 화면**이 맡는다. 이것이 역할 게이트보다 강한 답이다 — 역할은 *누가* 를 막고 이것은 *언제* 를 막으므로, 누가 눌러도 사고가 나지 않는다(#113 *위험은 문서 경고가 아니라 구조로 불가능하게*). **⚡ 어휘는 이미 계약에 있다** — 솔루션 실행 축이 `Running(Simulation)` | `Running(Live)` 로 **이미 배타**다(`entities/solutions.rs`). **없는 것은 개념이 아니라 그걸 읽는 쪽**이다: ⓐ order-sim 은 자기가 어느 솔루션에 붙었는지도 모른다(`FLEET_GRPC_URL` 하나로 붙어 쏜다) ⓑ Fleet 은 `order_source = ORDER_SIM` 을 그냥 수용한다(`InitFleet` 에 실행 모드 필드가 **없다** — `solution_id` 는 있다) ⓒ 클라는 라이브 여부와 무관하게 시뮬레이션 섹션을 띄운다. **세 층 중 어디서 막을지가 착수 전 결정**이고, 권장은 **출하 형상(라이브 사이트에 시뮬 바이너리를 안 넣는다) + Fleet 거부(승격으로 라이브가 되는 경우) + 화면 부재** 조합. **딸려 열리는 것 2건** = 관제 수동 발행(**B11 잔여의 비활성 「오더 추가」·「미션 추가」 버튼이 그 자리**) · **B27**(`OrderSource` 에 *관제·사람* 계층이 없다 — `Mes`/`Wms`/`OrderSimulator` 뿐) — **대체 경로가 먼저 서지 않으면 이 차단은 기능 후퇴**다(라이브 현장에서 손으로 오더를 넣을 길이 사라진다). **B21**(거부를 원인으로 만드는 환경 시뮬)의 자리도 이 규칙 안으로 들어온다. 착수 시 **ADR 후보**(나중에 반드시 "왜"를 묻는 종류). **⚡ ⓐ 종결(#135, ADR-043 Accepted)** — `SyncSimulation` 이 실물로 섰다: order-sim 이 `solution_id` 를 보유하고 배너·`/state` 로 말하며, push 는 `Running(Simulation)` SQL 필터가 구조로 라이브를 제외한다(**차단의 첫 절반 성립**). 나머지(화면 부재·Fleet 거부·수동 발행 대체 = B27)는 이 행 유지 | 관제 수동 발행(B11 잔여)이 서거나 첫 실사이트 준비가 올 때 — **차단보다 대체 경로가 먼저** | #131 → #133 |
| **B34** | **권한 모델 전면 재정립 — 전체 권한 표 (Master #131 지시: 지금 고민하지 않는다)** — *"소프트웨어 개발 막바지에 모든 기능이 동작할 때 전체 권한 표로 만들고 재정립하는 게 맞을 것 같다."* 〔지금까지 모인 재료〕 **Master 모델 = 사다리가 아니라 두 축** — Administrator = **고객 자동화 관리자**(IT팀 아님, 운영 권한) · Developer = **우리 현장 엔지니어 + 개발자**(엔지니어링 역량), 그래서 **Admin 이 못 하는 것이 있어야 한다**(특수 UI · 개발자 전용 · 테스트 기능). 이 모델에서 **#092 의 "승격은 Administrator 전용"이 처음으로 일관된다**(라이브 전환은 운영 책임이지 엔지니어링이 아니다) — 반대 방향이 비어 있었을 뿐이다. **IA-Q8(Engineer 역할 신설)은 이 방향에서 불필요**해진다(Developer 가 그 자리를 덮는다). **⚡ Master 정책(#131) = 「자기 자신보다 높은 권한으로의 변경은 불가」** — 권한 상승을 스스로 부여하지 못하게 한다. 이것이 아래 함정의 답이고, 표를 만들 때 **"높다"의 순서를 함께 정의**해야 한다(두 축 모델에서 Administrator 와 Developer 는 사다리가 아니므로, 전순서가 아니라 **부분순서 + 축별 상한**이 될 공산이 크다). 〔구조적 함정 1건〕 `require_user_admin` = Developer/Administrator 라 **Administrator 는 자기 자신을 Developer 로 바꿀 수 있다** — 이 정책이 없으면 역할 사다리로는 Admin 배제를 강제할 수 없다. 남은 선택지: **ⓐ 오조작 방지면 지금 구조 + 역할 검사만 좁힘**(자기 승격은 감사에 남는 의도적 행위) · ⓑ 책임 경계면 **Developer 부여는 Developer 만** · ⓒ 진짜 개발자 도구는 **역할이 아니라 빌드로**(`test-support` 선례). 〔Dev 전용 후보〕 시뮬레이션 3종(**단 B33 이 상태 축으로 이미 막으므로 역할 축의 부담이 줄어든다**) · 환경 결함 주입(B21) · 측위 프로파일·프레임 정합(ADR-031·027) · 트래픽/재계획 파라미터(B15) · 진단·테스트 표면. **공유 유지 후보** = 기준정보 쓰기 · 솔루션 운영 · 관제(자동화 관리자가 못 하면 현장이 안 돌아간다) | **개발 막바지 — 전 기능이 동작할 때 한 번에**(Master 지시). 그 전까지 개별 판단으로 흩뿌리지 않는다 | #131 |
| **B32** | **`CancelOrder` 는 모르는 오더도 받는다 — 어느 층도 판정하지 않는다 (#131 실측)** — `accepted: true` 가 **상수**다(ADR-034 *Queued, not judged* — RPC 시점에 판정하면 한 틱 낡은 세계를 읽는다). 그래서 **알 수 없는 `external_id` 도 202** 이고, 그 오더에는 상태 보고가 **영원히 오지 않는다**. 우리 콘솔에서는 도달 불가다(화면이 실발행만 보여 주고 끝난 줄엔 버튼이 없다) — **실 MES 가 붙으면 다르다**: id 를 오타 낸 상위는 수용 응답을 받고 취소된 줄 안다. 고치려면 판정 시점을 옮겨야 해서 **ADR-034 의 결정을 다시 여는 일**이고, 그 전에 *"수용 = 큐에 넣음"* 이 계약 문서에 그렇게 읽히는지부터 본다. 지금은 `http.rs::cancel_handler` 주석과 검증 대조가 이 사실을 고정한다 | 실 MES/WMS 연동 또는 상위가 취소 결과를 되묻는 요구가 올 때 | #131 |
| ~~**B35**~~ | ~~되감기가 못쓸 수준이다~~ **해소(#134, ADR-042 Accepted · TASK-157 Done)** — 재생기 전환 완주: MCAP 세그먼트 녹화(5분 회전·zstd·24h 보존·크래시 입양·기동 배너) + 서버 시킹(`manifest` 풋터-스캔 · `window?at_ms&span_secs` 청크 해제 · run 그룹 — sim 반복 축 분리 · 라이브 꼬리 이음 · gzip/zstd 전송 압축) + 클라 창 버퍼 재생기(manifest 즉각 진입 · 프리페치). **구 `/rewind` 는 계약에서 소멸**(404 가드 테스트). **수락 실측(실스택 브라우저)**: 진입 **114 ms**(종전 8,080 ms) · 진입+스크럽 총 전송 **278 KB**(종전 351 MB) · 스크럽 = 창 1회 · **~1.3 MB/h** 녹화(8h+ 성립). Foxglove 육안 ✅(Master — manifest 값과 전항 일치). **잔여 갈래**: 프레임 다이어트 ⓪ 는 **진단 정정으로 보류**(#134 — 실측 220건 = live 적체 200 + 종결 20 캡 선재, 종결분 이탈은 ~6 KB 효과. 라이브 WS 경량화 = 독립 안건, 콘솔이 행을 집계에만 씀은 실사 확인) · 녹화 공백(sim 일시정지 구간) 스크럽 시 창이 앵커 프레임 없이 빌 수 있음(플레이어는 최근접 프레임 폴백 — 필요 시 서버가 `at` 직전 프레임을 동봉하는 후속) | ~~다음 세션 = 구현 착수~~ | #132 → #133 → #134 |
| ~~**B36**~~ | ~~**기본 브랜치에 워크플로가 없다 — 그래서 ADR-040 의 차단 게이트가 한 번도 돈 적이 없다**~~ **해소(#136, ADR-044 Accepted)** — **Master 방침 = 기본 브랜치를 `develop` 으로 옮기고 `main` 은 1.0.0 을 위해 비워 둔다**(첫 입주자가 1.0.0 · 목적지는 *이 리포 main 승격* / *코드만 담은 새 리포(공개 검토)* 두 갈래로 **유보**). 실행 = 기본 브랜치 전환 + 로컬 `origin/HEAD` 재지정, **커밋 0 · Actions 분 0**. **9/1 쿼터 리셋과 동시에 야간 스캔이 처음 발화**(비용 = ubuntu 1× 2잡 × 실측 ~1분 → 월 ~60분 = 쿼터 3%). **딸려 해소** = `SECURITY.md` 도 기본 브랜치에서 읽히므로 B29 창구가 GitHub UI 에 처음으로 선다. **실사 2건이 선택지를 갈랐다** — ⓐ **브랜치 보호·rulesets 403**(*"Upgrade to GitHub Pro **or make this repository public**"* — Free+Private 은 잠김 → *main 보호 + PR 강제* 모델은 **강제 수단 자체가 없다**) ⓑ **CI 마지막 판정이 red**(08-03 `Check formatting` · `caf0c53` 이 치료했으나 이후 **25커밋 전부 `[skip ci]`** 라 CI 미확인 — 9/1 후 첫 푸시는 마커 없이 태워 회수). **AI 원안(develop→main FF + 승격 규칙)은 Master 교정으로 기각** — 출하 형상의 자리를 *채워서* 만들려 했으나 1.0.0 전의 main 은 출하물이 아닌데 출하물인 척한다(SBOM 잡 주석 = *"the artifact that matters is the one describing what we ship"*); **비워 두는 편이 예약을 더 정확하게 한다**. 〔원문〕 ① 기본 브랜치 **`main` 에 `.github/workflows/` 가 통째로 없다**(`main` 0 / `develop` 533 커밋). 저장소 기본 브랜치 기준으로는 **CI 가 아예 없는 상태**로 보인다 ② GitHub `schedule:` 은 **기본 브랜치의 워크플로만** 발화하는데 `security.yml` 은 `develop` 에만 있다 → `gh run list --event schedule` 이 **빈 결과**. #129 가 설계한 *"스케줄이 막고 PR 은 보고만"* 의 **막는 쪽 절반이 처음부터 존재한 적이 없다**. 참고: 최근 push 런은 전부 success 이고 유일한 실패(08-02 08:27)는 #130 이 고친 macOS `tick_timer` flake 다. **→ #128(첫 관문이 막혀 뒤가 안 돎) · #129(게이트가 그 코드를 안 고름) · #130(경고의 출력 경로 미확인) · #131(가드가 옮겨 간 타입을 안 따라감)에 이은 다섯 번째 변주 — 이번엔 게이트가 놓인 브랜치.** ~~⚠ **Master 판단 대기** — `main` 에 무엇을 언제 올릴지는 브랜치 정책이라 AI 가 정하지 않는다~~ **→ #136 결정** | ~~Master 지시~~ | #132 → #136 |
| **B37** | **AppShell 시안 구현 — 관제가 셸 시안 안에 있었다 (Master #132 지시)** — *"관제 화면 및 오더 시뮬레이션 화면 봤는데, 왜 시안하고 너무 달라?"* 시안을 **`.cowork/03_design_artifacts/AppShell.dc.html`**(127 KB)로 받아 두었다. #132 가 처음에 *"관제 전용 `.dc.html` 이 없다"* 고 본 것은 **반쪽만 맞았다** — 관제는 셸 시안 **안**에 있다(props `startView: control|ordersim|robotsim|envsim|rules` · `selectedRobot` · `routeGraphVisible` · `panelCollapsed`). **IA 4섹션(운영·솔루션·시뮬레이션·기준정보)은 일치**하고, 어긋난 것은 **셸의 실물**이다 — 예: 하단 상태바가 시안은 `● WS 연결됨` + `로봇 12대 온라인 · 2대 충전 중` / `지연 24ms` / `v2.4.1 · 15:42 KST` 인데 지금은 `● 끊김` / `알림 0건` 뿐이고, 폰트는 시안이 **Pretendard** 를 명시한다. **함께 온 소소 3건** = 가동률 KPI 우측 정렬(`KpiStrip.tsx:198` `KpiCell`) · 솔루션 콤보박스 폭이 글씨 따라 흔들림(`FleetView.tsx:456` `minWidth:200`) · **콤보박스를 바꿔도 운영현황 패널이 그 맵을 따라오지 않는다**(미조사). **접근 경로** = 내장 `DesignSync` `get_file`, projectId `84e1f033-ee53-409c-993d-cc364d666311` — **MCP 불필요**(#132 실증). **⚡ 셸 절반 해소(#133, `4db21f9`)** — ⓐ **Pretendard 가 실제로 로드된다**(테마는 처음부터 선언했으나 로드하는 곳이 없어 Roboto 로 조용히 떨어지고 있었다 — 죽은 `ml:auto` 와 같은 클래스) ⓑ 상태바 우측 = 시안대로 `지연 Nms`(프레임 벽시계 대비 수신, 스큐 포함 근사) + `v{버전} · HH:MM TZ`(원천 = package.json `define`), 알림 건수는 앱바 벨 배지가 이미 말하므로 퇴장 ⓒ liveBar = `라이브 솔루션` 라벨 + **검색되는 드롭다운**(Autocomplete, 행마다 Live 배지, 고정폭 — 로케일의 `live.search`·`live.badge` 가 선재한 계약 조각이었다) ⓓ 화면 제목은 낭독기 전용(브레드크럼이 말한다 — E2E 기하 앵커를 셀렉터로 교체) ⓔ `<title>` = Probe Fleet Console · lang=ko. 검증 = 브라우저 실측(computed font·지연 12ms 표기·검색 필터링) + E2E **66/66**. **잔여 = 맵 내부 시안 요소**(맵 툴바 검색 버튼 · 목적지 링/칩 세부 등 — B11 관제 심화와 같은 자리) · 오더 시뮬 뷰 세부 대조(`OrderSimulation.dc.html` — TASK-158 ③에서 예약 편집과 함께) | ~~다음 세션 즉시~~ → 잔여는 B11 자리 | #132 → #133 |
| **B38** | **라이브 WS 프레임 경량화 — TASK-157 ⓪ 의 후신 (#134 진단 정정으로 분리)** — 프레임 무게는 종결 재방송이 아니라 **대기열 재직렬화**다(실측 220건 = live 적체 200 + 종결 20 캡, 큐 가드가 ~100 KB 상한). 유효한 다이어트 = **오더·미션 행 전체가 프레임을 떠나고 집계 카운터로 대체** — #134 실사로 안전함은 확인됨(콘솔은 행을 개수 집계에만 쓰고 상세 필드 소비처 0곳, 오더 레인 서사는 이벤트가 나름. 덤 = 누적 완료 수가 처음으로 가능해진다). 되감기와는 이제 무관(저장·전송 모두 압축이 처리) — 순수 라이브 WS 대역 안건. 델타 계약(ADR-042 범위 밖)과 같은 자리에서 함께 판단해도 된다 | 라이브 WS 전송이 실제 병목이 되거나(다로봇 현장), 프레임 계약을 여는 다른 작업이 올 때 | #134 |
| **B39** | **발행 자산에는 고아 회수가 없다 — janitor 가 staging 에만 있다 (#136 실측)** — `storages/map/staging/` 은 `sweep_staging`(TTL **24h** · 기동 시 1회 + **매시** janitor, ADR-028 §7)이 지키지만 **발행된 `storages/map/maps/` 에는 그 대응물이 없다**. 회수 경로가 오직 **DB 행 삭제 연동**이라(`delete_version` → `remove_dir_all(storage_path)`), 행이 사라지는 경로를 타지 않은 자산은 **영구히 남는다**. `storages/ota/` 도 같은 구조다(`force_delete_sw_package` → `remove_file`. 실측은 **DB 6행 = 디스크 6파일로 정합**이나 원리는 동일). **실측(#136)**: `map_versions` **DB 2행** vs 디스크 버전 디렉터리 **42개** → **고아 40개**(파일 400개 · 0.33 MB)와 **빈 `{map_id}` 디렉터리 40개**. 뒤엣것은 **별개 원인**이다 — `delete_version` 이 `{map_id}/{hash}` 만 지우고 **부모 `{map_id}` 는 남긴다**. **#136 에서 일회성 정리 완료**(디렉터리 82→2 · 파일 927→527 · 3.8M→2.3M, DB 참조 2건 보존 확인) — 그러나 **구조는 그대로**라 개발·테스트를 돌리면 다시 쌓인다. ⚠ **#113 의 *"E2E 전후 16개 테이블 delta 0"* 는 DB 기준이었고 파일시스템은 그 게이트 밖이었다** — #128~#136 이 반복한 *"검사는 선언돼 있는데 그 자리에 도달하지 않는다"* 의 **여섯 번째 변주, 이번엔 디스크**. 〔유효 형태 후보〕 ⓐ **DB 기준 sweep**(참조 없는 디렉터리 회수 — staging janitor 와 **같은 자리**에 붙이면 된다) · ⓑ **부모 디렉터리 동반 회수**(한 줄) · ⓒ **E2E 게이트에 디스크 delta 0 추가**(#113 의 DB 판정과 짝을 이룬다) | 개발 중 재축적이 눈에 띄거나 **배포 형상 확정 시(B10 과 같은 자리)** | #136 |
| **B40** | **콘솔이 조용히 틀린 것 2건 — 실행이 드러냈다(#137 E2E 콘솔, 기존 결함)** — ⓐ **관제 알람 스트립 React 중복 키**(`AlarmRaised-4150-2222…`): 같은 알람이 두 번 그려지거나 **하나가 조용히 빠질 수 있다**. 키가 `종류-시각-로봇` 조합이라 같은 틱에 같은 로봇이 두 번 나면 충돌 — 알람 축이 실데이터를 갖는 순간(B20) 실제로 물린다 ⓑ **`<h2>` 안에 `<h6>` 중첩** — DOM 중첩 위반이라 낭독기 헤딩 구조가 깨진다. **둘 다 E2E 68/68 을 통과시키면서 살아 있었다** — 콘솔 경고는 어떤 게이트도 안 본다(#130 *"출력되지 않는 경고는 없는 경고다"* 의 반대 판본: **출력되는데 아무도 안 보는 경고**) | 관제 화면 손질 라운드(#121 세부 3건 · B22 와 같은 자리) 또는 알람 축이 실데이터를 가질 때(B20) | #137 |
| **B41** | **플러그인 경계가 라이선스 효력을 정한다 (ADR-045 후속)** — AGPL 이중 라이선스에서 **실제 레버는 §13 과 "플러그인이 파생물이 되는가"** 다. Probe 가 Plugin·Port 아키텍처이므로 **아키텍처 결정이 곧 수익 모델**이다: Rust 정적 링크 플러그인은 명백한 파생물이고, 별도 프로세스로 gRPC/MQTT 만 주고받으면 훨씬 다투기 쉽다. SI 가 쓰는 현장별 어댑터가 어느 쪽에 서느냐가 상용 라이선스 수요를 만든다. **하드코딩으로 카피레프트를 강제하는 안은 기각**(AGPL 은 수정이 아니라 배포·네트워크 제공에 걸리고, 발동해도 소스는 *그들의 사용자*에게 간다). 딸림 = **Pretendard 거취**(#133 이 *"선언만 있고 로드된 적 없다"* 로 판정 — 안 실으면 의존성에서 빼는 게 맞고, 싣으면 OFL 전문 동봉 의무) · **직무발명 경계 문서화가 공개보다 먼저**(AI 의견, 판단은 Master) **⚡ 절반 해소(#139)** — 딸림 2건 중 **Pretendard 종결**(실측: #133 이 실제로 로드하게 고쳐 뒀다 → **싣고 있으므로** OFL 전문 동봉 + NOTICE 기재. ADR-045 의 "안 실으면 빼라"는 낡은 전제였다) · **카피레프트 검사가 장치가 됐다**(`dependency_licenses.rs` 트립와이어, 양성 대조 완료). 〔본체 실측〕 **out-of-process 경로가 아직 없다** — `libloading`·`dlopen`·`abi_stable`·`extern "C"` **0건**, 플러그인 13종 전부 path dependency **정적 링크** in-tree. **오늘은 전부 명백한 파생물이라 회색지대가 없다.** 남은 결정 = *제3자 어댑터에 out-of-process 를 열어 줄 것인가*(열면 상용 수요가 준다) — **근거가 아직 얇고 트리거(B2 첫 실어댑터)가 안 왔다.** 잔여 = 직무발명 경계 문서화(Master) | **도래 트리거 = B2 첫 실어댑터 착수 시** (ADR-045 실행 4/6 은 #139 에 완료) | #138 → #139 |
| **B42** | **icon-map §9 — 네 화면의 MUI 이름이 아직 구현이 고른 것이다** — §5 가 "대응 없음"으로 적었던 8종은 실제로 `PromotionGateDialog` · `InstructionStepEditor` · `OrderSimulation` · `AppShell`(관제 운영 현황)에 있다. #138 이 §9 를 신설해 실제 임포트를 전건 대조해 적었으나 **이름은 구현이 골랐다** — 그 구간만 표가 SSOT 가 아니다. 디자인이 확정하면 §9 머리의 「디자인 확정 대기」 경고를 지운다. 창구 = `design-context.md`(정본 = 캔버스, **고칠 땐 먼저 받아 얹어 쓴다**) | **디자인 회신 대기** | #138 |
| **B17** | **2차 뎁스 시안 백로그 트리**(34건·★14) — #117 실사로 C 줄에서 이동: §13 구현 전략(JIT — 신규 패턴만 착수 직전 제작)상 **미리 소진하면 안 되는 목록**이라 청산 대상이 아니다 | 해당 화면 착수 직전(JIT) | #086 → #117 |

**저심각·기록 (지시 시에만)**

| # | 항목 | 출처 |
|---|------|------|
| ~~C1~~ | ~~#105 리뷰 기록 묶음~~ **해소(#117)** — ⓐ governance 테스트 사용자 누적은 **A10(#115)이 이미 해소**(default 스위트 delta 0 판정이 governance 포함, 토큰 헬퍼도 `common::role_token` 네임스페이스 경유 — 확인만 하고 종결) ⓑ determinism in-process 한계는 `determinism.rs` 독 코멘트에 기록(프로세스 전역 상태 클래스는 in-process N-run 이 못 잡는다 — **CI/타 머신 전용 diff 는 flake 가 아니라 이 게이트의 블라인드스팟으로 읽을 것**) ⓒ VDA5050 instant action 고정 `action_id`(`IA-pause` 등)는 **실재 확인 후 발행마다 유일화**(+유일성 테스트; order 경로 `ACT-*` 는 "오더 갱신 시 동일 액션 = ID 유지" 규칙이라 불변) ⓓ 삭제 다이얼로그 닫힘 잔상 = `ConfirmDeleteDialog` 가 마지막 이름을 유지(단일 관통점이라 호출부 전체 일괄 해소) ⓔ RBAC E2E = **Operator·Manager 파라미터화 + 캔버스 Modify 프로브**(DEV 전용 훅 `__probeLayoutTest` 로 월드→화면 좌표 변환·기하 비교, **쓰기 모드 양성 대조 테스트 동반** — 프로브가 빗나가도 통과하는 공허를 막는다) | #105 → #117 |
| ~~C2~~ | ~~장기 이월 묶음~~ **해소(#117) + 큰 작업 2건 트리거 이동(Master 승인)** — ⓐ TASK-049 리뷰 노트 3건: **트립 로봇 in-flight 태스크 스윕**(begin_tick, 에너지 경로의 트립 포기와 패리티 — task_robot 핀·미션이 영구 정체하지 않는다, 단위 테스트 동반) · interrupt `send().await` → **`send_timeout` 1s**(포화 Actor 가 호출 루프를 물고 늘어지지 않는다) · 고배율 rate 1ms hot-loop → **틱 배치**(슬립 바닥 10ms, 가속은 "덜 자기"가 아니라 **한 번 깨서 여러 틱**) ⓑ fleet e2e 헬퍼 추출(`scripted_robot`·`PortHandles::{started,completed,first_dispatched,pause_count}`·`sim_cfg`/`register_sim` — determinism.rs 는 #115 의 의도적 독립 유지) ⓒ TASK-130 struct de-sim: **`SimAdapter`→`StubAdapter` · `SimRobot`→`StubRobot`** 전소비처 10파일(당시 기록 보존), 거취 재결정만 TASK-052+ 트리거 잔존. **TASK-134 고급 traffic → B15 · TASK-104 실드라이버 후속 → B2 병합** | my_state → #117 |
| ~~C3~~ | ~~#097 리뷰 백로그 잔존~~ **해소(#117) + 2건 트리거 이동** — 실사부터 다시 했다(#097 이후 2단 개편·공통화로 지형이 변해 있었다): ⓐ MasterFormDialog 래퍼는 **9/11 이미 흡수돼 있었고** 잔여 `SolutionsView` 1건 교체로 완결 ⓑ CrudTable **제네릭화**(`rows: readonly T[]` — 이중캐스트 **12곳 → 0**, 캐스트는 컴포넌트 내부 1곳으로) ⓒ EditStep 동명 인터페이스 분리(`SkeletonStep` ↔ `InstructionEditStep`) ⓓ chip 공용화(`components/chips.ts` 신설 — `normalizeChips` 이주 + `booleanStateChip`; i18n 키·`isJsonObjectString` 중복은 이미 해소돼 있었음) ⓔ 경로 타입 **부분 조치**: `CrudResource` 유니온(12 세그먼트) — #097 A1(오타 경로가 런타임 404 로만 드러남) 재발 클래스를 `useCrudResource` 에서 컴파일 차단. **임시 경로 20여 곳의 전면 paths 코드젠 전환은 미착수로 기록** ⓕ **서버 CRUD 스캐폴드 = no-action 종결**: 공용 기계(페이지네이션·ETag·TOCTOU 술어)는 이미 `page.rs`, 잔여 반복은 엔티티 고유 SQL·타입 선언뿐이고 순수 CRUD 형태는 ~4개(나머지는 가드·논리삭제·검증으로 분화) — 매크로화는 가치보다 비용(디버깅·opt-out 드리프트)이 크다 ⓖ **DTO 접미사(D2) → B16 이동**(서버 utoipa 스키마 개명 + 재코드젠 동반이라 클라 단독 불가) ⓗ 2차 시안 트리는 **소진 대상이 아니었다**(§13 JIT 원칙 — 착수 직전에만 제작) **→ B17 이동** | #097 → #117 |

**✅ 완료(#116)** — Storybook 은퇴(ADR-032) — `vitest 131`=118+13 적발 · 절단+113 패키지 제거 · "ignore 는 없음을 뜻하지 않는다". 원문 = [state_archive.md](state_archive.md) `#119 마무리 하베스트 이관분`.

**✅ 완료(#127) — ADR-039 플릿 정합 축 신설(+Amendment) + #126 이월 실환경 검증 + 결함 2건 발견·수정.**
- **Master 발의가 축 하나를 갈랐다.** `InitFleet` 이 **카디널리티가 다른 두 일**(라이프사이클 1회 + 데이터 복제 N회)을 한 RPC 에 얹고 있었고, 그래서 기준정보 반영 경로가 **stop→start 하나**였다. → **ADR-039**: Init/Shutdown 은 라이프사이클로 남고 **`SyncFleet`** 이 정합을 맡는다(scope 스냅샷 + 해시 no-op · **소속 ≠ 가용성** · 회수 · push 유지 · **역방향은 보고** · 시점은 그 scope 의 승인 규칙 · 적용 모드 `DRAIN`|`QUIESCE`).
- **현장 답변이 초안을 두 번 고쳤다.** ⓐ *"고장 로봇은 전원을 꺼 둔다 → 관제엔 연결 안 됨이지 제거가 아니다"* → **스냅샷은 소속을 말하고 가용성은 런타임이 정한다** ⓑ **Amendment** — *"2층→1층 작업이 2층 관제로 내려오는데 소유 로봇만 보면 일할 로봇이 없다"* → **제어 가능은 소속의 부분집합이 아니다**(층을 넘어온 타 소유 로봇은 스냅샷에 없으면서 일한다). 원안 표에 **없던 행**이었고, 없었으면 *"소속 = 일할 수 있는 집합"* 이 코드로 굳었을 것이다.
- **`Q2 는 옵션이야, 배타적인 게 아니야`(Master)** — 무정지(`DRAIN`)와 *세우되 짧게*(`QUIESCE`)는 서로를 배제하지 않는다. **둘 중 하나를 고르는 질문으로 냈던 내 프레임이 틀렸다.**
- **실환경 검증(3프로세스) — ⓐ·ⓒ 확인, ⓑ 는 결함으로 종결.** `InitFleet applied=2`(선언이 런너 하드코딩을 이긴다) · 연속 적재가 **`total_tasks=5`**(6이 아니다 = 두 적재 사이에 이동이 없다, ADR-037). **착수 즉시 계획이 한 번 바뀌었다** — 런너 `nav_caps()` 가 이미 `LOAD_HANDLING` 을 줘서 원안 ⓑ가 성립하지 않았고, **선언으로 능력을 좁히는** 형태로 바꾸자 *"선언이 어댑터 보고를 이긴다"* 까지 같은 실험에서 증명됐다.
- **F1 — 인테이크가 스텝을 안 봤다(해소).** 수용 판정이 `NAVIGATION` 고정이라 `load_handling` 없는 플릿이 적재 오더를 **받아 놓고 배차하지 않았다**(거부도 실패도 아님 — #125 가 닫은 침묵의 변종). 원인은 같은 사실의 **두 곳 하드코딩**이라, 값을 하나 더 박는 대신 **출처를 하나로**(`StepKind::action_capability()`). 판정은 **한 로봇이 전부**(미션은 로봇에 결속되므로 *누구는 몰고 누구는 든다* 는 답이 아니다). 모드 A 는 글자 그대로 불변. **양성 대조**(끄면 음성 2건 실패) + 실환경 양방향.
- **F2 — 커미셔닝 폭발 반경(절반 해소).** 현장 전량 푸시라 **배정되지도 않은 로봇 한 대**가 남의 솔루션 start 를 409 로 막았다. *"모양이 안 정해졌다"* 는 주석과 달리 **실데이터에는 규약이 있었다**(초안 = `count` / 운영 = `instances` serial). 이제 **그 솔루션이 배정한 개체만** 민다. **부분 수용은 기각**(ADR-038 의 강한 거부는 오타의 침묵을 막는 장치다). 남은 절반(재시도 경로)은 `SyncFleet`.
- **KB 승격 3건** — #33(같은 사실을 두 곳에 박으면 갈린다, 고칠 것은 출처) · #34(경계에서 전량을 보내면 남의 결함이 내 실패가 된다) · #35(소속과 가용성을 한 목록으로 표현하면 둘 다 거짓말한다).
- 신규 이월 **B28**(동적 로봇 편입 경로 하나 + 입구 셋 — 발견·수동 추가·위임 인계. **⚠ 열린 질문 = 위임된 로봇이 들고 있던 오더·미션 처리**, Master 미계획).
- 검증 = clippy **0**(workspace) · **workspace 1995 passed / 실패 0** · fleet **133**(이전 129) · 커밋 5건 푸시. 상세 = session_2026-08-02_002.md.

**✅ 완료(#124)** — TASK-066 슬라이스 ②-a(IA 4섹션 셸 · order-sim `GET /state` · 오더 시뮬 뷰 골격) + 경계 있는 창 교훈 2회 + 재조정 굶주림·E2E 공허 단언 적발. 원문 = [state_archive.md](state_archive.md) `#127 마무리 하베스트 이관분`.

**✅ 완료(#123)** — TASK-066 슬라이스 ①(오더가 흐른다, ADR-033) + 미션-로봇 결속 + 오더 시뮬레이션 시안 확정. 원문 = [state_archive.md](state_archive.md) `#127 마무리 하베스트 이관분`.

**✅ 완료(#122)** — 관제 헤더 KPI/알람 스트립(B19 + B11 KPI) + 알람 발행자 부재 B20 등재. 원문 = [state_archive.md](state_archive.md) `#127 마무리 하베스트 이관분`.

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

- **세션 #138 (2026-08-05, 아이콘 단일화 + ADR-045 + CI 정책 + 디자인 채널)**: 상세는
  §다음 시작점 + session_2026-08-05_004.md. **핵심 교훈**: ① **선언은 효과가 아니다 —
  하루에 세 번 나왔다.** 지워진 글리프(`BotAmrIcon`)를 가리키던 주석 · CI 정책을
  *"여유 있다"* 로 고쳐 쓴 직후 확인된 소진 · 디자인이 *"§7 을 교체했다"* 고 답했으나
  그대로였던 파일. **합의·기록·주석은 산출물을 확인해야 참이 된다.** ② **집계 숫자는
  단위를 물어라** — 사용 지표의 759 는 **실측 분**이고 청구는 배수 적용분(~2,031/2,000).
  화면 하나만 보면 소진되는 날 *"38% 남았다"* 고 결론 낸다. macOS 는 **벽시계 13% 인데
  청구의 절반**. ③ **구조가 그 뒤의 판단을 싸게 만든다** — `icons.ts` 배럴 하나 덕에
  글리프 12건 교체가 한 커밋이었고, 되돌리기도 한 줄이라 **이견을 접는 선택이 저렴해졌다**
  (설비·작업양식). ④ **표를 따르되 두 개만 예외는 드리프트를 다시 만든다** — 1회 표명 후
  접었다. ⑤ **내 첫 집계가 절반이었다** — 아이콘 67종/29파일로 세고 착수했는데 **서브패스
  임포트 9파일을 통째로 놓쳤다.** 세는 방법을 하나만 쓰면 그 방법이 안 보는 것도 놓친다.
  ⑥ **전제 교정이 결정을 가른다** — Master 의 *"상업 사용은 허락받고"* 를 그대로 구현하면
  BUSL 인데, **AGPL 은 허락이 아니라 공개 의무 면제를 판다.** 물어서 갈랐다.
  ⑦ **경계는 글이 아니라 도구가 지킨다** — `Do not allow bypassing` 을 끄면 CLA 봇도
  브랜치 보호도 장식이다(유일 관리자가 Master 다). **다음(#139) = Master 지시 대기.**

- **세션 #133 (2026-08-04, 5건 처리 + CI 정산)**: 상세는 §다음 시작점 ✅완료(#133) + session_2026-08-04_001.md. **핵심 교훈**: ① **선언은 효과가 아니다** — 죽은 `ml:'auto'`(Stack margin 이 덮음)와 로드된 적 없는 Pretendard(테마 선언만)는 같은 클래스다. 스타일·폰트·정렬은 선언을 읽지 말고 **computed/실측으로** 판정한다(#130 의 "출력되지 않는 경고는 없는 경고다"의 화면 판본). ② **증상 축 3택을 들고 가면 Master 가 프레임을 바꾼다** — B35 에서 ⓐⓑⓒ 전부 "얼마나 줄일까"였고, 답은 "왜 다 옮기는가"였다. 선택지를 만들기 전에 **문제의 층위가 맞는지** 먼저 묻는다. ③ **업계 수렴 구조는 검색이 빠르다** — 동영상·게임·이벤트소싱·MCAP 네 갈래가 한 시간 조사로 같은 모양을 냈고, Master 현장 경험(*"rosbag2 몇십 GB"*)이 매체 결정을 즉석에서 갈랐다. ④ **큰 항목은 계획으로 끝내는 것이 이 팀의 관용구가 됐다** — B35·A 슬라이스 둘 다 "설계·계획서까지"(ADR Proposed + TASK 문서)로 재조정됐다. 다음 세션 메뉴 = **TASK-157 / TASK-158**, 둘 다 계획서가 SSOT. ⑤ **CI 는 9/1 까지 없다** — 전 푸시 `[skip ci]`, 로컬 게이트 전량이 대체(이 세션이 그 형태로 완주했다). **다음(#134) = TASK-157 or TASK-158, Master 선택.**
- **세션 #130 (2026-08-02, TLS 관통 검증 + B31 ⓐ)**: 상세는 §다음 시작점 ✅완료(#130) + session_2026-08-02_005.md. **핵심 교훈**: ① **"굴려 보지 않았다"는 결함 목록이 비어 있다는 뜻이 아니다** — 관통은 전건 성립했는데도 검증 행위 자체가 넷을 냈고, 그중 둘(인증서 gitignore · 클라이언트 절차)은 **코드가 아니라 절차의 구멍**이라 어떤 테스트도 잡지 못한다. ② **절차를 쓰는 것과 그 절차의 산출물을 다루는 것은 다른 일이다** — #129 는 `ca.key` 가 위험하다고 문서에 적고도 그 파일이 떨어질 폴더를 막지 않았다. **문서가 만들어 내는 파일이 어디에 떨어지는지 센다.** ③ **출력되지 않는 경고는 없는 경고다** — 출하 사고를 막으려 심은 경고가 기본 로그 레벨 뒤에서 한 번도 안 보이고 있었다. #128(첫 관문이 막혀 뒤가 안 돎)·#129(게이트가 그 코드를 안 고름)에 이어 **같은 클래스 3연속**이고, 이번 축은 *만들어 놓고 출력 경로를 확인하지 않은 것*이다. ④ **안내 문자열도 계약이다** — 배너의 `ws://` 는 주석이 아니라 운영자가 복사하는 줄이었다. 같은 사실을 판정과 안내 두 곳에 두면 갈린다(KB #33). ⑤ **내 프로브가 공허할 수 있다** — `zoneLabels` 는 캔버스 텍스트를 DOM 으로 찾고 있어 **어떤 경우에도 0** 이었다. 하마터면 그 0으로 결함을 보고할 뻔했다. **판정 전에 "이 프로브가 참이 되는 경우가 실제로 있는가"를 묻는다.** ⑥ **대조는 한 번으로 끝나지 않는다** — 첫 TLS 런의 빈 맵을 평문과 비교해 "차이"로 읽었으나, 같은 TLS 형상에서 재현하자 사라졌다(vite 콜드스타트). **차이를 봤으면 조건을 하나만 바꿔 다시 본다.** ⑦ **`| head` 는 여전히 종료코드를 먹는다** — #129 가 적어 둔 함정에 이 세션에서 실제로 한 번 걸렸다(fmt 결과를 파이프의 exit 로 읽을 뻔). **다음(#131) = ②-b2 잔여**(Master 지시 순서 2번, 범위 선택 선행).
- **세션 #129 (2026-08-02, B29 슬라이스 1+2 — 취약점 절차·SBOM + 전송 보안)**: 상세는 §다음 시작점 ✅완료(#129) ×2 + session_2026-08-02_004.md. **슬라이스 2 교훈**: ⓐ **"판정을 어디서 하는가"가 곧 실패 지점이다** — 네 표면이 각자 *"인증서가 있으면 TLS"* 를 구현하면 다르게 판단한 한 곳이 평문으로 뜬다. 그래서 `probe-tls` 하나가 정한다(B23 의 반복을 막는 쪽). ⓑ **끄는 스위치는 반드시 켜진다** — 런타임 `TLS_DISABLED` 를 기각한 이유가 이 한 줄이고, #113 `test-support` 가 같은 장치다. **위험은 문서 경고가 아니라 구조로 불가능하게.** ⓒ **보안 기능은 그 자체보다 딸린 것이 조용히 깨진다** — `PeerAddr` 를 세우지 않았으면 TLS 를 켠 순간 **감사 로그의 클라이언트 IP 가 사라졌다.** 규제가 요구하는 것이 정확히 그 기록이다. 새 계층을 끼울 때는 *그 계층을 통과하던 부수 정보*를 먼저 센다. ⓓ **닿지 못하는 게이트는 못 본 코드에 그린을 보고한다** — `serve` feature 가 CI 에서 한 번도 안 돌고 있었다. #128 이 *첫 관문이 막혀 뒤가 안 돈 것*이라면 이번은 *게이트가 그 코드를 아예 안 고른 것*이다. **게이트를 믿기 전에 그 게이트가 무엇을 컴파일하는지 센다.** ⓔ **양성 대조 없이 통과한 mTLS 는 mTLS 가 아니다** — 인증서 없는 클라이언트가 실제로 거절되는지 확인하지 않으면 *인가가 있다고 믿으면서 없는 상태*로 운영한다. ⓕ **fmt 가 clippy 를 드러내는 것은 재발한다** — #128 과 **글자 그대로 같은 린트**가 또 켜졌다. 포맷 뒤에는 반드시 clippy 를 다시 돌린다. **슬라이스 1 교훈**: ① **"권고 0건"과 "안 보고 있었다"는 다르다** — 도구를 처음 켜자 10건이 나왔다. 없어서 안 보인 게 아니라 **보는 눈이 없었다**. 새 감시 축을 세울 때 첫 실행 결과는 성적표가 아니라 **기준선**이다. ② **자동 게이트는 "고쳐라"가 답이 아닌 경우에 즉시 거짓말을 한다** — 수정본이 없는 것(`rsa`)과 수정본이 하향뿐인 것(`react-router`)이 첫 실행에 이미 있었다. 그래서 게이트를 만들기 전에 **분류 단계**를 먼저 설계한다. ③ **면제는 스위치가 아니라 판정이고, 판정에는 무효화 조건이 붙는다** — *"우리는 MySQL 을 안 쓴다"* 는 영원한 사실이 아니다. 조건 없이 적은 면제는 조건이 바뀌는 날 **아무도 모르게 거짓이 된다**. ④ **막을 수 없는 이유로 막는 게이트는 게이트가 아니다** — #128 의 빨간 CI 와 같은 클래스다. 새 권고 공개는 그 PR 이 만든 일이 아니므로, **알리는 것과 막는 것을 분리**했다. ⑤ **도구를 넣으면 도구도 부품이다** — 부품표 생성기가 스스로 권고를 들고 왔다(shell injection). 절차를 자기 자신에게 먼저 적용한 것이 우연히 가장 좋은 첫 시험이었다. ⑥ **내가 준 선택지의 전제가 틀릴 수 있다** — *"GitHub 비공개 신고 = 지금 실제로 동작하는 유일한 경로"* 라고 적어 승인을 받았는데, **비공개 저장소에는 그 기능이 없었다**(404). 승인 전에 **켜지는지 먼저 확인**했어야 한다. 권한 문제와 기능 부재를 가르는 데는 1분이 들었고, 그 1분을 앞에 쓰지 않아 잘못된 선택지를 드렸다. ⑦ **`| tail` 을 붙이면 종료코드가 파이프의 것이 된다** — `cargo test ... | tail -40` 의 exit 0 은 테스트 통과를 뜻하지 않는다. 검증 결과를 보고하려면 **집계가 남는 형태로** 돌린다. **다음(#129) = Master 지시 대기**.
- **세션 #128 (2026-08-02, B12 robots scope 구현)**: 상세는 §다음 시작점 ✅완료(#128) + session_2026-08-02_003.md. **핵심 교훈**: ① **델타를 전체 교체로 바꾸면 "안 보낸 것"의 뜻이 뒤집힌다** — *안 바뀜* 에서 *없어짐* 으로. 그러면 그 문장에 **주어**가 필요해진다. 말하는 사람이 여럿일 수 있는 계약에서 "이게 전부다"는 반드시 *누구의* 전부여야 한다(KB #53). ② **반례가 이미 환경에 서 있었다** — `robot_assignments: []` 인 `Running(Live)` 는 #127 이 이미 봤고 기록까지 해 뒀다. 새 규칙을 붙일 때는 **지금 데이터에 그 규칙을 먹여 본다**(가설이 아니라 조회). ③ **ADR 이 답을 이미 적어 둔 자리를 먼저 본다** — 주인 키의 근거는 새 설계가 아니라 ③의 *"현장은 여러 솔루션이 나눠 갖는다"* 였다. ④ **미구현은 조용하면 안 되고 소리내면 괜찮다** — `APPLY_QUIESCE` 를 DRAIN 으로 조용히 처리했다면 *멈추지 않은 플릿을 두고 멈췄다고* 답했을 것이다. ⑤ **넓은 트리거가 정교한 영향 분석보다 안전할 때가 있다** — 해시 no-op 이 비용을 없애 주므로, 어느 플릿이 영향받는지 계산해서 **틀리는** 대신 전부 밀고 no-op 이 거르게 했다. ⑥ **되돌리기 기준은 저자성이 아니라 내용이다**(Master 정정) — `cargo fmt` 결과를 *"이번에 내가 안 건드린 파일"* 이라며 되돌렸는데, **그 포맷이 정본이었다.** 리포의 코드는 전부 우리 것이므로 판단은 *향상인가 / 깨졌는가* 로 하고, 무관 churn 걱정은 **커밋 분할**로 푼다. ⑦ **CI 가 2026-07-18(#095) 이후 계속 빨간불이었다** — 첫 관문 `cargo fmt --check` 가 막혀 **clippy·build·test 가 CI 에서 한 번도 안 돌았다.** 매 세션 로컬 게이트만 보고 그린으로 판정해 온 탓에 못 봤다. **푸시 후 `gh run list` 로 결론까지 확인한다.** #128 에서 전량 포맷 + 그때 드러난 clippy 1건 수정으로 해소. **다음(#129) = Master 지시 대기**.
- **세션 #127 (2026-08-02, ADR-039 + F1·F2)**: 상세는 위 ✅완료(#127). **핵심 교훈**: ① **한 RPC 가 카디널리티가 다른 두 일을 하고 있으면 적은 쪽이 못 하게 된다** — `InitFleet` 이 라이프사이클(1회)에 데이터 복제(N회)를 얹은 탓에 반영 경로가 재시작뿐이었다. 이름을 의심하기 전에 **그 안에 든 일의 개수와 주기**를 센다. ② **같은 사실을 두 곳에 박으면 언젠가 갈리고, 고칠 것은 값이 아니라 출처다**(KB #33) — 인테이크에 `LOAD_HANDLING` 을 하나 더 박으려던 첫 충동이 정확히 드리프트를 늘리는 길이었다. ③ **경계에서 "전량"을 보내면 남의 결함이 내 실패가 된다**(KB #34) — 그리고 *"모양이 안 정해졌다"* 는 주석은 **실데이터를 한 번 조회**해 확인한다. 소비자가 이미 규약을 만들어 놨을 수 있다(클라가 lifecycle 로 가르고 있었다). ④ **실환경은 계획을 바꾼다** — ⓑ는 런너가 이미 능력을 줘서 성립하지 않았고, **선언으로 좁히는** 형태로 바꾸자 더 강한 명제가 증명됐다. 검증 시나리오가 안 서면 **더 약한 것으로 물러서지 말고 방향을 뒤집어 본다**. ⑤ **양성 대조 없이 통과한 테스트는 통과한 것이 아니다** — 수정을 끄고 음성 2건이 실제로 실패함을 확인했다(#123·#124 에 이어 3회째 관용구). ⑥ **현장 지식은 표의 빠진 행으로 온다** — 내가 쓴 위임 표는 *나가는* 쪽만 담고 있었고, Master 의 2층→1층 시나리오가 **들어오는 행**을 더했다. 표를 쓸 때 *"이 축의 반대 방향도 적었는가"* 를 묻는다. ⑦ **배타 선택으로 낸 질문이 사실은 옵션일 수 있다** — `DRAIN`/`QUIESCE` 를 양자택일로 물었고 Master 가 *"옵션이야"* 로 정정했다. 현장 요구 둘이 **서로를 배제하는지** 먼저 확인한다. **다음(#128) = Master 지시 대기**.
- **세션 #114 (2026-07-26, A6·A11·A4-a 해소)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#127 마무리 하베스트 이관분`.
- **세션 #113 (2026-07-26, A3·A8·A4-b 해소 + ADR-031)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#127 마무리 하베스트 이관분`.
- **세션 #112-B / #112-A (2026-07-26, A7 조직 라벨 + A2 WS 인증)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#127 마무리 하베스트 이관분`.
- **세션 #111 (2026-07-26, A1 종결 — 기준정보 9/9 2단)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#127 마무리 하베스트 이관분`.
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
| **HC-2026-08-02-001** | **제품 보안 신고 연락처 지정** — #129 에서 승인받은 창구(GitHub 비공개 신고)가 **비공개 저장소에는 없는 기능**이었다(API 404 · 토큰 admin 보유이므로 권한 문제 아님). 지금 `SECURITY.md` 는 *비공개 리포 `[SECURITY]` 이슈*를 창구로 적고, 출시 시 비공개 신고 + 연락처로 바뀐다고 명시해 두었다. **정할 것 = 제품 보안 연락처를 어디로 둘 것인가**(개인 / 별도 보안 메일 / 리포 공개 전환 시 GitHub 창구) — 개인 사전 보유 IP 와 소속의 경계가 걸리는 판단이라 AI 가 정하지 않는다. CRA·PSTI·62443-4-1 이 공통으로 *접근 가능한 창구*를 요구하므로 **출시 전에는 반드시 실물이 있어야 한다**. **Master 결정(#130) = 지금은 기록만, 실물 출시 시 재논의** — *"우리 소프트웨어는 아직 개발중인 것으로 실물이 나오기까지 기록만 해두고 실물 나오면 그때 다시 논의"*. 현재 창구(비공개 리포 `[SECURITY]` 이슈)는 개발 단계에서 성립하고, **되살아나는 트리거는 출시**다(그때 이 항목이 Open 으로 돌아온다) | High | `SECURITY.md` · `04_implementation/vulnerability_management.md` · 세션 로그 #129 · #130 | **Deferred (2026-08-02 #130, Master) — 트리거 = 실물 출시** |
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

> ADR 전체 목록·상태·번복(hard-reset/supersede) 이력은 **[adr_registry.md](../03_design_artifacts/adr_registry.md)** 단일 소스에서 관리한다. 현재 등록: **ADR-001~039** (ADR-013 = Superseded by ADR-016). **최신: ADR-039(#127, Amendment 2 = #128 구현) 플릿 정합 — `SyncFleet` 신설, 스냅샷은 소속이지 가용성이 아니다. Amendment 2: 전체 스냅샷에는 **주인**이 붙는다(`fleet_id` 필수 · 주인별 로스터/해시 · 유효 집합은 합집합) · 회수는 **선언 회수**이지 등록 해제가 아니다 · 이번 슬라이스는 robots scope 만(QUIESCE 는 명시 거절, 구현은 `world` 와 함께).** **최근: ADR-031(#113) 측위 프로파일 도메인 — 프레임 정합의 소유 단위를 **로봇 → 측위 구성 집단**으로 이관하며 **ADR-027 §5 저장 키를 정정**(`(robot, frame, map)` → `(측위 프로파일, CAD 배경)`; robot 키는 8점 방문을 로봇 수에 비례시켜 현장 절차를 실행 불가능하게 만든다). 프로파일 = 센서 + 알고리즘 + 버전(센서는 프레임이 아니라 **품질**을 정한다 · 버전은 정체성이 아니라 **staleness 트리거**) · 로봇 **개체**가 참조(모델 아님) · **측위 맵 배포는 우리 책임이고 그것이 곧 재정합 트리거**(배포하면 그 집단 정합 전부 stale — ADR-027 §6 이 처음으로 판정 가능해진다) · 층위(ADR-030 원칙) = 프로파일 카탈로그 / 맵 아티팩트·정합 현장 · 배포는 SW패키지·OTA 축 재사용 검토 · **CAD 맵 ≠ 측위 맵**. 범위 밖: 정합 알고리즘(ADR-027 유지) · 동적 드리프트 · 3D · 자기보고 · 품질 모델.** 직전: **ADR-030(#112) 조직 도메인 확정 — 순수 라벨(격리·권한·과금 경계 아님, 어떤 쿼리도 조직으로 행을 숨기지 않음) · 스레딩 8종(현장·고객)/제외 3종(벤더 카탈로그, 로봇·페이로드는 개체에만) · 전부 nullable + RESTRICT · 사용자만 폼 필수 · 상태 Active/Inactive(새 참조 거부, 기존 유지) · 삭제는 사전 참조 검사 후 사유+대안 · 참조 수는 상세 전용 · 계층은 후속. 범위 밖: 인가·멀티테넌시.** 직전: **ADR-029(#112) Fleet `/ws` 인증 — 서브프로토콜 Bearer(쿼리스트링·단명 티켓 기각) · 공유 HS256 검증(Fleet 은 발급자가 아님, 비대칭 전환은 별도 신뢰 도메인 배포 시) · `token_type=access` 만 통과 · 실패는 종류 불문 업그레이드 전 401 · `JWT_SECRET` 없으면 기동 거부 · `exp` 도달 시 close 4401 + 클라 단일 비행 재발급 재연결. 범위 밖: 인가(역할별 스코프) · 로그아웃 즉시 폐기.** 직전: **ADR-028(#107) 배경 임포트 파이프라인 — 파싱·타일 렌더·해시 산출 전부 서버(클라 WASM 기각) · `MapVersion` 실체화(발행 후 불변) · 자산 = 파일시스템 + DB 메타 · 타일 = 256px z0~z9 희소 사전 렌더 · CRS 는 배경 버전에 고정, extent 는 산출값. OQ-UI-001 Closed, tech_stack·ui_spec "WASM" 표기 정정. 구현 = TASK-059B 스트림 B.** 직전: **ADR-027(#106) 로봇→CAD 프레임 정적 정합 — N-점 대응 SE(2) 강체변환(스케일 1 고정)·점별 평균·폐형 최소제곱·순수 변환 적용(fusion 전 단계, A1과 직교). 구현=TASK-156(MS-012). 동적 드리프트·3D는 후속.** 직전: **ADR-026(#104) sans-IO 도메인 전이 규율 — 신규 전이 코드=순수 `step(state,input)→(state',events)` 기본값, 소급 없음, TASK-139 게이트가 최후 방어선.** 직전: **ADR-025(#101) Fleet 실시간 채널 utoipa 편입 · ADR-024(#099) 배경/`Map`/레이아웃 3층 명명 — `layouts` 식별자 폐기, #097 백로그 D1 해소, 서버·클라 리네임 동반(별칭 없음).** 직전: **ADR-023(#098) 맵 렌더링 엔진 = OpenLayers 단일(MapLibre 대체) — 개념설계 OL 선정을 ADR 없이 뒤집은 2026-03-31 반전 정정, TASK-138 스파이크 실측 근거, 결정범위=실내 비지리 CAD.** 이 표는 stale 중복이라 제거(#074) — 상세는 registry → `adrs/ADR-*.md`. **최근: ADR-021·ADR-022 + ADR-002 Amendment(#083, 작업 명령 도메인) — ADR-021(Order/Mission/Task 3-tier + L0~L4 + VDA5050 3.0 경계 + StepKind 고정/지시 + 신규 JobTemplate·MissionGroup) · ADR-022(크로스맵 미션, "CAD당 단일 라이브"→"관제 연결" 정정) · ADR-002 Amendment(능력 원천=factsheet + Capacity 정량 층). 캐노니컬 domain_model/ui_spec/ia_map 편입은 TASK-141. 직전 ADR-020(#080) Layout/Solution/Bundle.**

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
