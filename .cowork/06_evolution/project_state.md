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
| 활성 Milestone | **MS-007 Solution Client — In Progress (#076)** — React 웹 클라이언트. **Slice 0(Fleet WS 실시간 로봇 뷰 + 초기 위치 지정) + Foundation Sprint(P1~P4) 완료.** MS-005 Fleet Server MVP Done(9/9, #073)이 dep 충족. |
| 활성 Task | **#114 이월 A6 · A11 · A4-a 해소 (Master 승인: "권장대로").** 〔A6 미니맵〕 접기/펼치기 토글 + 접힌 상태 기억(`probe.minimapCollapsed`). OL `OverviewMap` 은 토글을 내장하고도 **접힘을 이벤트로 알리지 않아** 버튼 클릭을 직접 듣는다(OL 리스너가 생성자에서 먼저 등록되므로 우리 차례엔 이미 새 상태다). `uiSlice` 대신 feature-local 모듈 — `LayoutCanvas` 는 스토어를 모르는 leaf 이고 Storybook 에 Provider 가 없다. 화살표는 `aria-hidden` 장식, 이름은 글로 준다(`미니맵 접기`/`미니맵 펼치기` + `aria-expanded`). 〔A11 바이너리〕 **`<서버>-<동사>`** 통일 — `solution-serve`/`solution-serve-test`/`solution-migrate`/`solution-openapi` · `robot-serve` 신설 · fleet 무변경. 실사용 9곳 + 산문 전량 갱신(**당시 기록은 불변**), `target/debug/` 구 이름 산출물 제거, 규칙을 `coding_convention.md` §Rust 에 등재. 〔A4-a `localized`〕 **A4 전건 종결.** 좌표를 `Option` 으로 만들지 않고 **VDA5050 자신의 모양**(플래그가 좌표 옆에 동행)을 그대로 나른다 — 클라 프레임 가드가 `x/y/theta` 를 필수 숫자로 요구하는 것도 그대로 산다. 5홉 관통 = `mapper.rs`(**`agv_position` 부재도 `false` 로 접는다**) → ports `RobotStateUpdated.localized`(serde default **`true`** — 필드 이전에 쓰인 페이로드는 전부 "의미 있는 pose" 였다) → `RobotSnapshot::initial` = **false**(한 번도 보고하지 않은 로봇은 원점에 서 있는 것이 아니다) → `RobotLive` → openapi 재생성 → 클라 `livePose = localized ? pose : null`. **클라 판별자도 함께 고쳤다**: 유령 스윕·시드 해제가 `livePose` 로 "서버가 아는 로봇"을 판정하고 있었는데 **측위 전 로봇도 `livePose` 가 null** 이라 시드 전용 항목과 구분되지 않는다 → `lastFrameMs` 로 이관(개명 포함). **회귀 1건 동반 차단**: 팝업이 마커에 앵커돼 측위 전 로봇이 **초기 위치 지정에 닿지 못하게 됐다**(시드가 가장 필요한 로봇이 정확히 그 로봇) → 앵커를 현장 extent 중앙으로 옮기고 팝업이 **"위치 미상"**을 직접 말한다. 부수 정정 = `interface_contract` §6.3.1 예시가 구현에 없는 `map_id`·`driving`·`battery_soc` 를 적고 있었다 → 실 `RobotLive` 로 교체 + SSOT 표기. 검증 = fmt · clippy `-D` · **워크스페이스 전 스위트 그린** · tsc `--force` · eslint 0 error · **vitest 131**(+4) · **E2E 47**(45→47) · **실서버 브라우저 실측**. 〔직전 세션 상세〕 #113(A3·A8·A4-b + ADR-031) · #112(A2·A7 + ADR-029/030) · #111(A1 종결) = 아래 **§✅완료** 각 절. |
| 상태 | **Green** — #114 가 **이월 A6 · A11 · A4-a 를 해소**했다. 셋 다 Master 가 이미 방침을 준 것이라 새 결정은 없었고, 값은 **실행이 만들었다**: A6 은 브라우저에서 170×128 → 26×26 접힘과 새로고침 유지를 재서 확인했고, A4-a 는 시뮬을 **일시적으로 `localized:false` 로 뒤집어 실서버로 굴린 뒤 되돌려**(sim 은 접지 진실을 알아 항상 `true` 를 보낸다) 시드 있는 로봇은 시드 위치에 반투명, 없는 로봇은 마커 없이 "위치 미상" 임을 눈으로 봤다. **AI 가 스스로 잡은 것 2건**: ① A4-a 가 **팝업 접근 회귀**를 낳는다는 것(측위 전 로봇에게만 초기 위치 지정이 닿지 않는다) — 구현 도중 발견해 같은 커밋에서 막았다 ② 클라의 "서버가 아는 로봇" 판별자가 `livePose` 였다는 것 — A4-a 이후로는 틀린 판별이라 `lastFrameMs` 로 옮겼다. **환경 함정 1건 실측**: 죽지 않은 이전 세션 vite 두 개가 5173 을 물고 있어 새 dev 서버가 말없이 5175 로 올라갔다 — 그대로 뒀으면 **E2E 가 옛 코드를 테스트**했다(§다음 시작점에 등재). **잔여 이월은 셋뿐**: 측위 프로파일 구현(ADR-031, 유일하게 큰 작업) · A10 Rust 통합 스위트 뒷정리 · A9 E2E 화면 결정론. 〔직전〕 #113 = A3·A8·A4-b 해소 + ADR-031(커밋 9건 푸시) · #112 = A2·A7 해소(ADR-029/030) · #111 = A1 종결. 상세는 아래 **§✅완료** 각 절, 그 이전은 [state_archive.md](state_archive.md). |
| 대화 언어 | 한국어 |
| 작업 문서 언어 | 한국어 |
| 공식 산출물 문서 언어 | 한국어 |
| 마지막 갱신일 | 2026-07-26 |
| 마지막 갱신자 | AI |
| 참조 세션 로그 | session_2026-07-26_005.md (#114) |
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

**Build Phase — MS-007 Solution Client (Green).** #114 = **이월 A6 · A11 · A4-a 해소 — "지시만 하면 착수" 목록이 셋으로 줄었다.** Master 승인("권장대로")으로 작은 것 둘을 먼저 치우고 A4 를 종결했다. 〔A6〕 겹침을 **위치로 피하지 않았다** — 어느 자리로 옮겨도 다른 대상과 겹치므로, 지도 도구의 표준 관용구대로 **사용자가 치울 수 있게** 하고 그 선택을 기억한다. OL 이 토글을 내장하고도 **접힘을 이벤트로 알리지 않는다**는 것이 유일한 배선 지점이었다. 〔A11〕 `serve`·`migrate`·`openapi` 는 **주인이 안 적힌 일반명사**였고, 모든 크레이트의 bin 이 같은 `target/debug/` 에 떨어진다 — #113 이 실제로 당한 덮어쓰기와 같은 클래스다. `<서버>-<동사>` 로 통일하고 **규칙을 컨벤션에 등재**해 드리프트를 막았으며, 구 이름 산출물도 지웠다(남겨 두면 그게 곧 혼동이다). 〔A4-a〕 **A4 전건 종결.** 좌표를 `Option` 으로 만들지 않고 **VDA5050 이 스스로 쓰는 모양**(`localized` 플래그가 좌표 옆에 붙어 다닌다)을 그대로 날라, 어댑터→ports→snapshot→wire→클라 5홉을 관통했다. 핵심은 **원점이 맵 위의 실재하는 자리**라는 것이다 — 측위 전 로봇은 원점을 보고하므로, 플래그가 없으면 "모른다"와 "(0,0) 에 있다"가 구분되지 않고 운영자가 찍은 시드가 영구히 진다. **구현이 회귀를 하나 낳았고 같이 막았다**: 팝업이 마커에 앵커돼 있어 측위 전 로봇은 **초기 위치 지정에 닿지 못하게 됐다**(시드가 가장 필요한 로봇이 정확히 그 로봇). 앵커를 현장 중앙으로 옮기고 팝업이 **"위치 미상"**을 직접 말하게 했다. 검증 = fmt · clippy `-D` · **워크스페이스 전 스위트 그린** · tsc `--force` · eslint 0 error · **vitest 131**(+4) · **E2E 47**(45 → 47) · **실서버 브라우저 실측**(A6 접힘 170×128 → 26×26 · 새로고침 유지 / A4-a 는 sim 을 일시적으로 `localized:false` 로 뒤집어 실서버로 굴린 뒤 되돌림 — 시드 있는 로봇은 시드 위치에 반투명, 없는 로봇은 마커 없이 "위치 미상"). **다음(#115) = 측위 프로파일 / A10 / A9 — Master 지시 대기.**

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

- **현재:** MS-007 Solution Client — **#114 에서 A6 · A11 · A4-a 해소.** 미니맵을 치울 수 있게 되고, 바이너리가 주인을 밝히며, **측위 전 로봇이 더 이상 원점에 서지 않는다**(A4 전건 종결 — 지정한 시드가 드디어 화면에서 이긴다). "지시만 하면 착수" 이월이 **셋**으로 줄었다(측위 프로파일 · A10 · A9). 〔직전〕 **#113 에서 A3 · A8 · A4-b 해소 + ADR-031 신설**. E2E 가 자기가 만든 것을 치우고(개발 DB 실데이터만 잔존), 계약 부재 필드가 `*` 로 드러나며, 초기 위치 지정이 지도 제스처로 옮겨져 영속된다. 측위 프로파일은 **결정만 완료, 구현 미착수**. 〔직전〕 **A2·A7 해소(#112)**: 관제 실시간 채널이 인증 뒤로 들어갔고(ADR-029), 조직이 라벨로 확정돼 현장 데이터 8종에 스레딩됐다(ADR-030). 〔직전〕 A1 시안↔실화면 동기화 종결(#111, 기준정보 9/9 2단 + 솔루션·편집기 세부 대조) — 잔여는 전부 계약 부재분(A7 org 도메인 · A8 계약 갭 묶음 · B5 · B13). 〔직전〕 A1 착수(#110, 공통 프레임·관제·Pattern B 2뷰) · TASK-060 관제 상세 tracer Done(#109) · 스트림 B 심화 D1~D4 + 프레임워크 v1.3.0(#108) · TASK-059B 배경 파이프라인 tracer(#107). 기준정보 **9/9 완결**(#096) · 솔루션 라이프사이클 Done(#092) · 편집기 골격+오버레이 5종 Done(#099·#100) · Fleet 채널 계약화+거버넌스 스위프 Done(#101·#102) · 결정론 CI+ports 경화+클라 공통화 Done(#104) · RBAC E2E+리뷰 반영 Done(#105) · 이월 A1~A4 청산 Done(#106). **다음(#111) = 3택**(기준정보 7뷰 확산 / 솔루션·편집기 세부 대조 / A2 `/ws` 인증). 잔여 이월 전체 = **§이월 백로그 표(상시 휴대)** 단일 SSOT.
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

**⭐ 다음 시작점(#115) — Master 지시 대기.**

**"지시만 하면 착수" 목록이 비었다.** A2·A7 은 #112, A3·A8·A4-b 는 #113, A4-a·A6·A11 은 #114, **A10·A9 는 #115** 에서 해소됐고, 측위 프로파일은 #115 논의로 트리거 대기(**B14**)로 옮겼다.

남은 것은 전부 **트리거 대기(B1~B14)** 와 **저심각(C1~C3)** 뿐이다 — 즉 다음 세션은 이월 청산이 아니라 **새 작업을 고르는 자리**다. 후보는 §이월 백로그 표의 트리거 도래분(B5 모델 상세화 · B11 관제 심화 묶음이 가장 가깝다)이거나 MS-007 잔여 범위.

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

**푸시 상태 — #112 전량 푸시 완료**(#113 세션 시작 시 실측 정정: 작업 트리 clean, `origin/develop` HEAD = `96e21ed`). 이전 표기("A7 분 미푸시")는 마감 직후 기준이라 stale 이었다.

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
| B2 | **실드라이버 전 묶음** — TASK-140 clippy unwrap 게이트(RSK-014 ③) · ports 생성자 동반 non_exhaustive ~15곳 · 센서 출력 struct 생성자 선제 제공 · IoSignalValue 등 enum 비대칭 | 첫 실드라이버/실어댑터 착수 전 — **A2 인벤토리 트립와이어(#106)가 새 plugin 크레이트 추가 시 자동 발화해 이 묶음으로 안내**(`core/probe-tests/src/plugin_inventory.rs`) | #104·#105 감사 |
| ~~B3~~ | ~~robot_id↔serial 런타임 매핑~~ **해소(#109)** — `FleetUpdate.robots[].serial_number` + 클라 `matchRobot`(id·serial 양쪽). 후속은 B12 | ~~관제 상세 세션 내~~ | #101 → #109 |
| B4 | ZoneTaxonomy 구 저장 태그(alias/변환/드롭 결정) | `load_world_model` 배선 시 | #102 |
| **B5** | TASK-146 모델 상세화(시각 DAG 등) + PackRef Approved 서버 검증 | 모델 상세화 착수 시 — **#111 이 트리거 근처까지 왔다**: 작업 템플릿 상세에 **순차 스텝 체인**(`mission_skeleton` 파생)을 붙였고, 시안이 그린 **분기·동기 DAG + 파라미터 슬롯 + 미션 프리뷰 + 버전 계열**은 모델이 순차 배열인 동안 그릴 것이 없어 미착수. 모델을 넓히는 순간 이 묶음이 걸린다 | #096 → #111 |
| **B13** | **장비 설치 유닛 · SW 배포 인스턴스 2-tier** | ui_spec §3.1.1 이 각각 *서버 확장 시점* / *MS-008 Agent 연계* 로 명시 이월. #111 이 두 상세 패널에 **왜 없는지를 표시**해 두었으므로, 계약이 생기면 그 자리를 목록으로 바꾸면 된다 | #089 → #111 |
| B6 | TASK-139 async 결정론 하네스 | MS-006 본격 착수 시 | #104 |
| B7 | **TASK-156 로봇↔CAD 프레임 정합**(ADR-027) + 후속(무효 정합 pose 품질 강등 A1 연결 · 동적 드리프트 보정 · 3D) | MS-012 착수 시 | #106 |
| B8 | **PDF 배경 임포트** — 도면을 PDF 로 받은 현장용(리포트 PDF export 와 무관). PNG 경로는 #108 완료 | Rust 네이티브 렌더러 부재 → **네이티브 라이브러리(pdfium 계열) 동봉 = 배포 형상 결정**이 선행 | #107 → #108 |
| B9 | **벽 통과 링크 검출**(Layout Integrity 잔여) — ADR-020 §6 이 함께 적은 항목. 배경 기하 × 오버레이 교차 판정이라 그래프 도달성과 별개 작업 | 배경 구조 기하를 서버가 소비하게 될 때(현재 타일은 렌더 산출물뿐) | #100 → #108 |
| B10 | **배경 자산 오브젝트 스토리지 이관**(S3/MinIO) — janitor·삭제 회수는 #108 완료. **#115 관측 추가**: `storage_path` 가 DB 에 **루트를 포함한 전체 경로**로 저장된다(`./storages/map\maps\…`). `config.rs` 주석은 "루트를 바꿔도 로컬 변경"이라 적었지만 **실제로는 DB 전량 UPDATE 가 따라온다** — #115 의 `storages/` 재편에서 7행을 재작성했다. 이관 시 청구되는 비용이므로, 그때 **루트 상대 경로 저장으로 전환**할지 함께 판단 | 배포 형상 확정 시(ADR-028 B-3 기각·후속 여지) | #107 → #108 → #115 |
| **B11** | **관제 심화 묶음** — Live Rewind(Redis XRANGE 경로) · 오더/미션 추가 다이얼로그(버튼은 비활성으로 자리 유지) · 장비 오버레이·선택 로봇 경로/궤적·Zone 점유 색상 · 복수 라이브 동시 표시+검색('전체' 뷰 = **IA-Q6 여전히 열림**) · 실시간 KPI 스트립 · WebRTC(TASK-106) | 관제 심화 세션 착수 시 | #109 |
| **B12** | ~~robot_id↔serial 매핑(구 B3)~~ **해소(#109)** — 다만 실 플릿의 serial 공급원은 `InitFleet`(미구현) | Solution↔Fleet 라이프사이클(MS-003/008) 착수 시 | #109 |
| **B14** | **측위 프로파일 구현 (ADR-031)** — #115 논의로 "지시만 하면 착수"에서 이동. **결정은 끝났고(ADR-031 Accepted, ADR-027 §5 정정 동반) 남은 것은 착수 시점뿐이다.** 〔전체 분해 8덩어리〕 ① 프로파일 엔티티 + 기준정보 10번째 화면 ② 로봇 **개체**의 프로파일 참조(nullable) ③ SE(2) 추정 도메인(TASK-156 ①, 순수 sans-IO) ④ 정합 아티팩트 저장 `(프로파일, CAD 배경)` ⑤ 제어점 8점 수집 UX ⑥ 측위 맵 아티팩트 저장·배포(**MS-008 Agent/OTA 가 통째로 Planned**) ⑦ 배포→재정합 stale 자동 결선 ⑧ 파이프라인 적용(LocalizationPort 출력 후 변환). 〔#115 실사로 확인된 것〕 **core 도메인은 이미 있다** — `RouteNode`·`RouteLink`·`Anchor`·`Zone`·`Equipment`·`RouteGraph` 전부 `core/probe-world/src/entity.rs`(제어점 후보 = `RouteNode` 또는 `Anchor`, 후자는 주석부터 *"fixed reference point for robots"*). 정합 아티팩트의 실체 = **제어점별 (CAD 좌표 ↔ 로봇 보고 좌표 M샘플 평균)** 대응 표이고 ADR-027 §2 와 일치한다. **없는 것은 센서 카탈로그** — `equipments` 는 현장 설비(충전기·컨베이어)지 로봇 탑재 센서가 아니다(자유 텍스트 vs 신규 카탈로그가 첫 설계 갈림길, ADR-031 §2 근거로는 전자면 족하다). 〔미루는 이유〕 지금 만들면 **아무것도 읽지 않는 화면 1개 + 채울 일 없는 FK 1개**가 생기고, 실제 프로파일 두세 개를 보기 전에는 스키마가 다시 정해질 공산이 크다. "빈 struct 선점"은 더 나쁘다 — ADR-031 이 이미 산문으로 모양을 기록했고, 소비처 없는 타입은 검증을 늘리지 않으면서 관성만 만든다 | **둘 중 먼저 오는 쪽** — ⓐ **시뮬레이터 측위 오차·누적 드리프트 모델 도입**(Master 지적, #115): sim 이 접지 진실을 아는 것은 **도메인의 제약이 아니라 현재 sim 구현의 성질**이다. 오차 모델을 넣으면 정합이 항등이 아니게 되어 8점 대응→SE(2) 추정→적용 전 구간이 **실로봇 없이** 검증 가능해진다(#114 가 `localized` 를 sim 에서 뒤집어 검증한 것의 일반화) ⓑ 첫 실로봇/실어댑터 착수(B2 묶음 동반). ⑥ 배포 축만은 별도로 **MS-008 개시**에 걸린다 | #113 → #115 |

**저심각·기록 (지시 시에만)**

| # | 항목 | 출처 |
|---|------|------|
| C1 | VDA5050 미지 인터럽트 고정 action_id 중복(미확증) · governance 테스트 사용자 누적 · 삭제 다이얼로그 닫힘 잔상 · RBAC E2E 캔버스 Modify/Manager 미검증 · determinism in-process 한계 기록 | #105 리뷰 |
| C2 | TASK-134 고급 traffic(priority/예약/head-on) · TASK-104 실드라이버 후속(FINETECH/In2Power·Releasing 타임아웃·opportunity charging) · fleet e2e 헬퍼 추출 · TASK-049 리뷰 노트 3건 · TASK-130 struct de-sim | my_state 장기 이월 |
| C3 | #097 리뷰 백로그 잔존(C1 서버 CRUD 스캐폴드·C2 MasterFormDialog·C3 CrudTable 제네릭·C4 경로 타입·D2/D3) · 2차 백로그 트리(34건·★14) | state_archive·#086 |

**✅ 완료(#114) — 이월 A6 · A11 · A4-a 해소.** Master 승인("권장대로") — AI 권장 순서(작은 것 둘 먼저 → A4 종결) 그대로.

**〔A6 — 미니맵 겹침〕**
**① 겹침을 위치로 피하지 않았다.** 좌하단에서 다른 데로 옮겨도 그 자리의 대상과 겹친다 — 지도는 어디나 대상이 있다. Master 방침대로 지도 도구의 표준 관용구를 그대로 썼다: **사용자가 치울 수 있게 하고 그 선택을 기억한다**.
**② OL 이 토글은 주고 이벤트는 안 준다.** `OverviewMap.collapsible` 은 버튼까지 만들어 주지만 `handleToggle_` 이 사설 필드만 뒤집어 **`change:collapsed` 같은 것이 없다**. 그래서 버튼 클릭을 직접 듣는다 — OL 자신의 리스너가 생성자에서 먼저 등록되므로(같은 대상·같은 단계) 우리 핸들러가 도는 시점에는 `getCollapsed()` 가 이미 새 값이다.
**③ 지속을 `uiSlice` 에 두지 않았다.** 리포의 관용구는 uiSlice + store 리스너(테마·SideNav)지만, `LayoutCanvas` 는 스토어를 모르는 leaf 캔버스이고 **Storybook preview 에 redux Provider 가 없다**. 읽는 곳이 캔버스 하나뿐인 값을 위해 그 결합과 스토리 깨짐을 만들 이유가 없다 — 소비처가 늘면 그때 승격한다(그 판단을 모듈 주석에 적어 뒀다).
**④ 화살표는 접근성 이름이 될 수 없다.** `«`/`»` 를 낭독기가 읽어 봐야 무엇이 접히는지 알 수 없다 → `aria-hidden` 장식으로 두고 이름은 글로(`미니맵 접기`/`미니맵 펼치기`), 상태는 `aria-expanded`. #113 A8 의 "별표만으로는 부족하다, 뜻은 글이 진다"와 같은 규칙이다.
**⑤ 접히면 상자 장식도 함께 접는다.** ol.css 가 미니맵 본체만 숨기므로 테두리·그림자를 그대로 두면 **22 px 버튼 둘레에 빈 액자**가 남는다.

**〔A11 — 바이너리 이름 정규화〕**
**① 문제는 충돌이 아니라 주인 없음이었다.** 아직 충돌하지 않지만 `serve`·`migrate`·`openapi` 는 일반명사라 프로세스 목록·`target/debug/` 에서 무엇인지 알 수 없고, **모든 크레이트의 bin 이 같은 디렉터리에 떨어진다** — #113 이 실제로 당한 덮어쓰기와 같은 클래스다. `<서버>-<동사>` 로 통일(solution 4종 개명 · `robot-serve` 신설 · fleet 은 이미 정합).
**② 당시 기록은 손대지 않았다.** 세션 로그·`state_archive`·Done Task 셀의 옛 이름은 **그때 사실**이다. 고치면 기록이 아니라 위조가 된다. 갱신한 것은 지금 실행되는 것(Cargo·스크립트·설정)과 지금 읽히는 지침(README·doc comment·컨벤션)뿐.
**③ 구 이름 산출물을 지웠다.** `target/debug/` 에 `serve.exe` 가 남아 있으면 그게 정확히 A11 이 없애려던 혼동이다 — 이제 옛 이름으로 실행하면 그냥 실패한다(조용히 옛 바이너리가 뜨는 것보다 낫다).
**④ 규칙을 등재해 드리프트를 막았다.** `coding_convention.md` §Rust 에 한 행 추가 — 이름을 고치는 것만으로는 다음 크레이트가 또 자기 방식을 만든다.

**〔A4-a — `localized` 계약 관통, A4 전건 종결〕**
**① 좌표를 `Option` 으로 만들지 않았다.** 후보는 셋이었다(플래그 동행 / x,y,theta 각각 Option / pose 객체 Option). **VDA5050 자신이 쓰는 모양**(`agvPosition{x,y,theta,localized}`)을 그대로 나르는 쪽을 골랐다 — 원천 프로토콜과 같은 모양이면 어댑터가 번역할 것이 없고, 클라 런타임 프레임 가드가 `x/y/theta` 를 **필수 숫자**로 요구하는 규율도 그대로 산다.
**② 핵심은 "원점은 실재하는 자리"다.** 측위 전 로봇은 원점을 보고한다(프로토콜상 좌표를 안 보낼 방법이 없다). 플래그가 없으면 **"모른다"와 "(0,0) 에 있다"가 같은 값**이 되고, 운영자가 찍은 시드는 아무도 재지 않은 (0,0) 에 영구히 진다 — #113 이 저장을 열어 놓고도 화면이 아무 일도 안 하던 이유가 이것이다.
**③ 5홉을 관통했다.** `mapper.rs`(**`agv_position` 부재도 `localized:false` 로 접는다** — 없는 것과 못 믿는 것은 하류에서 같은 판정이다) → ports `RobotStateUpdated.localized`(**serde default `true`** — 필드 이전에 쓰인 페이로드는 전부 "이 pose 는 의미가 있다"는 뜻이었으므로 `false` 로 읽으면 과거를 왜곡한다) → `RobotSnapshot::initial` = **false**(한 번도 보고하지 않은 로봇은 원점에 서 있는 게 아니다) → `RobotLive` → **드리프트 가드가 openapi 재생성을 강제**(설계대로 빨갛게 떴다) → 클라 `livePose = localized ? pose : null`.
**④ 클라의 판별자가 틀리게 됐고 함께 고쳤다.** 유령 스윕과 시드 해제가 `livePose !== null` 로 **"서버가 아는 로봇"**을 판정하고 있었다. A4-a 이후로는 **측위 전 로봇도 `livePose` 가 null** 이라 시드 전용(클라 소유) 항목과 구분되지 않는다 → 프레임에서 사라져도 유령으로 남고, 시드를 지우면 서버가 아는 로봇이 삭제됐다가 다음 틱에 되살아난다(선택도 풀린다). `lastLiveMs` → **`lastFrameMs`** 로 개명해 뜻을 바로잡고 판별을 그쪽으로 옮겼다.
**⑤ 구현이 회귀를 낳았고 같은 커밋에서 막았다.** 팝업은 마커에 앵커돼 있는데 측위 전 로봇은 마커가 없다 → **초기 위치 지정이 그 로봇에게만 닿지 않는다.** 시드가 가장 필요한 로봇이 정확히 그 로봇이라, 이대로면 A4-a 는 A4-b 를 막는 변경이 된다. 앵커를 **현장 extent 중앙**으로 두고(뷰 중심이 아니라 extent 중심 — 팬·줌에 미끄러지지 않는다) 팝업이 구역 대신 **"위치 미상"**을 직접 말하게 했다. 자리를 비우면 "존 밖"과 "위치 자체를 모름"이 구분되지 않는다.
**⑥ 계약 문서의 예시가 구현과 달랐다.** `interface_contract` §6.3.1 이 `map_id`·`driving`·`battery_soc` 를 적고 있었는데 셋 다 구현에 없다(실제는 `mode`·`health`·`battery`(0–1)·`status`·`current_task`). `localized` 를 더하는 김에 예시 전체를 실 `RobotLive` 로 교체하고 SSOT 가 어디인지 명시했다.
**⑦ 실서버 검증은 시뮬을 뒤집어서 했다.** 시뮬 플릿은 접지 진실을 알아 **항상 `localized: true`** 다 — 즉 이 경로는 실 VDA5050 어댑터가 붙기 전에는 제품에서 자연 발생하지 않는다. 그래서 sim 어댑터를 **일시적으로** `false` 로 뒤집어 실서버(`fleet-serve`)로 굴리고, 확인 후 **되돌린 것을 `git diff` 로 확인**했다. 관측: WS 프레임 `SIM-01/SIM-02 x=0 y=0 localized=false` → 시드 있는 SIM-01 은 **시드 위치에 반투명 마커**, 시드 없는 SIM-02 는 **마커 없이 팝업이 "위치 미상" + 초기 위치 지정 액션**.

**〔환경 함정 — 실측〕** `npm run dev` 가 말없이 5175 로 올라갔다. 원인은 **이전 세션의 죽지 않은 vite 두 개**(4:23·6:06 자)가 5173·5174 를 물고 있던 것. Playwright 는 5173 만 보므로 그대로 뒀으면 **E2E 가 옛 코드를 테스트**한다 — 전부 초록인 채로. 죽이고 5173 에서 다시 띄운 뒤 스위트를 돌렸다.

**커밋 4건 전량 푸시 완료**(`0e83bd9` A6 · `568acd8` A11 · `d2ab1de` A4-a · `eadb2c8` 마감 — `origin/develop` HEAD = `eadb2c8`).

**검증**: fmt · clippy `-D warnings`(workspace, all-targets) · **cargo test --workspace 전 스위트 그린** · fleet openapi 재생성 + `gen:api:fleet` · tsc `-b --force` · eslint **0 error** · **vitest 131**(+4) · **E2E 47**(45 → 47, `fleet-monitor` A4-a 2건 신설 + `layout-editor` 렌더 테스트에 A6 기하·지속 단언 추가) · **실서버 브라우저 실측**(A6 = 170×128 → 26×26 → 새로고침 후에도 접힘, `localStorage` `true` / A4-a = 위 ⑦).

**✅ 완료(#113) — 이월 A3 · A8 · A4-b 해소 + ADR-031 신설.** Master 지시("A3에 대해 논의후 A3 시작" → "A8 진행" → "A4 진행" → "측위 프로파일 ADR 저장까지 가자"). 커밋 9건 전량 푸시.

**〔A3 — 테스트 데이터 누적〕**
**① 해법이 두 번 바뀌었고, 두 번 다 Master 쪽이 옳았다.** AI 원안은 **테스트 DB 격리**였다(문제를 *옮긴다*). Master 가 **고정 시드**를 냈고(문제를 *줄인다*), 이어서 **테스트 전용 강제 삭제 API** 를 냈다(원인을 *제거한다*). AI 가 본 축은 *어디에 쓰느냐*였고 Master 가 본 축은 *무엇을 쓰느냐* → *왜 안 지워지느냐* 였다. 최종안은 spec 재구성이 0 이다.
**② 누적은 게으름이 아니라 구조였다.** `users` 삭제는 `UPDATE ... SET state='Deleted'`(BR-SOL-05) — **API 가 허용하는 최대치를 다 해도 행이 남는다**. 지울 수 없는 부류가 **넷**(논리삭제 사용자 · 단일 라이브 승격 솔루션 · `RESTRICT` 조직·배경 · **승인 팩 불변**) — 착수 시엔 셋으로 봤고 넷째는 실측이 찾았다. 넷 다 운영에서 옳으므로 제품 규칙은 손대지 않고 **테스트에만 뒷문**을 냈다.
**③ 노출 방식이 이 작업의 핵심 안전 결정이다 — cargo feature(런타임 플래그 아님).** `test-support` 가 꺼지면 코드가 **바이너리에 존재하지 않는다**. `if env == "test"` 류는 설정 실수 한 번이면 켜지고, 이 엔드포인트는 단일 라이브 보호·감사 추적·라벨 가드를 **전부 우회**한다. 켜진 빌드는 기동 시 `THIS BUILD MUST NOT BE DEPLOYED` 를 찍고, 릴리즈는 `--all-features` 금지.
**④ 폭발 반경을 좁혔다.** 대상 + **대상이 소유한 것만** 지운다(솔루션→오버레이·게이트 / 배경→버전·잡·월드팩 + **디스크 자산 회수** / 조직→라벨 **분리**). 대상을 가리키는 **형제 행은 불가침** — 공유 개발 DB 에서 한 spec 의 정리가 남의 데이터를 부수면 안 된다. 소유 경계 밖이 막으면 **409 로 무엇이 막는지 이름을 댄다**.
**⑤ 부재를 테스트로 고정했다.** `tests/test_support_gate.rs` 의 두 반쪽은 절대 같이 컴파일되지 않는다 — **feature 없음 = 404**(출하 빌드에 없다는 것을 *실패할 수 있는 형태*로 고정. 주석은 실패할 수 없다), feature 있음 = 실제로 지워지는지 + **공개 경로는 여전히 거부하는지**까지 단언.
**⑥ 실측이 범위를 세 번 넓혔다.** AI 가 "잔재 남기는 spec = 3개"로 잡았는데, **실행 전후 행 수 delta** 를 재니 **7개**였다. `layout-editor` 의 사용자 정리는 **204 를 받고도 행을 남기고 있었다**(논리삭제). 문서·코드 읽기가 아니라 숫자가 판정했다.
**⑦ AI 가 자기 제안 하나를 철회했다.** purge 규칙을 "시드에 없으면 쓰레기"로 바꾸자고 했는데, 그건 **안전 방향이 뒤집힌다**(지금은 "모르면 안 지운다" = 사람 데이터 보호, 새 규칙은 "모르면 지운다" = 사람 데이터가 곧 시드 밖). 추측 기반 유지 + 조직만 보강.
**⑧ skip-그린도 동봉 해소.** `PROBE_REQUIRE_DB=1` 이면 `TEST_DATABASE_URL` 부재가 **panic**(맨몸 `cargo test --workspace` 는 skip 유지). #109·#112 2회 발생, 변수가 하나 더 느는 이 시점이 3회차 확률 최고였다.
**⑨ AI 오류 1건**: Master 가 "논의하자"고 했는데 `AskUserQuestion` 으로 선택지부터 들이밀었다("나도 말좀하자"). 논의 요청 ≠ 선택지 요청.
**검증**: fmt · clippy `-D warnings` **양쪽 feature 구성** · solution 서버 **139**(default) / **145**(feature, gate 7 신설) · tsc `--force` · eslint **0 error** · **E2E 42**(41 + 신규 setup 1) · `PROBE_REQUIRE_DB` 게이트 실발화(9건 즉시 실패) · **feature 없는 서버로 E2E → 40건 미실행**(의도된 정지) · **핵심 판정 = 전체 E2E 전후 16개 테이블 행 수 delta 0**(배선 전 같은 측정 = `+1 sol +1 map +1 usr +1 mapver`, 다음 라운드 `+2 wi`).

**〔serve / serve-test 바이너리 분리 — Master 제안〕** AI 가 "`cargo test` 뒤엔 재빌드 필요"를 **문서 4곳에 경고로** 적었더니 Master 가 되물었다: *"바이너리 이름 자체를 테스트 전용으로 바꾸면 되지 않아?"* 맞는 지적이고, **AI 가 cargo feature 를 고를 때 쓴 논리("끄는 게 아니라 없애는 것으로 막는다")를 정작 바이너리에는 적용하지 않았다.** `src/serve.rs` 로 본문 추출 → `serve`(출하) / `serve-test`(`required-features`) 두 bin. **기본 빌드·`cargo test` 가 타깃을 아예 건너뛴다** — md5 로 실증(테스트 전후 해시 동일). 방금 쓴 경고 문서 4곳은 **되돌렸다**(없어진 함정에 대한 경고는 그 자체가 잘못된 기록).

**〔잔재 청소 + 범위 정정〕** 새 강제 삭제 API 로 치웠다(SQL 경로와 달리 **디스크 자산까지 회수**). **255행 + 고아 자산 96디렉터리**(3.2M → 109K). 청소가 **실결함 1건**을 잡았다 — `test-admin` 이 422 로 막혔고, 원인은 그 사용자가 승인한 팩의 `approved_by` 참조였다. 조직 라벨과 같은 성질인데 놓쳤다: **작성자 스탬프는 소유가 아니다** → 5종 NULL 분리 + 그 형태를 테스트로 고정. **그리고 "delta 0" 은 E2E 한정이었다** — Rust 통합 스위트는 여전히 쌓인다(3회 실행에 사용자 +30) → 신규 이월 **A10**.

**〔A8 — 계약 부재 필드 `*` 표기〕** Master 아이디어대로 서버 확장 없이 표기로 처리. `DetailAttribute.pending` → 라벨 `*`(장식, `aria-hidden`) + 값 자리 **"계약 준비 중"** + 격자당 범례 1줄. **별표만으로는 부족하다** — 낭독기는 "표시명, —"만 듣는다. **뜻은 글이 진다**. **대상이 실사로 줄었다**: 조직 상태·사용자 계정 잠금은 이미 구현됐고, **조직 담당자는 ADR-030 이 의도적으로 기각**한 것이라 `*` 로 표시하면 **없는 계획을 광고**하게 된다 → 최종 8칸. 세 종류를 섞지 않는 규칙을 `ui_spec` §3.1.1 에 기록(계약 부재 *속성* = `*` / *기능·액션* = 사유 문구 / *기각된 것* = 표시 안 함).

**〔툴바 세로 쪼개짐 — 육안 적발〕** A8 스크린샷에서 `임포트` 가 "임/포/트"로 렌더. `BackgroundsView` 만 `toolbarSlot` 을 `<Stack>` 으로 감싸 공용 규칙이 검색 필드에 닿지 못했다. 8뷰와 같은 형태로 되돌리고 공용 층에서 버튼 수축 금지 + **기하로 고정**.

**〔A4 — 대조 + A4-b 구현〕** 착수 조건대로 먼저 대조했고, **초기 위치 지정이 두 벌이며 양쪽 다 반쪽**임이 드러났다(기준정보 `seed_pose` = 저장되나 **소비처 없음** / 관제 폼 = **새로고침에 소멸** + 로봇 ID 타이핑). 폼 제거 → **로봇 팝업 → 지도 2클릭** → `seed_pose` 영속·하이드레이트. 0021 마이그레이션이 "소비처 = 관제 맵"이라 적어 둔 자리가 처음으로 채워졌다. **브라우저가 AI 의 버그를 잡았다**: `setState` **업데이터 안에서** dispatch·저장을 호출 → StrictMode 이중 호출 → **PUT 두 번** → 늦은 쪽이 낡은 ETag 로 **412**. 테스트로는 못 잡는다. **남는 한계(명시)**: 저장된 시드는 **아직 안 보인다**(`livePose` 가 항상 이긴다) — 그게 **A4-a**.

**〔ADR-031 — 측위 프로파일 도메인〕** Master 가 A4 논의 중 제기. **ADR-027 §5 의 결함을 정확히 짚었다** — 저장 키 `(robot, frame, map)` 은 8점 방문을 **로봇 수에 비례**시켜(100대 = 100회) 현장 절차를 실행 불가능하게 만든다. 아무도 수행하지 않는 동안 드러나지 않았을 뿐이다. AI 가 "각자 만든 SLAM 맵이면 프레임이 갈린다"는 **관측 문제**를 제기했고, Master 가 **소유로 해소**했다 — 우리가 맵을 배포하면 묻지 않아도 안다. 그 결과 **배포가 곧 재정합 트리거**가 되어 ADR-027 §6 의 staleness 가 처음으로 판정 가능해진다. 명명은 `Package`(SW 패키지 충돌)·`Set`(불명) 기각 → **측위 프로파일**. ADR-027 은 **Superseded 아님** — 키 하나만 정정.

**전체 검증**: 서버 fmt·clippy 양쪽 구성 · **139(default) / 146(feature)** · 클라 tsc `--force` · eslint **0 error** · vitest **114** · **E2E 45** · **실서버 브라우저 실조작**(시드 제스처 → DB 기록 → 재진입 복원).

**✅ 완료(#112-B) — 이월 A7 해소: 조직 도메인 확정 + 라벨 스레딩 (ADR-030).** Master 지시("A7 조직 도메인 재정의 시작"). 5축 질문에 Master 답변 → **AI 이견 1건 채택**(계층은 분리) + **조건부 1건**(사용자 필수는 DB NOT NULL 대신 **폼 필수**) → ADR-030. **기록 정정(Master 확인)**: 생성 권한을 "AI 이견으로 Admin 전용 철회"라고 적었던 것은 오독이다 — Master 의 "Administrator"는 **관리자 티어**를 뜻했고 이 프로젝트에서 Developer 가 그 상위라 Dev 를 함축한다. **의도와 구현은 처음부터 일치**했고 번복은 없었다.
**① 결정의 뼈대는 "라벨이다"** — 격리·권한·과금 경계가 아니고, **어떤 쿼리도 조직으로 행을 숨기지 않는다**. 조직에 담당자 같은 사람 필드를 두지 않는 이유도 같다(조직이 권한을 가진 것처럼 읽혀 결정을 자해한다).
**② 스레딩 대상은 목록이 아니라 원칙으로 갈랐다** — *"특정 현장·고객의 것인가, 벤더 카탈로그인가"*. **8종**(사용자·배경·로봇 **개체**·페이로드 **개체**·장비·작업지시서·작업 템플릿·솔루션) / **제외 3종**(로봇 모델·페이로드 모델·SW 패키지). 로봇·페이로드가 개체에만 붙는 것이 이 원칙의 시금석이다.
**③ 되돌리기 쉬운 방향을 골랐다** — 전부 nullable. 사용자만 **폼에서** 필수(운영 정책은 폼에 산다). `NOT NULL` 은 조직 없는 모든 유입 경로에 sentinel 조직을 만들어 내고, 필수→선택은 그 오염 뒤라 되돌릴 수 없다. 필요해지면 백필 1회 + `ALTER SET NOT NULL`.
**④ 삭제를 FK 에 맡기지 않았다** — 제약 위반은 **테이블 하나만 지목하고 멈춘다**. 운영자가 그것만 치우고 재시도하면 다음이 또 거부한다. `GET /organizations/{id}/references` 가 8종을 한 왕복으로 세고 **그 숫자가 그대로 거부 다이얼로그의 문구**가 된다. 0 도 내려보낸다(빠진 키 = "못 셌다"). `SET NULL` 은 기각 — 어느 라벨이었는지가 조용히 증발한다.
**⑤ 상태(`Active`/`Inactive`) 는 RESTRICT 의 짝이다** — 참조가 남으면 지울 수 없으니 은퇴시킬 자리가 필요하다. 비활성 = 새 참조 거부, **기존 참조 유지**(은퇴가 그 라벨을 달았던 이력을 다시 쓰면 안 된다). 선택기는 활성 + **현재 값**(빠지면 저장이 곧 의도치 않은 라벨 제거).
**⑥ 화면**: 조직 상세의 인스턴스 목록 자리를 **통계 카드 8종**이 대신한다(조직에는 인스턴스 tier 가 없다). 카드 클릭 = `?organization=<id>` 로 해당 목록 이동 — 여덟 뷰가 같은 파라미터를 읽도록 `useOrganizationFilter` 한 곳에서 배선. 참조 수는 **목록 컬럼이 아니다**(행마다 8집계).
**⑦ 시안이 결정을 전부 반영했다**(Master 가 프롬프트로 갱신) — 담당자 제거 · 데이터셋 컬럼 제거(3열) · 통계 8종 클릭 카드 · 삭제 거부 다이얼로그 · 비활성 안내 바 · 샘플에 내부 부서 혼합.
**⑧ 검증이 잡은 것 3건**: ⓐ 첫 서버 테스트가 `DATABASE_URL` 만 주고 돌아 **통합 스위트가 통째로 skip 된 채 "그린"** 이었다(#109 클래스) → `TEST_DATABASE_URL` 로 재실행 ⓑ 린트가 두 훅의 effect 내 동기 `setLoading` 을 지적 → 이 리포의 기존 관용구(`useMapVersions`)대로 **loading 을 파생**으로 전환 ⓒ **E2E 의 동시 수정 PUT 이 조직을 지우고 있었다** — PUT 은 전체 교체라 필드를 빼면 라벨이 날아간다. 테스트를 고쳤지만 **모든 API 소비자에 해당하는 성질**이다.
**⑨ 브라우저가 잡은 것 1건**: 상태 칩 컬럼을 더하자 **행 액션(삭제)이 452 px 패널 밖으로 밀려 잘렸다** — 앞 두 컬럼을 좁혀 해소(기하로 확인).
**검증**: fmt · clippy `-D` · **solution 실DB 전 스위트 그린**(lib 69 · crud 8→**9**) · openapi 재생성 · tsc `--force` · eslint 0 error · **vitest 129** · **E2E 41/41**(+1) · **실서버 7경로**(라벨 부착·통계 8종·필터·409 사유·비활성 유지·정리 후 삭제) · **브라우저 육안**(통계 카드 8종 · 카드 클릭 → 필터 걸린 목록 · 컬럼 기하).

**✅ 완료(#112-A) — 이월 A2 해소: Fleet WS `/ws` 인증 (ADR-029).** Master 승인("승인" — 권장안 A2 착수). 결정 3건 전부 권장안(AskUserQuestion): **① 전달 = `Sec-WebSocket-Protocol` 서브프로토콜** · **② 검증 = HS256 공유 시크릿**(비대칭은 후속) · **③ 만료 = 서버가 `exp` 에 close**.
**① 계약이 이미 답을 갖고 있었다.** `interface_contract` §2.4 가 "WebSocket: 핸드셰이크 시 `Sec-WebSocket-Protocol` 또는 첫 메시지로 토큰 전달"이라 적어 두었는데 구현이 따라가지 않은 상태였다. 반대로 §6.1 은 "`Authorization` 헤더"라고 적어 **브라우저가 할 수 없는 일**을 명세하고 있었다 — 같은 문서 두 곳이 서로 다른 말을 했고, 실행 가능한 쪽이 맞았다. 두 절 모두 구현에 맞춰 개정.
**② 서버**: `ws_auth.rs` 신설(검증·`bearer.` 접두 추출·잔여 수명 계산). `bearer.` 는 **위치가 아니라 접두사로** 찾는다(프록시가 순서·공백을 바꾼다). `token_type=access` 만 통과 — refresh 는 발급용 자격이지 플릿을 읽을 자격이 아니다. 실패는 종류 불문 **업그레이드 전 401**(사유는 서버 로그에만). `ws.protocols([WS_SUBPROTOCOL])` **에코가 계약**이다 — 서브프로토콜을 제시한 브라우저는 서버가 아무것도 선택하지 않으면 스스로 연결을 실패시킨다.
**③ fail-closed 기동**: `fleet-serve` 는 `JWT_SECRET`(≥32B, Solution 과 같은 기준) 없이 뜨지 않는다. 검증할 수 없는 Fleet 에게 안전한 폴백은 없다 — 그냥 뜨는 것이 곧 이 작업이 막으려는 상태다. **실행으로 확인**(에러 후 종료).
**④ 수명**: 소켓이 자격보다 오래 살지 않게 `select!` 에 만료 팔을 하나 더 달아 close **4401**(비공개 범위)로 닫는다. 클라는 4401 을 "재발급 후 재연결", 그 외를 "같은 토큰으로 재접속"으로 가른다.
**⑤ 클라**: 토큰을 **값이 아니라 공급자**로 넘긴다 — 연결 시점 값을 붙잡으면 재발급 뒤 재연결이 방금 늙은 그 토큰을 다시 쓴다. 재발급은 REST 401 복구와 **단일 비행 공유**(`recoverSession()`): 서버가 refresh 를 회전시키므로 두 경로가 각자 재발급하면 늦은 쪽이 폐기된 토큰으로 실패하고 **멀쩡한 세션이 로그아웃된다**.
**⑥ 검증 위치를 옮겼다.** 콘솔 E2E 는 `page.routeWebSocket` 으로 `/ws` 를 가로챈다 — **브라우저 테스트는 이 핸드셰이크에 영원히 도달하지 않는다**. 그래서 `servers/fleet/tests/ws_auth.rs` 가 **실 TCP 리스너 + 실 WS 클라이언트**(`tokio-tungstenite`, dev-only)로 에코와 4401 을 지킨다. 라우터 단언으로는 둘 다 못 지킨다: 에코가 빠져도 서버는 멀쩡해 보이고 실패는 브라우저 안에서만 일어난다.
**⑦ 실행이 확인한 것**(테스트가 아니라 실서버): 무프로토콜 · 프로토콜만 · 위조 · refresh 토큰 → **전부 401**, 정상 access → **101 + `probe.fleet.v1` 에코 + 실프레임**(`robots=2 SIM-01/Ready, SIM-02/Ready`). 브라우저에서는 fleet 소켓 URL 이 `ws://127.0.0.1:8081/ws` 로 **토큰 흔적 0**(같이 잡힌 `?token=` 소켓은 vite HMR 이다), `AUTH_ACCESS_TTL_SECS=30` 으로 낮춰 재시도하니 **소켓 #1 이 29.6초에 닫히고 #2 가 즉시 붙어** 50초 뒤에도 "연결됨", 로그인 화면으로 튕기지 않았다.
**⑧ 부수 정정**: `interface_contract` §2.4 액세스 토큰 수명 표기 **30분 → 15분**(`AUTH_ACCESS_TTL_SECS` 기본 900 이 실제 값).
**검증**: fmt · clippy `-D warnings` · **fleet 91/0**(80 → 91: ws_auth 유닛 7 + 통합 4) · 클라 tsc `-b --force` · eslint **0 error** · **vitest 129**(+6) · **E2E 40/40** · **실서버·브라우저 실측**(위 ⑦).

**✅ 완료(#111) — A1 종결: 기준정보 9/9 2단 + 솔루션·편집기 세부 대조.** Master 지시("미커밋 먼저 푸시하고, 기준정보 나머지 7뷰 2단, 솔루션 편집기 세부 대조 진행하고 상황 봐서 이월 A2 진행할지 말지 결정하자"). 결정 2건(AskUserQuestion): **① 계약에 없는 시안 요소는 "레이아웃 + 클라 파생까지"**(권장안 — 서버 변경 0) **② org 참조 스레딩은 가장 뒤로**(org 자체를 먼저 정의하고 도메인+시안 일괄 결정 → 신규 이월 **A7**).
**① 실사가 계획을 바꿨다.** 시안 캔버스에 기준정보 **9종 전부** `*MasterDetail` 프레임이 있었다(제작 요청 불요). 한 장을 열어 보니 **조직(ui_spec 상 Pattern A)도 좌 452 px 2단**이었다 — 즉 **A/B 아키타입은 *인스턴스 tier 유무*이지 배치가 아니다**. "Pattern A 는 2단이 아니다"라는 내 전제가 틀렸고, 7뷰 전부가 대상이 맞았다.
**② 되는 것은 파생으로 전부 채웠다(서버 변경 0).** 사용자 **RBAC 유효 권한 격자**(`rbac.ts ROLE_PERMISSIONS` — 서버는 역할 문자열만 주지만 권한 매트릭스의 SSOT 가 클라다) · SW **버전 계열**(`name` 그룹핑 — 계약에 "계열" 엔티티가 없다. 목록에서 모으지 않고 따로 조회하는 이유는 **같은 이름의 다른 버전이 다음 페이지에 있으면 계열이 하나뿐인 것처럼 보이기** 때문이고, 서버 `name` 이 LIKE 라 **정확 일치 재필터**가 필수다) · 작업 템플릿 **스텝 체인**(`mission_skeleton`, 끊긴 PackRef 는 id 를 밝힌다 — 빈칸이면 "스텝이 비었다"로 읽히지만 실제로는 참조 문제다) · 배경 **"핀한 솔루션" + "업데이트 가능"**(`GET /solutions?map_id=` 가 이미 exact 필터, 핀 판정 = `world_pack_hash` vs 최신 월드팩. **계보 로딩 중에는 칩을 띄우지 않는다** — 빈 배열을 최신으로 읽으면 모든 솔루션이 한순간 "업데이트 가능"이 되어 없는 작업을 만든다).
**③ 안 되는 것은 빈칸 대신 사유를 적었다.** 장비 설치 유닛(서버 확장 이월) · SW 배포 인스턴스(MS-008) · 작업 템플릿 분기 DAG(TASK-146). ui_spec 이 이미 이월로 못 박은 항목들이라, 자리를 비우는 대신 **왜 없는지**를 화면에 쓴다.
**④ 솔루션 구성 매니페스트에 오버레이 행 신설.** ADR-020 합성 5요소 중 **솔루션이 유일하게 소유·편집하는 부분**이 매니페스트에서 빠져 있었다 — "이 번들이 고정한 구성"을 읽고도 레이아웃을 그렸는지조차 알 수 없었다. 노드/링크/존 수 + 편집기 링크(기존 오버레이 문서 엔드포인트 파생).
**⑤ 대조가 잡은 실결함 6건.** ⓐ **`Map.version` 을 발행 버전처럼 노출** — 목록 배지가 `v2` 인데 발행 계보에는 `v1` 뿐이었다. `Map.version` 은 편집마다 +1 되는 **낙관적 잠금 카운터**다(서버 주석 명시). 계약이 행마다 발행 번호를 주지 않으므로 목록에서 빼고 상세 배지는 계보에서 직접 가져왔다. ⓑ **작업 템플릿 제목만 "작업양식"으로 드리프트** — 네비·브레드크럼·ui_spec 은 전부 "작업 템플릿". 한 이름으로 이동해 다른 이름에 도착한다(#110 브랜드 라벨 충돌과 같은 클래스). ⓒ **공용 툴바가 필터 3개를 3줄로 쌓음** — `fillHeight` 규칙이 필드마다 `width:100%` 를 강제했는데, 검색 하나짜리 목록을 전제한 규칙이었다. ⓓ **이름 셀 서브라인이 gridcell 접근성 이름을 오염** — "1층 피킹장"이 "1층 피킹장 DXF · site-plan.dxf"가 되어 이름 기반 조회가 전부 어긋났다(E2E 가 적발). `aria-hidden` 으로 제외 — 낭독기가 한 덩어리로 읽던 것도 함께 고쳐졌다. ⓔ **상세 제목이 heading 이 아니었다** — 크게 보이지만 접근성 트리에서는 본문 문단이라 제목 이동에도 조회에도 안 잡혔다(→ level 2). ⓕ **배경 임포트 안내가 선택 전에는 안 보였다** — 상세로 옮겼는데, 그건 임포트가 무엇을 받는지에 대한 안내이고 임포트하려는 사람은 아직 아무것도 고르지 않은 상태다.
**⑥ 시안 자체의 오류 2건.** ⓐ `SolutionDetailFrame` 이 **Live 솔루션에도 "배경 업데이트"** 를 그렸다 — ADR-020 이 Live·Retired 번들을 동결하고 서버가 거부하므로 **구현이 맞고 시안이 앞서갔다**. ⓑ 시안 3장이 **org 참조 스레딩**을 전제 — #094 결정과 정면 충돌(→ A7).
**⑦ 편집기는 오히려 구현이 앞섰다.** `LayoutEditorFrame` 이 노드·링크·앵커·장비를 "후속 제공(0건)"으로 그려 뒀는데 실화면은 전부 동작하며 실 카운트를 낸다.
**검증**: tsc `--force` · eslint **0 error** · **vitest 123** · **E2E 40/40**(33 → 40). 신설 `master-layout.spec.ts` 7건 = **배치를 문구가 아니라 기하로 고정**한다(상세 패널이 목록 오른쪽에서 시작하는가) — 세로로 쌓아도 화면은 멀쩡히 그려지고 뷰별 테스트는 전부 통과하므로, 이 회귀는 조용하다. 실제로 #110 이전에 그 상태로 여러 세션이 지나갔다. 브라우저 육안·기능 확인 = 9뷰 선택 흐름 · 솔루션 4탭 · 편집기. 문서 = `ui_spec` §3.1.1·§3.1.2 개정.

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

> ADR 전체 목록·상태·번복(hard-reset/supersede) 이력은 **[adr_registry.md](../03_design_artifacts/adr_registry.md)** 단일 소스에서 관리한다. 현재 등록: **ADR-001~031** (ADR-013 = Superseded by ADR-016). **최근: ADR-031(#113) 측위 프로파일 도메인 — 프레임 정합의 소유 단위를 **로봇 → 측위 구성 집단**으로 이관하며 **ADR-027 §5 저장 키를 정정**(`(robot, frame, map)` → `(측위 프로파일, CAD 배경)`; robot 키는 8점 방문을 로봇 수에 비례시켜 현장 절차를 실행 불가능하게 만든다). 프로파일 = 센서 + 알고리즘 + 버전(센서는 프레임이 아니라 **품질**을 정한다 · 버전은 정체성이 아니라 **staleness 트리거**) · 로봇 **개체**가 참조(모델 아님) · **측위 맵 배포는 우리 책임이고 그것이 곧 재정합 트리거**(배포하면 그 집단 정합 전부 stale — ADR-027 §6 이 처음으로 판정 가능해진다) · 층위(ADR-030 원칙) = 프로파일 카탈로그 / 맵 아티팩트·정합 현장 · 배포는 SW패키지·OTA 축 재사용 검토 · **CAD 맵 ≠ 측위 맵**. 범위 밖: 정합 알고리즘(ADR-027 유지) · 동적 드리프트 · 3D · 자기보고 · 품질 모델.** 직전: **ADR-030(#112) 조직 도메인 확정 — 순수 라벨(격리·권한·과금 경계 아님, 어떤 쿼리도 조직으로 행을 숨기지 않음) · 스레딩 8종(현장·고객)/제외 3종(벤더 카탈로그, 로봇·페이로드는 개체에만) · 전부 nullable + RESTRICT · 사용자만 폼 필수 · 상태 Active/Inactive(새 참조 거부, 기존 유지) · 삭제는 사전 참조 검사 후 사유+대안 · 참조 수는 상세 전용 · 계층은 후속. 범위 밖: 인가·멀티테넌시.** 직전: **ADR-029(#112) Fleet `/ws` 인증 — 서브프로토콜 Bearer(쿼리스트링·단명 티켓 기각) · 공유 HS256 검증(Fleet 은 발급자가 아님, 비대칭 전환은 별도 신뢰 도메인 배포 시) · `token_type=access` 만 통과 · 실패는 종류 불문 업그레이드 전 401 · `JWT_SECRET` 없으면 기동 거부 · `exp` 도달 시 close 4401 + 클라 단일 비행 재발급 재연결. 범위 밖: 인가(역할별 스코프) · 로그아웃 즉시 폐기.** 직전: **ADR-028(#107) 배경 임포트 파이프라인 — 파싱·타일 렌더·해시 산출 전부 서버(클라 WASM 기각) · `MapVersion` 실체화(발행 후 불변) · 자산 = 파일시스템 + DB 메타 · 타일 = 256px z0~z9 희소 사전 렌더 · CRS 는 배경 버전에 고정, extent 는 산출값. OQ-UI-001 Closed, tech_stack·ui_spec "WASM" 표기 정정. 구현 = TASK-059B 스트림 B.** 직전: **ADR-027(#106) 로봇→CAD 프레임 정적 정합 — N-점 대응 SE(2) 강체변환(스케일 1 고정)·점별 평균·폐형 최소제곱·순수 변환 적용(fusion 전 단계, A1과 직교). 구현=TASK-156(MS-012). 동적 드리프트·3D는 후속.** 직전: **ADR-026(#104) sans-IO 도메인 전이 규율 — 신규 전이 코드=순수 `step(state,input)→(state',events)` 기본값, 소급 없음, TASK-139 게이트가 최후 방어선.** 직전: **ADR-025(#101) Fleet 실시간 채널 utoipa 편입 · ADR-024(#099) 배경/`Map`/레이아웃 3층 명명 — `layouts` 식별자 폐기, #097 백로그 D1 해소, 서버·클라 리네임 동반(별칭 없음).** 직전: **ADR-023(#098) 맵 렌더링 엔진 = OpenLayers 단일(MapLibre 대체) — 개념설계 OL 선정을 ADR 없이 뒤집은 2026-03-31 반전 정정, TASK-138 스파이크 실측 근거, 결정범위=실내 비지리 CAD.** 이 표는 stale 중복이라 제거(#074) — 상세는 registry → `adrs/ADR-*.md`. **최근: ADR-021·ADR-022 + ADR-002 Amendment(#083, 작업 명령 도메인) — ADR-021(Order/Mission/Task 3-tier + L0~L4 + VDA5050 3.0 경계 + StepKind 고정/지시 + 신규 JobTemplate·MissionGroup) · ADR-022(크로스맵 미션, "CAD당 단일 라이브"→"관제 연결" 정정) · ADR-002 Amendment(능력 원천=factsheet + Capacity 정량 층). 캐노니컬 domain_model/ui_spec/ia_map 편입은 TASK-141. 직전 ADR-020(#080) Layout/Solution/Bundle.**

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
