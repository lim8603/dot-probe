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
| 활성 Task | **#116 Storybook 은퇴(ADR-032).** Master 가 "이제 안 쓰게 된 것 같은데 확인해 보자" → 실사가 확인: 스토리 **5파일/13개**(단언 0), 커버리지 **56 중 5**, #109 이후 신설 표면은 0. 그런데 **`vitest 131` = unit 118 + storybook 13** 이었고 CI 는 그 13개 때문에 매 실행 **Chromium 을 설치**하고 있었다. 최초 채택(#007~#008)은 **Claude Design 이 없던 시절**의 결정이고, 출시 후 병행 구상은 실행되지 않았다 — 이 프로젝트의 UI 결함은 **격리에서 안 보이는 종류**라 검증이 실앱 E2E 로 옮겨 갔다. 절단 = `.storybook/` + 스토리 5 + 패키지 10종(**113 제거**) + vite/eslint/gitignore/**CI Chromium 스텝**. **ignore 를 걷으니 잔재가 드러났다** — `storybook-static/` 9.8 MB 가 두 겹 ignore 뒤에 살아 eslint 에러 13건을 냈다(#114 `target/debug/` 와 같은 클래스). 죽은 코드 `probeTheme`(유일 소비처 = preview.ts) 제거. **⚠ `vitest 131` → `118`(회귀 아님)** · **⚠ 접근성 자동 점검 표면 0**(재도입 트리거 = ADR-032). 〔직전 #115〕 이월 A10 · A9 해소 — "지시만 하면 착수" 목록이 비었다. 〔A10 Rust 통합 스위트〕 격리와 회수 **두 축**. 격리 = `TEST_DATABASE_URL` 이 이미 독립 변수였고 가리키는 곳만 개발 DB 였다 → **`probe_solution_test`**(코드 변경 0, 마이그레이션 자동). 회수 = **픽스처 진입 시** — Rust 엔 async Drop 이 없어 teardown 은 후행 호출이고 패닉한 테스트는 거기 못 간다(즉 **실패한 실행에서만 정확히 샌다**). 이름은 `common::name`/`stable_name` 이 **`t-<suite>-…`** 를 찍고 `SUITE = env!("CARGO_CRATE_NAME")` 이라 바이너리마다 자동으로 갈려 **회수 범위 = 생성 범위**. 최대 누수는 `audit_log`(+29/run)였고 그 행 주인이 **고정 시드 사용자**라 시드까지 네임스페이스에 넣어야 했다. 판정 = default 3회 · feature 2회 연속 **19테이블 delta 0**(정상상태는 **평평한 것이지 빈 것이 아니다**). 〔A9 E2E 결정론〕 A = **고정 데모 시드**(setup 프로젝트 `auth→seed→chromium`, 접두사 **`demo-`** — `e2e-` 면 정리가 곧 시드 파괴, 멱등하되 **갱신은 안 한다**) + 읽기 spec 을 시드 위로. B = **`Date.now()` 전건 제거**(12 spec · 29곳 → 0), 409 는 **`Cleanup.reclaim()`** 으로 해소, 이름은 **spec 마다 유일**. **화면이 실행마다 문자 단위로 같아져 스크린샷 비교의 전제가 성립**. 〔B14〕 측위 프로파일은 논의 후 **트리거 대기로 이월** — 트리거 = ⓐ sim 측위 오차 모델 ⓑ 첫 실어댑터 **둘 중 먼저**. 〔부수〕 자산 루트 **`storages/{map,ota}`** 재편 + DB 포인터 7행 재작성. 〔직전 세션 상세〕 #114(A6·A11·A4-a) · #113(A3·A8·A4-b + ADR-031) = 아래 **§✅완료** 각 절. |
| 상태 | **Green** — #116 이 **Storybook 을 은퇴**시켰다(ADR-032). 이번 것은 이월 표에 없던 항목이고 **Master 가 먼저 꺼냈다** — AI 는 `vitest 131` 을 세 세션째 그대로 보고하면서 그 숫자의 구성을 한 번도 묻지 않았다. 그러니 **"이월 표에 없다 = 볼 것이 없다"가 아니다**: 표는 *등재된* 부채만 담고, 안 쓰는 도구가 게이트에 남아 있는 종류는 표에 오르지 않는다. **다음 세션 = 새 작업 선택**(B5 / B11) — #115 가 "지시만 하면 착수"를 0 으로 만든 상태 그대로다. 〔직전 #115〕 **A10 · A9 를 해소해 "지시만 하면 착수" 이월을 0 으로** 만들었다. 남은 것은 트리거 대기(B1~B14)와 저심각(C1~C3)뿐이라, 다음 세션은 **이월 청산이 아니라 새 작업을 고르는 자리**다. **Master 가 AI 판단을 두 번 고쳤고 두 번 다 옳았다**: ① 측위 프로파일을 "막혔다"고 본 것 — **시뮬에 측위 오차 모델을 넣으면** 실로봇 없이 검증된다(sim 이 접지 진실을 아는 것은 도메인 제약이 아니라 현재 구현의 성질이다). 이 정정이 B14 트리거 문구를 바꿨다 ② A9 의 B(이름 고정)를 비권장한 것 — 반대 근거는 A10 이 이미 푼 문제였고 값(스크린샷 비교의 전제)도 과소평가였다. **실행이 잡은 것 3건**: 전 테이블이 `name` 인 줄 안 것(개체는 `serial_number`) · **깨끗한 DB 가 잠복 순서 의존을 드러낸 것**(잔재가 시드 보장 누락을 메우고 있었다) · 읽기 spec 이 **그리드 첫 행**에 서 있어 데이터가 테스트 결과를 정하던 것. 커밋 **5건 전량 푸시**(`origin/develop` HEAD = `63c5eb4`). 〔직전〕 #114 = A6·A11·A4-a · #113 = A3·A8·A4-b + ADR-031 · #112 = A2·A7. 상세는 아래 **§✅완료**, 그 이전은 [state_archive.md](state_archive.md). |
| 대화 언어 | 한국어 |
| 작업 문서 언어 | 한국어 |
| 공식 산출물 문서 언어 | 한국어 |
| 마지막 갱신일 | 2026-07-27 |
| 마지막 갱신자 | AI |
| 참조 세션 로그 | session_2026-07-27_002.md (#116) |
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

**Build Phase — MS-007 Solution Client (Green).** #116 = **Storybook 은퇴(ADR-032).** Master 가 "이제 안 쓰게 된 것 같은데"로 꺼냈고 실사가 확인했다 — 스토리 **5파일/13개**에 단언이 하나도 없고 커버리지는 **56 컴포넌트 중 5**, #109 이후 만든 표면은 전부 0. 그런데 **`vitest 131` 은 unit 118 + storybook 13** 이었고 CI 는 그 13개를 위해 매 실행 Chromium 을 깔고 있었다. **최초 결정은 Claude Design 이 없던 시절의 것**이고(#007~#008), 출시 후 "Design + Storybook 병행" 구상은 실행되지 않았다 — 이 프로젝트의 UI 결함이 **격리 렌더에서 보이지 않는 종류**(실 데이터 결선·배치 기하·맵 피처 유실·소켓 수명)여서 검증 무게가 자연히 실앱 E2E 로 옮겨 갔기 때문이다. 절단은 결합점이 0 이라 깨끗했고(앱 코드는 Storybook 을 모른다), **ignore 를 걷어내자 잔재가 드러났다** — `storybook-static/` 9.8 MB 가 `.gitignore` + eslint ignore 두 겹 뒤에 살아 있다가 eslint 에러 13건을 냈다. **ignore 는 "없음"을 뜻하지 않는다.** 죽은 코드(`probeTheme`, 유일 소비처가 preview.ts)와 소멸한 설계 근거(#114 의 "Storybook 에 Provider 가 없다")도 함께 정리했다. **⚠ 보고 숫자 `vitest 131` → `118` — 회귀 아님.** **다음(#117) = 새 작업 선택 — B5 / B11.** 〔직전 #115〕 **이월 A10 · A9 해소 — "지시만 하면 착수" 목록이 비었다.** 〔A10〕 통합 스위트를 **전용 DB** 로 격리하고 **픽스처 진입 시 회수**를 깔았다. 진입 시로 고른 이유가 이 작업의 핵심이다 — Rust 엔 async Drop 이 없어 teardown 은 결국 후행 호출이고, 패닉한 테스트는 거기 도달하지 못한다. 즉 teardown 기반 정리는 **실패한 실행에서만 정확히 새고**, 그때가 잔재가 가장 헷갈리는 순간이다. 그리고 규율을 문서가 아니라 **구조**로 옮겼다: 이름을 얻는 편한 길을 헬퍼 하나로 만들고 그것이 스위트 네임스페이스를 찍게 하니, 회수 범위와 생성 범위가 **정의상 일치**한다. **정리를 넣자 잔재가 가리고 있던 결함이 즉시 드러났다** — 시드를 보장하지 않던 순서 의존을 이전 실행이 남긴 행이 매번 메우고 있었다. 〔A9〕 읽기 spec 이 그리드 **첫 행**에 서 있어 **데이터가 테스트 결과를 정하고** 있었고(뷰가 비면 조용히 skip), 쓰기 spec 은 `Date.now()` 로 매 실행 다른 화면을 만들었다. 고정 시드(`demo-`, 멱등, 정리 규칙 밖)와 이름 고정으로 둘 다 닫아 **화면이 실행마다 문자 단위로 같아졌다** — 스크린샷 비교의 전제가 처음으로 성립한다. 〔B14〕 측위 프로파일은 **결정이 아니라 착수 시점만** 정해 이월했고, Master 지적대로 트리거를 **sim 측위 오차 모델**까지 넓혔다(좁게 적었으면 항목이 영원히 잠긴다). 검증 = fmt · clippy `-D` 양쪽 feature · **워크스페이스 1876** · solution 139/146 · tsc · eslint 0 error · vitest 131 · **E2E 48**. **다음(#116) = 새 작업 선택 — B5 / B11 이 가장 가깝다.**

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

- **현재:** MS-007 Solution Client — **#116 에서 Storybook 을 은퇴**시켜 프론트엔드 검증 표면이 **실앱 + Playwright E2E 하나**가 됐다(ADR-032). **클라 게이트 = tsc · eslint · `npx vitest run`(118) · `npm run e2e`(48)** — `npm run storybook`·`build-storybook` 은 더 이상 없다. 〔직전 #115〕 **A10 · A9 해소로 "지시만 하면 착수" 이월이 0 이 됐다.** 테스트가 개발 DB 를 더 이상 건드리지 않고(전용 DB), 스위트가 자기 네임스페이스를 진입 시 회수하며(delta 0), E2E 화면이 실행마다 같다(고정 시드 + 고정 이름). 측위 프로파일은 **B14 트리거 대기**(sim 오차 모델 또는 첫 실어댑터). 자산 루트는 `storages/{map,ota}`. 〔직전〕 #114 = A6 미니맵 접기 · A11 바이너리 `<서버>-<동사>` · A4-a `localized` 5홉 관통(측위 전 로봇이 원점에 서지 않는다). 〔직전〕 #113 = A3 테스트 전용 강제 삭제 · A8 계약 부재 `*` 표기 · A4-b 지도 제스처 시드 · ADR-031. 〔직전〕 #112 = A2 WS 인증(ADR-029) · A7 조직 라벨(ADR-030). 기준정보 **9/9 완결**(#096) · 솔루션 라이프사이클(#092) · 편집기 골격+오버레이(#099·#100) · Fleet 채널 계약화(#101·#102) · 결정론 CI+ports 경화(#104) · RBAC E2E(#105) · 이월 A1~A4 청산(#106). **다음(#116) = 새 작업 선택**(B5 모델 상세화 / B11 관제 심화가 가장 가깝다). 잔여 이월 전체 = **§이월 백로그 표(상시 휴대)** 단일 SSOT.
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

**⭐ 다음 시작점(#117) — Master 지시 대기. 후보 = B5 / B11.**

**클라 게이트가 바뀌었다(#116, ADR-032)**: `npm run storybook` · `npm run build-storybook` 은 **없다**. 프론트 검증 = `npx tsc -b --force` · `npm run lint` · `npx vitest run`(**118**, 구 131 = unit 118 + storybook 13) · `npm run e2e`(**48**). CI 는 Chromium 을 더 이상 깔지 않는다.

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

**푸시 상태 — #116 전량 푸시 완료**(커밋 3건: `6f502da` Storybook 절단 · `f974f68` 기록 · 마감 커밋). 〔이전〕 **#112 전량 푸시 완료**(#113 세션 시작 시 실측 정정: 작업 트리 clean, `origin/develop` HEAD = `96e21ed`). 이전 표기("A7 분 미푸시")는 마감 직후 기준이라 stale 이었다.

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
| **B11** | **관제 심화 묶음** — Live Rewind(Redis XRANGE 경로) · 오더/미션 추가 다이얼로그(버튼은 비활성으로 자리 유지) · 장비 오버레이·선택 로봇 경로/궤적·Zone 점유 색상 · 복수 라이브 동시 표시+검색('전체' 뷰 = **IA-Q6 여전히 열림**) · 실시간 KPI 스트립 · WebRTC(TASK-106) | 관제 심화 세션 착수 시 | #109 |
| **B12** | ~~robot_id↔serial 매핑(구 B3)~~ **해소(#109)** — 다만 실 플릿의 serial 공급원은 `InitFleet`(미구현) | Solution↔Fleet 라이프사이클(MS-003/008) 착수 시 | #109 |
| **B14** | **측위 프로파일 구현 (ADR-031)** — #115 논의로 "지시만 하면 착수"에서 이동. **결정은 끝났고(ADR-031 Accepted, ADR-027 §5 정정 동반) 남은 것은 착수 시점뿐이다.** 〔전체 분해 8덩어리〕 ① 프로파일 엔티티 + 기준정보 10번째 화면 ② 로봇 **개체**의 프로파일 참조(nullable) ③ SE(2) 추정 도메인(TASK-156 ①, 순수 sans-IO) ④ 정합 아티팩트 저장 `(프로파일, CAD 배경)` ⑤ 제어점 8점 수집 UX ⑥ 측위 맵 아티팩트 저장·배포(**MS-008 Agent/OTA 가 통째로 Planned**) ⑦ 배포→재정합 stale 자동 결선 ⑧ 파이프라인 적용(LocalizationPort 출력 후 변환). 〔#115 실사로 확인된 것〕 **core 도메인은 이미 있다** — `RouteNode`·`RouteLink`·`Anchor`·`Zone`·`Equipment`·`RouteGraph` 전부 `core/probe-world/src/entity.rs`(제어점 후보 = `RouteNode` 또는 `Anchor`, 후자는 주석부터 *"fixed reference point for robots"*). 정합 아티팩트의 실체 = **제어점별 (CAD 좌표 ↔ 로봇 보고 좌표 M샘플 평균)** 대응 표이고 ADR-027 §2 와 일치한다. **없는 것은 센서 카탈로그** — `equipments` 는 현장 설비(충전기·컨베이어)지 로봇 탑재 센서가 아니다(자유 텍스트 vs 신규 카탈로그가 첫 설계 갈림길, ADR-031 §2 근거로는 전자면 족하다). 〔미루는 이유〕 지금 만들면 **아무것도 읽지 않는 화면 1개 + 채울 일 없는 FK 1개**가 생기고, 실제 프로파일 두세 개를 보기 전에는 스키마가 다시 정해질 공산이 크다. "빈 struct 선점"은 더 나쁘다 — ADR-031 이 이미 산문으로 모양을 기록했고, 소비처 없는 타입은 검증을 늘리지 않으면서 관성만 만든다 | **둘 중 먼저 오는 쪽** — ⓐ **시뮬레이터 측위 오차·누적 드리프트 모델 도입**(Master 지적, #115): sim 이 접지 진실을 아는 것은 **도메인의 제약이 아니라 현재 sim 구현의 성질**이다. 오차 모델을 넣으면 정합이 항등이 아니게 되어 8점 대응→SE(2) 추정→적용 전 구간이 **실로봇 없이** 검증 가능해진다(#114 가 `localized` 를 sim 에서 뒤집어 검증한 것의 일반화) ⓑ 첫 실로봇/실어댑터 착수(B2 묶음 동반). ⑥ 배포 축만은 별도로 **MS-008 개시**에 걸린다 | #113 → #115 |

| **B15** | **TASK-134 고급 traffic + TASK-135 재계획** — priority grant · 예약 lookahead(N-hop) · head-on 데드락 회피 · 이동 중 재계획. #117 실사로 C 줄에서 이동: **청산이 아니라 기능 개발이다**(포트 계약 확장 = ADR 후보 포함) | Basic traffic 한계(head-on 데드락·우선순위 부재)가 운영/시뮬에서 실제로 도래하거나 MS-005 post-MVP 착수 지시 시 | #070 → #117 |
| **B16** | **DTO 스키마 명명 통일**(#097 D2) — 입력 DTO 하나에 6가지 규칙 공존(`Upsert*` 9종 / `Create*`·`Update*` / 동사형 / `*Request` / `*Input` / bare 예외). 서버 utoipa 스키마 개명 + `gen:api` 재생성 + 클라 임포트 일괄이라 **클라 단독 불가** | 릴리즈 1.0.0 전 계약 정리 시(A8-원안 서버 확장 판단과 같은 자리) | #097 → #117 |
| **B17** | **2차 뎁스 시안 백로그 트리**(34건·★14) — #117 실사로 C 줄에서 이동: §13 구현 전략(JIT — 신규 패턴만 착수 직전 제작)상 **미리 소진하면 안 되는 목록**이라 청산 대상이 아니다 | 해당 화면 착수 직전(JIT) | #086 → #117 |

**저심각·기록 (지시 시에만)**

| # | 항목 | 출처 |
|---|------|------|
| ~~C1~~ | ~~#105 리뷰 기록 묶음~~ **해소(#117)** — ⓐ governance 테스트 사용자 누적은 **A10(#115)이 이미 해소**(default 스위트 delta 0 판정이 governance 포함, 토큰 헬퍼도 `common::role_token` 네임스페이스 경유 — 확인만 하고 종결) ⓑ determinism in-process 한계는 `determinism.rs` 독 코멘트에 기록(프로세스 전역 상태 클래스는 in-process N-run 이 못 잡는다 — **CI/타 머신 전용 diff 는 flake 가 아니라 이 게이트의 블라인드스팟으로 읽을 것**) ⓒ VDA5050 instant action 고정 `action_id`(`IA-pause` 등)는 **실재 확인 후 발행마다 유일화**(+유일성 테스트; order 경로 `ACT-*` 는 "오더 갱신 시 동일 액션 = ID 유지" 규칙이라 불변) ⓓ 삭제 다이얼로그 닫힘 잔상 = `ConfirmDeleteDialog` 가 마지막 이름을 유지(단일 관통점이라 호출부 전체 일괄 해소) ⓔ RBAC E2E = **Operator·Manager 파라미터화 + 캔버스 Modify 프로브**(DEV 전용 훅 `__probeLayoutTest` 로 월드→화면 좌표 변환·기하 비교, **쓰기 모드 양성 대조 테스트 동반** — 프로브가 빗나가도 통과하는 공허를 막는다) | #105 → #117 |
| ~~C2~~ | ~~장기 이월 묶음~~ **해소(#117) + 큰 작업 2건 트리거 이동(Master 승인)** — ⓐ TASK-049 리뷰 노트 3건: **트립 로봇 in-flight 태스크 스윕**(begin_tick, 에너지 경로의 트립 포기와 패리티 — task_robot 핀·미션이 영구 정체하지 않는다, 단위 테스트 동반) · interrupt `send().await` → **`send_timeout` 1s**(포화 Actor 가 호출 루프를 물고 늘어지지 않는다) · 고배율 rate 1ms hot-loop → **틱 배치**(슬립 바닥 10ms, 가속은 "덜 자기"가 아니라 **한 번 깨서 여러 틱**) ⓑ fleet e2e 헬퍼 추출(`scripted_robot`·`PortHandles::{started,completed,first_dispatched,pause_count}`·`sim_cfg`/`register_sim` — determinism.rs 는 #115 의 의도적 독립 유지) ⓒ TASK-130 struct de-sim: **`SimAdapter`→`StubAdapter` · `SimRobot`→`StubRobot`** 전소비처 10파일(당시 기록 보존), 거취 재결정만 TASK-052+ 트리거 잔존. **TASK-134 고급 traffic → B15 · TASK-104 실드라이버 후속 → B2 병합** | my_state → #117 |
| ~~C3~~ | ~~#097 리뷰 백로그 잔존~~ **해소(#117) + 2건 트리거 이동** — 실사부터 다시 했다(#097 이후 2단 개편·공통화로 지형이 변해 있었다): ⓐ MasterFormDialog 래퍼는 **9/11 이미 흡수돼 있었고** 잔여 `SolutionsView` 1건 교체로 완결 ⓑ CrudTable **제네릭화**(`rows: readonly T[]` — 이중캐스트 **12곳 → 0**, 캐스트는 컴포넌트 내부 1곳으로) ⓒ EditStep 동명 인터페이스 분리(`SkeletonStep` ↔ `InstructionEditStep`) ⓓ chip 공용화(`components/chips.ts` 신설 — `normalizeChips` 이주 + `booleanStateChip`; i18n 키·`isJsonObjectString` 중복은 이미 해소돼 있었음) ⓔ 경로 타입 **부분 조치**: `CrudResource` 유니온(12 세그먼트) — #097 A1(오타 경로가 런타임 404 로만 드러남) 재발 클래스를 `useCrudResource` 에서 컴파일 차단. **임시 경로 20여 곳의 전면 paths 코드젠 전환은 미착수로 기록** ⓕ **서버 CRUD 스캐폴드 = no-action 종결**: 공용 기계(페이지네이션·ETag·TOCTOU 술어)는 이미 `page.rs`, 잔여 반복은 엔티티 고유 SQL·타입 선언뿐이고 순수 CRUD 형태는 ~4개(나머지는 가드·논리삭제·검증으로 분화) — 매크로화는 가치보다 비용(디버깅·opt-out 드리프트)이 크다 ⓖ **DTO 접미사(D2) → B16 이동**(서버 utoipa 스키마 개명 + 재코드젠 동반이라 클라 단독 불가) ⓗ 2차 시안 트리는 **소진 대상이 아니었다**(§13 JIT 원칙 — 착수 직전에만 제작) **→ B17 이동** | #097 → #117 |

**✅ 완료(#116) — Storybook 은퇴(ADR-032).** Master 가 "이제 사용 안 하게 된 것 같은데 확인해 보자" → 실사 → "불필요한 스토리북은 은퇴시키자".

**① Master 가 먼저 알아챘다.** AI 는 직전 세션까지 **`vitest 131`** 을 아무 의심 없이 보고했고, 그 131 이 **무엇의 합인지 물은 적이 없었다** — 실사해 보니 **unit 118 + storybook 13** 이었다.
**② 값을 못 하는데 게이트로는 돌고 있었다.** 스토리 **5파일/13개**(`play`·단언 **0**, 렌더 스모크), 커버리지 **56 컴포넌트 중 5**, #109 이후 신설 표면(MasterDetailShell·EmptyState·LayoutCanvas·기준정보 9뷰·RobotPopup·OperationsPanel)은 **스토리 0**. 그런데 `vite.config` 의 `storybook` vitest 프로젝트가 실 Chromium 을 쓰는 탓에 **CI 가 매 실행 Chromium 을 설치**하고 있었다.
**③ 결정의 수명이 다한 이유(Master 진술).** 최초 채택(#007~#008)은 **Claude Design 이 없던 시절**이라 코드 카탈로그가 AI 와 시안을 주고받는 유일한 표면이었다. 출시 후 병행(Design + Storybook 역연동)을 AI 가 권고해 채택했으나(`design_decisions` §13 기준 ②) **실행되지 않았다** — 이 프로젝트의 UI 결함이 #109~#111 이 보여 주듯 **격리에서 보이지 않는 종류**(실 데이터 결선·배치 기하·맵 피처 유실·401·소켓 수명)라 검증 무게가 실앱 E2E 로 옮겨 갔기 때문이다.
**④ 결합점 0 이라 깨끗하게 빠졌다.** `src/` 의 storybook import 0건 · preview 는 앱 자산을 **단방향** 참조 · `@vitest/browser-playwright` 는 storybook 전용(E2E 는 `@playwright/test`) → **앱 무영향**. 부수 발견 = `@storybook/addon-themes` 가 **`dependencies`(프로덕션 목록)에 오배치**.
**⑤ ignore 를 걷어내자 잔재가 드러났다(실행이 잡은 것).** eslint 가 갑자기 **에러 13건** — 코드가 아니라 디스크의 **`client/storybook-static/`(9.8 MB, 07-14 빌드 산출물)**, `.gitignore` + eslint ignore **두 겹이 덮고 있었다**. #114 가 `target/debug/` 구 바이너리를 지운 것과 같은 클래스. **교훈: ignore 는 "없음"을 뜻하지 않는다** — 은퇴 목록에는 그동안 ignore 가 가리던 산출물도 넣는다.
**⑥ 죽은 코드가 딸려 나왔다.** `theme.ts` 기본 내보내기 `probeTheme` 의 **유일한 소비처가 `.storybook/preview.ts`** 였다(앱은 `createAppTheme`). 주석 *"Storybook 등 하위호환용"* 은 사실 **"Storybook 전용"** 이었다 → 제거.
**⑦ 설계 근거 하나가 소멸했다.** #114 가 미니맵 상태를 `uiSlice` 에 안 둔 근거로 *"Storybook preview 에 Provider 가 없다"* 를 인용했었다. 전제는 사라졌고 **결정은 다른 근거(leaf 캔버스·소비처 1곳)로 유지**하되 주석에 소멸을 명시. **안 쓰는 도구가 아키텍처 논거로 인용되던 상태**가 끝났다.
**⑧ 문서는 두 갈래(#114 교훈).** 정정 = `tech_stack` 행 교체(디자인 협업 Storybook → **UI 검증 표면 Playwright**) · MS-007 개요 방식 전환 박스 · `verification_evidence` **EV-004 = Superseded**(삭제 아님) + **EV-007 신설**(실앱 E2E 48). 보존 = TASK-057 Done 셀 · task_registry #076 셀 · `design_decisions` §13 · `deliverable_plan` · 세션 로그 · archive.
**⚠ 보고 숫자 변경**: **`vitest 131` → `118`**. 131 = unit 118 + storybook 13 이었으므로 **회귀가 아니다**.
**⚠ 잃은 것(기록)**: 접근성 자동 점검 표면(`addon-a11y`, 강제되지 않던 상태)이 **0** 이 됐다. 현재는 E2E 역할 기반 셀렉터 + 리뷰가 실질적으로 지킨다. **재도입 트리거** = 디자인 시스템 외부 배포 · 접근성 자동 게이트 결정(ADR-032).
**검증**: tsc `-b --force` **0** · eslint **0 error**(warning 1 = 기존) · **vitest 118** · `npm run build` 통과 · **E2E 48/48**(실 `solution-serve-test` + vite). 의존성 **113 패키지 제거**. 커밋 `6f502da`.

**✅ 완료(#115) — 이월 A10 · A9 해소 + 측위 프로파일 B14 이관 + `storages/` 재편.** "지시만 하면 착수" 목록이 **비었다**.

**〔측위 프로파일 — 논의 후 이월〕**
**① 실사가 전건을 정정했다.** Master 관측("core 에 node/link/port 가 안 보인다")을 확인했더니 `core/probe-world/src/entity.rs` 에 `RouteNode`·`RouteLink`·`Anchor`·`Zone`·`Equipment`·`RouteGraph` 가 **전부 있었다**(열어 두신 `world_pack.rs` 는 팩/매니페스트라 안 보이는 게 맞다). 반대로 Master 의 **추론은 정확**했다 — 정합 아티팩트의 실체는 "제어점의 CAD 좌표 ↔ 로봇 보고 좌표 M샘플 평균" 대응 표이고 ADR-027 §2 와 일치한다.
**② AI 판단 오류 1건 — "막혔다"가 틀렸다.** AI 는 "sim 이 접지 진실을 알아 정합이 항등이므로 검증 경로가 닫혔다"고 했는데, Master 지적대로 **시뮬레이터에 측위 오차·누적 드리프트 모델을 넣으면** 실로봇 없이 전 구간이 검증된다. sim 이 접지 진실을 아는 것은 **도메인의 제약이 아니라 현재 sim 구현의 성질**이다. #114 가 `localized` 를 sim 에서 뒤집어 검증한 것의 일반화인데 AI 가 그것을 일반화하지 못했다. **이 정정이 등재 문구를 바꿨다** — 트리거를 "첫 실어댑터"로만 적었으면 잘못된 자물쇠가 된다(B14 트리거 = 둘 중 먼저 오는 쪽).
**③ 미루는 근거.** 지금 만들면 아무것도 읽지 않는 화면 1개 + 채울 일 없는 FK 1개가 생기고, 실제 프로파일 두세 개를 보기 전에 스키마가 다시 정해질 공산이 크다. "빈 클래스 선점"은 더 나쁘다 — ADR-031 이 이미 모양을 기록했고, 소비처 없는 타입은 **검증을 늘리지 않으면서 관성만** 만든다.

**〔A10 — Rust 통합 스위트〕**
**① 범위를 숫자로 잡았다.** 2회 연속 delta 로 **멱등 시드 8행**(누수 아님)과 **진짜 누수 16행 + audit 29**를 분리했다.
**② 축이 둘이고 독립이라 둘 다 걸었다.** 격리 = `TEST_DATABASE_URL` 이 이미 독립 변수였고 가리키는 곳만 개발 DB 였다 → **`probe_solution_test`**(코드 변경 0). 회수 = **픽스처 진입 시**. Rust 엔 async Drop 이 없어 패닉한 테스트는 후행 정리에 도달하지 못하고, teardown 기반 정리는 **실패한 실행에서만 정확히 샌다**.
**③ 구조로 막았다.** `common::name(tag)` 가 **`t-<suite>-…`** 를 찍고 `SUITE = env!("CARGO_CRATE_NAME")` 이라 바이너리마다 자동으로 갈린다 — 회수 범위와 생성 범위가 **정의상 일치**한다. 바이너리들이 한 DB 를 공유하며 동시 실행되므로 더 넓게 지우면 **형제 스위트의 살아 있는 픽스처를 지운다**.
**④ 최대 누수가 예상과 달랐다.** `audit_log` +29 가 가장 컸고 그 행 주인은 **고정 시드 사용자**였다 → 시드까지 `stable_name` 으로 네임스페이스에 넣어야 회수됐다.
**⑤ 실행이 잡은 것 2건**: ⓐ 전 테이블이 `name` 인 줄 알았으나 **개체는 `serial_number`**(42703 으로 터짐) ⓑ **깨끗한 DB 가 잠복 순서 의존을 드러냈다** — `admin_user_id` 가 시드를 보장하지 않고 조회만 했는데 **이전 실행이 남긴 행**이 그 구멍을 메우고 있었다.
**판정**: default 3회 · feature 2회 연속 **19테이블 delta 0** · 개발 DB 무변경 · 잔재 36건 청소 후 세션 시작 스냅샷 복원.

**〔A9 — E2E 화면 결정론〕**
**① AI 가 B 를 비권장했다가 정정했다.** 반대 근거(크래시가 남긴 고정 이름이 409 를 낸다)는 **A10 에서 이미 푼 문제**였고, B 의 값(**스크린샷 비교의 전제**)도 과소평가했다. Master 질문에 정정하고 A → 검증 → B 순으로 진행.
**② A = 고정 시드.** setup 을 `auth → seed → chromium` 으로 확장, 타임스탬프 없는 데이터셋을 **멱등** 생성(조회 후 없을 때만 — **갱신은 안 한다**, 갱신하면 사람이 만져 둔 상태를 매번 되돌린다). 접두사 **`demo-`**: `e2e-` 를 쓰면 정리가 곧 **시드 파괴**다.
**③ 실사가 실결함 1건.** `master-layout.spec.ts` 가 여섯 뷰에서 그리드 **첫 행**을 잡았다 — 통과 이유는 이 머신에 마침 행이 있어서였고, 뷰가 비면 **조용히 skip** 되어 회귀를 놓친다. 즉 **데이터가 테스트 결과를 정했다**.
**④ B = 이름 고정.** `Date.now()` 전건 제거(12 spec · 29곳 → 0), 409 는 **`Cleanup.reclaim()`** 으로 해소. 이름은 **spec 마다 유일**하게(A10 과 같은 교훈 — `solutions` 와 `backgrounds` 가 둘 다 `e2e-bg` 를 차지할 뻔했다).
**⑤ 남은 것(범위 밖, 기록)**: 실행 간 개발 DB delta 는 **`audit_log` +17** 하나 — `admin` 행위의 감사 기록이라 사용자 삭제로 회수되지 않는다. #113 의 "16개 테이블 delta 0" 이 19개 중 16개였던 이유다.

**〔`storages/` 재편 — Master 지시〕** `map-storage/`·`ota-storage/` → **`storages/map/`·`storages/ota/`**(환경변수 이름 유지, 기본값만 이동). **딸려 온 것**: `storage_path` 가 DB 에 **루트 포함 전체 경로**로 저장돼 **7행 재작성**이 필요했다 — `config.rs` 주석은 정반대("루트를 바꿔도 로컬 변경")를 적고 있었고, 이 비용은 B10 에 등재했다. 검증은 실서버로: 타일 핸들러가 **파일 부재를 빈 투명 PNG 로 조용히 대체**하므로 200 은 증명이 아니다 → 환경변수 **없이** 기동해 타일 **md5 동일**(빈 PNG 아님) + `deploy` 200(저장 파일 재읽기 + SHA-256 + Ed25519 재검증).

**커밋 5건 전량 푸시**(`92b4318` storages · `fe0df9f` A10 · `a72296a` 기록 · `74cebb0` A9 · `63c5eb4` 기록 — `origin/develop` HEAD = `63c5eb4`).

**검증**: fmt · clippy `-D warnings` **워크스페이스 + 양쪽 feature 구성** · **cargo test --workspace 1876** · solution **139**(default) / **146**(feature) · tsc `--force` · eslint **0 error** · **vitest 131** · **E2E 48**(47 + seed).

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
