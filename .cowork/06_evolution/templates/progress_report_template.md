# Progress Report Template (중간보고 양식)

> 프로젝트 규모 · 기술 스택 · 진척을 **A4 한 장**으로 내는 중간보고 양식

| 항목 | 내용 |
|------|------|
| 문서 역할 | **Template** (`document_role_inventory.md` 기준) |
| 렌더 셸 | [progress_report_template.html](progress_report_template.html) |
| 산출 위치 | Artifact 게시 또는 `docs/progress_report_YYYY-MM-DD.html` |
| 최초 작성 | 2026-08-09 (#147) — 첫 인스턴스가 이 양식의 출처다 |

---

## 사용 규칙

- **숫자는 문서에서 베끼지 않고 매번 실측한다.** 이 양식의 존재 이유가 그것이다 —
  `project_state.md`·`work_status_snapshot.md`의 집계는 갱신 시점에 고정돼 있고,
  세션이 지나면 실제 코드와 갈라진다(#147 에서 스냅샷 MS-008 `14%` vs 실측 `22%`).
- **§실측 절차의 명령을 순서대로 돌린 결과만 채운다.** 명령을 바꿨으면 이 문서도 함께 고친다.
- **스택은 「선언」이 아니라 「코드에 있는가」로 표기한다** — 3단계(`실사용` / `부분` / `선언만`).
  `CLAUDE.md` §프로젝트 컨텍스트의 기술 스택 줄은 **선언**이므로 근거가 아니다.
  (#147 실측에서 넷이 갈라져 있었다: MQTT · OpenTelemetry · Prometheus · ECharts.)
- **A4 1페이지를 넘기지 않는다.** 넘치면 항목을 줄이지 말고 §지금 위치와 앞을 막는 것의
  문장을 줄인다 — 숫자는 대조 가능해야 하고 산문은 세션 로그에 원문이 있다.
- 인스턴스는 이 양식을 복사해 채운 **Instance** 문서다. 이 파일 자체를 고쳐 쓰지 않는다.

---

## 실측 절차

> 리포 루트에서 실행. 결과를 §섹션 구성의 대응 자리에 그대로 넣는다.

### ① 크레이트 수 · 구성

```bash
find . -name Cargo.toml -not -path "./target/*" -not -path "./node_modules/*" | wc -l   # 워크스페이스 루트 1개 포함
sed -n '/\[workspace\]/,/^\[/p' Cargo.toml                                              # 영역별 분류는 members 주석이 든다
```

### ② 코드 규모

```bash
for d in core ports plugins proto servers; do
  n=$(find $d -name "*.rs" -not -path "*/target/*" | wc -l)
  l=$(find $d -name "*.rs" -not -path "*/target/*" -exec cat {} + | wc -l)
  echo "$d: files=$n lines=$l"
done
cd client && find src \( -name "*.ts" -o -name "*.tsx" \) -exec cat {} + | wc -l
cd client && find e2e -name "*.ts" -exec cat {} + | wc -l
```

### ③ 산출 원장

```bash
ls .cowork/03_design_artifacts/adrs/*.md | wc -l          # ADR
ls servers/solution/migrations/*.sql | wc -l              # 마이그레이션
ls proto/probe-proto/proto/*.proto | wc -l                # Protobuf 계약
find . -path "*/tests/*.rs" -not -path "./target/*" | wc -l
ls .cowork/03_design_artifacts/*.dc.html | wc -l          # 시안 사본
git rev-list --count HEAD && git log --reverse --format=%ad --date=short | head -1
```

### ④ 진척 — Milestone × TASK (task_registry 원장 직접 집계)

```bash
grep -E "^\| \*\*TASK-|^\| TASK-" .cowork/04_implementation/task_registry.md \
| awk -F'|' '{ms=$4; gsub(/[ *]/,"",ms); s=$7; gsub(/\*/,"",s);
    if (s ~ /Cancel/ || s ~ /Decomposed/) next;
    tot[ms]++; if (s ~ /Done/ && s !~ /In Progress/) done[ms]++}
  END {for (m in tot) printf "%s %d/%d %d%%\n", m, done[m], tot[m], (done[m]*100/tot[m])}' | sort
```

- `Cancelled` · `Decomposed` 는 **분모에서 뺀다**(유효 TASK 기준).
- `MS-00X(Phase2)` 같은 하위 라벨은 상위 Milestone 으로 합산한다.
- 합계가 `work_status_snapshot.md` 와 다르면 **실측이 맞고 스냅샷이 늦은 것**이다.

### ⑤ 스택 — 선언 3단계 판정

```bash
sed -n '/\[workspace.dependencies\]/,$p' Cargo.toml     # Rust 실사용 + 버전
cat rust-toolchain.toml
grep -n "image:" deploy/docker-compose*.yml             # 인프라 핀 버전
node -e "const p=require('./client/package.json');console.log(p.dependencies,p.devDependencies)"
```

- **부분** 판정 예 — 이미지는 뜨지만 기능 정의가 0인 경우
  (`grep -rl create_hypertable servers/solution/migrations/` → 0건이면 TimescaleDB 는 `부분`).
- **선언만** 판정 — `CLAUDE.md`·`tech_stack.md` 에는 있는데 `grep` 이 코드에서 0건.

### ⑥ 최근 검증 수치

- 직전 세션 로그 / `project_state.md` §활성 Task 의 **검증 = …** 줄에서 가져온다.
- ⚠ **재실행하지 않는다** — 긴 스위트 중복 실행 금지(검증 실행 경제성).
  단 값이 3세션 이상 묵었으면 그때는 돌리고, 돌린 사실을 적는다.

---

## 섹션 구성

| # | 섹션 | 들어가는 것 | 출처 |
|---|------|-------------|------|
| 1 | **머리말** | 프로젝트명 · 한 줄 정체 · Phase/상태 램프 · 세션 번호 · 커밋 수 · 주차 | `project_state.md` §핵심 필드 + ③ |
| 2 | **논지 한 단락** | 아키텍처를 3~4문장으로. 숫자 3개 이하 | 세션 판단 |
| 3 | **머릿수 5칸** | 크레이트 · Rust lines · TS lines · TASK 완료율 · Milestone Done | ①②④ |
| 4 | **규모 표** | 영역별 크레이트/파일/lines + 막대 · 합계 행 | ①② |
| 5 | **산출 원장 표** | ADR · 마이그레이션 · proto · 테스트 파일 · 시안 · 세션 수 | ③ |
| 6 | **기술 스택** | 6군(Runtime/Data/보안·기록/Frontend/검증/프로토콜) × 3단계 표기 + 범례 | ⑤ |
| 7 | **진척** | Milestone 전건 미니 막대 (Done/진행/미착수 3색) | ④ |
| 8 | **최근 검증** | 스위트별 통과 수 + 린트 0 + 워킹트리 | ⑥ |
| 9 | **지금 위치와 앞을 막는 것** | 진행 축 · 이월 규모 · ⚠ 리스크 3~4건 | `project_state.md` §다음 시작점 + 이월 백로그 |
| 10 | **꼬리말** | 프레임워크 버전 · 팀 구성 · 실측일 · HEAD 커밋 | — |

**§9 는 이 보고서에서 유일하게 판단이 들어가는 자리다.** 나머지는 전부 실측이므로,
여기에만 *"무엇이 다음 세션을 막는가"* 를 적고 근거 문서를 링크한다.

---

## 렌더

1. [progress_report_template.html](progress_report_template.html) 을 복사한다.
2. `{{TOKEN}}` 을 실측값으로 치환한다(토큰 목록은 그 파일 상단 주석).
3. 브라우저 인쇄 → **A4 세로**. `@page` 가 여백 11/12mm, 인쇄 시 `font-size: 8.1px` 로 축소한다.
4. 공유가 필요하면 Artifact 로 게시한다(기본 비공개).

⚠ **행이 늘면 인쇄 1페이지가 깨진다.** Milestone 이 14건을 넘거나 스택 칩이 6군을 넘으면
`@media print` 의 `font-size` 를 0.2px 씩 낮춰 맞춘다 — 항목을 지우는 것보다 낫다.
