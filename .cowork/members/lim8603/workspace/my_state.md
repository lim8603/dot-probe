# My State — lim8603

> 개인 작업 상태 인덱스 — 내 세션의 AI가 가장 먼저 읽는 개인 문서. **현재 + 포인터만 유지**한다. 과거 세션 누적분은 [state_archive.md](../../../06_evolution/state_archive.md) `## my_state.md 이관분` 참조.

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 이름 | lim8603 |
| 역할 (Role ID) | Master (프로젝트 오너) |
| 활성 Milestone | **MS-007 Solution Client — In Progress** — **B11 슬라이스 1(맵 표현 심화, TASK-060) 진행 중**. #117 = **저심각 C1~C3 전량 청산 + 슬라이스 준비 완결**: C 줄 실사로 큰 작업 3건을 트리거 행으로(B15·B16·B17 + B2 병합, Master 승인), 나머지 전량 해소(C1 5건 — governance 는 A10 이 기해소·action_id 유일화·다이얼로그 잔상·RBAC E2E Manager+Modify 프로브(양성 대조 동반) / C2 — TASK-049 노트 3건(트립 스윕·send_timeout·틱 배치)·fleet e2e 헬퍼·TASK-130 `Sim*`→`Stub*` 완결 / C3 — CrudTable 제네릭화(캐스트 12→0)·EditStep 분리·chip 공용화·`CrudResource` 유니온·**서버 CRUD 스캐폴드 no-action 종결**). **B11 준비**: 시안 갱신 브리프(`design_brief_060_map_depth.md`) → Master 제작·**대조 클린**(경로가 노드 체인 경유·점유 사선·충전기 상태·$preview 2종) · 네비형 로봇 아이콘/순환 경로는 구현·데이터에서 흡수 · **예제 DXF**(자동차 조립/부품 60×40 m, `deploy/examples/auto-assembly-60x40.dxf` + 생성기 + 파서 고정 테스트 — R12 `$INSUNITS` 드롭 적발). 검증 = 워크스페이스 **1878/0** · feature 146 · vitest **119** · **E2E 50/50**. 남은 이월 = **트리거 대기 B1~B17 만**(저심각 C 줄 소멸) |
| 마지막 갱신일 | 2026-07-28 (#117) |
| 참조 세션 로그 | session_2026-07-28_001.md (#117) |

---

## 현재 담당 작업

> 활성/근시일 Task만. 완료 Task 상세는 `04_implementation/task_registry.md` + [state_archive.md](../../../06_evolution/state_archive.md).

| Task ID | 제목 | 관련 Milestone | 상태 | 블로커 |
|---------|------|----------------|------|--------|
| **TASK-059** | **레이아웃 편집기 (배경 핀 + 오버레이 편집)** | MS-007 | **In Progress — 059A·059B-A·059B-B + 스트림 B 심화 D1~D4 Done (#099·#100·#107·#108)** · 잔여=PDF 임포트(배포 형상 결정 선행)·벽 통과 링크 검출·오브젝트 스토리지 — 전부 트리거 대기 · 상세=[tasks/TASK-059.md](../../../04_implementation/tasks/TASK-059.md) | 없음 |
| **TASK-060** | **관제 뷰 (실시간 맵 · 운영현황 · Live Rewind)** | MS-007 | **In Progress — 상세 tracer Done (#109) + 시안 정합·맵 렌더 복원 (#110)** · 잔여 = Live Rewind·오더/미션 다이얼로그·장비 오버레이·복수 라이브(IA-Q6)·KPI 스트립 = project_state §이월 B11 | 없음 |
| **TASK-058** | **기준정보 9종 (공통 CRUD 프레임 + 2단 마스터-디테일)** | MS-007 | **Done (#111)** — 058A~058E 이후 **9뷰 전건 2단 정합** 완료. 우측 본문은 전부 기존 계약 파생(서버 변경 0). 잔여는 계약 부재분 = project_state §이월 **A7**(org 도메인) · **A8**(계약 갭 묶음) · **B5**(작업 템플릿 DAG) · **B13**(장비 유닛 · SW 배포 2-tier) | 없음 |
| TASK-129 | SimulatorControlPort (Solution↔Simulator 관리 평면) | MS-006 | Planned | TASK-052/087/016 |
| TASK-130 | probe-adapter-sim → 테스트 stub de-sim | MS-006 | In Progress (rename Done #061, struct명 de-sim 잔여) | TASK-129 |
| TASK-156 | 로봇↔CAD 프레임 정합 (N-점 SE(2) 강체변환) | MS-012 | Planned (#106 신설, ADR-027 · 저장 키는 ADR-031 로 정정) | **이월 B14 트리거** — sim 측위 오차 모델 또는 첫 실어댑터 |

- **직전 완료(요약):** MS-005(TASK-044~051+104) · MS-003(TASK-014~019) · MS-010(TASK-081~089+107~110) · MS-004 Infra(TASK-123A~H). 각 상세는 task_registry / state_archive.

---

## 오늘의 세션 Intent

> 최근 세션만. #001~#067 전체 이력은 [state_archive.md](../../../06_evolution/state_archive.md) `오늘의 세션 Intent`.

| 세션 | 날짜 | 세션 Intent | 대상 | 결과 |
|------|------|------------|------|------|
| #117 | 2026-07-28 | **저심각 C1~C3 청산 + B11 슬라이스 1 준비** — Master "저심각 끝내고 B11" → 실사(큰 작업 3건 발견) → Master 승인 "트리거 이동"(B15·B17 신설, B2 병합) → C1 5건·C2 3건·C3 처리(해소 12 + no-action 1 + D2→B16) → 검증 전 게이트 → Master "B11 슬라이스?" 답 = 맵 표현 심화 + 갱신 시안 브리프 요청 → 브리프 작성 → **Master 시안 제작·대조 클린** → Master "CAD 예제가 먼저" + 타겟 = 자동차 조립/부품 라인 → **예제 DXF 생성기 + 자산 + 파서 고정 테스트** | 서버(fleet·vda5050·stub·solution cad) + 클라(CrudTable 제네릭 등) + E2E + 시안 브리프 + DXF | **Done(준비 단계)** — 워크스페이스 1878/0 · feature 146 · vitest 119 · **E2E 50/50** · 커밋 11건 |
| #116 | 2026-07-27 | **Storybook 은퇴(ADR-032)** — 브리핑(이월 "지시만 하면 착수" 0건, 권장 = B11) → Master **"스토리북 이제 안 쓰게 된 것 같은데 확인해 보자"** → 실사 보고(5파일/13스토리·단언 0·커버리지 56 중 5·`vitest 131`=118+13·CI Chromium) → Master **"불필요한 스토리북은 은퇴시키자"**(배경: Claude Design 출시 전 결정 → 출시 후 병행 권고 채택 → 실사용 미발생) → ADR-032 + 절단 + 문서 두 갈래 정정 | 클라 설정·CI·캐노니컬 3문서 | **Done** — tsc 0 · eslint 0 error · **vitest 118** · build · **E2E 48/48** · 113 패키지 제거. 커밋 `6f502da` |
| — | — | 이전 세션(#112-B~#106) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#117 이관분` (R1 하베스트) | — | — |
| — | — | 이전 세션(#105~#095) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#108 이관분`·`#107 이관분` (R1 하베스트) | — | — |
| — | — | 이전 세션(#104~#097) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#107 이관분` (R1 하베스트) | — | — |

---

## 다음 시작점

> 단일 SSOT = `project_state.md` §다음 시작점(#118). 아래는 요약.

**#118 = B11 슬라이스 1(맵 표현 심화) 실행 — Master 기지시, 브리핑 후 바로 착수.** 5단계 중 ①(예제 DXF) 완료. 순서·상세 = `project_state.md` §다음 시작점(#118): **② DXF 임포트→발행**(매핑 WALLS=벽/EQUIP-FIX=도면/TEXT=제외, ×1.0 프리필 확인) → **③ 편집기 순환 라우트 그래프 레이아웃**(외곽 링+크로스 링크+충전 분기, 존 4종, 충전 도크 3기, SIM-01/02 결선) → **④ `demo-` 시드 반영**(A9 결정론 규칙 준수) → **⑤ 구현**(WS 계약에 route/점유/장비 + 클라 레이어 + **네비형 로봇 마커**).

**환경(#114 갱신 — 바이너리 이름이 전부 바뀌었다)**: `<서버>-<동사>`. E2E 는 `--bin solution-serve-test --features test-support` · 출하는 `--bin solution-serve` · `--bin solution-migrate` / `--bin solution-openapi` · `fleet-serve` 는 `--features serve` · robot 은 `robot-serve`. 구 이름은 없고 `target/debug/` 잔여 산출물도 지웠다. 서버 통합 테스트는 `TEST_DATABASE_URL` + `PROBE_REQUIRE_DB=1` · 관제 시드 실측에는 `SIM-01`/`SIM-02` 로봇 개체 필요(등록 완료). **함정**: `npm run dev` 는 5173 이 물려 있으면 말없이 5174·5175 로 올라가고 Playwright 는 5173 만 본다 — 기동 전 `netstat -ano | grep :517` 로 이전 세션 vite 를 확인해 죽인다(#114 실측).

## 최근 결정/작업 메모

> 최근만. #061~#031 상세는 [state_archive.md](../../../06_evolution/state_archive.md) `최근 결정/작업 메모`.

- **#117 (2026-07-28)**: **저심각 C1~C3 전량 청산 + B11 슬라이스 1 준비 세션(커밋 11건 푸시).** **교훈 6건**: ① **표의 심각도 라벨은 실사 대상** — "저심각" 줄에 MS-006급 기능·하드웨어 선행·JIT 금지 목록이 얹혀 있었다. "쉬우니까 끝내자"는 지시도 착수 전에 줄의 실제 크기를 재고 범위를 Master 와 확정한 뒤에야 이행 가능했다(B15·B16·B17 신설 + B2 병합) ② **오래된 백로그는 실사부터** — #097 기록과 현재 지형이 양방향으로 어긋나 있었다(MasterFormDialog 9/11 이미 흡수 vs CrudTable 캐스트 9→12 악화). 기록 시점 목록을 그대로 착수하면 이미 한 일을 다시 하거나 커진 일을 작게 본다 ③ **no-action 종결도 청산이다** — 서버 CRUD 스캐폴드는 "공용 기계는 이미 page.rs, 잔여는 엔티티 고유 분화"라는 근거를 적고 닫았다. 근거 없는 방치와 근거 있는 기각은 다르다 ④ **프로브 테스트는 양성 대조가 먼저** — 읽기전용에서 캔버스 Modify 가 죽어 있음을 드래그로 검증하려면, 같은 드래그가 쓰기 모드에서 실제로 기하를 바꾸는 테스트를 먼저 세워야 한다. 음성 단언만 있는 프로브는 빗나가도 통과한다(E2E DEV 훅 `__probeLayoutTest` 신설) ⑤ **가속은 "덜 자기"가 아니라 "몰아서 하기"** — 고배율 rate 의 1ms hot-loop 는 슬립을 줄여서가 아니라 깨어날 때마다 여러 틱을 돌려서 푼다(유효 가속 유지 + wake 1/10) ⑥ **리포 자산은 생성기로 만들고 테스트로 고정한다** — 예제 DXF 를 스크립트 자작(익명화·라이선스·단위 통제·재현)하고 파서 고정 테스트를 박자, dxf 크레이트 기본 버전(R12)이 `$INSUNITS` 를 조용히 떨어뜨리는 결함을 그 테스트가 즉시 적발했다. **B11 준비 확정 사항**: 슬라이스 = 맵 표현 심화 · 시안 갱신 완료(경로 = 노드 체인 경유, Master 방침) · 네비형 로봇 아이콘·순환 경로는 구현·레이아웃 데이터에서 흡수 · 예제 = 자동차 조립/부품 라인 60×40 m(순환 밀크런과 궁합). 검증 = 워크스페이스 1878/0 · feature 146 · vitest 119 · **E2E 50/50**.
- **#116 (2026-07-27)**: **Storybook 은퇴 세션(ADR-032).** **Master 가 먼저 꺼낸 항목**이고 이월 표에는 없던 것이다 — AI 는 `vitest 131` 을 세 세션째 보고하면서 **그 숫자가 무엇의 합인지 한 번도 묻지 않았다**(실은 unit 118 + storybook 13). **교훈 5건**: ① **이월 표에 없다 ≠ 볼 것이 없다** — 표는 등재된 부채만 담고, *안 쓰는 도구가 게이트에 남아 있는* 종류는 표에 오르지 않는다 ② **집계 숫자는 구성을 물어야 한다** — 합계만 보고하면 안 쓰는 절반이 그 안에 숨는다 ③ **ignore 는 "없음"을 뜻하지 않는다** — `storybook-static/` 9.8 MB 가 `.gitignore` + eslint ignore 두 겹 뒤에 살아 있다가, 걷어내자 eslint 에러 13건으로 드러났다(#114 `target/debug/` 와 같은 클래스). 은퇴 목록에는 **ignore 가 덮고 있던 산출물**도 넣는다 ④ **"등 하위호환용" 같은 주석은 실사 대상** — `probeTheme` 의 소비처는 정확히 하나(`preview.ts`)였고 "등"은 없었다 ⑤ **도구를 은퇴시키면 그 도구를 인용한 설계 근거를 찾아 정정한다** — #114 가 `uiSlice` 를 피한 근거 하나가 소멸했다(결정은 다른 근거로 유지, 주석에 명시). **결정 배경(Master)**: 최초 채택은 Claude Design 이 없던 시절이고, 출시 후 병행 권고는 AI 가 했으나 **실행되지 않았다** — 격리 렌더로는 이 프로젝트의 결함 유형이 안 보였기 때문. 검증 = tsc 0 · eslint 0 error · **vitest 118** · build · **E2E 48/48**.
- **#114 (2026-07-26)**: **A6 · A11 · A4-a 해소 세션.** Master 승인("권장대로")으로 AI 권장 순서 그대로 — 방침이 이미 선 작은 것 둘을 먼저 치우고 A4 를 종결했다. **교훈 10건**: ① **겹침은 위치로 못 푼다**(지도는 어디나 대상이 있다 → 치울 수 있게 + 기억) ② **내장 위젯이 토글은 줘도 이벤트는 안 줄 수 있다**(OL `OverviewMap` 은 `change:collapsed` 가 없다 — 밖에서 지속하려면 *알림이 있는가*부터) ③ **원점은 실재하는 자리다**(부재를 나타내려면 좌표 밖에 자리를 만들어야 한다 → [[knowledge_base]]) ④ **원천 프로토콜의 모양을 이기려 하지 않는다**(좌표 `Option` 대신 VDA5050 의 플래그 동행 — 어댑터에 번역이 없고 클라 가드 규율도 산다) ⑤ **의미가 좁아진 필드는 그것을 프록시로 쓰던 자리를 전부 깨뜨린다**(`livePose` → 유령 스윕·시드 해제 두 곳이 조용히 틀려졌다 → `lastFrameMs` 로 이관. **계약을 좁힐 때는 프록시 사용처를 찾는 것이 본 작업**) ⑥ **접근성 이름은 글이어야 한다**(화살표 `«` 는 이름이 될 수 없다 — #113 A8 별표와 같은 규칙) ⑦ **개선이 낳은 회귀는 같은 커밋에서 막는다**("가장 필요한 대상이 가장 먼저 막힌다"는 형태를 의심한다) ⑧ **제품에서 자연 발생하지 않는 경로는 뒤집어서 굴린다**(sim 을 일시 반전 → 실서버 확인 → 되돌리고 `git diff` 로 증명) ⑨ **죽지 않은 dev 서버는 조용히 옛 코드를 테스트한다**(vite 가 말없이 포트를 옮기고 Playwright 는 5173 만 본다) ⑩ **당시 기록은 개명 대상이 아니다**(A11 에서 세션 로그·archive 의 옛 이름은 그대로 — 고치면 위조다). **AI 가 스스로 잡은 것 2건**: 팝업 접근 회귀 · 클라 판별자 오류. 검증 = 워크스페이스 전 스위트 그린 · vitest **131** · **E2E 47** · 실서버 브라우저 실측.
- **(#113 · #112-B · #112-A · #111 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#117 이관분` — R1 최근 3세션 유지)**
- **(#106 이전 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#109 이관분` — R1 최근 3세션 유지)**
- **(#105~#095 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#108 이관분` — R1 최근 3세션 유지)**
- **(#091 이전 메모는 [state_archive.md](../../../06_evolution/state_archive.md) `#106 이관분` 등 참조.)**

---

## 이월 항목

- **단일 SSOT = project_state §이월 백로그 표(상시 휴대, #105 신설).** 본 문서의 구 저심각 목록(TASK-134·TASK-104 실드라이버 후속·e2e 헬퍼 추출·TASK-049 리뷰 노트 3건·TASK-130 de-sim)은 표의 C2 행으로 이관.

---

## 참조 세션 로그

> 최근만. #001~#043 전체 표는 [state_archive.md](../../../06_evolution/state_archive.md) `참조 세션 로그`.

| 세션 | 날짜 | 주요 내용 |
|------|------|----------|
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
