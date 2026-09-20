# My State — lim8603

> 개인 작업 상태 인덱스 — 내 세션의 AI가 가장 먼저 읽는 개인 문서. **현재 + 포인터만 유지**한다. 과거 세션 누적분은 [state_archive.md](../../../06_evolution/state_archive.md) `## my_state.md 이관분` 참조.

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 이름 | lim8603 |
| 역할 (Role ID) | Master (프로젝트 오너) |
| 활성 Milestone | **MS-005/007/008 병행 — #208(2026-09-20, 마감): 디자인 회신을 반영하고, 발견한 결함을 그 자리에서 닫은 뒤 TASK-162 와 B47 을 관통했다.** Master 교정 하나가 이 세션의 방식을 정했다 — *"업무만 진행하면 백로그나 트리거가 기하급수적으로 자가증식을 해서 못살겠어"* → 곁가지 결함은 등재하지 말고 **그 자리에서** 고친다(B72 · B73 즉시 종결 · 메모리 승격). **TASK-162** ⓐ 조직이 솔루션 폼의 후보를 좁힌다(ADR-030 §95 — 좁히는 자리는 서버가 아니라 폼 · 라벨 없는 행과 이미 고른 값은 남긴다 · `organizationScope.ts`) ⓑ **선언 → 핀**(0073) — `work_instruction_pins` 는 빈 칸이 아니라 **작업지시서 저장이 제자리냐 `version + 1` 이냐를 가르는 판정 입력**이었고, 기록자가 없어 **그 분기가 제품에서 영영 한쪽으로만 돌고 있었다**(ADR-065 가 서버 테스트의 수동 SQL 에서만 살아 있었다). 곁가지로 **초안이 딛고 선 팩이 삭제되던 구멍**과 `clone` 의 `organization_id` 누락도 닫혔다. **B47** — 표는 *"정해지지 않았다"* 였으나 실사하니 **ADR-020 §4 가 「SW 패키지 버전들」로 정해 두었고 0031 이 그 표를 개명해 나가며 생긴 드리프트**였다(즉 ⓑ 를 골랐다면 ADR 을 마이그레이션 부수효과에 맞춰 고치는 쪽). Master 결정 = ⓐ → 0074(계열 선언 + 승격이 릴리즈 핀 · 「최신」의 뜻을 `latest_version` 과 같은 순서로 · 핀된 판은 회수 불가) · ADR-020 **Amendment**. ⚠ **「e2e 로는 못 한다」고 적었다가 Master 지적으로 바로잡았다** — 계정 · 진입로가 이미 다 있었고 막던 것은 헬퍼가 한 spec 에 갇힌 것뿐이라, `e2e/software.ts` 로 꺼내 **선언 → 승격 → `이름@1.1.0`** 을 관통시켰다(기대값을 틀리게 바꿔 **단언이 실제로 도는 것까지 역검증**). **원장 정합** — registry 상태 칸이 **넷** 어긋나 있었고(내 추천 하나가 그 위에 섰었다) 전수 대조 후 `task_status_check.py` 를 「마무리」 절차에 넣었다. 검증 = 서버 310 · vitest 338 · e2e 107 통과 / 1 skip · clippy/fmt/tsc/eslint 0. **CI 는 태우지 않았다**(9월 잔여 ≈ 21 · 커밋 아홉 전부 `[skip ci]`). ▶ 다음 = TASK-165(**논의 선행**) · TASK-163/164(저장 위치 결정) · 디자인 회신 하나. 상세 = [세션로그 #208](session_logs/session_2026-09-20_002.md). 〔직전〕 **MS-005/007/008 병행 — #207(2026-09-20): 디자인 🧭 지시 한 판을 반입하고(시안 열하나 바이트 일치 · 계약 요청 없음) 백로그에서 지금 자리인 셋을 닫았다.** B55 = `FleetView` 카운트 재조회에 요청 번호를 둬 최신 응답만 반영 · 위저드 회전 칸 = 시안에 그 장치가 없어 종결 · B48 = `ci.yml` 에 Linux 전용 `solution-db` 잡(실 postgres · `PROBE_REQUIRE_DB=1`). 그 로컬 재현이 **HEAD 의 적색 2건**을 잡았다 — 0071 · 0072 가 들어왔는데 `MIGRATION_COUNT` 가 70 이었다(72 로 정정). 디자인 지시의 구현 몫 = **B70** 신설 후 **S1 · S2 Done** — 규약 목록(참조 「n곳」 · 매체 가운데 · 툴팁 둘) · 격자를 **한 행렬**로(단 · 열 머리칸 · shift · ctrl · 끌기 · 배치 편집 · 도움 줄은 편집 때만). 전체 e2e 107 통과 / 1 skip. **그리고 풀런을 하루 당겨 돌렸다**(Master 승인) — [run 35489656291](https://github.com/lim8603/dot-probe/actions/runs/35489656291) **5/6 초록**이라 9/5 이후 미검증 커밋 110건에 크로스 OS 결함은 없었고, 실패한 하나는 오늘 세운 `solution-db` 가 **자기 존재 이유를 증명한 것**이다(발견 테스트가 스캔 첫 항목을 자기 에이전트로 가정 → 나란히 도는 mDNS 광고 테스트의 후보를 묶었다 · `fc4bd9fb` 로 호스트 이름 선택 · 로컬 6 통과 · 곁가지 제품 결함은 **B71** 로). ⚠ **소모가 288 환산분으로 내 예상(100~130)을 두 배 넘겼다** — 근거였던 8월 표는 러너가 따뜻하고 코드가 적었을 때의 값이고 **Windows 가 macOS 만큼 비싸졌다**(64분 중 11분이 캐시 업로드). ⚠ **`gh run rerun --job` 은 옛 커밋으로 도는 재실행이라 수정 검증이 안 된다** → Master 승인으로 `ci.yml` 에 `only` 입력을 달아(`1619e2b2`) 한 레그만 돌렸고 **장치는 의도대로**(나머지 셋 skipped) 동작했으나 **`rust-lld` 가 SIGBUS 로 죽어 테스트는 컴파일도 못 끝냈다** — 디버그 정보 off · 캐시 폴백 분리 · 디스크 기록으로 `035b985e` 에 손보고 **한 번 더 태울지는 Master 결정으로 남겼다**(잔여 ≈ 21). ▶ 다음 = 그 결정 → 백로그(B60 묶음) · 디자인 회신 하나 대기(`LayoutEditor` 카드 머리). 상세 = [세션로그 #207](session_logs/session_2026-09-20_001.md). 〔직전 #206(2026-09-18, 마감) — **이 문서에 빠져 있던 것을 #207 이 채웠다**(마감 커밋은 동기화했다고 적었으나 my_state 는 #205 에 머물러 있었다)〕 B69 운반물 칸 이름 둘 · B67 SW 지원 OS 집계(0071) · B66 개발 DB 잔재(Master purge 248건 · 잔재 0) · B68 래스터 보정 발행(`republish`) · **ADR-074** 적재 방식 · 인식 방식 고정 어휘(0072) · 디자인 두 판 반입(요청 22 · 23). 상세 = [세션로그 #206](session_logs/session_2026-09-18_001.md). 〔#205 = [state_archive.md](../../../06_evolution/state_archive.md) `#208 하베스트 이관분`〕 〔#204 = [state_archive.md](../../../06_evolution/state_archive.md) `#207 하베스트 이관분`〕 〔#203 = [state_archive.md](../../../06_evolution/state_archive.md) `#207 하베스트 이관분`〕 〔#202 = [state_archive.md](../../../06_evolution/state_archive.md) `#205 마무리 하베스트 이관분`〕 〔#201 = [state_archive.md](../../../06_evolution/state_archive.md) `#204 마무리 하베스트 이관분`〕 〔#200 = [state_archive.md](../../../06_evolution/state_archive.md) `#203 마무리 하베스트 이관분`〕 〔#199 = [state_archive.md](../../../06_evolution/state_archive.md) `#202 마무리 하베스트 이관분`〕 〔#198 = [state_archive.md](../../../06_evolution/state_archive.md) `#201 마무리 하베스트 이관분`〕 〔#197 이하 = [state_archive.md](../../../06_evolution/state_archive.md)〕
| 마지막 갱신일 | 2026-09-20 (#208 **마감** — TASK-162 두 슬라이스 · B47 종결(ADR-020 Amendment · 0073 · 0074) · 디자인 구현 몫 셋 · B72 · B73 · B11 ① · B19 · B37 · 원장 어긋남 4건 + 대조 도구. 상세 = [세션로그 #208](session_logs/session_2026-09-20_002.md)) 〔직전〕 2026-09-20 (#207 **마감** — 디자인 반입 · B55 · B48 · B70 · HEAD 적색 정정 · **CI 풀런 5/6 초록 · 288 환산분 · `only` 입력 · B71 신설**. 상세 = [세션로그 #207](session_logs/session_2026-09-20_001.md)) 〔직전〕 2026-09-18 (#206 마감 — B69 · B67 · B66 · B68 종결 · ADR-074 · 디자인 두 판. 상세 = [세션로그 #206](session_logs/session_2026-09-18_001.md)) 〔직전〕 2026-09-18 (#205 마감 — 디자인 MCP 반입 경로 · TASK-175 Done · B68 신설 · B65 · B62 종결 + R1 하베스트. 상세 = [세션로그 #205](session_logs/session_2026-09-17_002.md)) 〔#204 = [state_archive.md](../../../06_evolution/state_archive.md) `#207 하베스트 이관분`〕 〔#203 = [state_archive.md](../../../06_evolution/state_archive.md) `#207 하베스트 이관분`〕 〔#202 = [state_archive.md](../../../06_evolution/state_archive.md) `#205 마무리 하베스트 이관분`〕 〔#201 = [state_archive.md](../../../06_evolution/state_archive.md) `#204 마무리 하베스트 이관분`〕 〔#200 = [state_archive.md](../../../06_evolution/state_archive.md) `#203 마무리 하베스트 이관분`〕 〔#199 = [state_archive.md](../../../06_evolution/state_archive.md) `#202 마무리 하베스트 이관분`〕 〔#197 이하 = state_archive.md〕
| 참조 세션 로그 | session_2026-09-20_002.md (#208) · session_2026-09-20_001.md (#207) · session_2026-09-18_001.md (#206) |

---

## 현재 담당 작업

> 활성/근시일 Task만. 완료 Task 상세는 `04_implementation/task_registry.md` + [state_archive.md](../../../06_evolution/state_archive.md).

| Task ID | 제목 | 관련 Milestone | 상태 | 블로커 |
|---------|------|----------------|------|--------|
| **TASK-175** | **배경 편집기 (ADR-064)** | MS-007 | **Done (#205)** — S0 서버 계약(#188) · S1 골격 + 보정 · S2 벡터 편집 + 버전 행 「편집」 · S3 끝에서 끝 e2e | 남긴 것 = B68(래스터 보정 발행 경로) · 위저드 회전 칸 |
| **TASK-187** | **디자인 4차 반영 — 같은 대상은 한 조각으로** | MS-007 | **Done (#202)** — S5 편집 카드 한 틀 · S7 여러 개 고르기 + 정렬 · S9 게이트(#202) · S1~S4 · S6 · S8(#201) · S3 손질 = B62(#205 종결) | 없음 |
| **TASK-186** | **시뮬레이션과 실물은 접속 주소만 다르다 (ADR-073)** | MS-008 · MS-006 | **S1 · S2 Done (#201)** — 배정 = 개체 id · 커미셔닝 id 조인 · 0068 · 배정 탭 한 모양 | S3 = MS-006(소비처 · B64) |
| **TASK-188** | **기준정보 CRUD · UX 정합** | MS-007 | **Done (#204)** — S1 삭제 계약(0069 · 0070) · S2 5차 · 6차 · S3 두 표 대조(`RowIconButton` · 회색 외곽선 · RBAC 행렬 · 작업지시서 행 휴지통) · S4 게이트 · S5 🧭 운반물 원장. 미룬 것 = 6차 g(TASK-175 뒤) · SW 지원 OS(B67) | 없음 |
| **TASK-185** | **개체 포트 수 = 타입 (ADR-066 결정 4)** | MS-007 | **Done (#200)** — `follow_type` · 다른 키 422 · 접점 409 · 타입 저장 전파 · 0067 · 개체 화면 추가/삭제 제거 | 없음 — 화면 재설계 = 디자인 4차 M12 · M13 |
| **TASK-184** | **링크는 방향 하나 (ADR-072)** | MS-005 · MS-007 | **Done (#200)** — `direction` 은퇴 · 옛 입력 펼침 `{id}~r` · 0066 · 편집기 한 방향 | 없음 — 반대 링크 쌍 표현 = 디자인 4차 질문 B |
| **TASK-176** | **기준정보 보강 (디자인 2차 A 회신 기준 · ②③④⑤⑥⑧⑨)** | MS-007 | **Done (#192)** — 〔#207 정정: 셀 본문이 「→ TASK-176 Done (#192)」 로 끝나는데 머리만 `In Progress` 로 남아 있었다 — TASK-175 옛 행 · TASK-058E 와 같은 부류〕 — 화면 = 사용자 · 조직 · 운반물(#189) · 로봇(#190) · 설비 · 배경(#191) · 작업지시서 · 작업양식 다이얼로그(#192) Done · ⑨ 전역 설정 + `SettingsView` 정합 Done · 페이지 안내 드로어 · 주문 프레임 · 「잠김」 칩(#192) Done → **TASK-176 Done (#192)**. 인계 = TASK-177 · TASK-178.** 〔#192〕 임포트 = 서버 JSON 왕복(계약 0 · zip 팩 `*`) · v1 꼬리말 · 해시 · 승인 철거 = TASK-177. 〔#191 원문〕 〔배경 계획 원문〕 배경(0052 설명 제거) → 다이얼로그 → 안내 드로어** | 없음 — 시안 전부 확정(A·B·C · **#191 셀/포트 enable · 설정 페이지 수신**) |
| **TASK-177** | **공통 버전 모델 UX (배경 · 규약 · 작업지시서 · 작업양식, ADR-065)** | MS-007 | **Done (#193) — S0 서버(#192 · 0053) · S1 공통 조각 · S2 넷 화면 정합(규약 인라인 · 작업지시서 셸 · 작업양식 카드 편집 · 배경 이관 + 「편집기 열기」 잠김 · 드로어 · 꼬리말 · e2e 21)** | 없음 — 시안 괴리 5 는 일괄 정리 회차 · 핀 기록자 오더 축(`*`) |
| **TASK-180** | **3차 마스터 시안 요청의 구현 몫 (기준정보 · 솔루션 · 편집기 정합 · ADR-069)** | MS-007 · MS-005 | **Done (#198) — S1~S13**(S13 = 실행 모드 화면 넷 · ADR-070 Amendment 1) | 없음 |
| **TASK-178** | **솔루션 1페이지 + 레이아웃 편집기 개편 (디자인 2차 C · ADR-067 월드팩 · ADR-066 Amendment 2)** | MS-007 · MS-005 | **Done (#199)** — S0(#194 · #195) · S1 솔루션 한 페이지(0065 · 선택 = URL) · S2 편집기 오버레이 정리(배치 칸 · 이동 잠금 · 「사용」 넷 · 위치 입력). 재범위 = TASK-178.md §S1 · S2 재범위 | 없음 — 후속 후보 넷(「정책」 칸 B60 · 노드 타입 칩 · 다중 포트 잇기 · 링크 통행 칩) |
| **TASK-179** | **관제 실시간 `enabled` 오버라이드 (ADR-068 · 여섯 = 영역 · 노드 · 링크 · 포트 · 설비 · 로봇)** | MS-005 · MS-007 | **Done (#198)** — S0 = `solution_overrides`(0064) · 엔드포인트 셋 · 매니저 이상 · 라이브만 · 승계(**ADR-068 A1** = 승계 축은 계열이 아니라 **현장**). S1 = **실효값이 관제에 선다** — 실사가 드러낸 것은 관제가 설계값 `enabled` 를 **전혀 읽지 않았다**는 사실이다(편집기에서 끈 링크로 계속 경로를 냈다). ⓐ 월드에 선다 ⓑ 도착(`InitFleet` 동봉 = **재시작 복원**) ⓒ 로봇 축(배차 제외 + 가동률 분모) · **ADR-068 A2**(라이브 층은 `FleetCore` 가 든다 · 로봇의 이름은 **시리얼** · 오버라이드는 **배차**를 막는다). S2 = **꺼짐이 화면에 선다** — 캔버스에 꺼짐 표현 자체가 없었다. 회색 · 점선 · 라벨 글자 한 어휘(편집기와 관제가 한 캔버스) · 객체 팝업 다섯이 한 카드 · 로봇 「비가용」 칩이 상태와 **나란히** · 「지금 꺼진 것」 맵 배지 · 가동률 부제가 분모를 설명. 현장 규칙 = 재승격 뒤 유지 · 매니저 이상 · 발행된 오더는 못 막음(B58) | 없음 — 후속 후보 = 예약 종료 시각 · B58
| ~~**TASK-173**~~ | ~~설비 세 층 (타입 · 개체 · 배치) 정합~~ | MS-007 · MS-005 | **Done (#182) — S1·S2·S3 한 세션 완주.** ADR-062. 후행 = ADR-060 Slice 2(`Port.equip_id` = 배치 id) → ADR-061 | 없음 |
| **TASK-059** | **레이아웃 편집기 (배경 핀 + 오버레이 편집)** | MS-007 | **In Progress — 059A·059B-A·059B-B + 스트림 B 심화 D1~D4 Done (#099·#100·#107·#108)** · 잔여=PDF 임포트(배포 형상 결정 선행)·벽 통과 링크 검출·오브젝트 스토리지 — 전부 트리거 대기 · 상세=[tasks/TASK-059.md](../../../04_implementation/tasks/TASK-059.md) | 없음 |
| **TASK-060** | **관제 뷰 (실시간 맵 · 운영현황 · Live Rewind)** | MS-007 | **In Progress — 상세 tracer Done (#109) · 시안 정합 (#110) · Live Rewind Done (#119) · KPI/알람 스트립 Done (#122) · Q2 오더 다이얼로그 4탭 Done (#177 운반·이동 + #178 작업양식).** 〔#178 작업 탭〕 자리(`{name}`) 형식화 — Solution 이 스켈레톤 target 에서 파생·노출(`JobTemplate.placeholders`·빈 자리 422), 오더 다이얼로그 작업 탭이 양식→자리 입력→`bindings` 제출(하류 `expand`=#176). D1 파생·문자열·범위 tracer([design_decisions_job_template_bindings.md](../../../03_design_artifacts/design_decisions_job_template_bindings.md)). Rust 5+실 바이너리 왕복·vitest 236·e2e 12. 〔#177 Q2〕 운반(origin→dest+payload)·이동(dest+지목 로봇) = 지점=라이브 오버레이·운반물=`/payloads`. 〔#178 둘째 층 L1〕 편집기 target 저작 Done(Master (가) 문자열 유지) — `MissionSkeletonEditor` 스텝 노드 입력·빈 자리 차단·미리보기 `@target`+상세 자리 칩, 자리 있는 템플릿 UI 저작 가능. 검증 jobTemplateMeta 6·vitest 242·job-templates e2e 5. 〔#178 Q4/Q5〕 **코드 완료 확정**(Explore) — Rewind·오버레이·경로 전부 구현됨, "잔여"는 ui_spec §3.2.1 문서 드리프트였고 정정. 유일 실갭=도어/엘리베이터 상태색=서버 계약 후속(설계상 충전기 중심). 〔#178 Q3〕 **처리량 카드 Done** — fleet `GET /timeline/throughput` → KpiStrip 「오늘 완료」(되감기 중 뺌). 평균 임무 소요는 후속(상관키 스키마). 〔#178 Q1〕 **별도 설계 세션 이월** — 백엔드 계약 선행(InitFleet 생명주기·주소 계약 부재·3축 A/B/C, B12). 잔여 = Q3 평균 소요 · Q1(설계 세션) · 자리 라벨/타입(D1 (A)→(B))·TASK-146(작업 탭 셋째 층) · WebRTC = §이월 B11 | 없음 |
| ~~**TASK-066**~~ | ~~servers/order-sim (오더 시뮬레이션)~~ | MS-008 | **Done (#159) — 종결.** ①②③(a:`DeadlineExceeded`·b:`AlarmRaised` 알람 ADR-050)④(재시작 생존 관측 tracer: `fleet-epoch` 헤더+고아 정리) 관통. 이월 라우팅: ④ 지속·복구→**TASK-170** · DB/3프로세스→TASK-067 · 대조 뷰→프론트 · B20→로봇축 · 복수 라이브→TASK-060. 상세=[task_registry](../../../04_implementation/task_registry.md) TASK-066 | 없음 |
| ~~**TASK-170**~~ | ~~Fleet 재시작 영속·복구 + 재커미션~~ | MS-005 + MS-008 | **S0~S5 Done + ㉮ 복구 드릴 실증 (#175) · ADR-051 Accepted (#160·#165).** ㉮(#175) = 전 mTLS·도커 3서버에서 Fleet mid-flight kill→동일 store 재시작 "restored 136 orders, 140 missions"·복구 후 처리 지속 · `run-local-stack.ps1 -RestartFleet` 재현 배선. 〔S5〕 무도커 2프로세스 "restored 12". S3b SQLite durable + S3 미션 재구성(conduit 실 gRPC). **잔여 = live 이어받기 루프**(=conduit-robot 구동 확장, `report_recovery` 계약 이미 존재 — B2/실 vda5050 게이트 아님). 상세=[tasks/TASK-170.md](../../../04_implementation/tasks/TASK-170.md)·[ADR-051](../../../03_design_artifacts/adrs/ADR-051_Fleet_Restart_Recovery.md) | 없음 |
| **TASK-171** | **`conduit` 네이티브 로봇 프로토콜 (Phase 1~2)** | MS-005 + MS-008 | **Phase 1 + Phase 2 착지 (#162·#163)** — 매처 게이트(비선형 DAG→`dag_execution`→VDA5050 거절) + `recovery_policy_for` 배선 + 포트 dispatch 완전 충실도(mission_id·depends_on·mission_source) + **MQTT B2(#163)**: 워크스페이스 최초 실 MQTT(rumqttc dep·rumqttd dev-dep) · `MqttConduitAdapter`+`MqttConduitRobot`(gRPC 형제·**연결방향 역전** robot→broker) · 같은 `pb` 계약(prost)·`to_pb_dispatch` 추출 · **앱-레벨 ack**(DispatchAck.task_id 상관·ack 토픽·dispatch accept/reject 왕복, gRPC 동등) · **mTLS**(probe-tls 재사용·`connect_mtls`/`serve_mtls`·rumqttc use-rustls-no-provider ring 일원화·rumqttd verify-client-cert·무인증서 거부 실증) · **오더 래퍼 전선**(external_id → §D2 ✗ 전량 커버) · **adapter I/O 전용 스레드**(런타임 소유 제거·단일 I/O 스레드·채널 통신·drop-guard 종료) · tracer 7. 검증 conduit 7·fleet lib 190·serve 233·probe-tests 72(라이선스 tripwire green)·workspace green·clippy/fmt 0. **Phase 2 코어 닫힘** — 잔여=실3프로세스(TASK-067). 상세=[tasks/TASK-171.md](../../../04_implementation/tasks/TASK-171.md) | 없음 |
| **TASK-160** | **소프트웨어 세 영역 화면 (패키지 · 릴리즈 · 인스턴스 + agent 발견)** | MS-007 | **슬라이스 0·1·2 Done · B46-A Done (#165) · B46-B Done (#166).** **B46-B** = 강제 종료 액션(`CONTROL_FORCE_STOP` verb·`kill_matching` pid kill·`POST /force-stop` developer·개체 결속 409 거절·확인 다이얼로그) — **실 hung 프로세스 브라우저 관통 실측 완료, 이월 없음**. 상세 = [tasks/TASK-160.md](../../../04_implementation/tasks/TASK-160.md §B46) | 없음 |
| ~~**TASK-172**~~ | ~~운영현황 하루 이력 (서버측 보존·집계, 달력일)~~ | MS-008 | **S0~S3 + S4a·S4b Done → 완주 (#169·#170, ADR-056).** 〔S4b #170〕 보존 설정 UI = **되감기 바 톱니 → 다이얼로그**(시안 회신이 Master 개입 3건으로 전역 페이지에서 이동 — 보존값은 fleet마다 다르니 관제 뷰 맥락에). `RetentionSettings.tsx`·RewindBar 톱니·`getRetention`/`putRetention`·RBAC `fleet:configRetention`(사다리 구현). vitest 235·e2e 24/24 실 스택 왕복. 〔S4a〕 fleet 소유·영속·런타임 실효 `GET/PUT /config/retention`(Administrator+). 상세=[tasks/TASK-172.md](../../../04_implementation/tasks/TASK-172.md) 〔S3 #170〕 프루닝을 이벤트 결속→**실 벽시계·유휴 안전**: 채널 `std::sync::mpsc`(`recv_timeout`)·startup+시간 기반 프루닝·`RETENTION_DAYS_DEFAULT` SSOT. **Master 결정 = mcap(24h)↔ops(30d) 두 축 유지 + 관계 문서화**(S4에서 함께 노출). writer_tests 3·serve 244·실 바이너리 구동(stale 프루닝·라이브 4행). 〔S0~S2 #169〕 카운트·목록을 클라 200-cap(개수축) 아닌 **서버 SQLite 이벤트 인덱스**에서 **오늘(달력일·서버 로컬 TZ) 창** 집계·페이지 → 세션 내내 누적 안 함·자정 리셋·리와인드 무관. S1=`timeline_index.rs`+writer 스레드+serve 세 번째 sink+`/timeline/summary`·`/list`(보존 30일 config). S2=클라 카운트(summary)+「더 보기」(list 페이징·카운트=목록 일치). 검증 serve 241·vitest 231·e2e 23/23. **다음 = S3 프루닝 정착 → S4 설정 페이지.** ⚠ S2b 교차 run 벽시계 후속. 상세=[tasks/TASK-172.md](../../../04_implementation/tasks/TASK-172.md)·[ADR-056](../../../03_design_artifacts/adrs/ADR-056_Ops_History_Daily_Index.md) | 없음 |
| **B20** | **로봇 fault 축 (알람 계약 배선 + 상시 활성 패널 + 원천 분류)** | MS-005 + MS-007 | **백엔드 관통(#167 ADR-054) + 프론트(#168 알람 탭 「활성」) + 원천 분류·미스매치(#169 ADR-055).** #169: 알람 원천 3값(Robot/Control/Platform 예약)·`AlarmOrigin` 필드·미스매치 감지기(`robot_state_mismatch` Control 상시)·타임라인 축 기동(접속 시 실 녹화 시드). 상세=[ADR-055](../../../03_design_artifacts/adrs/ADR-055_Alarm_Origin_Taxonomy.md). 〔#167 원문 ADR-054〕 — `AlarmGrade`/`SafetyZone`/`core/probe-alarm` 배선(호출자 0이었음): probe-alarm(`recovery`+`reconcile_source`)·계약(`ReportedAlarm`+`RobotStateUpdated.alarms`)·Fleet(`AlarmManager`·`FleetUpdate.alarms`+`RobotLive.alarm_grade`·AlarmRaised/**첫 AlarmCleared** 발행)·conduit(첫 발행자·loopback `report_alarms`)·vda5050(빈). 트레이서 `conduit_alarms`(실 gRPC 래치 E-stop→raise→clear). 상세=[ADR-054](../../../03_design_artifacts/adrs/ADR-054_Robot_Alarm_Contract_Shape.md)·[설계노트](../../../03_design_artifacts/design_decisions_robot_alarm_axis.md) | **프론트 상시 알람 패널 = 시안 대기**(Master 수정 후 회신) |
| ~~**TASK-064**~~ | ~~`servers/agent` — 대리인(발견 · 코디네이션 · 원격 설치)~~ | MS-008 | **Done (#157) · 종결 (#158).** ①②③·④-a/b/c/d 전부(발견·헬스·전송·설치·롤백·콘솔 SW 업데이트 주문 브리지). ⚠ 실 3서버 왕복·mTLS·per-robot 거부 → TASK-067. 상세=[tasks/TASK-064.md](../../../04_implementation/tasks/TASK-064.md)·[task_registry](../../../04_implementation/task_registry.md) | 없음 |
| **TASK-149** | **SW 패키지 서명 발급 도구 + 키 관리 절차** | MS-008 | **In Progress — 도구 Done (#144)** · `solution-sign-package`(keygen/sign/public/verify). 개인키는 파일로만 · 덮어쓰기 거절 · 종료 코드로도 말한다 · 회전은 `OTA_PUBLIC_KEY` 쉼표 목록. 잔여 = **키 보관·교체 운영 절차 문서** | 없음 |
| **TASK-065** | **OTA 배포 파이프라인 (첫 설치 · 개체 결속)** | MS-008 | **In Progress — 결속 Done (#144)** · 마이그레이션 0030(FK 2 + 최대 한 대 CHECK + 뷰가 시리얼) · `instance_config`→`env` 관통 · 첫 설치는 **사람만** 승인(`install::admit`). 잔여 = 안전 검사 순서 심화 · 무인 재설치 근거(TASK-150 과) | 없음 |
| ~~TASK-166~~ | ~~로봇 상태 축 분리 (모드=물리 키 / 활동 / 이상)~~ | MS-005 | **Done (#148·#150) — ①~④ 전부.** ④ 에서 시안이 ③ 의 로스터 확장을 되돌리게 했다(칩+태그 두 축). 색 규범 조사로 `docs/hmi/` 신설. 브라우저 실측 완료 | 해소 |
| **TASK-169** | **운반물 보유 잠금 (판정 · 할당 게이트 · 화면에서 푸는 자리)** | MS-005 + MS-007 | **Planned — #150 신설(B26 승격)** — Master 현장 지식: 짐 실은 로봇은 치우기 전까지 새 작업을 못 받는다. 실측 = 강제 취소가 `current_task` 를 지워 **할당 풀에 돌아온다**. 설계는 ADR-035 에 이미 있다 | TASK-166 ①②③ (해소) |
| **TASK-152** | **ports API 표면 경화 (ADR-019 §4 이행 장치)** | MS-011 | **In Progress** — ①~④ Done (#104) · **⑤ 분리 이월** | 첫 실어댑터 착수 전 |
| TASK-129 | SimulatorControlPort (Solution↔Simulator 관리 평면) | MS-006 | Planned — **⚠ 형태 재고(#136)**: ADR-043/TASK-158 이 *"Solution DB = 설정 SSOT + 스냅샷·해시 push"* 관용구를 실증했다. 새 포트 신설 vs **그 관용구의 두 번째 소비자** | TASK-052/087/016 |
| TASK-156 | 로봇↔CAD 프레임 정합 (N-점 SE(2) 강체변환) | MS-012 | Planned (#106 신설, ADR-027 · 저장 키는 ADR-031 로 정정) | **이월 B14 트리거** — sim 측위 오차 모델 또는 첫 실어댑터 |

> **#207 정리** — `TASK-175` 가 **두 줄이었다**(위 = Done #205 · 아래 = In Progress #188 옛 행) · `TASK-058E` 는 #141 이 「다음 정리에서 퇴장」 이라 적어 둔 행 · `TASK-176` 은 셀 본문이 Done 인데 머리만 In Progress — 셋 다 이 표에만 남아 있던 잔존이고 완료분 SSOT 는 원장(`task_registry.md`)이다. 세 건 정리.

> **#136 정정** — `TASK-058`(**Done #111**)과 `TASK-130`(**Done #117**)이 이 표에만 활성으로 남아 있었다(원장 `task_registry.md` 는 둘 다 Done). 완료분 SSOT 는 원장이므로 이 표에서 퇴장. 진행 중 4건(059·060·066·152)과 근시일 3건만 남긴다. 전수 현황 = [work_status_snapshot.md](../../../06_evolution/work_status_snapshot.md).

- **직전 완료(요약):** MS-005(TASK-044~051+104) · MS-003(TASK-014~019) · MS-010(TASK-081~089+107~110) · MS-004 Infra(TASK-123A~H). 각 상세는 task_registry / state_archive.

---

## 오늘의 세션 Intent

> 최근 세션만. #001~#067 전체 이력은 [state_archive.md](../../../06_evolution/state_archive.md) `오늘의 세션 Intent`.

| 세션 | 날짜 | 세션 Intent | 대상 | 결과 |
|------|------|------------|------|------|
| **#207** | 2026-09-20 | **브리핑 → 「디자인 동기화 해주고, 백로그 남은것 처리하자」(반입 + B55 · B48 · 위저드 회전 칸) → 「my_state 는 적절히 수정」 → 「B70 시작하자」(S1 · S2) → 「커밋 푸쉬하고, 풀런한번 돌려봐」 → 풀런 뒷일 → 「마무리」** | design/ 시안 11 · FleetView · ci.yml · lib.rs · ProtocolsView · PortLayout · cellArray(신설) · CellArrayField · EquipmentPortsField · editorCards · 로케일 3벌 · e2e(protocols · equipments) · agent_discovery.rs · CLAUDE.md | **B55 · B48 · 위저드 회전 칸 · B70 종결 · B71 신설 · HEAD 적색 정정 1** — e2e 107 통과(skip 1) · tsc/eslint 0 · vitest 334 · **CI 2회(풀런 5/6 초록 · 288 환산분 + 한 레그 8 · 잔여 ≈ 21)** · 커밋 12 · 푸시 5 |
| **#206** | 2026-09-18 | **B 시리즈 넷 + ADR-074 + 디자인 두 판 반입 · 요청 23 발행**(마감 커밋이 my_state 동기화를 적었으나 실제로는 갱신되지 않아 **#207 이 채웠다**) | 로케일 3벌 · sw 집계 · BackgroundEditor · purge 스크립트 · 0071 · 0072 | **B69 · B67 · B68 · B66 종결 · ADR-074** — 개발 DB purge 248건(잔재 0) |
| **#205** | 2026-09-17~18 | **브리핑 + 디자인 MCP 실측 → 「권고 처리하고 작업시작」(반입 경로 개정 · 시안 30 원본화 · 요청 22) → TASK-175 S1 → 「이어서하자」 S2 → S3 → Done → 「B65, B62 처리하고 세션마감」 → 마감** | design_import.py · CLAUDE.md · features/background(신설) · VersionTab · BackgroundsView · MasterDetailShell · OrganizationField · BatchCreateDialog · e2e(background-editor 신설 · sw-packages · helpers) | **TASK-175 Done · B68 신설 · B65 · B62 종결** — tsc/eslint 0 · vitest 330 · e2e 전체 106 통과(skip 1) · 스크린샷 14 · 서버 변경 없음 · 커밋 12(코드 6) 전부 `[skip ci]` · 마감 푸시 1회 |
| — | — | 〔#204 · #203 세션 Intent 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#207 마무리 하베스트 이관분`〕 (R1 — 최근 3세션 = #207·#206·#205) | — | — |
| — | — | 이전 세션(#202) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#205 마무리 하베스트 이관분` (R1 — 최근 3세션 = #205·#204·#203) | — | — |
| — | — | 이전 세션(#201) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#204 마무리 하베스트 이관분` (R1 — 최근 3세션 = #204·#203·#202) | — | — |
| — | — | 이전 세션(#200) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#203 마무리 하베스트 이관분` (R1 — 최근 3세션 = #203·#202·#201) | — | — |
| — | — | 이전 세션(#199) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#202 마무리 하베스트 이관분` (R1 — 최근 3세션 = #202·#201·#200) | — | — |
| — | — | 이전 세션(#198 · #197) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#201 마무리 하베스트 이관분` (R1 — 최근 3세션 = #201·#200·#199) | — | — |
| — | — | 이전 세션(#196 ~ #137) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#199 마무리 하베스트 이관분` (R1 — 최근 3세션 = #199·#198·#197) | — | — |
| — | — | 이전 세션(#140) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#143 마무리 하베스트 이관분` | — | — |
| — | — | 이전 세션(#139) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#142 마무리 하베스트 이관분` (R1 — 최근 3세션 = #142·#141·#140) | — | — |
| — | — | 이전 세션(#138) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#141 마무리 하베스트 이관분` (R1 — 최근 3세션 = #141·#140·#139) | — | — |
| — | — | 이전 세션(#136·#135·#134) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#139 마무리 하베스트 이관분` (R1 — 최근 3세션 = #139·#138·#137) | — | — |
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

**#207 마감 → 다음 = ① `solution-db` 를 한 번 더 태울지 Master 결정**(≈ 8 환산분 · **잔여 ≈ 21** · 내 권고는 10/1 리셋까지 미루기 — 고친 코드는 로컬 통과이고 실패는 러너의 링커에서 났다) **② 백로그에서 고른다**(B71 은 **트리거 대기** — 주소 선호 순서가 현장 배치에 달린 Master 판단 자리다 · B60 묶음) **③ 🎨 디자인 회신 하나**(`LayoutEditor` 카드 머리 변경이 의도인지 — Master 가 「동기화」 한마디) **④ 리셋 뒤 `only=rust-linux` 갈래 확인**(매트릭스를 `fromJSON` 으로 좁히는 표현식이 아직 안 돌았다). ⚠ **로컬** — `solution-serve-test`(:8080) · docker `probe-postgres` · `probe-redis` **마감에서 셋 다 내렸다.**

> 단일 SSOT = `project_state.md` §다음 시작점. 아래는 요약.

**#206 마감 → 다음 = ① ⏰ 9/21 CI 풀런**(미검증 ≈ 108 · 크로스 OS 위험 없음 · 잔여분 · 예상 소모를 Master 에게 먼저) ② 백로그 표에서 고른다(B60 묶음 · 위저드 회전 칸). Master 손 · 디자인 대기 = 없음. ⚠ **로컬** — `solution-serve-test` 는 마감 때 내렸다(다음 기동 = 픽스처 OTA 키 · 0072 까지 적용된 빌드) · docker `probe-postgres` · `probe-redis` 켜 둔 채. 〔#206 중반〕 **다음 = ① Master 손 셋**(ⓐ 개발 DB 청소 `node deploy/purge-test-data-api.mjs --apply` — 권한 분류기가 AI 실행을 막았다 · 서버 :8080 떠 있음 ⓑ 디자인 「동기화」 = 요청 23 운반물 칸 이름 시안 ⓒ 핸들링 고정 어휘 결정) ② ⏰ **9/21 CI 풀런**(미검증 코드 커밋 ≈ 103 · 크로스 OS 위험 없음) ③ 백로그 표에서 고른다(B60 묶음 · 위저드 회전 칸). ✅ 이번 세션 = B69 · B67 · B68 · B66 종결 + 디자인 반입 + 요청 23 푸시. ⚠ **로컬** — `solution-serve-test`(:8080 · 오늘 빌드 = 0071 + republish) 떠 있음 · docker `probe-postgres` · `probe-redis` Up.
〔이전〕 **#205 마감 → 다음 = ⓪ B69**(운반물 칸 이름 「적재 방식」 · 「인식 방식」 — Master 결정 · 기록만 하고 마감했다) **① 백로그**(B66 개발 DB 잔재 · B67 SW 지원 OS 집계 · B68 래스터 보정 발행 경로) ② ⏰ **9/21 CI 풀런**(미검증 코드 커밋 98 · 크로스 OS 위험 없음 · 실행 전 잔여분 · 예상 소모를 Master 에게) ③ Master 결정 = 핸들링 고정 어휘 · 🎨 회신 대기 = 요청 22(규약 §2 · 시안 아님). ⚠ **로컬** — `solution-serve-test` 는 마감 때 내렸다(마지막 기동은 **픽스처 OTA 키** — `sw-packages` 성공 경로를 돌리려면 그 키로 띄운다 · 스펙 헤더) · docker `probe-postgres` · `probe-redis` 는 켜 둔 채.
〔이전〕 **#204 마감 → 다음 = TASK-175 S1** · B62 · B65 · B66 · B67 · 9/21 풀런(92) · 핸들링 고정 어휘. 〔#205 보충 — #203 · #204 마감이 이 줄을 남기지 않았다〕
〔이전〕 **#202 마감 → 다음 = ① B63**(노드 제약 `bidirectional` · 고아 운영 오버라이드 행 — Master 「디자인 수정 반영이 끝나면 같이」 · TASK-187 이 닫혔으니 차례) ② 🎨 요청 19 회신(+ 항목 10 icon-map §16 정정 · `design-context.md` 미커밋) ③ ⏰ 9/21 CI 풀런(미검증 코드 커밋 83 · 크로스 OS 위험 없음) ④ 그 뒤 = TASK-188 → TASK-175 S1 · B62(규칙 36 콤보 v 왼쪽을 설비 속성 카드에도 · `COMBO_CHEVRON_LEFT_SX` 공용). ⚠ **로컬** — `solution-serve-test`(:8080) 는 마감 때 **껐다** · docker `probe-postgres` · `probe-redis` Up · 스크래치 OTA 키는 세션마다 새로. 상세 = project_state §다음 시작점.
〔#201 · #200 다음 시작점 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#205 마무리 하베스트 이관분` (R1)〕
〔#199 다음 시작점 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#202 마무리 하베스트 이관분` (R1)〕
〔#198 · #197 다음 시작점 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#201 마무리 하베스트 이관분` (R1)〕
〔#195 이하 다음 시작점 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#199 마무리 하베스트 이관분` (R1)〕

## 최근 결정/작업 메모

> 최근만. #061~#031 상세는 [state_archive.md](../../../06_evolution/state_archive.md) `최근 결정/작업 메모`.

- **#207 (2026-09-20)**: **Master 결정** — 「디자인 동기화 + 백로그」 · 「B70 시작」 · 「풀런 한번 돌려봐」(9/21 예정을 하루 당김) · 갈래 질문에 **ⓐ**(잡 선택 입력을 달아 한 레그만). **AI 판단** — 위저드 회전 칸을 시안 근거로 종결 · B70 ⓒ(SW 열 폭)는 열 구성이 달라 대응물 부재로 종결 · 도움 한 줄은 **고칠 수 있을 때만**(읽기 화면은 「칸이 말한다」) · 두 번째 CI 태우기는 임의로 하지 않고 보고. **교훈** — ⓐ **초록 리포트도 효과가 아니다**(안 돈 테스트가 `passed` 로 세어져 건수가 같다 · 가르는 것은 소요 시간) ⓑ **내 예상치의 근거가 낡았는지 먼저 본다**(8월 표로 288분을 100~130 이라 말했다) ⓒ **재실행은 옛 커밋을 돈다** — 수정 검증에 쓸 수 없다.
- **#206 (2026-09-18)**: **Master 결정** — 「B 시리즈 진행」 · 「두 칸 다 고정 어휘 · 적재 방식 = 시안 셋」(ADR-074) · purge 세 번 직접 실행 · 「디자인 로컬도 읽어」(요청 푸시 불필요). **AI 판단** — B67 목록 열 안 더함(시안) · B68 republish 는 세 포맷 한 모양 · 래스터 미리보기 = 틀 + 옛 자리 타일(OL 제약) · B66 = 가드로 봉인(원인 = #203 이 스위트를 개발 DB 로 돌림). **교훈** — 「없다」는 코드로(「맞출 각도」) · 기록과 기억이 다르면 묻는다(고정 어휘) · purge 는 두 바퀴.
- **(#202 · #201 · #200 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#206 마무리 하베스트 이관분` — R1 최근 3세션 = #206·#205·#204)**
- **(#199 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#202 마무리 하베스트 이관분` — R1 최근 3세션 = #202·#201·#200)**
- **(#198 · #197 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#201 마무리 하베스트 이관분` — R1 최근 3세션 = #201·#200·#199)**
- **(#194 · #187 · #186 · #185 · #182 · #164-B · #164 · #163 · #158 · #159 · #149 · #143 · #141 · #135 · #134 · #129 · #125 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#199 마무리 하베스트 이관분` — R1 최근 3세션 = #199·#198·#197)**
- **(#160 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#163 마무리 하베스트 이관분` — R1 최근 3세션 = #163·#162·#161)** — A(order-sim 대조 뷰) + B(TASK-170 재시작 복구 ADR-051 S0~S4). 교훈: 경계 주장은 구조체로 실측(복원 단위=미션·(미션+태스크)⊃VDA5050) · 파급은 코드가 정정(16곳→1곳) · tracer→slice→seam 점증 → 메모리 `verify-expressiveness-boundaries-against-structs`.
- **(#157 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#160 마무리 하베스트 이관분` — R1 최근 3세션 = #160·#159·#158)** — TASK-064 ④-d 콘솔 SW 업데이트 주문 다이얼로그 + 제출 브리지. 교훈: 「전선까지 서 있다」가 반쪽(`declared-is-not-effective`, ADR-049 신설) · 실 브라우저가 heading vs dialog 갈랐다(`verify-by-running`).
- **(#156 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#159 마무리 하베스트 이관분` — R1 최근 3세션 = #159·#158·#157)** — TASK-064 ④-c-②-a(신호→설치)+③(완료 loopback)+②-b(전송 mTLS) → ④ 백엔드 관통. 교훈: 신설 전 있는 것부터(4번째 재발) · 실사가 두 슬라이스 연속 계획 정정.
- **(#155 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#158 마무리 하베스트 이관분` — R1 최근 3세션 = #158·#157·#156)** — TASK-064 ④-b-②b 주차·hold + ④-c-① Fleet→Solution 신호. 교훈: Master 결정이 hold 를 2 task 로 갈랐다 · 큰 슬라이스는 tracer 로 방향부터 · ⚠ Solution 통합 미실행(DB 게이트).
- **(#154 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#157 마무리 하베스트 이관분` — R1 최근 3세션 = #157·#156·#155)** — TASK-064 ④-b-②a 배차 전 핀 + `Move.robot` 소비처. 교훈: **실사가 설계를 굳혔다**(`mission_robot` 재사용 = 배정 코드 무변경) · 의도적 경계(전선 미탑재는 ②b).
- **(#153 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#156 마무리 하베스트 이관분` — R1 최근 3세션 = #156·#155·#154)** — TASK-064 ④-b-① 엔드투엔드. 교훈: **설계 서사가 약속한 배선은 실사로 확인**(포트 주석·§1-2 둘 다 미구현이었다 → 메모리 `declared-is-not-effective`).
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

- **#207 — `solution-db` 재실행 여부(Master 결정 · 잔여 ≈ 21) · B71(트리거 대기) · 🎨 `LayoutEditor` 카드 머리 회신 · `only=rust-linux` 갈래 확인(리셋 뒤)** · ~~B55 · B48 · 위저드 회전 칸 · B70~~(✅ #207 종결) · ~~⏰ 9/21 풀런~~(✅ 9/20 실행)
- **#206 — ⏰ 9/21 풀런(≈108 · 첫 일) · 임포트 위저드 회전 칸 · 래스터 미리보기 타일 재샘플(현장 요구 때)** · ~~B69 · B67 · B68 · B66~~(✅ #206 종결) · ~~요청 22 · 23 회신~~(✅ 반입) · ~~purge~~(✅ 248) · ~~고정 어휘~~(✅ ADR-074)
- 〔#202 · #201 · #199 이월 줄 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#206 마무리 하베스트 이관분`〕
- **#205 — ~~B69~~ · ~~B66 · B67 · B68~~(✅ #206) · 임포트 위저드의 회전 칸 · ~~🎨 요청 22 회신~~(✅ #206) · ⏰ 9/21 풀런(98) · Master 결정 = 핸들링 고정 어휘** · ~~B62 · B65~~(✅ #205 종결) · ~~TASK-175~~(✅ Done)
- **#188 — TASK-176 화면**(A 회신 기준 · ⑧ 운반물 타입 계약 + `reach_mm` 서버 포함) · **TASK-175 S1~S3**(B 회신 뒤 · 위저드 `description` 필수 전환) · **디자인 B·C 회신 대기**(RBAC 표 되돌림 · 「출발점」 셀렉트 판단) · **TASK-174 ⓕ**(C 회신 뒤) · **조직 컬럼 rename**(화면과 함께) · **배치 시 포트 자동 생성**(ADR-066 결정 4 · C 뒤) · **Master 검수 대기 서버 판단**(조직 소유 = 필터 축 · `referenced_by.live` 은퇴 포함 · `comm_id` 보존 · 없는 사용자명 미기록 · #188 AI 판단 = 위저드 설명 선택 유지 · 잠금 = 무기한 `locked_until` · 활동 이력 = 행위자 기준 · 설비 배치 이름 = 시리얼 채번) · ⏰ 9/21 CI 풀런(미검증 코드 커밋 #187 4 + #188 1).
- **#187 — TASK-174 ⓕ**(설비 카드 오버라이드 축소 · Master 시안 손질본 뒤) · **ADR-064 확인** · **TASK-176**(②③⑥⑤④ 화면) · **TASK-175**(S0~S3) · **디자인 2차 마스터 요청 대기**(「출발점」 셀렉트 존치 판단 포함) · **월드팩 → 승격 산출물 정렬 ADR 후보** · **Master 검수 판단 15건**(#186 7 + #187 8) · 기존 결함 2(`sw_instances` 테스트 원시 파라미터 · `test_support_gate` expect_used).
- ~~**#186 — TASK-174 후속 6건**~~(5/6 Done #187 · ⓕ 만 위로) · ~~**Master 검수 판단 7건**~~(위 15건에 합류) · **⏰ 9/21 CI 풀런**(그전 `[skip ci]`) · **표준 행 표 액션 숨김**(공용 CrudTable) · **`tests/test_support_gate.rs` expect_used 3**(feature clippy 조합, CI 무관) · **`sw_instances` 테스트 원시 `?organization_id=`**(누적 행에 밀리는 기존 결함).
- **#130 신설 — CI 는 무료 분을 쓴다.** 비공개 리포라 실행마다 계정 쿼터를 소모하고(Free 월 2,000분 · macOS 10× · 결제수단 없으면 소진 시 **차단**), 8/1~8/2 이틀에 **69%** 를 썼다. 정책 SSOT = `CLAUDE.md` §CI 실행 정책(**기본 스킵**, 6조건일 때만 실행). **9월 이후 이 정책으로 무료 분을 쓴다**(Master).
- **#130 신설 — 공개 전환은 열린 판단.** 표준 러너가 무료가 되지만 **커밋 521개 전부**가 공개되고, `b9e0b3f`(#106 기록 문구 정리) **이전 327 커밋에 옛 문구가 남아 있다**. 실제 비밀키는 히스토리에 없다(확인 완료). **IP·고용 경계 판단이 선행하므로 AI 가 정하지 않는다.**
- **단일 SSOT = project_state §이월 백로그 표(상시 휴대, #105 신설).** ⚠ **#141**: 그 표가 `0663d97`(#139 마감)의 R1 하베스트에 딸려 나가 **두 세션 동안 없었고**, `git show 0663d97^:…` 로 **전문 복원**했다. R1 규칙에 *"이 표는 하베스트 대상이 아니다"* 를 박았다. 본 문서의 구 저심각 목록(TASK-134·TASK-104 실드라이버 후속·e2e 헬퍼 추출·TASK-049 리뷰 노트 3건·TASK-130 de-sim)은 그 표의 C2 행으로 이관.

---

## 참조 세션 로그

> 최근만. #001~#043 전체 표는 [state_archive.md](../../../06_evolution/state_archive.md) `참조 세션 로그`.

| 세션 | 날짜 | 주요 내용 |
|------|------|----------|
| **#207** | 2026-09-20 | **디자인 반입 · B55 · B48 · B70 종결 · B71 신설 · CI 풀런(5/6 초록 · 288 환산분) · `only` 입력** → [session_2026-09-20_001.md](session_logs/session_2026-09-20_001.md) |
| **#206** | 2026-09-18 | **B69 · B67 · B68 · B66 종결 · 디자인 반입(규약 §2 · BackgroundEditor) · 요청 23** → [session_2026-09-18_001.md](session_logs/session_2026-09-18_001.md) |
| **#205** | 2026-09-17~18 | **디자인 MCP 반입 경로 · TASK-175 Done(S1 · S2 · S3) · B68 신설 · B65 · B62 종결** → [session_2026-09-17_002.md](session_logs/session_2026-09-17_002.md) |
| **#204** | 2026-09-17 | **TASK-188 S3 · S4 · S5 → Done · 디자인 회신 반입(앞 판 여덟)** → [session_2026-09-17_001.md](session_logs/session_2026-09-17_001.md) |
| **#203** | 2026-09-16~17 | **B63 종결(ADR-068 A3) · 디자인 5차 · 6차 반입 · TASK-188 S1 · S2** → [session_2026-09-16_002.md](session_logs/session_2026-09-16_002.md) |
| **#202** | 2026-09-16 | **TASK-187 S5 · S7 · S9 → Done** — 편집 카드 한 틀(`editorCards` · `CardRow`) · id 편집 `rename` · 링크 끝 콤보 + 집기 · Ctrl 여러 개 고르기 + 정렬 여섯 · e2e 신설 · 스크린샷 7 → [session_2026-09-16_001.md](session_logs/session_2026-09-16_001.md) |
| **#201** | 2026-09-15~16 | **디자인 회신 반입 · ADR-073 · TASK-186 S1 · S2 · TASK-187 S1~S4 · S6 · S8** → [session_2026-09-15_001.md](session_logs/session_2026-09-15_001.md) |
| **#200** | 2026-09-14 | **디자인 4차 요청 · ADR-072 · ADR-066 통합본 · TASK-184 · 185** → [session_2026-09-14_001.md](session_logs/session_2026-09-14_001.md) |
| — | — | #199 행 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#202 마무리 하베스트 이관분` |
| — | — | #198 · #197 행 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#201 마무리 하베스트 이관분` |
| — | — | #196 이하 행 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#199 마무리 하베스트 이관분` (이 표는 #189~#196 · #124~#142 가 원래 비어 있었다 — 세션별 상세 = 각 세션 로그) |

- 더 이전(#001~#066)은 `session_logs/` 디렉토리 + [state_archive.md](../../../06_evolution/state_archive.md).
