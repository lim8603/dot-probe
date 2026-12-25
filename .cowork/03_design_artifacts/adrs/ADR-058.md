# ADR-058 — 인증서 발급·수명주기를 사설 CA 로 위임 (오프라인 루트 + 온라인 중계, 단명 + ZTP)

## ADR ID
`ADR-058`

## 제목
정적 파일 PKI(`deploy/certs` + `probe-cert-issue`)를 넘어, **사설 CA 서버(step-ca 유력)** 가 로봇·서비스 인증서의
**발급·자동 갱신·enrollment** 를 맡도록 점진적으로 위임한다. 루트 CA 는 **오프라인(필요 시에만 기동·외부 차단)**,
발급은 **상시 온라인 중계 CA** 가 담당하며, 인증서는 **단명(short-lived) + 자동 갱신**으로 CRL/OCSP 폐기 조회를
회피하고, 로봇은 부트스트랩 토큰으로 클라이언트 인증서를 자동 발급받는다(Zero-Touch Provisioning).

## 상태
**Proposed (#173)** — **방향 후보**다. Master 가 인증서버 운영을 검토하며 정리한 초안으로, 아래 세 가지가 확정되기
전에는 Accepted 로 승격하지 않는다: ① step-ca 가 우리에 실제로 맞는지 추가 조사 · ② 오프라인 루트 컨테이너를
"필요 시에만 기동하고 외부 차단"하는 운영이 실제로 가능한지 검토 · ③ `probe_tls` 의 잎사귀 **무재시작 리로드**
경로(단명 인증서의 전제).

## 날짜
2026-08-29

---

## 맥락

#173 의 mTLS 작업(conduit 브로커·로봇 mTLS, F2 표면별 client-CA)으로 **전송 보안은 섰으나, 그 인증서를
누가·어떻게 발급·갱신·폐기하느냐**는 여전히 비어 있다. 현 형상은 이렇다:

- **정적 파일 PKI**: `deploy/certs/`(ca + server + client 잎사귀), 발급기 = `probe-cert-issue`(`probe-tls` 의
  `issue` 피처, rcgen). 만료는 `probe_tls` 가 로그로 경고만 한다(B31).
- **로드 시점**: `probe_tls::server_transport`/`client_material` 은 **기동 시 1회** PEM 을 읽는다. 인증서를 갱신해도
  프로세스를 재시작해야 반영된다.
- **트러스트 루트**: F2 로 표면별 client-CA 가 생겼다(`PROBE_TLS_AGENT_CLIENT_CA`·`PROBE_TLS_CLIENT_CA` · conduit
  브로커 CA). 지금은 전부 같은 정적 `ca.crt` 를 가리킨다.

현장 사실이 요구를 키운다: **가변 로봇 대수(수백 대)·로밍(Wi-Fi/5G, 음영 지역 잦은 재접속)·폐쇄망.** 이 조건에서
① 로봇마다 클라 인증서를 손으로 발급·배포하는 것은 불가능에 가깝고 ② CRL/OCSP 조회는 폐쇄·로밍 환경에서 취약하며
③ 잦은 재접속마다 mTLS full handshake 는 실비용이다.

외부(Gemini) 정리가 방향을 제시했으나 우리 아키텍처를 모르고 쓴 부분이 있어, 아래에서 채택·기각을 가른다.

## 결정 요인

- **발급·갱신·enrollment 는 손으로 짜지 않는다.** 보안 경계에서 가장 하기 싫은 자리이고, 검증된 도구가 있다.
- **폐기 구조는 단명으로 간소화한다.** CRL/OCSP 대신 짧은 수명 + 자동 갱신(SPIFFE·step-ca 철학). 우리 `probe_tls`
  만료 경고와 철학이 일치한다.
- **점진 위임.** big-bang PKI 교체는 위험하다. `probe-cert-issue` 는 테스트·로컬 픽스처로 남기고, 실발급만 조각씩 이관한다.
- **우리 "임베드·config 로 가름·무게이트웨이" 철학을 지킨다**(ADR-052/053).

## 검토한 안

### CA 도구

| 안 | 판정(잠정) |
|----|------|
| **step-ca (smallstep)** | **유력** — CA 전용·경량·ACME/provisioner(one-time-token ZTP) 내장·같은 이미지 dev↔prod. 우리 임베드 철학과 맞다. **단 Master 추가 조사 후 확정.** |
| HashiCorp Vault | 보류 — PKI 가 한 엔진일 뿐인 무거운 시크릿 플랫폼. 우리 규모엔 운영 표면 과다. |
| 자체 rcgen 발급기를 enrollment 서비스로 키움 | 기각(주 경로로는) — `probe-cert-issue` 가 이미 있으나, enrollment·갱신·provisioner 를 손수 구현하는 것은 보안 경계 자작이라 피한다. **테스트·로컬 픽스처 용도로만 존치.** |

### 루트 CA 운영 (Master 제안)

| 안 | 판정(잠정) |
|----|------|
| **오프라인 루트 컨테이너(필요 시에만 기동·외부 차단) + 상시 온라인 중계 CA 컨테이너** | **유력** — 정석 "오프라인 루트 / 온라인 발급"을 컨테이너로 옮긴 형태. 루트 키는 평소 꺼져 있고 격리되며, 중계 CA 발급·CRL 갱신 등 루트 서명이 필요한 순간에만 기동. **실운영 가능성(키 보관·기동 절차·격리 보장)은 검토 대상.** |
| 단일 온라인 CA 한 대 | 시작 단순하나 루트 키가 상시 온라인이라 노출면이 크다. |

### 폐기(revocation)

| 안 | 판정(잠정) |
|----|------|
| **단명 인증서 + 자동 갱신** | **유력** — CRL/OCSP 회피. 로밍·폐쇄망에 유리. |
| CRL/OCSP | 기각(주 경로로는) — 폐쇄·로밍 환경 조회 취약. |

### enrollment

- **Zero-Touch Provisioning**: 로봇이 최초 부팅 시 **부트스트랩 토큰**으로 CA 에서 클라 인증서를 자동 발급받는다
  (step-ca one-time-token/JWK provisioner). 수백 대·로밍에 필수.

## 잠정 결정 (Proposed)

1. **사설 CA 채택**(step-ca 유력, Master 확정 대기): 발급·자동 갱신·ZTP enrollment 의 권위자.
2. **오프라인 루트 + 온라인 중계** 컨테이너 형상: 루트는 필요 시만 기동·외부 차단, 중계 CA 가 상시 발급.
3. **단명 인증서 + 자동 갱신**으로 폐기 조회 제거.
4. **점진 위임**: `probe-cert-issue`(rcgen)는 테스트·로컬 픽스처로 강등(은퇴 아님), 실발급만 조각씩 이관.
5. **우리 트러스트 모델에 배선**: F2 의 표면별 client-CA(`PROBE_TLS_AGENT_CLIENT_CA` 등)와 conduit 브로커 CA 가
   CA 의 root/intermediate 를 가리키게 재배선. **`probe_tls` 잎사귀 무재시작 리로드**가 선행 조각이다.

## 범위 밖 (명시 기각/보류)

- **API Gateway(Envoy) 다중프로토콜 종단**: ADR-052/053 의 **무게이트웨이·직결·Fleet 내장 브로커** 결정과 충돌한다.
  프로덕션 엣지 하드닝은 **별도 에픽**이지 이 ADR 이 끌어들일 것이 아니다.
- **standalone MQTT 브로커(emqx 등)**: ADR-053 이 **rumqttd 를 Fleet 에 내장**하기로 정했고 #173 에 mTLS 로 실증했다.
  브로커 신설은 그 결정을 되돌리는 것이라 하지 않는다.
- **TLS Session Resumption**: 로밍 재접속 handshake 비용 완화로 타당하나, 전송(rustls/rumqttc) 튜닝 항목이라 이
  ADR 과 직교한다. 후속에서 다룬다.

## 열린 질문 (Accepted 전 해소)

- **step-ca 적합 확증**(Master 조사): provisioner·ACME·폐쇄망 운영·라이선스·유지보수.
- **오프라인 루트 온디맨드·격리**의 실운영 절차: 루트 키 보관(HSM 여부)·기동/종료 절차·격리 보장.
- **`probe_tls` 잎사귀 무재시작 리로드** 경로(단명의 전제, CA 무관 선행 조각).
- **CA 가용성**: 단명 = 잦은 갱신이라 CA 다운타임이 신규·재접속 차단으로 이어진다. 이중화 시점.
- **트러스트 루트 재배선 비용**: F2 client-CA envs·conduit 브로커 CA 를 CA root 로 옮기는 마이그레이션.

## 관련 문서
ADR-041(전송 보안·서비스 신원) · ADR-052/053(conduit·무게이트웨이·내장 브로커) · ADR-048(원격 SW·OTA 서명) ·
TASK-067 §F2(표면별 client-CA) · `probe-cert-issue`/`probe-tls`(rcgen 발급·만료 경고).
