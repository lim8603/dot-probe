# Coding Convention

> 코드 작성 규칙 — AI가 생성하는 코드와 Human이 작성하는 코드가 동일한 스타일을 유지하도록
> 명시적인 규칙을 정의한다.

---

## 사용 방법

1. **기술스택 확정 시**: `03_design_artifacts/tech_stack.md`에 기술이 확정되면, AI가 이 문서의 언어/프레임워크별 섹션을 자동으로 구성한다.
   - 확정된 기술에 해당하는 컨벤션 섹션만 존재한다.
   - 프로젝트에서 사용하지 않는 기술의 컨벤션은 포함하지 않는다.
   - 기존에 없는 기술이 선정되면 AI가 모범 사례 기반으로 초안을 제안한다.
2. **AI 자동 적용**: `CLAUDE.md` 또는 `copilot-instructions.md`에서 이 파일을 참조하므로,
   세션 시작 후 AI가 자동으로 해당 컨벤션을 따른다.
3. **추가/수정**: 팀 규칙에 맞게 각 섹션을 자유롭게 수정한다.

---

## 공통 규칙 (모든 언어)

| 항목 | 규칙 |
|------|------|
| 파일 인코딩 | UTF-8 |
| 줄 끝 | LF (모든 플랫폼 통일, `.gitattributes`로 강제) |
| 후행 공백 | 제거 |
| 최종 개행 | 파일 끝 개행 1개 |
| 대화 언어 | 한국어 |
| 코드 / 커밋 언어 | 영문 |

### 주석 규칙 (공통)

| 항목 | 규칙 |
|------|------|
| 공개 API | 반드시 문서 주석 작성 |
| 복잡한 로직 | Why 중심 주석 (What은 코드가 설명) |
| TODO | `// TODO(담당자): 설명` |
| FIXME | `// FIXME: 설명 + 재현 조건` |

### Git 컨벤션 (공통)

**Commit Message (Conventional Commits)**
```
<type>(<scope>): <subject>

<body>

<footer>
```
**Types:** `feat` `fix` `refactor` `docs` `test` `chore` `perf` `ci`

**Branch Naming**
```
<type>/<short-description>
예: feat/motion-planner-refactor, fix/velocity-overflow
```

### Git Workflow (팀 프로젝트)

> 아래는 기본 템플릿이다. 프로젝트 초기에 AI가 팀 규모와 프로젝트 성격을 분석하여 적절한 전략을 제안하고, Human 승인 후 확정한다.

**브랜치 전략**

| 브랜치 | 역할 | 머지 대상 |
|---------|------|----------|
| `main` | 안정 릴리즈 | ← `develop` (Quality Gate 통과 후) |
| `develop` | 통합 개발 | ← `feature/*`, `fix/*`, `docs/*` |
| `feature/<설명>` | 기능 개발 | → `develop` |
| `fix/<설명>` | 버그 수정 | → `develop` |
| `docs/<설명>` | 문서 변경 (`.cowork/` 포함) | → `develop` |

> 1인 프로젝트나 소규모 팀에서는 `main` + `feature/*` 단순 구조로 충분하다.

**머지 규칙**

| 대상 | 규칙 |
|------|------|
| feature → develop | PR 필수, 최소 1인 리뷰 (팀 2인 이상 시) |
| develop → main | Quality Gate 통과 + Master 승인 |
| 긴급 수정 (hotfix) | main에서 분기 → main + develop 동시 머지 |

**커밋 분리 원칙**

| 커밋 유형 | 접두사 | 예시 |
|----------|---------|------|
| `.cowork/` 문서 변경 | `docs(cowork):` | `docs(cowork): update project_state for Phase 2` |
| 소스코드 변경 | `feat/fix/refactor:` | `feat(planner): add velocity limit check` |
| 테스트 변경 | `test:` | `test(planner): add boundary condition tests` |

> `.cowork/` 문서 변경과 소스코드 변경은 별도 커밋으로 분리한다.

### .cowork 파일 충돌 방지 및 해결

팀 프로젝트에서 `.cowork/` 파일의 머지 충돌을 최소화하기 위한 규칙이다.

**충돌 방지 설계**

| 파일 | 수정 범위 | 충돌 위험 |
|------|----------|----------|
| `project_state.md` | 세션 종료 시 동기화 | 중간 — push 전 pull 필수 |
| `team_board.md` | 각자 담당 행만 수정 | 낮음 — 행 단위 분리로 충돌 최소 |
| `my_state.md` | 본인만 수정 | 없음 |
| 개인 `session_logs/` | 본인만 생성, git 제외 | 없음 |
| ADR 파일 | 신규 생성 (기존 수정 듬무) | 낮음 |
| `deliverable_plan.md` | 확정 후 변경 드뭄 | 낮음 |
| `requirement_spec.md` 등 공유 문서 | 복수 팀원 수정 가능 | 중간 — docs/ 브랜치 권장 |

