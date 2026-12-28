# 설계 노트 — 작업양식 자리(placeholder) 형식화

> **근거 노트(번호 없는 문서)** — 현재 결정의 정본 = ADR-037 Amendment 3. 이 문서는 그 결정에 이른 논의 기록이며, 정본과 다르면 정본이 맞다.

> TASK-060 작업 탭(Q2 잔여) 선행. #178(2026-08-30) 실사로 연 노트.
> 관련 = ADR-037(가변 길이 시퀀스 · 자리는 범위 밖) · TASK-146(스켈레톤 형식화 이월 B5).

---

## 왜 이 노트가 필요한가

콘솔 오더 다이얼로그의 **작업 탭**은 작업양식을 고르고 그 **자리(binding 키)** 를 채워
제출한다. #177 이 "자리 스키마 조회 계약이 없다"며 연기했는데, #178 실사가 그 벽의 실체를
확정했다: **자리라는 개념이 스택 어디에도 형식화되어 있지 않다.**

- 자리는 `HostOrderStep.target` 문자열 안 `{name}` 토큰으로 **암묵적으로만** 산다
  ([template.rs:122-155](../../../servers/fleet/src/template.rs#L122-L155) `substitute` = 순수 문자열 치환).
- Solution `validate_skeleton` 이 검증하는 필드는 `kind`·`action`·`pack_id` 뿐 —
  `target`/자리는 **계약 밖** ([job_templates.rs:69-102](../../../servers/solution/src/entities/job_templates.rs#L69-L102)).
- InitFleet 변환기가 `target` 을 best-effort 로만 읽는다
  ([fleet_client.rs:341-374](../../../servers/solution/src/fleet_client.rs#L341-L374)) — 주석이 "형식화는 TASK-146" 이라 못 박음.
- **편집기가 `target` 을 저작하지 못한다** — `SkeletonStep` 은 `kind`/`action`/`pack_id` 뿐
  ([jobTemplateMeta.ts:14-24](../../../client/src/features/master/jobTemplateMeta.ts#L14-L24)).
- **시드에 자리를 쓰는 템플릿이 없다** — 메커니즘은 Fleet tracer 로만 존재.

하류(제출·치환)는 이미 완성되어 대기한다: `SubmitOrderBody{template_id, bindings}`
→ `process_order` → `TemplateRegistry::expand`.

---

## 현재 사슬 (자리가 흐르는 경로)

```mermaid
flowchart LR
  subgraph Solution["Solution (기준정보 소유)"]
    JT["job_templates.mission_skeleton (JSONB)\n스텝 {kind, action|pack_id, target?}\n⚠ target/자리 = 계약 밖"]
    ED["작업양식 편집기\n⚠ target 저작 못 함"]
    API["GET /job-templates/{id}\n(자리 노출 없음)"]
  end
  subgraph Fleet["Fleet (사본 보유)"]
    REG["TemplateRegistry\nexpand(id, bindings)\n⚠ 자리 열거 메서드 없음"]
    BR["POST /orders 브리지\nSubmitOrderBody{template_id, bindings}\n✅ 완성·대기"]
  end
  subgraph Console["콘솔 (관제 뷰)"]
    OD["OrderDialog 작업 탭\n⚠ jobStub — 안내 문구 한 줄"]
  end

  ED -.->|저작 불가| JT
  JT -->|InitFleet skeleton_steps\ntarget best-effort| REG
  JT -->|CRUD| API
  API -.->|자리 못 파생| OD
  OD -->|template_id + bindings| BR
  BR --> REG
```

---

## 세 층 (작업 탭이 실제로 동작하려면)

| 층 | 내용 | 현재 |
|----|------|------|
| **L1 저작** | 편집기가 스텝 `target`(리터럴 노드 or `{자리}`)을 저작 | ⚠ 없음 |
| **L2 형식화·노출** | 자리 규약 명문화 + 검증 + 콘솔에 자리 목록 노출 | ⚠ 없음 |
| **L3 오더 폼** | 작업 탭이 자리마다 입력 → bindings 제출 | ⚠ jobStub |

하류(제출→치환)는 이미 서 있으므로 세 층만 채우면 종단이 닫힌다.

---

## 결정 축

### D1 — 자리를 어떻게 형식화하나

| 안 | 내용 | 값 | 비용 |
|----|------|-----|------|
| **(A) 파생·문자열** | `target` 안 `{name}` 이 자리다 — 규약 명문화 + 검증. 자리는 **이름뿐**(라벨·타입 없음). 콘솔은 자리마다 텍스트 입력 | SSOT 단일(target) · 최소 계약 · 만들어보고 제시 | 라벨/타입 못 담음 → 폼이 존/설비/운반물 피커 재사용 불가(자유 텍스트) |
| **(B) 명시·타입** | 스텝/템플릿에 자리 선언 필드 추가(`name`+`label`+`kind`: 지점/운반물/텍스트). 콘솔이 kind 별 피커 재사용(운반·이동 탭과 동형) | 자기서술 폼 · 현장 친화(지점=오버레이 존/설비 드롭다운) | 계약 큼 · 선언↔target 이중 유지(drift) · 편집기 부담 |

D1 이 D-폼(자리 타입)을 결정한다: (A)면 텍스트 입력만, (B)면 타입 피커.

### D2 — 어느 층이 자리를 노출하나 (권고 = Solution)

Solution 이 job_templates 를 소유하고 콘솔이 이미 그 CRUD API 를 읽으므로,
`GET /job-templates/{id}` 응답에 자리를 실어 노출하는 것이 자연스럽다(Fleet 사본은
같은 스켈레톤에서 파생하므로 Fleet read 엔드포인트 신설은 중복). 논쟁 여지 적어 권고로 둠.

### 범위 — 이번 슬라이스 경계

| 안 | 내용 |
|----|------|
| **tracer** | L2+L3 만: 자리 있는 템플릿을 시드/raw 로 넣고, 형식화·노출 + 오더 폼. 편집기(L1)는 후속 |
| **full** | L1+L2+L3: 편집기 target 저작까지 이번에 |

---

## 권고 (착수 전 Master 결정 대기)

- **D1 = (A) 파생·문자열** — 자리는 정의상 `{ }` 안의 것이고 target 이 유일 진실이다.
  라벨·타입은 소비자(폼)가 요구를 실증한 뒤 얹는 둘째 층(memory
  `standards-from-building-not-declaring`·`abstraction-needs-a-second-consumer`).
- **D2 = Solution 노출**.
- **범위 = tracer** — 종단을 먼저 닫고, 편집기 저작은 자리가 실제로 쓰이는 걸 본 뒤.

⚠ 단 D1 은 현장 사용성(자리가 대개 지점이면 텍스트 입력이 불편)에 걸려 있어 Master 판단 필요.

---

## 결정 (Master, #178 2026-08-30)

- **D1 = (A) 파생·문자열.** 자리는 `target` 안 `{name}` 파생, 이름뿐(라벨·타입 없음). 폼은 자리마다 텍스트 입력.
- **D2 = Solution 노출.** Solution 이 자리를 파생해 내보낸다(Fleet read 엔드포인트 신설 없음).
- **범위 = tracer.** L2(형식화·노출) + L3(오더 폼)만. 자리 있는 템플릿은 시드/raw 로 넣는다. 편집기 target 저작(L1)은 후속.

라벨·타입(지점=오버레이 피커 재사용)은 폼이 요구를 실증한 뒤 얹을 둘째 층으로 남긴다.

---

## 구현·검증 (#178 Done)

**L2 백엔드** (`servers/solution/src/entities/job_templates.rs`) — `placeholder_tokens`(Fleet
`substitute` 브레이스 스캔 미러) + `skeleton_placeholders`(distinct·first-appearance) + `JobTemplate.placeholders`
(`#[sqlx(default)]` 파생, list/get/create/update 에서 채움) + `validate_skeleton` 빈 자리 `{}` 422.
openapi 재생성 → 클라 타입 `placeholders?: string[]`.

**L3 프론트** (`OrderDialog.tsx`·`orderApi.ts`) — `ConsoleOrderBody` 에 `job_template` 팔 · 열릴 때
`/job-templates` 로드 · 양식 셀렉트 → 자리별 텍스트 입력(`data-order-binding`) → `bindings` 제출 ·
빈 자리 화면-측 선-검증 · 자리 없는 양식 안내(`data-order-no-bindings`) · 제출 버튼 잠금 해제 · 로케일 ko/en/zh.

**검증(verify-by-running)**:
- Rust 단위 5(추출·스캔·검증) · **실 바이너리 왕복**: POST `{station}` 2회→`placeholders:["station"]`(dedup)·
  GET·list 노출·빈 `{}`→**422**·delete 204.
- tsc/eslint/build 0 · vitest **236**(+1 job_template 팔) · **e2e 12 실 브라우저**(작업 탭 신규 3: 제출·자리없음·검증).

**둘째 층 L1 편집기 target 저작 (#178 Done, Master (가) 문자열 유지)** — `MissionSkeletonEditor` 에 스텝별
`target` 필드 추가(리터럴 노드 or `{자리}`), `jobTemplateMeta` 에 `target` 파싱·직렬화(빈 값 생략)·빈 자리 `{}`
저장 전 차단(`targetHasEmptyPlaceholder`, 서버 422 미러), `JobTemplatesView` 미리보기 `@target`+상세 파생 자리 칩.
이로써 자리 있는 템플릿을 **UI 로 저작**할 수 있다(기존 API/raw 전용 해소). 검증 jobTemplateMeta 단위 6·vitest 242·
**e2e 5**(편집기 `{station}` 저작→실 Solution→`target`+`placeholders` 결속→상세 칩).

**후속(트리거 대기)**: 자리 라벨·타입(지점=오버레이 피커 재사용, D1 (A)→(B)) · 스켈레톤 target 형식 정본화(TASK-146).
