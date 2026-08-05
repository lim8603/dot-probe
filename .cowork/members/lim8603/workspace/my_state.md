# My State — lim8603

> 개인 작업 상태 인덱스 — 내 세션의 AI가 가장 먼저 읽는 개인 문서. **현재 + 포인터만 유지**한다. 과거 세션 누적분은 [state_archive.md](../../../06_evolution/state_archive.md) `## my_state.md 이관분` 참조.

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 이름 | lim8603 |
| 역할 (Role ID) | Master (프로젝트 오너) |
| 활성 Milestone | **MS-008 — In Progress** (MS-007 병행) — **#138**: **아이콘 체계 단일화 + ADR-045(라이선스·공개 형상) + CI 정책 개정 + 디자인 채널 전환.** `icons.ts` **배럴**이 변형·글리프의 단일 출처(배럴 밖 직접 임포트 **0건**) → 대응표 19항 전건 적용이 **한 커밋**. 「가상 로봇」=**`Navigation`(채움)** — 디자인이 두 SVG path 대조로 `NearMe` 와 다른 도형임을 확인하고 시안 케이스를 맵 `navArrow` path 로 교체. **ADR-045 Accepted** = **AGPL-3.0-or-later + 상용 이중 · 두 리포**(현행은 Prior IP 증거로 영구 비공개), **실행은 1.0.0**(Master). **CI 소진 확인** — 사용 지표의 759 는 **실측 분**, 청구는 배수 적용분 **~2,031/2,000**(macOS = 벽시계 13% · **청구 절반**). 오늘의 축 = **선언은 효과가 아니다, 세 번**(지워진 글리프를 가리킨 주석 · "여유 있다"로 고쳐 쓴 직후의 소진 · *"§7 교체했다"* 는 답변과 그대로인 파일). 커밋 24건 푸시 · 미푸시 0. **다음(#139) = Master 지시.** 〔직전 #137〕 **한국어 어휘 관통 + 시뮬레이션 라벨 확정** — 페이로드→운반물 · 장비→설비 · SW 패키지→소프트웨어 · SideNav = 가상 오더/로봇/환경(접힘 시 라벨이 혼자 서야 한다는 근거). 식별자 0건 변경. E2E 68/68. 〔직전 #136〕 **B36 종결(ADR-044 Accepted) + 전수 현황판 신설 + 원장 정합 정리 — 코드 변경 0.** 기본 브랜치를 `develop` 으로 옮기고 **main 은 1.0.0 예약석으로 비워 둔다**(Master 방침이 AI 원안을 기각 — *채워서*가 아니라 *비워서* 예약하는 편이 정확하다). 9/1 리셋과 동시에 ADR-040 야간 스캔이 처음 발화. **전수 실측** = TASK 원장 **184** · 완료율 **61%** · **남은 69건 + 이월 대기 33건**, 네 전선 중 ④(25건)는 전량 `Could`·특수 기구라 **1.0.0 을 ①+②로 잡으면 37건**. **원장 stale 10건 정정**(TASK-103S 중복 행 · TASK-081 umbrella · intent MS 매핑 3 · milestone 범위 8건 · 활성 Task 표 11행 · R1 하베스트 …). **MS-006 재계획안** = TASK-053 을 세 갈래로 분해(Redis 종결 · File SSOT → **B29 C6 규제 축으로** · TimescaleDB 는 프레임 아닌 **이벤트** 인덱스로), TASK-054 는 **개명**(Run Reproduction — 「Replay」가 두 가지를 가리켰다). **storages 수명 정책 판정** — 넷 중 둘만 자동(rewind 24h · staging TTL+매시 janitor)이고 **maps·ota 는 DB 연동뿐** → 고아 40개 회수(927→527 파일) + **B39 등재**. **다음(#137) = Master 지시.** 〔직전 #135〕 **TASK-158 시뮬레이션 작업 도메인 ⓪~④ 한 세션 완주 — ADR-043 Accepted · B33 ⓐ 종결 · 예약 편집(#132 지적) 해소.** 300대 스트레스 + 계약 대조 브리핑 → Master 4건 승인(파일 폴백 강등 · `FLEET_MAX_LIVE_ORDERS` 승격 · `probe.ordersim` 신설 · 잡 N:1+활성 1). 재현 = **(seed, snapshot_hash)**. 〔구현〕 ① 도메인+API(0028 · 부분 유니크 활성 1 · 읽기까지 Dev/Admin · 전 변이 audit) ② `SyncSimulation`(order-sim 첫 gRPC 서버 · 결속>해시 · rebase 무버스트 · 순서 보존 해시) ③ 클라 편집 표면(인덱스+이름 매칭 · 결속 시만 · steps 원본 운반) ④ 마감. 〔실환경〕 mTLS 14단계 + 브라우저 9단계 — **편집→반영 재시작 0회** · 실기동이 결함 1건 적발(`/state` 까지 mTLS 요구 → 스트립). 게이트 = solution 21스위트 · order-sim 43 · clippy 0 · vitest **195** · **E2E 68/68** · 커밋 9건. **다음(#136) = Master 지시 · B36 판단 대기.** 〔직전 #134〕 TASK-157 되감기 재생기 완주(ADR-042 Accepted · 114 ms · 278 KB). 〔직전 #133〕 5건 처리 + CI 정산. 〔#132 이하〕 → [state_archive.md](../../../06_evolution/state_archive.md) `#135 마무리 하베스트 이관분` (R1) |
| 마지막 갱신일 | 2026-08-05 (#138 마감) |
| 참조 세션 로그 | session_2026-08-05_004.md (#138) |

---

## 현재 담당 작업

> 활성/근시일 Task만. 완료 Task 상세는 `04_implementation/task_registry.md` + [state_archive.md](../../../06_evolution/state_archive.md).

| Task ID | 제목 | 관련 Milestone | 상태 | 블로커 |
|---------|------|----------------|------|--------|
| **TASK-059** | **레이아웃 편집기 (배경 핀 + 오버레이 편집)** | MS-007 | **In Progress — 059A·059B-A·059B-B + 스트림 B 심화 D1~D4 Done (#099·#100·#107·#108)** · 잔여=PDF 임포트(배포 형상 결정 선행)·벽 통과 링크 검출·오브젝트 스토리지 — 전부 트리거 대기 · 상세=[tasks/TASK-059.md](../../../04_implementation/tasks/TASK-059.md) | 없음 |
| **TASK-060** | **관제 뷰 (실시간 맵 · 운영현황 · Live Rewind)** | MS-007 | **In Progress — 상세 tracer Done (#109) + 시안 정합·맵 렌더 복원 (#110)** · Live Rewind Done (#119) · **KPI/알람 스트립 Done (#122)** · 잔여 = 오더/미션 다이얼로그(계약 부재) · 복수 라이브(= Solution↔Fleet 라이프사이클, #122 실사) · WebRTC = project_state §이월 B11 | 없음 |
| **TASK-066** | **servers/order-sim (오더 시뮬레이션)** | MS-008 | **In Progress** — 슬라이스 ①~②-b2 + 시뮬레이션 작업 도메인(ADR-043, #135) Done · 잔여 = 발행 모드 B 확산(**B24-원안** 어휘 통일 동반) · **B21 환경 결함 주입**(예약 편집 표면이 전제를 채웠다) | 없음 |
| **TASK-152** | **ports API 표면 경화 (ADR-019 §4 이행 장치)** | MS-011 | **In Progress** — ①~④ Done (#104) · **⑤ 분리 이월** | 첫 실어댑터 착수 전 |
| TASK-058E | 솔루션 라이프사이클 뷰 | MS-007 | Planned — MS-007 잔여 중 가장 앞(목록/상세 탭 · Promotion Gate · clone · J2 시안) | 없음 |
| TASK-129 | SimulatorControlPort (Solution↔Simulator 관리 평면) | MS-006 | Planned — **⚠ 형태 재고(#136)**: ADR-043/TASK-158 이 *"Solution DB = 설정 SSOT + 스냅샷·해시 push"* 관용구를 실증했다. 새 포트 신설 vs **그 관용구의 두 번째 소비자** | TASK-052/087/016 |
| TASK-156 | 로봇↔CAD 프레임 정합 (N-점 SE(2) 강체변환) | MS-012 | Planned (#106 신설, ADR-027 · 저장 키는 ADR-031 로 정정) | **이월 B14 트리거** — sim 측위 오차 모델 또는 첫 실어댑터 |

> **#136 정정** — `TASK-058`(**Done #111**)과 `TASK-130`(**Done #117**)이 이 표에만 활성으로 남아 있었다(원장 `task_registry.md` 는 둘 다 Done). 완료분 SSOT 는 원장이므로 이 표에서 퇴장. 진행 중 4건(059·060·066·152)과 근시일 3건만 남긴다. 전수 현황 = [work_status_snapshot.md](../../../06_evolution/work_status_snapshot.md).

- **직전 완료(요약):** MS-005(TASK-044~051+104) · MS-003(TASK-014~019) · MS-010(TASK-081~089+107~110) · MS-004 Infra(TASK-123A~H). 각 상세는 task_registry / state_archive.

---

## 오늘의 세션 Intent

> 최근 세션만. #001~#067 전체 이력은 [state_archive.md](../../../06_evolution/state_archive.md) `오늘의 세션 Intent`.

| 세션 | 날짜 | 세션 Intent | 대상 | 결과 |
|------|------|------------|------|------|
| **#138** | 2026-08-05 | **#137 잔여 종결 + 아이콘 체계 단일화 + 라이선스 결정 + 채널 전환** — 브리핑 → Master 지시 0번(잔여) → 아이콘 변형 통일 위임 → 라이선스 논의 → 디자인 회신 반영 → 마무리 | 시안 11/11 · `icons.ts` 배럴 · 대응표 19항 · ADR-045 · CI 정책 · `design-context.md` | **Done.** 배럴 밖 직접 임포트 **0건** · 글리프 12건 교체가 한 커밋 · 「가상 로봇」=`Navigation`(채움, 맵 마커와 동일 도형) · **ADR-045 Accepted**(AGPL+상용 이중 · 두 리포, 실행 1.0.0) · **CI 소진 실측**(759=실측분, 청구 ~2,031) · tsc 0 · lint 0 · vitest **195** · 육안 확인 · 커밋 24건 · 미푸시 0. ⚠ E2E 68 미실행(아이콘 변형만) |
| **#137** | 2026-08-05 | **한국어 어휘 관통 + 시뮬레이션 라벨 확정** — 사이드바 라벨 하나에서 시작해 화면 문자열 축 전체로 | 화면 문자열 · 캐노니컬 · 소스 주석 · E2E spec | **Done.** 페이로드→운반물 · 장비→설비 · SW 패키지→소프트웨어 · SideNav = 가상 오더/로봇/환경(**접힘 시 라벨이 혼자 서야 한다**가 근거). 식별자·라우트·권한 키·i18n 키 **0건** 변경. B11 stale 정정 · B24 완결 · ia_map 파킹(#084~) 해소. tsc 0 · vitest 195 · **E2E 68/68** · 커밋 14건 |
| **#136** | 2026-08-05 | **B36 종결 + 전수 현황 파악 + 원장 정합 정리**(코드 변경 0) — 브리핑 → **B36 지시** → 실사(스케줄 런 0건 · 브랜치 보호 **403** · CI 마지막 red) → 구조 그림 + 선택지 4 + 권고 → **Master 방침이 AI 원안 기각**(*"1.0.0 이 첫 main"* — 채우지 말고 **비워서** 예약) → 기본 브랜치 `develop` 전환 + **ADR-044** → **Master 지시 = 전수 현황판** → 원장 4종 파싱·집계(상태 문자열 50여 변형 정규화) → **stale 10건 적발·정정** → **TASK-053 재계획 질의 → 서브에이전트 코드 실사** → 세 계층 분해안 + **TASK-054 개명** → **Master 질의 = storages 수명 정책** → 정책 4종 판정 + **고아 40개 정리** + **B39 등재** | `.cowork` 전반(ADR-044 · adr_registry · intent_registry · milestone_registry · task_registry · MS-006 · project_state · state_archive · **work_status_snapshot 신설**) · 〔저장소 설정〕 기본 브랜치 · 〔디스크〕 storages/map 고아 회수 | **Done** — 코드 변경 0 · 커밋 6건 · 정정 10건(TASK-103S 중복 · TASK-081 umbrella · intent MS 매핑 3 · 활성 요약 · milestone 범위 8건 · 활성 Task 표 11행 · R1 하베스트 · my_state 2건) · 고아 정리 927→527 파일 |
| **#135** | 2026-08-05 | **TASK-158 전 슬라이스 완주** — 브리핑 → Master 지시(300대 가정 계약 재평가) → ⓪ 실사(Schedule 전수 · E2E 는 /state 가로챔 · `probe.simulation` 은 로봇 시뮬 선점 · `FLEET_MAX_LIVE_ORDERS` 는 ADR-034 명명 선재) → 구조 브리핑(컴포넌트+시퀀스+선례 대응) → **4건 승인** → ① 구현(authz_sweep 이 미등재 8건 적발 — 설계대로) → ② SyncSimulation(mTLS 14단계 실환경 — 결함 1건 적발·수정) → ③ 편집 표면(시안 DesignSync 페치 → 계약 있는 부분만 · 브라우저 9단계) → ④ 마감(ADR-043 **Accepted**). 중간 질의 2건 = 시안 사본 린터 진단 2원(내장 CSS 224 + webhint 500+) 차단 — **Master 종결**(*"사본이면 고칠 대상이 아니네"*) | proto(ordersim 신설)+order-sim(lib·serve)+fleet(가드 승격)+solution(0028·simulation_jobs·ordersim_client·solutions·auth·app·openapi)+client(useScenario·ReservationDialog·뷰·로케일 3)+e2e+deploy/README+.cowork+IDE 설정 | **Done** — solution 21스위트 · order-sim 43 · clippy 0(workspace `-D warnings`) · vitest **195** · **E2E 68/68** · 실환경 mTLS 14 + 브라우저 9(재시작 0회) · 커밋 9건 |
| **#134** | 2026-08-04~05 | **TASK-157 되감기 재생기 전 슬라이스** — 브리핑 → Master 선택(TASK-157) → ⓪ 실사에서 **계획서 진단 정정**(220 = live 적체 200 + 종결 캡 20 — 두 상수의 합) → 범위 질문이 **Master 피드백 3연속**을 부름(*"구조적으로 해결하자는데 또 다이어트" · "패키지·시퀀스 다이어그램은 전혀 말 안 하고" · "진작 이렇게 먼저"*) → **구조 브리핑**(컴포넌트+시퀀스 2종+선례 대응, Mermaid) → 승인 → ① 녹화기(R1 컴파일 확인 → recorder.rs → 실기동 회전·입양 실증) → ② 재생 API(mcap `Summary`/`stream_chunk`/sans-IO 풋터 리더 조립 · run 그룹 · 전송 압축) → ③ 클라 재생기(manifest 진입 · 창 버퍼 · 프리페치 · 구 `/rewind` 소거 · MAXLEN 축소 · `REWIND_WINDOW_MIN` 은퇴) → **수락 실측**(실스택 브라우저 Playwright — vite env·포트 함정 2건 처리) → ④ 마감(ADR-042 **Accepted** · B35 종결 · B38 신설 · 기술문서 재작성 — Master 지시로 조사 메모 → 구조·구현·검증 문서 전환) | Cargo(mcap·tower-http) · fleet 서버 7파일(recorder.rs·replay.rs 신설) · openapi+codegen · client 8파일 · e2e 2 · deploy/README · docs/research 1 · .cowork(ADR-042·registry 2·TASK-157·project_state·이월 표) | **Done** — fleet(serve) **193**/0 · clippy 0(workspace `-D warnings`) · vitest **192** · eslint 0 err · **E2E 66/66** · 진입 **114 ms** · 전송 **278 KB** · ~1.3 MB/h · Foxglove 육안 ✅ · 커밋 8건 |
| — | — | 이전 세션(#133) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#136 마무리 하베스트 이관분` (R1 — 최근 3세션 = #136·#135·#134) | — | — |
| — | — | 이전 세션(#132) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#135 마무리 하베스트 이관분` (R1 — 최근 3세션 = #135·#134·#133) | — | — |
| — | — | 이전 세션(#131·#130) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#134 마무리 하베스트 이관분` (R1 — 최근 3세션 = #134·#133·#132) | — | — |
| — | — | 이전 세션(#129~#124) 요약 = [state_archive.md](../../../06_evolution/state_archive.md) `#133 마무리 하베스트 이관분` (R1 — 표 원문의 SSOT 는 각 세션 로그·git 이력) | — | — |
| — | — | 이전 세션(#123) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#126 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#122) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#125 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#121) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#124 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#120) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#123 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#119 · #118) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#122 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#117) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#120 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#116) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#119 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#112-B~#106) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#117 이관분` (R1 하베스트) | — | — |
| — | — | 이전 세션(#105~#095) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#108 이관분`·`#107 이관분` (R1 하베스트) | — | — |
| — | — | 이전 세션(#104~#097) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#107 이관분` (R1 하베스트) | — | — |

---

## 다음 시작점

> 단일 SSOT = `project_state.md` §다음 시작점(#139). 아래는 요약.

**#139 = Master 지시 대기.** #138 잔여는 전부 트리거 대기이거나 1.0.0 예약이다.

후보 = **B11 관제 심화**(오더/미션 다이얼로그 — 오더 축이 섰다) · **B21 결함 주입**(예약 편집 표면 선재) · **B15 고급 traffic**(경합 부하 전제 충족) · **B39 고아 회수 구조화**(정리는 #136 에 했으나 구조는 그대로). **착수 시 첫 출력 = 구조 그림**(메모리 `structure-before-details`).

〔#138 이 남긴 것〕 **[1.0.0 예약]** ADR-045 실행 6건 — LICENSE·메타데이터 **AGPL** 전환 · **새 공개 리포**(`.cowork/` 제외) · `COMMERCIAL-LICENSE.md`(**없으면 이중 라이선스가 화면에 존재하지 않는다**) · NOTICE · **CLA**(공개 리포에서만 가능 — Free+Private 은 브랜치 보호 403 · **`Do not allow bypassing` 이 나머지를 지탱**) · 유래 표기. ⚠ **현행 리포 삭제 금지**(첫 커밋이 입사보다 3.7개월 앞선 것이 Prior IP 증거). **[1.0.0 전]** **B41 플러그인 경계 = 라이선스 효력**(Rust 정적 링크는 파생물 · 별도 프로세스 gRPC/MQTT 는 다투기 쉽다 → **아키텍처가 곧 수익 모델**) · **Pretendard 거취**(#133 이 *"선언만 있고 로드된 적 없다"* 로 판정 — 안 실으면 빼는 게 맞다) · **직무발명 경계 문서화가 공개보다 먼저**. **[대기]** **B42** icon-map §9 이름 확정(디자인) · **E2E 68 미실행**(다음 코드 푸시에 동반) · **CI 소진**(리셋 전까지 없음 · 줄일 자리는 **macOS 레그가 첫 후보** — 벽시계 13%, 청구 50%).

〔#138 환경 메모〕 아이콘은 **`client/src/components/icons.ts` 배럴만 고친다** — 앱의 어떤 파일도 `@mui/icons-material` 을 직접 임포트하지 않는다(실측 0건). 디자인 질의는 **`design-context.md` 단일 채널**(정본 = 캔버스 projectId `84e1f033-ee53-409c-993d-cc364d666311`, **고칠 땐 `get_file` 로 먼저 받아 얹어 쓴다** · `finalize_plan` 은 `deletes` 를 빈 배열이라도 요구).

**전수 현황(#136 실측)** — TASK 원장 **184**(Done 109 · Planned 65 · 진행 4 · Cancelled 4 · Decomposed 2) · 유효 178 중 **완료율 61%** · **남은 작업 69건 + 이월 트리거 대기 33건**. 네 전선 = ① MS-007·008 (14) ② MS-004·005·011 (23) ③ MS-006 (7) ④ MS-009·012·013 (25, 전량 `Could`·특수 기구). **1.0.0 을 ①+②로 잡으면 37건.** 상세 = [work_status_snapshot.md](../../../06_evolution/work_status_snapshot.md).

**⚠ CI 쿼터 소진(9/1 리셋)** — 전 푸시 head `[skip ci]` · 로컬 게이트 대체 · 리셋 후 첫 푸시는 CI 회수. ~~B36 Master 판단 대기~~ **종결(#136, ADR-044)** — 기본 브랜치 = `develop`, main 은 1.0.0 예약석. 9/1 리셋과 동시에 ADR-040 야간 스캔이 처음 발화한다.

**환경 메모(#129 신설)**: 로컬 서버 기동에 **`insecure-plaintext` feature 가 필요하다** — 없으면 *"PROBE_TLS_CERT and PROBE_TLS_KEY must be set"* 로 기동을 거부한다(의도된 fail-closed). 기동 명령 원문 = `deploy/README.md` §Transport security. 인증서는 `cargo run -p probe-tls --bin probe-cert-issue -- --out deploy/certs --host …`.

**Master 확인 대기 3건** — ⓐ `RobotConfig.capability_params` 를 이어갈지(양쪽 미소비, 패턴 #9) ⓑ 보안 조사 §6 미확인 5건 ⓒ **HC-2026-08-02-001 제품 보안 연락처**(#129 — 트리거 = 출시).

**환경 메모(#128 신설)**: **`cargo fmt --all` 은 정상 운영 절차다**(로컬 rustfmt = 핀된 1.96.0 = CI 가 요구하는 정본). 그리고 **푸시 후 `gh run list --branch develop` 로 결론까지 확인한다** — 로컬 게이트 그린은 CI 그린과 다른 문장이고, #128 이전 2주간 그 차이가 보이지 않았다. (쿼터 소진 중엔 "미발화 확인"이 그 자리다.)

**②-b2 잔여(트리거 대기)** = **작업양식 id 참조**(`job_templates` 는 Solution DB → **B12 라이프사이클 뒤**) · `PackRef` 스텝(MS-008 대기). **대기** = B26(소재 판정) · B27(현장 발원 오더). **#126 이 연 설계 안건 2건** — ⓐ 운반물 레퍼런스의 요구 능력 축(Master F-01) ⓑ `extra_json` 영속·조회(그 능력이 저장하라는 것만).

**〔완료됨 블록 이관〕** #129 B29 · #128 B12 · #127 관통 검증 · #124 슬라이스 ② 계획 원문 → [state_archive.md](../../../06_evolution/state_archive.md) `#134 마무리 하베스트 이관분`.

**환경(#114 갱신 — 바이너리 이름이 전부 바뀌었다)**: `<서버>-<동사>`. E2E 는 `--bin solution-serve-test --features test-support` · 출하는 `--bin solution-serve` · `--bin solution-migrate` / `--bin solution-openapi` · `fleet-serve` 는 `--features serve` · robot 은 `robot-serve`. 구 이름은 없고 `target/debug/` 잔여 산출물도 지웠다. 서버 통합 테스트는 `TEST_DATABASE_URL` + `PROBE_REQUIRE_DB=1` · 관제 시드 실측에는 `SIM-01`/`SIM-02` 로봇 개체 필요(등록 완료). **함정**: `npm run dev` 는 5173 이 물려 있으면 말없이 5174·5175 로 올라가고 Playwright 는 5173 만 본다 — 기동 전 `netstat -ano | grep :517` 로 이전 세션 vite 를 확인해 죽인다(#114 실측).

## 최근 결정/작업 메모

> 최근만. #061~#031 상세는 [state_archive.md](../../../06_evolution/state_archive.md) `최근 결정/작업 메모`.

- **#135 (2026-08-05)**: **TASK-158 완주 — ADR-043 Accepted, 커밋 9건.** **교훈 4건**: ① **스케일 가정은 계약의 판정 기준이 된다** — "300대" 한 마디가 도메인(스케일 프리)과 그 아래층(인테이크 상수·프레임 계약)을 갈랐고, 하드코딩 200 이 로봇 수보다 작은 가드라는 것은 상수의 주석이 스스로 경고한 실패 모드였다. ② **편집이 런타임에 닿으면 재현성이 시간축을 얻는다** — "같은 시드·같은 예약"의 예약이 시점 함수가 되므로, 적용 시점 규칙(다음 발행 판정부터)과 발행 저널의 유효 해시 기록이 계약에 들어가야 BR-004 가 산다. ③ **레이트를 기동 변수에 캡처하면 sync 가 닿지 않는다** — 루프 배율·주입 다이얼이 시작값을 붙들고 있었고, 런타임 값으로 옮겨야 "다음 폴부터"가 성립한다. ④ **새 env 하나가 기존 표면의 계약을 바꿀 수 있다** — `PROBE_TLS_CLIENT_CA` 를 order-sim 에 주자 기존 `/state` HTTP 까지 클라 인증서를 요구했다(콘솔은 제시 불가). 게이트 전량 그린에서 실기동만 잡는 클래스 — fleet WS 가 같은 이유로 client_ca 를 벗겨내는 선례가 이미 리포에 있었다. **부수**: authz_sweep 인벤토리가 미등재 신규 라우트 8건을 잡아 세웠다(#101 가드의 설계대로 첫 발화).
- **#134 (2026-08-04~05)**: **TASK-157 되감기 재생기 완주 — ADR-042 Accepted, 커밋 8건.** **교훈 4건**: ① **전달 순서가 내용만큼 중요하다** — 곁가지(다이어트) 실사부터 꺼냈다가 Master 지적 3연속. 설계 작업의 첫 출력은 **구조 그림**(컴포넌트·시퀀스·선례 대응)이고, 실사 발견·범위 질문은 그 그림 위에서 말한다(메모리 `structure-before-details`). ② **진단은 상수와 대조하라** — 실측 220건 = `MAX_LIVE_ORDERS`(200) + `TERMINAL_ORDER_RETENTION`(20). 구성 숫자가 상수 합과 일치하면 그 상수들이 진단이다 — 계획서 3문서(조사·ADR·TASK)가 같은 오판독을 복제하고 있었고, 코드를 연 실사가 정정했다. ③ **라이브러리의 Drop 을 확인하라** — `mcap::Writer::drop` 이 `finish()` 를 불러 "drop = 크래시" 시뮬레이션이 성립하지 않았고, 진짜 크래시 형상(풋터 없음)은 읽기가 **Err** 를 내므로 Err 를 죽은 파일로 읽으면 입양분이 재생에서 빠진다(선형 폴백). ④ **소비자가 이주하기 전에 계약을 자르지 않는다** — 구 `/rewind` 대체·MAXLEN 축소를 ②에서 하라는 계획을 ③(클라 이주와 동시)으로 미뤘다 — 인터림 UX 후퇴 없이 같은 결과. **부수**: 실측 함정 2건(vite 는 5173 점유 시 조용히 5174 로 · E2E 저장 세션은 900 s TTL).
- **#129 (2026-08-02)**: **B29 보안 축 — 슬라이스 1(ADR-040) + 슬라이스 2(ADR-041), 커밋 9건 푸시.** **교훈 6건**: ① **"권고 0건"과 "안 보고 있었다"는 다르다** — 도구를 처음 켜자 10건이 나왔다. 새 감시 축의 첫 실행은 성적표가 아니라 **기준선**이다. ② **자동 게이트는 "고쳐라"가 답이 아닌 경우 즉시 거짓말한다** — 수정본이 없는 것(`rsa`, 컴파일도 안 된다)과 하향뿐인 것(`react-router`, RSC 미사용)이 첫 실행에 이미 있었다. 게이트를 만들기 전에 **분류 단계**를 설계한다. ③ **면제는 스위치가 아니라 판정이고, 판정에는 무효화 조건이 붙는다** — *"우리는 MySQL 을 안 쓴다"* 는 영원한 사실이 아니다. ④ **내가 준 선택지의 전제가 틀릴 수 있다** — *"GitHub 비공개 신고 = 지금 동작하는 유일한 경로"* 로 승인을 받았는데 **비공개 리포엔 없는 기능**이었다(404). 확인에 1분이 든다면 그 1분은 **질문 앞**에 쓴다. ⑤ **닿지 못하는 게이트는 못 본 코드에 그린을 보고한다** — `serve` feature 가 CI 에서 한 번도 안 돌고 있었다(미사용 import 1 + clippy 4가 그 뒤에). #128 이 *첫 관문이 막힌 것*이라면 이번은 *게이트가 그 코드를 안 고른 것*. ⑥ **새 계층은 부수 정보를 조용히 떨어뜨린다** — `PeerAddr` 를 세우지 않았으면 TLS 를 켠 순간 감사 로그의 클라이언트 IP 가 사라졌고, 규제가 요구하는 것이 하필 그 기록이다. 부수: **`| tail` 을 붙이면 종료코드가 파이프의 것이 된다**(테스트 통과를 잘못 읽을 뻔).
- **#125 (2026-08-01)**: **거부·취소 계약 관통(ADR-034) + 운반물 소재 판정 설계(ADR-035) — 커밋 7건 푸시.** **교훈 5건**: ① **침묵이 계약이었다** — 인테이크가 실패를 warn 한 줄로 삼켜 발행한 오더가 조용히 사라졌다. 계약이 없다는 것은 곧 그 침묵이 계약이라는 뜻 ② **상태 이름이 그럴듯하다고 지속 시간이 있는 것은 아니다** — CancelKind 를 Received/Processing 으로 가르려 했으나 인테이크가 계획·링크를 한 호출에 끝내 Received 는 한 틱도 없다. 테스트가 즉시 반증 ③ **누적 집계를 경계 있는 창에 묶지 않는다**(KB #49 재적용) — 사유별 분포를 이벤트 링에서 세면 #124 함정 재발. 이 하나가 세 옵션의 판정을 갈랐다 ④ **현장 지식은 유도되지 않는다** — Master 정정 6회 전건 적중(PIO 종료 조건 · 설비 단위 변이 · 이기종 · ID 축 · 정격 대비 비율 · 슬로싱). 특히 첫 번째가 설계 방향을 반전시켰다(*추측을 잘하자* → *관측을 받아 오자*) ⑤ **엮인 선택을 옵션으로 만들면 결합을 사람에게 떠넘긴다**(KB #31 승격) — 새 사실마다 옵션을 만들려 한 반응이 6회 전부 틀렸고, 답은 매번 **선언 → 유도**였다. **Master 작업 방식 제안 채택**: 자유 진술 대신 **정리된 현장 질문 → 답변**(field_knowledge_qa.md), 질문은 **계약의 모양(일찍) / 동작의 상세(착수 시)** 로 가른다.
- **(#124 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#135 마무리 하베스트 이관분` — R1)**
- **(#123 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#135 마무리 하베스트 이관분` — R1)**
- **(#122 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#125 마무리 하베스트 이관분` — R1 최근 3세션 유지)**
- **(#121 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#124 마무리 하베스트 이관분` — R1 최근 3세션 = #124·#123·#122)**
- **(#120 · #119 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#123 마무리 하베스트 이관분` — R1 최근 3세션 = #123·#122·#121)**
- **(#118 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#121 마무리 하베스트 이관분` — R1 최근 3세션 = #121·#120·#119)**
- **(#117 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#120 마무리 하베스트 이관분` — R1 최근 3세션 = #120·#119·#118)**
- **(#116 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#119 마무리 하베스트 이관분`)**
- **(#114 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#118 마무리 하베스트 이관분` — R1 최근 3세션 = #118·#117·#116)**
- **(#113 · #112-B · #112-A · #111 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#117 이관분` — R1 최근 3세션 유지)**
- **(#106 이전 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#109 이관분` — R1 최근 3세션 유지)**
- **(#105~#095 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#108 이관분` — R1 최근 3세션 유지)**
- **(#091 이전 메모는 [state_archive.md](../../../06_evolution/state_archive.md) `#106 이관분` 등 참조.)**

---

## 이월 항목

- **#130 신설 — CI 는 무료 분을 쓴다.** 비공개 리포라 실행마다 계정 쿼터를 소모하고(Free 월 2,000분 · macOS 10× · 결제수단 없으면 소진 시 **차단**), 8/1~8/2 이틀에 **69%** 를 썼다. 정책 SSOT = `CLAUDE.md` §CI 실행 정책(**기본 스킵**, 6조건일 때만 실행). **9월 이후 이 정책으로 무료 분을 쓴다**(Master).
- **#130 신설 — 공개 전환은 열린 판단.** 표준 러너가 무료가 되지만 **커밋 521개 전부**가 공개되고, `b9e0b3f`(#106 기록 문구 정리) **이전 327 커밋에 옛 문구가 남아 있다**. 실제 비밀키는 히스토리에 없다(확인 완료). **IP·고용 경계 판단이 선행하므로 AI 가 정하지 않는다.**
- **단일 SSOT = project_state §이월 백로그 표(상시 휴대, #105 신설).** 본 문서의 구 저심각 목록(TASK-134·TASK-104 실드라이버 후속·e2e 헬퍼 추출·TASK-049 리뷰 노트 3건·TASK-130 de-sim)은 표의 C2 행으로 이관.

---

## 참조 세션 로그

> 최근만. #001~#043 전체 표는 [state_archive.md](../../../06_evolution/state_archive.md) `참조 세션 로그`.

| 세션 | 날짜 | 주요 내용 |
|------|------|----------|
| #123 | 2026-08-01 | **TASK-066 슬라이스 ① — 오더가 흐른다(서버 관통, ADR-033)** — ports/probe-host-interface(폴링 계약) · order_manager(모드 A = 2구간 이송) · **미션-로봇 결속**(양성 대조 검증) · 실패 태스크→미션 실패(잠복 결함) · FleetUpdate.orders · **관제 별표 제거** · servers/order-sim(별도 프로세스, 단위=예약) · gRPC OrderService. **오더 시뮬 시안 4라운드 → 확정**(실패 주입 소속 근본 정정 포함). clippy 0 · fleet 87+14 · order-sim 12 · vitest **166** · **E2E 57** · 실환경 관통 · 커밋 9건 |
| #122 | 2026-08-01 | **관제 헤더 KPI/알람 스트립(B19 + B11 KPI)** — KPI 4칸 + 알람 점유·순환 · 운영현황 접기 · "실시간" 제거 · 휴지통→⋯ 메뉴(되는 것만) · 이월 B20(알람 발행자 부재). vitest **163** · **E2E 56/56** |
| #121 | 2026-08-01 | **Master "고쳐야 할 것" 목록 접수·처리(관제 실사형)** — 마커 시안 원문 복원(원판+navArrow) · 미니맵 조망 복귀 + 클릭 이동 + ol.css 기본 테두리 제거 · 오더 stats 2칸 선행(+A8 별표, 축은 시뮬레이터 뒤) · 헤더 중복 제거 · B18·B19 등재 · 주석 정책 메모리. vitest 133 · **E2E 52/52** · 커밋 2건 |
| #120 | 2026-07-31 | **논의·정비** — AppShell 210건 종결(시안 사본 잔재 2곳 추가 삭제 + 소스 결백) · 루트 가짜 node_modules 청소 · **도커 필수 정책**(compose 유일 경로 + redis 7.4.10/influxdb 2.7.12 고정, deploy/README §Dev-infra policy) · **재현 체계**(dev_environment_guide.md · extensions.json · rust-toolchain 1.96.0 · engines · doctor.ps1 14/14). 커밋 3건 |
| #119 | 2026-07-29 | **B11 슬라이스 2(Live Rewind) 구현 + 실사 연동** — Frame 적재·/rewind(CORS)·창 길이 env·벽시계·이벤트 보강(미션 이름+담당 로봇)·Redis ConnectionManager · RewindBar+과거 모드+표시 원천 전환+마커 토글+2줄 타임라인+로컬시간 · 셸 100vh·OL 제약 해소 · compose noeviction · #118 소급 마감. fleet 84 · vitest 133 · **E2E 52/52** · 실Redis 재시작 관통 · 커밋 14건 |
| #118 | 2026-07-28 | **B11 슬라이스 1(맵 표현 심화) 구현 완료** — 예제 DXF 발행(`demo-1층-레이아웃` v1 @4709d97c) · 밀크런 링 16노드·16링크 승격 live+start · `demo-world.ir.json` 단일 SSOT+핀 테스트 2건 · WS `route`/`zones`/`chargers` + 스텁 웨이포인트 주행 + `DEMO_PATROL` · 클라 레이어 4종+네비형 마커+범례 7종 · 잠복 결함 1건(존 핸들 위치 인덱스) 수정. fleet 80 · vitest **124** · **E2E 51/51** · 브라우저 실확인 · 커밋 4건 |
| #117 | 2026-07-28 | **저심각 C1~C3 전량 청산 + B11 슬라이스 1 준비** — 큰 작업 3건 트리거 이동(B15·B16·B17+B2 병합) · 해소 12건(트립 스윕·send_timeout·틱 배치·action_id 유일화·다이얼로그 잔상·RBAC Manager+Modify 프로브·CrudTable 제네릭(캐스트 12→0)·EditStep 분리·chip 공용화·CrudResource 유니온·`Sim*`→`Stub*`·fleet e2e 헬퍼) + 서버 CRUD 스캐폴드 no-action 종결 · 시안 갱신 대조 클린(경로=노드 체인) · **예제 DXF**(자동차 조립/부품 60×40 m + 생성기 + 파서 고정 테스트). 워크스페이스 1878/0 · vitest 119 · **E2E 50/50** · 커밋 11건 |
| #116 | 2026-07-27 | **Storybook 은퇴(ADR-032)** — 스토리 5파일/13개(단언 0)·커버리지 56 중 5·`vitest 131`=118+13·CI 가 그 13개 때문에 Chromium 설치. 절단 = `.storybook/`+스토리 5+패키지 10종(**113 제거**)+vite/eslint/gitignore/CI 스텝. **ignore 를 걷으니 `storybook-static/` 9.8 MB 잔재 노출**(eslint 13 에러) · 죽은 코드 `probeTheme` 제거 · #114 설계 근거 소멸 명시. 문서 두 갈래(tech_stack 행 교체·MS-007 박스·**EV-004 Superseded + EV-007 신설**). tsc 0 · eslint 0 err · **vitest 118** · **E2E 48/48**. 커밋 `6f502da` |
| #114 | 2026-07-26 | **A6 · A11 · A4-a 해소** — 미니맵 접기 토글 + 접힌 상태 기억(OL 이 접힘 이벤트를 안 줘 버튼 클릭 직접 청취) · 바이너리 `<서버>-<동사>` 통일(구 이름 산출물 제거 + 컨벤션 등재) · **`localized` 5홉 관통으로 A4 전건 종결**(원점은 실재하는 자리 → 측위 전 좌표를 위치로 승격하지 않는다, 팝업 접근 회귀 동반 차단, `interface_contract` §6.3.1 예시 실계약으로 정정). 워크스페이스 전 스위트 그린 · vitest 131 · **E2E 47** · 실서버 브라우저 실측 |
| #113 | 2026-07-26 | **A3 · A8 · A4-b 해소 + ADR-031** — 테스트 전용 강제 삭제 API(`test-support` feature, `serve`/`serve-test` 바이너리 분리) + E2E `cleanup` 픽스처(잔재 delta 0) + 잔재 255행·자산 96디렉터리 청소 + 계약 부재 필드 `*` 표기(ui_spec 규칙화) + 초기 위치 지정 지도 제스처·영속화 + **ADR-031 측위 프로파일**(ADR-027 §5 저장 키 정정). 서버 139/146 · vitest 114 · **E2E 45** · 커밋 9건 푸시 |
| #112 | 2026-07-26 | **이월 A2 + A7 해소** — 〔A7 ADR-030〕 조직 = 순수 라벨 · 스레딩 8종/제외 3종(로봇·페이로드는 개체에만) · nullable + RESTRICT · 사용자만 폼 필수 · 상태 Active/Inactive · 삭제 사전 참조 검사 후 사유+비활성 대안 · 조직 상세 = 통계 카드 8종 · 계층은 후속. 시안 3장 수정. E2E 41/41 · 실서버 7경로. 〔A2 ADR-029〕 — 서브프로토콜 Bearer + 공유 HS256 검증 + `token_type=access` 만 통과 + 업그레이드 전 401 + `JWT_SECRET` 없으면 기동 거부 + `exp` 도달 시 close 4401(클라 단일 비행 재발급 재연결). E2E 가 `/ws` 를 가로채므로 실 TCP + 실 WS 클라 테스트 신설. fleet 91 · vitest 129 · E2E 40/40 · 실서버 5경로 + 브라우저 만료 재연결 실측 |
| #111 | 2026-07-26 | **A1 종결 — 기준정보 9/9 2단 + 솔루션·편집기 세부 대조** — 시안 7장 전수 임포트·계약 대조 → 파생으로 우측 본문 구현(RBAC 격자·버전 계열·스텝 체인·핀한 솔루션, 서버 변경 0) · 오버레이 매니페스트 행 신설 · 실결함 6건 + 시안 오류 2건 적발 · **`master-layout.spec.ts` 신설**(배치를 기하로 고정). vitest 123 · **E2E 40/40** · 3커밋 |
| #109 | 2026-07-25 | **TASK-060 관제 상세 tracer + 공통 빈 상태** — Fleet WS 계약 확장(`RobotLive`·`FleetEvent` 5레인·`MissionLive`, 로스터 판정 서버 단일 권위 + Offline 신설) · B3 해소(serial 조인 + 딥링크) · 관제 맵 = 편집기 `LayoutCanvas` 공용(구 `CanvasRenderer`/`MapRenderer` 폐지, ui_spec §5.4 개정) · 운영현황 통합 패널 · `EmptyState`/`BrandMark` + `CrudTable` 일괄 · **타입체크 증분 캐시 문제 적발**. fleet 69 · vitest 97 · **E2E 27/27** |
| #109 | 2026-07-25 | **TASK-060 관제 상세 tracer + 공통 빈 상태 + 실화면 재작업** — 서버 계약 확장(RobotLive·FleetEvent·MissionLive) · B3 해소 · 맵 편집기 공용화 · 운영현황 패널 · EmptyState 일괄 · **Master 실화면 점검 결함 7건 수정**(캔버스 가둠·칩 추종·마커·유령 로봇·리사이즈·401·WS 스코프) · E2E 다국어 가드 · DB 정리. fleet 69 · vitest 117 · **E2E 29/29** · 7커밋 |
| #108 | 2026-07-25 | **갭 청산 + 프레임워크 v1.3.0(F-11·F-12) + 스트림 B 심화 D1~D4 전건** — stale 표기 정리 · F-11/F-12 승격+태그 발행+Probe 흡수 · 비동기 발행(202+`map_version_jobs` 0024) · 자산 위생(janitor·회수·삭제 가드) · Layout Integrity 강한 연결성 실검사(+`layout_integrity_detail` 0025) · PNG 래스터 소스. 실DB 0 failed · **E2E 24/24** · 5커밋 푸시 |
| #107 | 2026-07-25 | **TASK-059B 스트림 B 배경 파이프라인 tracer + ADR-028** — 서버 전량 DXF 파싱·희소 타일 피라미드(0023 `map_versions`) · 임포트 위저드 4단계 · extent 서버 유래 전환 · 편집기 실배경 타일 · OQ-UI-001 Closed. E2E 가 결함 2건 적발(해시 유일성 범위·clone 오버레이 미복사). 실DB 전 스위트 0 failed · E2E 23/23. 커밋 `aadd347`~`438eaab` |
| #106 | 2026-07-23 | **이월 백로그 A1~A4 청산 + Docker 방침 교정 + 프레임 정합 ADR** — A1 fusion 랭킹 하이브리드(동결 소스 격파 해소·신규 3테스트) · A2 plugins 인벤토리 fail-closed 트립와이어 · A3 Layout Integrity 오버레이 재검증(신규 2테스트·seed 형식 버그 적발) · A4 기록 문구 정리(33건→0) · **ADR-027+TASK-156** 프레임 정합(로봇↔CAD SE(2), MS-012). Docker/DB AI 직접 실행 교정. reflector 64·probe-tests 57·**solution DB 전체 그린**. 커밋 `d86d045`~`17abba1` |
| #105 | 2026-07-21 | **소규모 이월 2건 + 4앵글 리뷰** — RBAC 읽기전용 E2E 신설 · ports pub struct non_exhaustive 무료 9 적용(생성자 동반 ~15 = 실드라이버 전 묶음 이월) · 리뷰 HIGH 0·반영 7(traffic fail-closed floor·reflector 에러 불변·determinism 6-run·스모크 타임아웃·트립와이어·시드 창·should_panic)·기각 1. 실DB 1810/0·E2E 22/22. fusion 랭킹 = Master 대기 |
| #104 | 2026-07-21 | **지속 이월 일괄 청산 스위프** — TASK-139 결정론 CI 게이트(+실비결정 수정)+ADR-026 sans-IO · TASK-152 ①~④ ports 경화(⑤ 분리 이월) · 클라 공통화 래퍼 3종·10곳 전환 · connect_info 실소켓 스모크 · deploy 소급 기록. 실DB 1807/0·E2E 21/21. RSK-014 ② 해소·OQ-DM-002 종결. 잔여 이월=트리거 미도래분만 |
| #099 | 2026-07-18 | **TASK-059A 편집기 tracer + ADR-024 명명 + layouts→maps** — 3층 명명 확정·전면 리네임(D1 해소) · 서버 `overlays`(0020, 단일문서·draft가드·422) · 클라 OL 편집기(m CRS·Draw/Modify/Snap·Command Pattern Undo/Redo·5패널·lazy) · ZoneTaxonomy 캐노니컬 개정 · 브라우저 구동이 실결함 3건 발견. 서버 72·클라 67·E2E 19/19. 5커밋 |
| #098 | 2026-07-18 | **맵 엔진 결정 → ADR-023 OpenLayers 단일 엔진** — 비교형 스파이크(정합·성능·통합 다축 실측): OL 비지리 m CRS·편집 내장 우세, 성능은 래스터타일+컬링으로 동등(AOI 40~47fps). MapLibre 반전(2026-03-31 ADR부재, 품질저하 구간) 정정. maplibre-gl 제거·스파이크 폐기·RSK-014 ① 해소. 2커밋 |
| #096 | 2026-07-18 | **기준정보 잔여 2종 Done → 9/9 완결** — 배경 얇은 카탈로그(순수 클라, world_pack 계보) + 작업양식 풀스택(migration 0018·`job_templates.rs`·`MissionSkeletonEditor` tracer). 통합 Sage created_by 소실 수정. 클라 vitest 67·서버 실DB 전체·E2E 15/15. 다음=미정 3택 |
| #095 | 2026-07-18 | **TASK-137 작업지시서 클라 Done** — 마스터-디테일+승인 워크플로우+리치 스텝 5종+i18n+E2E 라이프사이클. 통합 Sage: 서버 delete FK 순서 버그(#094 스코프 B) 수정+생성/clone 최신순 스냅. 클라 vitest 67·E2E 13/13·서버 실DB 전체 그린. 다음=미정 4택 |
| #091 | 2026-07-16 | **Fable 5 아키텍트 리뷰** — 계획 필터 판정 "계획-코드 정합" · TASK-152/153 등재(트리거 게이트) · 문서 정정 4건(domain_model v1.3 등) · KB #13 · TASK-138/139 트리거 알림. 다음 = TASK-151 → 058E |
| #090 | 2026-07-15 | **TASK-058D Done** — 로봇·페이로드 Pattern B 마스터-디테일 신설(순수 클라·서버 변경 0)·CrudTable 행선택 확장·InstanceRuntimeLink(§10.5)·E2E 2종 신설. JIT=스펙+토큰(캔버스 DesignSync 밖). Sage 9건 전건 반영. 클라 67·E2E 8/8. 다음 = TASK-058E |

- 더 이전(#001~#066)은 `session_logs/` 디렉토리 + [state_archive.md](../../../06_evolution/state_archive.md).