**충돌 발생 시 해결 우선순위**

1. **`project_state.md`**: 최신 세션 데이터 우선 — 더 최근에 갱신된 데이터 채택
2. **`team_board.md`**: 각자 담당 행은 해당 팀원의 버전 우선
3. **공유 소스 문서**: 승인된 ADR/결정 기록 우선 → 세션 로그 → 대화 내용
4. **판단 불가 시**: 두 버전 모두 보존하고 Human에게 확인 요청

---

## 크로스플랫폼 규칙

개발 환경: Windows, Linux (Ubuntu 22.04+), macOS
배포 대상: Windows Server 2019+ / Windows 10 IoT Enterprise LTSC 2021+ / Ubuntu 22.04+ (NFR-CMP-003, NFR-CMP-004)

### 필수 규칙

| 항목 | 규칙 | 위반 예시 |
|------|------|----------|
| 파일 경로 | `std::path::Path` / `PathBuf` 사용, 경로 구분자 하드코딩 금지 | `"data\\logs"`, `"data/logs"` 문자열 직접 사용 |
| 줄바꿈 | `.gitattributes`에 `* text=auto eol=lf` 설정 | CRLF 혼입으로 셸 스크립트 실행 실패 |
| TLS | `rustls` 사용 (OpenSSL 네이티브 의존 회피) | `openssl` 직접 링크 |
| protobuf | `tonic-build` 빌드 시 codegen (시스템 protoc 의존 최소화) | `protoc` 전역 설치 가정 |
| 환경 변수 | `std::env::var()` + `.env` 파일 (dotenv), OS별 기본값 분기 금지 | `if cfg!(windows) { "C:\\data" }` |
| 임시 파일 | `std::env::temp_dir()` 사용 | `/tmp/` 하드코딩 |
| 서비스 관리 | 별도 크레이트/모듈로 격리 (`#[cfg(target_os)]`) | 메인 로직에 systemd/Windows Service 코드 직접 삽입 |

### CI 매트릭스

```yaml
# GitHub Actions 기본 매트릭스
strategy:
  matrix:
    os: [ubuntu-latest, windows-latest, macos-latest]
    rust: [stable]
```

- 모든 PR에서 3개 OS 빌드 + 테스트 통과 필수
- WASM 빌드는 Linux runner에서만 실행 (wasm-pack)

---

## 언어/프레임워크별 컨벤션

### Rust

| 항목 | 규칙 |
|------|------|
| Edition | 2024 |
| Formatter | `rustfmt` (기본 설정, `rustfmt.toml` 필요 시 최소 커스텀) |
| Linter | `clippy` — `#[deny(clippy::all)]`, `#[warn(clippy::pedantic)]` |
| 에러 처리 | `thiserror` (라이브러리), `anyhow` (애플리케이션/서버) |
| 비동기 | `tokio` (멀티스레드 런타임) |
| 직렬화 | `serde` + `serde_json` |
| 로그 | `tracing` + `tracing-subscriber` |
| 네이밍 | `snake_case` (함수/변수), `PascalCase` (타입/트레이트), `SCREAMING_SNAKE_CASE` (상수) |
| 모듈 구조 | `mod.rs` 대신 파일명 모듈 (`foo.rs` + `foo/bar.rs`) |
| 공개 범위 | `pub(crate)` 기본, `pub` 은 크레이트 경계 API만 |
| unsafe | 금지 (FFI/WASM 바인딩 예외, 반드시 `// SAFETY:` 주석) |
| 테스트 | 단위: `#[cfg(test)] mod tests`, 통합: `tests/` 디렉토리 |

### TypeScript (React)

| 항목 | 규칙 |
|------|------|
| 런타임 | Node 22+ (LTS) |
| 패키지 관리자 | npm |
| Formatter | Prettier (기본 설정) |
| Linter | ESLint (flat config) |
| 네이밍 | `camelCase` (변수/함수), `PascalCase` (컴포넌트/타입), `UPPER_SNAKE_CASE` (상수) |
| 컴포넌트 | 함수 컴포넌트 + Hooks (클래스 컴포넌트 금지) |
| 상태 관리 | Redux Toolkit (`createSlice`, `createEntityAdapter`) |
| 스타일링 | MUI `sx` prop + `styled()` (CSS 파일 최소화) |
| 타입 | `interface` 우선 (`type`은 유니온/인터섹션에만) |
| import 순서 | React → 외부 라이브러리 → 내부 모듈 → 타입 |
