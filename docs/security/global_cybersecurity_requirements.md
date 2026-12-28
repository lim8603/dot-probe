# 글로벌 사이버보안 요구사항 조사 — 유럽 / 미주 / 아시아

| 항목 | 내용 |
|------|------|
| 조사 시점 | 2026-08-02 (#128) |
| 발단 | Master 지시 — *"유럽에서 통신보안 관련 검증이 이루어지고 있고, Secure 가 안 된 소프트웨어는 유럽에 팔 수 없게 되어가고 있다"* |
| 이월 | **B29** (`project_state.md` §이월 백로그 표 — 단일 SSOT) |
| 성격 | **AI 웹 조사. 법률 자문이 아니다.** 제품 범주 판정과 적용 여부는 확인 필요 |

---

## 0. 요약 — 세 문장

1. **TLS 는 이 축에서 가장 작은 조각이다.** 어느 체계든 실제 부담은 *취약점 처리 절차 · 보안 업데이트 경로 · SBOM · 감사 로그* 쪽이고, 암호화 전송은 그중 가장 기계적인 항목이다.
2. **소비자 IoT 라벨링 체계는 대부분 우리를 겨냥하지 않는다.** 영국 PSTI · 싱가포르 CLS · 미국 Cyber Trust Mark · 일본 JC-STAR 는 전부 *소비자 커넥티드 기기* 가 출발점이다. Probe 는 B2B 산업 제어 소프트웨어다.
3. **실제로 걸리는 것은 넷이다** — EU **CRA**(법적 강제, 기한 임박) · EU **기계류 규정**(AMR 이라서) · **IEC 62443**(시장이 요구하는 기술 프레임, 경쟁 제품이 이미 인증) · 중국 **MLPS 2.0**(운영자 의무이지만 우리 제품이 그 통제를 지원해야 한다).

---

## 1. 유럽 — 법적 강제, 기한이 가깝다

### 1.1 사이버복원력법 (CRA) — Regulation (EU) 2024/2847

| 항목 | 내용 |
|---|---|
| 대상 | EU 시장에 놓이는 **디지털 요소를 가진 제품** — 소비재부터 **B2B 소프트웨어·산업 시스템까지 포괄**. 컨트롤러를 가진 기계·로봇도 포함 |
| 발효 | 2024-12-10 |
| **취약점 신고 의무 (Art. 14)** | **2026-09-11** |
| 본 의무 | **2027-12-11** |
| 범주 | 기본 / Annex III **중요(Class I·II)** / 핵심. Class I·II 예시 = 방화벽 · VPN · 부트매니저 · 하이퍼바이저 · 라우터 |
| **Probe 판정(추정)** | **기본 범주 → 자체 평가.** 다만 확인 필요 — 범주가 갈리면 제3자 인증기관이 붙는다 |

**요구의 실체** — security by design · **취약점 처리 절차** · 기술문서 · 적합성 평가 · CE 마킹. 지속적으로 부담이 되는 것은 취약점 처리이고, **SBOM 없이는 실제로 악용 중인 취약점을 체계적으로 탐지·신고할 수 없다**(2026-09 의무의 실질적 전제).

### 1.2 기계류 규정 — Regulation (EU) 2023/1230

| 항목 | 내용 |
|---|---|
| 적용 | **2027-01-20 이후** EU 시장에 놓이는 기계류 전량 |
| 의의 | **기계류에 사이버보안 요구가 처음으로 구속력을 갖는다** |

**두 조항이 Probe 를 직접 가리킨다:**

- **변조 방지 + 변조 증거 로그** — *"안전에 영향을 주는 하드웨어·소프트웨어 구성요소는 우발적·의도적 변조에 견뎌야 하고, **정당한 개입과 부당한 개입을 모두 기록하는 로그**를 보유해야 한다."*
- **AMR 감독 기능** — *"자율주행 로봇은 감독자에게 활동에 관한 실시간 정보를 제공하고, **정지·재배치·시작으로 개입**할 수 있게 해야 한다."*

**둘째는 관제 화면이 이미 하고 있는 일이다.** 첫째가 갭 후보다(→ §5).

> 참고: 기계류 사이버보안 정합 표준으로 **EN 50742** 초안이 진행 중이다. 확정되면 이 조항의 구체적 판정 기준이 된다.

---

## 2. 미주 — 법이 아니라 **조달**이 요구한다

미국에는 산업 제어 소프트웨어에 대한 **단일 강제법이 없다.** 대신 세 갈래로 요구가 들어온다.

### 2.1 연방 조달 (사실상의 강제)

- **NIST IR 8259 시리즈** — IoT 제품 제조사의 기초 사이버보안 활동(IR 8259r1, 2026-04-20 개정). **8259A** = 기기가 갖춰야 할 기술 역량 기준선(기기 식별 · 보안 업데이트 · 데이터 보호), **8259B** = 제조사의 비기술적 조치(문서화 · **취약점 공개**).
- **IoT Cybersecurity Improvement Act of 2020** + **SP 800-213** — 연방기관이 조달하는 기기는 이 기준선 충족을 확인하거나 예외를 문서화해야 한다.
- **OMB M-22-18** — 연방기관에 소프트웨어를 납품하면 **SBOM 증빙 + SDLC 자기확인서**를 제출해야 한다.

### 2.2 CISA Secure by Design / Secure by Demand

법이 아니라 **구매 요구사항으로 계약서에 들어온다.** 에너지·수처리·의료·금융 부문 사업자가 OT/ICS 소프트웨어를 조달할 때 Secure by Design 기준을 계약에 넣는 사례가 늘고 있고, CISA 는 OT 소프트웨어 제조사를 겨냥한 지침을 별도로 냈다.

### 2.3 범위 밖으로 보이는 것

- **주(州) 소비자 IoT 법** — 캘리포니아 SB-327 · 오리건 HB 2395. **소비자 기기 대상**이고 핵심은 *기본 비밀번호 금지 + 합리적 보안 조치*. Probe 는 대상이 아닐 가능성이 크지만, **요구 내용 자체는 우리에게도 그대로 옳다**(→ §5 D1).
- **FCC Cyber Trust Mark** — **무선 소비자 IoT** 대상. 유선/임베디드는 라벨 대상이 아니고 NIST 기준선을 따른다. 2026-04-13 ioXt Alliance 가 Lead Administrator.

---

## 3. 아시아

### 3.1 일본 — JC-STAR (자발적)

METI 정책(2024-08)에 근거해 IPA 가 운영하는 **IoT 제품 보안 라벨링**. IP 로 통신하는 IoT 제품 대부분이 대상(PC·스마트폰 제외). **다단계** 구조 — **STAR-1** 은 공통 최소 위협에 대한 통일 기준선, **STAR-2~4** 는 제품 범주별. ETSI EN 303 645 · NISTIR 8425 와 정합.

**판정** — 자발적 제도이고 소비자 IoT 기준선에서 출발하므로 **Probe 직접 대상은 아니다.** 다만 일본 조달에서 *라벨 보유 여부를 묻는* 흐름은 볼 필요가 있다.

### 3.2 중국 — MLPS 2.0 (등급보호)

**성격이 다르다: 제품 인증이 아니라 *네트워크 운영자* 의 의무다.** 시스템을 등급 분류하고, 등급별 통제를 구현한 뒤, **인증된 평가기관의 기술 평가**를 받아 등록해야 한다.

**MLPS 2.0 이 커버리지를 확장하면서 산업 제어 시스템·IoT·클라우드가 명시적으로 포함됐고, 등급별 확장 통제가 별도로 붙는다.**

**Probe 함의** — 중국 사이트에 배치되면 **의무 주체는 고객(운영자)** 이지만, 고객이 평가를 통과하려면 **우리 제품이 그 통제를 지원해야 한다**: 세분화된 접근 통제 · 감사 로그(보존 기간 포함) · 신원 관리 · 전송 암호화. 즉 우리에게는 *인증*이 아니라 **기능 요구**로 들어온다.

### 3.3 한국

조사 범위에서 **산업 자동화 소프트웨어에 대한 명시적 보안 인증 의무는 확인되지 않았다.** KC 인증은 무선·안전 형식승인(하드웨어) 축이다. 정보통신망법·ISMS 계열이 어떻게 걸리는지는 **미확인 — 사내 확인 대상.**

### 3.4 싱가포르 — CLS

**소비자 스마트 기기 위생 제도**(ETSI EN 303 645 기반). CSA 스스로 *"산업·제조·의료 등 더 높은 보증이 필요하면 Common Criteria 계열을 고려하라"* 고 안내한다 → **Probe 범위 밖.** 영국 PSTI 준수 제품은 CLS Level 1 충족으로 상호 인정된다.

### 3.5 참고 — 영국 PSTI (유럽도 미주도 아니지만 같은 계열)

2024-04-29 시행. **커넥터블 제품** 대상 — 기본 비밀번호 금지 · **보안 업데이트 지원 기간 명시·공표** · 적합성 선언. 위반 시 **1천만 파운드 또는 전 세계 매출 4%** 중 큰 금액. 소비자 축이라 직접 대상은 아니나, *지원 기간을 공표하라* 는 요구는 CRA 와 같은 방향이다.

---

## 4. 산업 표준 — 실제로 시장이 요구하는 것: **IEC 62443**

규제가 *무엇을* 요구하는지 정한다면, **IEC 62443 은 산업 제어 제품이 그것을 *어떻게* 증명하는지의 공용어다.**

| 파트 | 대상 | 우리에게 |
|---|---|---|
| **62443-4-1** | 제품 공급자의 **보안 개발 생애주기** | 보안 요구 정의 · 보안 설계 · 시큐어 코딩 · 검증/검사 · **결함 관리 · 패치 관리 · 단종(EOL)** |
| **62443-4-2** | **구성요소** 별 보안 요구(SL 1~4) | 인증·인가·무결성·기밀성·가용성 기술 요구 |
| 62443-3-3 | 시스템 수준 | 통합자·운영자 축 |
| 62443-2-1 | 운영자 보안 프로그램 | 고객 축 |

**순서가 정해져 있다 — 4-2 인증은 4-1 인증을 선행 조건으로 요구한다.** 즉 제품 기능을 아무리 갖춰도 **개발 프로세스가 먼저다.**

### 시장 기준선 (중요)

**AMR 플릿 관리 소프트웨어 경쟁 제품이 이미 `IEC 62443-4-2 SL-C 3` 정합을 표방한다**(MiR Fleet Enterprise). 즉 이 축은 *언젠가의 규제 대비*가 아니라 **지금 RFP 에서 비교당하는 항목**이다. CRA 와도 정합이 좋아서, 62443-4-1 을 갖추면 CRA 의 security-by-design·취약점 처리 요구가 상당 부분 함께 충족된다.

---

## 5. Probe 적용 판단 — 무엇을 해야 하는가

### 5.1 모든 체계가 공통으로 요구하는 것 (규제 무관하게 옳은 것)

| # | 요구 | Probe 현황 | 판정 |
|---|---|---|---|
| C1 | **전송 암호화 (TLS 1.3)** | 인바운드 4표면 **전부 평문**(Solution HTTP · Fleet gRPC · Fleet WS · order-sim HTTP). `rustls` 는 `tech_stack` 에 선언돼 있으나 **실사용은 sqlx 아웃바운드 DB 한 곳뿐** | **갭** |
| C2 | **기본/공유 자격증명 금지** | 부트스트랩 admin 은 env 주입(`BOOTSTRAP_ADMIN_*`)이라 구조는 옳다. 다만 **개발 기본값 `admin/admin`** 이 출하 형상으로 새지 않는 보장이 필요 | **확인** |
| C3 | **보안 업데이트 경로** | **절반 있다** — SW 패키지 업로드가 **Ed25519 서명을 검증**하고(BR-SOL-04, 실패 시 422 예외 없음) 배포 시 재검증한다. 에이전트 rollout 은 MS-008 미착수 | **부분** |
| C4 | **취약점 공개·처리 절차** | 없음 — `SECURITY.md` · 연락 창구 · CVE 대응 절차 부재 | **갭** |
| C5 | **SBOM** | 생성하지 않음. `Cargo.lock` · `package-lock.json` 은 있으므로 재료는 있다 | **갭** |
| C6 | **감사 / 변조 증거 로그** | Solution 은 `audit_log`(기준정보 CRUD). **Fleet 운영자 개입(취소·E-stop·되감기)이 같은 수준으로 남는지 미확인** — 기계류 규정이 직접 요구하는 자리 | **확인 → 갭 후보** |
| C7 | **최소 권한 / RBAC** | 있다 — 역할 tier + `authz_sweep` 가 **모든 변경 라우트의 권한 등급을 강제**(신규 라우트는 분류 없이 통과 불가) | **충족** |
| C8 | **기본값이 안전할 것** | 부분 — Fleet 은 `JWT_SECRET` 없으면 **기동 거부**(ADR-029), order-sim 도 동일. 반면 **Solution→Fleet gRPC 는 인증이 아예 없다** | **부분** |

### 5.2 Probe 고유의 갭 — 우선순위 순

1. **`SyncFleet`/`SubmitMission` 등 Fleet gRPC 에 인증이 없다.** WS 만 ADR-029 로 JWT 를 요구하고, **gRPC 표면은 누구나 부를 수 있다.** 신뢰 경계를 *"같은 호스트/사설망"* 에 두고 있는 셈인데 그 전제가 문서에 없다. 62443-4-2 의 **식별·인증 통제(FR1)** 가 정확히 이것을 본다.
2. **평문 위의 Bearer 토큰.** ADR-029 는 WS 액세스 토큰을 서브프로토콜에 싣는다 — **TLS 는 규제 이전에 이미 ADR-029 의 미명시 전제였다.**
3. **HS256 공유 비밀이 3개 서비스에 복제**(이월 **B23**). 키 회전 경로가 없고, 대칭키라 검증자가 곧 발급자가 될 수 있다. ADR-029 §Consequences 의 비대칭 전환과 같은 문 뒤.
4. **Fleet 개입 감사.** 기계류 규정의 *"정당한 개입과 부당한 개입을 모두 기록"* 은 **거부된 시도까지** 남기라는 뜻으로 읽힌다. 지금 Fleet 은 이벤트 로그·되감기를 갖고 있으나 **그것은 운영 관측이지 감사 기록이 아니다**(보존·불변성·주체 식별 요건이 다르다).
5. **지원 기간(EOL) 정책 부재.** PSTI 는 공표를, 62443-4-1 은 단종 관리를, CRA 는 지원 기간 내 보안 업데이트를 요구한다. **제품 정책 결정이지 코드가 아니다.**

### 5.3 순서에 대한 판단

**C4·C5(취약점 절차 + SBOM)가 먼저다.** 이유가 셋이다 — ⓐ CRA 의 **2026-09-11** 신고 의무가 가장 먼저 도래하고 ⓑ 코드 변경이 거의 없어 **지금 착수 비용이 가장 싸며** ⓒ **62443-4-1 의 결함/패치 관리와 같은 산출물**이라 한 번에 두 체계를 만족시킨다.

**TLS(C1)는 그다음**이고, 착수 시 결정할 것은 B29 에 정리돼 있다(종단 vs 프록시 위임 · 현장망 인증서 공급/회전 · 서버 간 mTLS · 개발환경 평문 허용 범위를 **feature 로 불가능하게** 만들지).

**62443-4-2 제품 인증은 마지막이다** — 4-1(프로세스)이 선행 조건이고, 4-1 은 개발 방식 자체에 대한 것이라 준비 기간이 길다.

---

## 6. 미확인 / 확인 필요

| # | 항목 | 왜 중요한가 |
|---|---|---|
| U1 | **CRA 제품 범주 판정** — 기본 / Annex III 중요 | 범주가 갈리면 **제3자 인증기관**이 붙어 일정·비용이 달라진다 |
| U2 | **Probe 가 기계류 규정의 "안전 관련 구성요소"인가** | 그렇다면 2027-01-20 이 실질 기한이 된다 |
| U3 | **한국 정보통신망법·ISMS 계열 적용 여부** | 조사에서 확인되지 않았다 |
| U4 | **사내 준비 체계와의 정합** | 다른 팀의 보안 전환 과제와 중복·역할 분담 |
| U5 | **EN 50742 확정 시점** | 기계류 사이버보안의 판정 기준이 된다 |

---

## 출처

- [Cyber Resilience Act — Summary of the legislative text (European Commission)](https://digital-strategy.ec.europa.eu/en/policies/cra-summary)
- [Regulation (EU) 2024/2847 — EUR-Lex](https://eur-lex.europa.eu/eli/reg/2024/2847/oj/eng)
- [The Cyber Resilience Act Explained: Scope, Classes & Deadlines](https://www.cyberresilienceact.eu/explained.html)
- [EU Machinery Regulation 2023/1230: Cybersecurity Obligations for Manufacturers (Nemko)](https://www.nemko.com/blog/eu-machinery-regulation-2023/1230)
- [Machinery Regulation (EU) 2023/1230 and machine safety](https://safetysoftware.eu/en/blog/machinery-regulation-eu-2023-1230-machine-safety-now-includes-software-data-and-cyber-risk)
- [EN 50742: New draft standard for cybersecurity of machines](https://digitale-faszination.de/en/2026/01/11/draft-en-50742/)
- [What Are ISO/IEC 62443-4-1 and 62443-4-2? (Security Compass)](https://www.securitycompass.com/blog/iso-iec-62443-4-1-and-62443-4-2/)
- [ISA/IEC 62443 Series of Standards (ISA)](https://www.isa.org/standards-and-publications/isa-standards/isa-iec-62443-series-of-standards)
- [MiR Fleet (제품 페이지 — 62443-4-2 SL-C 3 표방)](https://mobile-industrial-robots.com/products/software/mir-fleet)
- [NIST Cybersecurity for IoT Program](https://www.nist.gov/itl/applied-cybersecurity/nist-cybersecurity-iot-program)
- [NIST IR 8259r1 — Foundational Cybersecurity Activities for IoT Product Manufacturers](https://nvlpubs.nist.gov/nistpubs/ir/2026/NIST.IR.8259r1.pdf)
- [CISA — Secure by Demand: Priority Considerations for OT Owners and Operators](https://www.cisa.gov/resources-tools/resources/secure-demand-priority-considerations-operational-technology-owners-and-operators-when-selecting)
- [FCC — U.S. Cyber Trust Mark](https://www.fcc.gov/CyberTrustMark)
- [Understanding the California IoT Security Law (SB-327)](https://www.upguard.com/blog/california-iot-security-law)
- [Japan Cyber STAR (JC-STAR) — IPA](https://www.ipa.go.jp/en/security/jc-star/index.html)
- [Japan — Launch of IoT Product Security Labeling Scheme JC-STAR (TÜV Rheinland)](https://www.tuv.com/regulations-and-standards/en/japan-launch-of-iot-product-security-labeling-scheme-jc-star.html)
- [China Released Core National Standards Updating MLPS Requirements (Inside Privacy)](https://www.insideprivacy.com/data-security/cybersecurity/china-released-core-national-standards-updating-mandatory-cybersecurity-requirements-under-the-cybersecurity-multi-level-protection-scheme/)
- [Enforcement of China's Multi-Level Protection Scheme (Control Risks)](https://www.controlrisks.com/campaigns/china-business/enforcement-of-chinas-multi-level-protection-scheme)
- [Cybersecurity Labelling Scheme — CSA Singapore](https://www.csa.gov.sg/our-programmes/certification-and-labelling-schemes/cybersecurity-labelling-scheme/about/)
- [The UK PSTI Act and Regulations: Overview & Guide to Compliance (QIMA)](https://blog.qima.com/eletronics/uk-psti-act-compliance-guide)
- [Industrial Cybersecurity Readiness in the EU: CRA, IEC 62443 and equipment selection](https://ipc2u.com/articles/knowledge-base/industrial-cybersecurity-readiness-in-the-eu-a-practical-guide-to-the-cyber-resilience-act-iec-62443/)
