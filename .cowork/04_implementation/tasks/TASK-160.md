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
| 상태 | **In Progress — 슬라이스 0 착수 (#145)** |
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

### 〔후속 후보〕 wire 이름의 이음매

`DownloadReleaseRequest.release_id` 는 이제 **아티팩트**를 가리킨다 — agent 에게는 처음부터
*"받아서 깔 한 덩어리"* 의 식별자였고 그 덩어리가 OS 로 갈렸을 뿐이다. 필드 이름을 지금
바꾸면 proto + agent 4모듈 + `managed.json` 원장이 함께 움직이는데, **CI 가 소진 상태라
크로스 OS 로 확인할 수 없다.** 이음매를 문서로 남기고 이름 정리는 뒤로 둔다
(KB #54 「이름 3곳 일치」와 같은 자리 — 지금 흔들 이유가 없다).
