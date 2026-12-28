# TASK-160 — 소프트웨어 세 영역 화면 (패키지 · 릴리즈 · 인스턴스 + agent 발견)

> **문서 역할:** Instance (상세 Task 문서). registry 본문은 요약 + 이 문서 포인터.
> **#145 착수** — 시안 검수(Master, 2026-08-06)가 **OS 축**을 새로 세웠고, 그것이
> 화면보다 **서버 도메인을 먼저** 움직인다. 이 문서는 그 정렬(슬라이스 0)부터 담는다.

| 항목 | 내용 |
|------|------|
| Task ID | TASK-160 |
| 관련 Milestone | MS-007 (ADR-046 실행 3단계) |
| 관련 Intent | INT-005 |
| 담당 | Forge (슬라이스 0·1) + Lux (슬라이스 2) |
| 상태 | **Done (#166)** — **슬라이스 0·1·2 Done (#145·#146·#147)** — 서버 도메인 정렬 + 원격 조작 REST(observe/control/install) + 화면 3탭(브라우저 실측). **B46-A Done (#165)** — 5번째 상태(무응답) 관통. **B46-B Done (#166)** — 강제 종료 액션(`CONTROL_FORCE_STOP` verb + `kill_matching` pid kill + `POST /force-stop` developer + 개체 결속 거절 + 확인 다이얼로그). **실 hung 프로세스 브라우저 관통 실측 완료 — 이월 없음** |
| 의존 | TASK-159(Done) · TASK-064 ③(Done) |
| 근거 문서 | ADR-046 · ADR-047 · ADR-048 · ADR-030 · `design-context.md`(캔버스 정본) |

---

## 왜 화면보다 도메인이 먼저인가

시안이 **그리다가 사실을 하나 찾아냈다**. Master 원문:

> *"배포에는 OS축이 절대적인 사실을 늦게 인지했고, 어느 SW배포 사이트나 환경에서도
> OS용 설치파일을 먼저 받게 되는데 (…) 절대적으로 필요한 것 같으니"*

ADR-046 이 3층을 정의할 때 없었고, TASK-159 가 테이블을 만들 때 없었고, **#144 가 설치
경로를 통째로 관통시킬 때도 없었다** — 지금 릴리즈는 파일 하나·해시 하나·서명 하나다.
화면부터 만들면 OS 칸이 **화면에서만** 참이 된다.

**지금 나온 것이 싸다** — 릴리즈는 발행 후 불변이라 기존 행을 재해석할 일이 없고,
개발 원장의 `sw_packages` · `sw_instances` 는 **둘 다 0행**이다(#145 실측).

---

## 지금 형상 — 한 테이블이 두 층을 겸하고 있다

```mermaid
erDiagram
    sw_packages {
        uuid   id  PK
        string name        "실은 계열 이름 — 문자열로만 존재"
        string version     "실은 릴리즈"
        string target_device_type
        string package_hash  "아티팩트 하나"
        string signature
        string storage_path
    }
    sw_instances {
        uuid id PK
        uuid release_id FK "→ sw_packages"
        uuid organization_id FK
        string host_name
    }
    sw_packages ||--o{ sw_instances : "설치본"
```

**계열은 테이블이 아니다** — `name` 이 같은 행들을 묶은 파생 개념이고, 0029 주석이
*"계열 실체화는 트리거 대기"* 라 적어 두었다. **시안이 그 트리거다**(패키지 탭이 계열을
행으로 세우고 `+추가`·`편집`을 건다).

그리고 **OS 가 어디에도 없다.**

---

## 다음 형상 — 3층 + 아티팩트

```mermaid
erDiagram
    sw_packages {
        uuid   id PK
        string name UK "계열 = 모델. probe-agent · fleet-control · robot-drive …"
        string target_device_type "라벨. 설치를 막지 않는다"
        string description
    }
    sw_releases {
        uuid   id PK
        uuid   package_id FK
        string version "UK(package_id, version)"
    }
    sw_release_artifacts {
        uuid   id PK
        uuid   release_id FK
        string os "linux / windows / macos — UK(release_id, os)"
        string package_hash UK
        string signature
        bigint file_size_bytes
        string storage_path
    }
    sw_instances {
        uuid id PK
        uuid artifact_id FK "설치된 것은 OS 빌드 하나다"
        uuid organization_id FK "설치본마다 각자 든다"
        uuid robot_instance_id FK
        uuid equipment_id FK
        string host_name
    }
    sw_packages ||--o{ sw_releases : "버전들"
    sw_releases ||--o{ sw_release_artifacts : "OS별 빌드"
    sw_release_artifacts ||--o{ sw_instances : "설치본"
```

### 결정 3건

**D1 — 릴리즈는 「버전 행 + OS별 아티팩트 자식」이지, OS마다 한 행이 아니다.**
같은 버전의 Linux 빌드와 Windows 빌드는 **한 판에서 나온 것**이다. 이를 두 행으로 두면
*"이 버전"* 이 원장에 없고 **문자열 비교로만** 존재하게 되는데, 그것이 정확히 지금 계열이
겪고 있는 결함이다 — **한 층 아래에서 같은 실수를 반복하지 않는다.** 시안이 요구한
*"목록은 버전 한 행에 OS 아이콘으로 접고, 노트는 버전 단위로 한 번"* 도 이 모양에서만
성립한다.

**D2 — `sw_instances` 는 아티팩트를 가리킨다.**
호스트에 실제로 깔린 것은 OS 빌드 하나다. 계열·버전·OS·배포 대상은 전부 파생이라
뷰가 실어 주고, *"어느 조직에서 어떤 모델·버전이 도는가"* 는 조인 하나 더로 그대로 답한다.
설치 시 **그 호스트 OS 의 아티팩트가 없으면 고를 것이 없다** — 시안의 설치 폼 규칙이
스키마에서 바로 나온다.

**D3 — 배포 대상은 계열의 라벨이고, 설치 관문이 아니다** (Master #145).
실측: `target_device_type` 을 판정에 쓰는 곳은 **옛 OTA API `/deploy` 한 곳**뿐이고,
그것도 **부르는 쪽이 자기가 무슨 기계인지 신고한 값**과 대조한다 — 실제 호스트를 보지
않는다. #144 가 세운 진짜 설치 경로(`Stage`→`Install`)는 이 값을 아예 읽지 않는다.
Master 정리: *"agent가 설치된 Host에 SwPackage에 올라온 SW릴리즈를 선택해서 설치·업데이트
하면 되는 것"* — **거르는 것은 OS 하나**다.
버전이 올라가도 안 바뀌는 성질이므로 자리는 계열 층이 맞다(시안 판단 유지).

### 조직은 손대지 않는다 (Master #145 교정)

한 현장에 조직이 여럿 섞인다 — A공장(솔루션) · B로보틱스/C로보틱스(로봇 개체). 그리고
HW 회사와 SW 회사가 다를 수 있다. 그래서 **호스트 단위 상속 + 자물쇠는 성립하지 않고**,
설치본이 조직을 **각자** 든다(현행 0029 그대로). 시안의 자물쇠 UI 가 수정 대상이다.

편의는 **기본값 프리필**로 준다(Master 확인) — 발견한 호스트를 등록할 때 그 호스트의
`probe-agent` 인스턴스 조직을 미리 채우되 **사람이 바꿀 수 있다.** 화면 몫이라 슬라이스 2.

---

## 슬라이스

| # | 무엇 | 왜 이 순서 |
|---|---|---|
| **0** | **서버 도메인 정렬** — 계열 실체화 + OS 축(마이그레이션 0031) · `SwPackage`→`SwRelease` 개명 · 아티팩트 표면 | 화면이 붙을 계약이 먼저 참이어야 한다 |
| **1** | **원격 조작 REST 표면** — Solution 이 agent RPC 를 부르는 라우트(설치·기동·정지·업데이트) | agent 쪽 RPC 는 **이미 있고**(#142~#144) 화면이 부를 REST 만 없다 |
| **2** | **화면 3탭** — 시안 그대로 + 발견 패널 + 조직 프리필 + `*` 범례 재조정 | 이월 **B44** 가 여기 붙는다 |

### 슬라이스 0 의 폭발 반경 (#145 실측)

- 서버: `entities/sw_packages.rs`(분해) · `entities/sw_instances.rs`(뷰·SPEC) ·
  `release_delivery.rs`(아티팩트 조회) · `openapi.rs`
- 테스트 **9파일** — `ota` · `release_delivery` · `sw_instances` · `crud` · `e2e` ·
  `list_contract` · `authz_sweep` · `agent_discovery` · `common/mod`
- 클라: `generated.ts`(재생성) · `resources.ts` · `SwPackagesView` · `SwPackageUploadDialog` ·
  `SolutionDetailView` · `navConfig` · `Breadcrumb` · E2E `sw-packages.spec.ts`

---

## 슬라이스 2 — 화면 3탭 (#147)

### 구조

한 화면이 세 층을 탭으로 든다. **탭을 갈아도 필터가 따라간다** — 시안의 칩 줄이
그 상태를 보여 주는 자리이고, 드릴다운 버튼(*"릴리즈 N건 보기"*)이 그것을 세운다.

```mermaid
flowchart LR
  subgraph shell["SoftwareView — 라우트 1개(master/sw-packages)"]
    direction TB
    tabs["탭 3 + 필터 칩 줄<br/>state: tab · pkgFilter · relFilter · orgFilter · statusFilter"]
  end
  tabs --> P["① SwPackagesPanel<br/>계열"]
  tabs --> R["② SwReleasesPanel<br/>(계열, 버전)"]
  tabs --> I["③ SwInstancesPanel<br/>설치본 + 발견"]
  P -- "릴리즈 N건 보기<br/>pkgFilter := 계열" --> R
  P -- "인스턴스 N건 보기" --> I
  R -- "이 릴리즈가 도는 곳<br/>relFilter := 릴리즈" --> I
  R -- "계열 보기" --> P
  I -- "계열 보기" --> P
```

**라우트는 안 바꾼다.** `master/sw-packages` 는 navConfig·Breadcrumb·E2E 가 이미
가리키고 있고, 이 화면의 이름은 「소프트웨어」라 경로도 여전히 맞다. 바꾸면
얻는 것 없이 네 파일이 함께 움직인다(A11 이 정한 이름 규칙과 다른 축이다).

**탭은 URL 에 안 싣는다.** 이 앱의 master-detail 선택이 전부 컴포넌트 상태이고
(`useMasterDetailSelection`), 탭만 URL 에 두면 두 관용구가 한 화면에 선다.

| 파일 | 무엇 |
|---|---|
| `SoftwareView.tsx` | 셸 — 탭 · 칩 줄 · 탭 간 상태의 단일 저자 |
| `SwPackagesPanel.tsx` | ① 계열. 목록 + 상세(제조사·설명 편집) + 등록 |
| `SwReleasesPanel.tsx` | ② 릴리즈. **현행 `SwPackagesView.tsx` 의 몸통이 이리 온다** |
| `SwInstancesPanel.tsx` | ③ 설치본 + 발견 세그 + 원격 조작 |
| `swPackageMeta.ts` | 어휘 한 곳 — 상태·분류·OS·조작 게이트 |

⚠ **현행 `SwPackagesView.tsx` 는 이름과 달리 릴리즈 화면이다**(0031 개명이 파일
이름까지 오지 않았다). 슬라이스 2 가 그 이름을 제자리로 돌린다.

### 시안이 서버 계약과 어긋난 자리 3건 (#147 실측)

**① 상태 어휘 — 시안 5종 vs 원장 4종.**
원장은 `Unknown` · `Running` · `Stopped` · `Unreachable` 이다(0029 CHECK).
시안의 **「무응답」과 「연결 끊김」을 가르는 것은 B46**(agent 가 프로세스 목록을
본다)이고 그것이 아직 없다 — 지금 둘은 `Unreachable` 한 칸이다.
→ **`opsMatrix` 를 4종으로 접는다.** 귀결로 **강제 종료는 열릴 상태가 없다**
(시안 매트릭스에서 `kill` 은 `no_response` 에서만 1이다). 시안이 이미
`강제 종료 *` 로 적어 둔 것과 어긋나지 않는다 — 계약이 없다는 뜻이 같다.

**② 「패키지 설치」에 부를 표면이 없었다 → 이 슬라이스에서 만든다 (Master 승인).**
agent `Stage`/`Install` RPC 는 #144 에 있고, 옛 `/sw-releases/{id}/deploy` 는
§D3 이 *"실제 호스트를 안 본다"* 고 실측해 둔 레거시다. 슬라이스 1 이 세운
`observe`·`control` 옆에 **`POST /sw-instances/{id}/install`** 을 같은 관용구로
붙인다 — 두 스트림을 서버가 소화하고 **마지막에 재관측**해서 원장을 쓴다.

**③ `*` 재점검 결과 — 남는 것은 넷이다.**
슬라이스 1 이 `observe`·`control` 을 세워 「상태 확인」·「기동」·「정지」·
「업데이트」의 `*` 가 걷힌다. **남는 `*`** = 제거(원장 삭제일 뿐 agent 에 안 묻는다) ·
릴리즈 노트 · 에이전트 버전 · 강제 종료(B46) · 최근 응답.

### 실행 기록 (#147)

| 층 | 만든 것 |
|---|---|
| 서버 | `POST /sw-instances/{id}/install` — `Stage`→`Install` 두 스트림을 소화하고 **마지막에 재관측**. OS 관문은 `(계열, 버전, 그 호스트 OS)` 조회 하나이고 **agent 에 붙기 전에** 난다 |
| 계약 | `AgentCandidate`·`ApproveCandidate`·`ScanRequest` **openapi 등재** — `ToSchema` 를 달고도 빠져 있어 클라가 타입을 손으로 미러링할 뻔했다 |
| 화면 | `SoftwareView`(셸) + `SwPackagesPanel`·`SwReleasesPanel`·`SwInstancesPanel` + `AgentDiscoveryPanel` + `softwareScope`(탭·좁힘) |
| 어휘 | `swPackageMeta` — 상태 4종 · 분류 3종 · `opsGate` · `opsReason` |
| 로케일 | ko/en/zh `software.*` 전건 + **설비 「계약 준비 중」 문구 종결**(#146 「안 만든다」) |

**딸려 나온 결함 2건 — 둘 다 실행이 잡았다.**

**① 클라 RBAC 표에 developer 칸이 아예 없었다.** 서버는 `require_package_register`
= `MIN_DEVELOPER` 로 카탈로그 등록을 사다리 맨 위에 두는데(#142), 클라에는 그 등급을
말할 **어휘 자체가 없어** 화면이 `solution:write`(administrator)로 판정하고 있었다 —
즉 Administrator 에게 **버튼은 보이고 요청은 403** 이었다. `solution:package:register`
신설 + 포함관계 단언 추가. 브라우저에서 `admin` 계정에 「추가」가 **안 뜨는 것**을 확인.

**② 조직 상속 표기가 DOM 중첩을 깼다.** `MasterDetailShell` 의 값 자리는 `<p>` 안인데
`Stack`(div) + `Typography`(p) 를 넣어 *"`<p>` cannot be a descendant of `<p>`"* 가
콘솔에 났다. `display:block` 을 준 `<span>` 두 겹으로 교체. **정적 게이트가 전부
초록인 채로 나 있던 오류**라 브라우저를 안 열었으면 그대로 나갔다.

**실행 확인** (도커 + `solution-serve` + vite, 시드 2계열·2설치본):

| 확인한 것 | 결과 |
|---|---|
| 탭 3 · 드릴다운 → 좁힘 칩 | 「계열 · probe-agent」로 릴리즈 탭이 1건으로 좁혀짐 |
| 조작 게이트 (Running) | 기동 **닫힘** · 정지 열림 · 패키지 설치 열림(감독자 행) |
| 조작 게이트 (Stopped, 상속행) | 기동 열림 · 정지 **닫힘** · 패키지 설치 **없음** |
| 조직 상속(F-3) | 「이 호스트의 agent 에서 상속」 + **편집 버튼 닫힘** |
| `*` 4칸 | 강제 종료 · 제거 · 최근 응답 · 에이전트 버전 (범례 1줄) |
| 업데이트 → 설치 폼 | 계열 고정 + 버전 선택으로 열림 |
| 수동 등록 | 주소 칸 + OS 선택이 뜬다 |

**검증** = solution **202**(전건 실 DB · `PROBE_REQUIRE_DB=1` · 스킵 0) ·
vitest **198** · `tsc -b` 0 · eslint 0 error · clippy/fmt 0.

### ⚠ #147 슬립 1건 — `[skip ci]` 를 빠뜨려 red run 2건이 쌓였다

TASK-167 커밋(`7d63fe9`)에 마커를 안 붙였고, CI·Security 두 워크플로가 각각
**3초 만에** 죽어 원장에 남았다. 사유는 코드가 아니다 — annotation 이 그대로 적었다:
*"The job was not started because recent account payments have failed…"*. 즉
**잡이 시작조차 안 됐고**, 검증은 전부 로컬에서 초록이다.

CLAUDE.md §CI 실행 정책이 *"소진 상태에서 마커를 붙이는 이유는 분을 아끼려는 게
아니라 실패한 red run 을 원장에 쌓지 않기 위해서"* 라고 적어 둔 그 자리에 정확히
걸렸다. **같은 세션의 앞선 세 푸시는 붙였고 네 번째에서 빠졌다** — 붙이는 것이
습관이 아니라 매번의 판단이었기 때문이다. 리셋(9/1) 전까지는 **판단할 것이 없다:
전부 붙인다.**

## B46 — 「멎었다」와 「무응답」을 가른다 + 강제 종료 (#165~)

Master #145 발의 · #147 등급 확정(강제 종료 = developer 전용 `solution:forceStop`). 지금
`Unreachable` 한 값이 **두 사실**을 겹쳐 든다 — agent 에 못 닿음 / agent 는 멀쩡한데 그
프로그램이 무응답. 앞은 손쓸 수 없고 **뒤는 되살릴(강제 종료) 수 있는데** 같은 값이라 화면이
그 문을 못 연다. **추측 대신 OS 프로세스 목록으로 가른다.**

### B46-A — 5번째 상태(무응답) 관통 (#165, Done)

두 슬라이스로 나눴다: **A = 상태를 세운다**(강제 종료의 선행) · **B = 강제 종료 액션**.
A 는 순수 가법이라 **`Running` 경로를 건드리지 않는다** — `Unreachable` 중 「이 agent 가
띄웠던(영속 pid) + OS 에 아직 사는」 것만 `Unresponsive` 로 재분류한다.

| 층 | 만든 것 |
|---|---|
| `probe-system` | `SystemMonitorPort::process_matches(pid, exe_name)` — pid 생존 **AND 이름 일치**(pid 재사용 가드: 죽은 pid 를 남이 물려받아도 강제 종료가 엉뚱한 프로세스를 안 죽인다). sysinfo `refresh_processes`(전체 새로고침 아님). 스텁 `with_live_process`. `sysinfo` 는 agent 에 이미 있어 **의존 0 추가** |
| agent | `SoftwareState::Unresponsive` + proto `SOFTWARE_UNRESPONSIVE=4`. **pid 영속**(`running-pids.json` — start 시 기록·stop 시 삭제·`children` 맵은 인메모리라 재시작에 사라지므로 디스크가 유일한 복구원). `managed_snapshot` = 1패스(handle+`Alive`) → `Unreachable`+영속pid 만 모아 **1회** `spawn_blocking` OS 스캔 → 살아 있으면 `Unresponsive`(매 프레임 전수 스캔 회피) |
| Solution | 마이그레이션 **0038**(state CHECK 4→5) · `agent_reporting::state_label` += `Unresponsive` · `sw_instances` `STATES` 5종 · `MIGRATION_COUNT` 38 |
| 클라 | `SW_INSTANCE_STATES`/`SW_STATE_COLOR`(무응답=error, 라벨이 가른다)/`opsGate`(무응답=질의만)/`opsReason` += `unresponsive` · 로케일 ko/en/zh `states.Unresponsive`+`opsReason.unresponsive` |

**설계 판단**: (a) 상태 판정은 **agent 안**(control.rs)이다 — Solution 은 agent 가 준 값을 적을 뿐.
(b) `Running`(handle 살아 있음)은 `Alive` 를 안 묻는다(회귀 0) — 무응답 재분류는 handle 잃은
**재시작 생존자**에만 문다. (c) VDA5050 은 미션·진행도를 못 실 듯 **agent 도 프로세스 목록이
없으면 이 둘을 못 가른다** — 그래서 포트를 한 겹 넓혔다(B44 hwinfo 와 같은 자리).

**검증**: probe-system **33**(process_matches 실 OS: 자기 pid+이름 매치·이름 틀리면 거절·없는 pid 거절) ·
agent **79**(pid 영속이 **새 Supervisor**(재시작)를 넘김) · solution **107**(실 DB · 0038 적용 · 마이그 순차/전수 가드) ·
vitest **214** · tsc -b 0 · eslint 0 · clippy(probe-system·agent serve·solution)/fmt 0.
⚠ **실 무응답 표시 브라우저 실측은 B46-B** — 실 hung 프로세스 + agent 재시작이 필요하고, 강제 종료 버튼이
그 상태에서 눌리는 전 구간을 그때 한 번에 본다.

### B46-B — 강제 종료 액션 (#166, Done)

Master 결정(#166 승인 ①): **새 `ControlVerb`**(별도 RPC 아님) — force-stop 의 다른 의미(안전 우회·pid kill)는
agent 핸들러 분기와 Solution 전용 핸들러·developer 게이트가 담고, 전선 계약은 verb 하나로 족하다(resolve/observe 재사용).

| 층 | 만든 것 |
|---|---|
| `agent.proto` | `ControlVerb += CONTROL_FORCE_STOP=4`. 기존 `Control` RPC·`ControlCommand`/`ControlAck` 재사용 |
| `probe-system` | `SystemMonitorPort::kill_matching(pid, exe_name)` — **이름 일치 확인 후 kill**(B46-A `process_matches` 의 pid 재사용 가드 재사용: 물려받은 pid 의 새 주인을 안 죽인다). `sysinfo::Process::kill`(SIGKILL/TerminateProcess). 이름 매치는 `exe_name_matches` 로 두 메서드가 공유. 스텁은 매칭 항목 제거로 「죽음」을 모사 |
| agent `supervise.rs` | `Supervisor::force_stop(pkg)` — `persisted_pid`(손잡이는 정의상 없다) → `spawn_blocking` OS kill → `Slot::Stopped`+`clear_pid`. **못 죽여도(이미 사라짐/pid 재사용) 성공**(멱등). 우리 것 아니면 `NotOurs`(stop 과 같은 가드) |
| agent `control.rs` | `FORCE_STOP` verb → **`ask()`(안전 질의) 우회** → `supervisor.force_stop`. 기동과 한 arm(둘 다 질의 없음, 이유는 주석) |
| Solution `auth.rs` | `require_force_stop` = `MIN_DEVELOPER`(`require_package_register` 본떠 — 사다리 맨 위, Administrator 도 안 닿음) |
| Solution `sw_operations.rs` | `POST /sw-instances/{id}/force-stop` — require_force_stop → resolve → **개체 결속(robot/equipment)이면 409 「관제 질의 선행」** → connect → control(FORCE_STOP) → observe → current. `Target`/`resolve` 에 `robot_instance_id`+`equipment_id` 추가 |
| 클라 | 버튼 placeholder → 실 endpoint 배선. **무응답에서만** 활성(`forceStopOpen`)·개체 결속분은 툴팁으로 거절 사유 표시(`machineBound`/`forceStopState`)·**확인 다이얼로그**(되돌릴 수 없음). rbac.ts 계약 조각 주석 갱신. 로케일 ko/en/zh(`killed`·`killConfirm*`·opsReason 2종) |

**안전 경계**: 로봇·설비 결속(`robot_instance_id`/`equipment_id`) 설치본은 **관제-안전 질의 선행**(TASK-064 ④ 경로) —
B46-B 는 **호스트 레벨(비결속)만** 열고 결속분은 서버가 409 로 거절(화면도 툴팁으로 먼저 막는다). 관제-안전 경로는 후속.

**검증**: probe-system **35**(+2 — 실 OS 로 자식 프로세스 spawn→이름 틀리면 no-op→이름 맞으면 kill→사라짐 확인·pid 없음) ·
agent **81**(+2 — force_stop 멱등 + NotOurs/Unknown 가드) · solution lib 107 + **sw_instances 15**(+1 — developer 전용·개체 결속 거절·비결속은 connect 도달 양성대조·admin 403) + **authz_sweep 2**(force-stop 라우트 = Developer tier 등재) · vitest **214** · tsc/eslint 0 · clippy/fmt 0.

**실 무응답 브라우저 관통 실측 완료 (#166 — verify-by-running, 이월 없음).** 실 hung 프로세스로 전 구간 관통:
`agent-serve`(managed.json = `hung-sw` → `ping -t`, peer_port=0)가 START 로 ping 을 띄우고(pid 영속) → **agent kill·재시작**(ping 은 `kill_on_drop(false)` 로 생존, 핸들만 상실) → 원장이 **`Unresponsive`** 로 관측(B46-A OS 스캔) →
**브라우저에서 developer 로 로그인 → 「강제 종료」(무응답에서만 활성) → 확인 다이얼로그 → 실행** → agent 로그 `force-stopped pid=10956 killed=true` → ping **실제 종료** · 원장 `Unresponsive→Stopped` · `running-pids.json` 비워짐. 스텝별 스크린샷 = 세션 #166 스크래치패드. (플레인텍스트 2프로세스 + client dev + Docker DB.)

### 〔후속 후보〕 wire 이름의 이음매

`DownloadReleaseRequest.release_id` 는 이제 **아티팩트**를 가리킨다 — agent 에게는 처음부터
*"받아서 깔 한 덩어리"* 의 식별자였고 그 덩어리가 OS 로 갈렸을 뿐이다. 필드 이름을 지금
바꾸면 proto + agent 4모듈 + `managed.json` 원장이 함께 움직이는데, **CI 가 소진 상태라
크로스 OS 로 확인할 수 없다.** 이음매를 문서로 남기고 이름 정리는 뒤로 둔다
(KB #54 「이름 3곳 일치」와 같은 자리 — 지금 흔들 이유가 없다).
