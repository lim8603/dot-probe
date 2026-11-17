# 로봇 하드웨어 대표 제품 조사

AMR · 물류 로봇에 가장 많이 쓰이는 장치 · 센서의 대표 제품을 한 번 넓게 조사한 문서다. 장치마다 대표 제품 · 통신 방식 · 드라이버 생태계(ROS 2 · 공개 프로토콜 · Rust crate)를 모았다. 실물 장치를 고를 때, 장치별 요구사항 문서(`bms_requirements.md` 꼴)를 쓸 때, 드라이버를 만들지 가져다 쓸지 정할 때 이 문서에서 시작한다.

- **Task** = TASK-249 S0(실물 장치 대표 제품 조사 · 장치별 요구사항). 뼈대 = 세션 #019 장치 30 종 조사([general_device_gap_analysis.md](../research/general_device_gap_analysis.md)) · 포트 현황 = [virtual_devices_and_ports.md](virtual_devices_and_ports.md).
- **조사 시점** = 2026-11-16. 웹 검색 · 제조사 페이지 · 데이터시트 · ROS index · GitHub 를 봤다. Rust crate 칸은 crates.io API 를 직접 조회한 값이다(핵심 8 개 `ethercrab` · `socketcan` · `tokio-modbus` · `canopen-rs` · `xsens-mti` · `livox2` · `realsense-rust` · `gilrs` 는 문서를 쓰며 다시 조회해 일치를 확인).
- **읽는 법**: 「시장 위치」 칸은 점유율 통계가 아니라 제조사 자료 · 공개 사례로 내린 정성 판단이다. 「확인 못 함」은 추측하지 않고 비운 칸이다. 유통사 · 업계 목록에서만 나온 안전 등급 값은 채택 전에 제조사 인증서로 확인한다. 고객사 이름은 쓰지 않는다(제조사 · 제품명만).
- **이 문서가 정하지 않는 것**: 실제 채택 제품과 실물 드라이버 착수(이월 B2 · B96 트리거). 장치별 요구사항은 S1(안전 스캐너) · S2(서보 드라이브) 이후 문서가 정한다.

---

## 0. 요약

### 0.1 장치 쪽 통신은 네 갈래로 수렴한다

| 전송 | 쓰는 장치 | Rust 바탕 | 성숙도 |
|---|---|---|---|
| **CAN**(CANopen · J1939 · 제조사 DBC) | BMS · 무선 충전기 · 보급형 서보 · 지게차형 견인 · 유압 밸브 · 이재 장치(롤러 · 액추에이터) · 와이어 드로우 · 절대 엔코더 · 산업용 리모컨 | `socketcan`(성숙) · `can-dbc`(성숙) · `canopen-rs` · `j1939` | **CANopen 스택이 미성숙**(`canopen-rs` 0.6.1 · 2026-08 공개 · 내려받기 765) |
| **EtherCAT**(CiA 402 · CoE) | 고급 48 V 서보 · 휠 모듈 · 일부 안전 컨트롤러 · I/O | `ethercrab` 0.7.1(순수 Rust 마스터 · Probe 가 고른 것) | 마스터는 있음 · **CiA 402 상위 API · ESI 처리는 없음** |
| **Ethernet**(UDP · TCP · Modbus TCP · HTTP) | 안전 스캐너 측정 · 주행 라이다 · 바코드 리더 · 안전 PLC 게이트웨이 · 카메라(RTSP · ONVIF) · 무선 클라이언트(SNMP) | `tokio-modbus`(성숙) · `retina` · `oxvif` · `snmp2` | Modbus 는 성숙 · 장치별 UDP 디코더는 직접 |
| **DIO**(+ IO-Link) | 컨택터 · 브레이크 해제 스위치 · 범퍼 · 광전 센서 · E84 PIO · 표시등 · 블루 스팟 · 팬 · enabling 스위치 | GPIO · EtherCAT I/O(`ethercrab`) · Modbus I/O | DIO 는 단순 · **IO-Link 스택은 미성숙** |

USB · 시리얼(IMU · 게임패드 · 저가 라이다)과 GMSL2 · USB 3(뎁스 카메라 · 제조사 SDK 에 묶임)이 그 밖에 있다.

### 0.2 공통 결론

1. **장치 전용 Rust 드라이버는 거의 없다.** 안전 스캐너 · 산업 2D 라이다 · 서보 드라이브 · BMS · 충전기 · 바코드 리더 · 안전 PLC 모두 0 개다. 있는 것은 Livox · Hesai(XT32) · RPLIDAR · RealSense · Orbbec · ZED · Basler · Xsens · Robotiq · UR · Patlite · Daly BMS 정도이고 대부분 커뮤니티 0.x 판이다. → **직접 구현이 기본값**이고, 그래서 **「프로토콜 문서를 받을 수 있는가」가 장치 선정의 첫 판정 기준**이다(Wiferion · Delta · BMS DBC · Orion 등은 요청해야 받는다).
2. **안전 경로는 하드웨어가 닫고, 로봇 SW 는 읽고 요청만 한다.** 안전 스캐너의 필드 세트 전환 · STO / SBC · E-Stop · 범퍼 · enabling 스위치는 모든 제조사가 안전 입력 · 안전 PLC · 안전 필드버스로만 다룬다. 이더넷 측정 데이터와 게이트웨이 데이터는 비안전이다. FSoE · PROFIsafe · CIP Safety 를 Rust 로 직접 하는 길은 미성숙하므로 필요하지도 않게 짠다. 도메인 원칙(최종 방어선 = 로봇)과 맞는다.
3. **두 공통 계층이 드라이버 대부분을 덮는다.** ① CiA 402 상태기계 하나(EtherCAT 과 CANopen 이 같은 객체 사전을 씀) + 장치별 PDO · ESI / EDS 프로필 ② 신호 매핑을 데이터로 주입하는 I/O · CAN 백엔드(DBC · EDS · 신호 이름 표). 장치별 드라이버는 그 위의 얇은 층이 된다.
4. **결정이 필요한 것**: CANopen 스택을 `canopen-rs` 위에 얹을지 직접 만들지 · CiA 402 상태기계 · ESI 처리를 Probe 안에 둘지 외부 crate(`taktora-cia402` · `taktora-ethercat-esi`, 아직 젊음)를 쓸지. S2 가 판단 자료와 권고를 모았다(직접 구현 · ESI 는 실행 경로 밖) → [servo_drive_requirements.md](servo_drive_requirements.md) §8 · 메인을 거쳐 묻는다.

### 0.3 지금 포트 계약과 어긋날 수 있는 자리 (S1 이후의 입력)

| 자리 | 조사에서 본 것 | 지금 Probe |
|---|---|---|
| 안전 스캐너 | 실물은 ① 측정 스트림(비안전) ② 필드 세트 선택(안전 경로) ③ 안전 상태 셋으로 갈리고, 산업 AMR 은 측정 데이터를 주행 · 위치 추정에 겸용한다 | `ProtectiveStopPort`(②③) · `ScannerPort`(주행 스캔 · 연결 안 됨)가 따로 있다 → S1 |
| 안전 PLC | 스캐너 · E-Stop · STO · 속도 감시를 한 장치가 묶고 로봇 PC 는 Modbus TCP 로 상태만 읽는다 | **어긋남 아님(S1 확인)** — `ProtectiveStopPort` 는 「여러 스캐너 앞의 안전 컨트롤러」를 장치 하나로 받도록 되어 있고(필드 세트 대조 · `SPEED_MONITORING` · 자가 시험 포함) 런타임은 보호 정지 장치를 하나만 붙인다 → [safety_scanner_requirements.md](safety_scanner_requirements.md) §1 |
| 서보 드라이브 | CiA 402 상태기계 · STO / SBC · 브레이크 지연이 드라이브 몫 | `WheelDrive`(코어) · 실물 경로는 B96 · **S2 확인** — 드라이브 장치 포트 · 버스 바인딩 · 고장 알람 · 활성화 순서 · 단위 환산 · 조향 원점이 비어 있다(실드라이버 착수 몫) → [servo_drive_requirements.md](servo_drive_requirements.md) §6 |
| 브레이크 해제 확인 | 서보용 · 휠 모듈 내장 브레이크는 해제 스위치가 대개 없다 | `VirtualBrakeBank` 는 스위치가 있는 꼴만 흉내 낸다 · **S4 확인** — 스위치 없는 브레이크는 체결 실패를 모르고 시작 시험도 `none` 뿐(실제 시험 = 드라이브 토크 · B96) · 안전 컨트롤러 하나가 여러 포트를 내는 바인딩이 없다 → [safety_power_path_requirements.md](safety_power_path_requirements.md) §6 |
| IMU | 실물은 거의 다 자이로가 있고 타임스탬프 지연 보정이 필요하다 | `VirtualImu` 는 자이로 없는 정지 로봇 · **S3 확인** — 포트가 최신 값 하나만 넘겨 자이로 적분 표본이 버려지고, 표본 시각 · 장착 회전 · 중력 포함 여부가 계약에 없다(위치 추정이 IMU 를 쓸 때 몫) → [imu_requirements.md](imu_requirements.md) §6 |
| 무선 충전기 | 로봇 쪽 CAN 장치(충전 허가 · 상한 · 실측 전류) | 로봇 쪽 충전은 PIO 핸드셰이크 + 충전 컨택터로 흉내 · `ChargerPort` 는 관제 쪽 → S3 |
| 감지 · 표시 I/O | 광전 · 범퍼 상태 · 표시등 · 팬 · E84 는 DIO / IO-Link 이고 신호 이름 매핑이 본체 | `IoMapPort`(연결 안 됨) · `IndicatorPort` · `PioPort` · **S5 확인(PIO)** — 선 8 + 8 · 링크 · 상대 선택 꼴은 실물과 맞고, 남은 것은 무선 주소를 바꾸는 시간 · E84 원문 대조 → [pio_module_requirements.md](pio_module_requirements.md) §6 |

### 0.4 #019 장치 30 종 대응표

| # | 장치(#019) | 이 문서 | Probe 포트 |
|---|---|---|---|
| 1 | Battery / BMS | 3.1 | `BmsPort` · `PowerStatePort` |
| 2 | LaserScanner | 1.2 | `ScannerPort` |
| 3 | SafetyScanner | 1.1 | `ProtectiveStopPort` |
| 4 | Motor | 5.1 | `WheelDrive`(드라이브 뒤) |
| 5 | MotorControlUnit | 2.1 · 2.2 | `WheelDrive` · `FieldbusPort` |
| 6 | PLC | 3.4 | (안전 PLC = 컨택터 · 스캐너 · 패널 포트에 나뉨) |
| 7 | IMU | 2.6 | `ImuPort` |
| 8 | Camera | 1.3 | `VisionPort` |
| 9 | DetectSensor 계열 | 1.4 | `IoMapPort` · `PayloadSensorPort` |
| 10 | Encoder | 2.5 | `PositionFeedbackPort` |
| 11 | Brake | 2.4 | `BrakePort` |
| 12 | Contactor | 3.3 | `ContactorPort` |
| 13 | CommunicationInterface | 5.2 | 포트 아님(전송 어댑터) |
| 14 | Lamp | 3.6 | `IndicatorPort` |
| 15 | Buzzer | 3.6 | `IndicatorPort` |
| 16 | Speaker | 3.6(음성 표시등) | `IndicatorPort` |
| 17 | Fan | 5.4 | 없음(`IoMapPort` 로 읽을 자리) |
| 18 | Charger | 3.2 | `ChargerPort`(관제) |
| 19 | WirelessCharger | 3.2 | `WirelessChargerPort` |
| 20 | ValveController | 4.5 | `ValveControllerPort` |
| 21 | AccessPoint | 5.3 | 포트 아님(상태 감시만) |
| 22 | BarcodeReader | 4.2 | `IdentificationPort` |
| 23 | QRCodeReader | 4.2 | `IdentificationPort` |
| 24 | DistanceSensor | 4.3 | `PositionFeedbackPort` · `IoMapPort` |
| 25 | CCTV (Pan/Tilt) | 5.5 | `VisionPort` |
| 26 | WireDraw | 4.3 | `PositionFeedbackPort` |
| 27 | Simulator | 5.7 | 포트 아님(Probe 는 자체 가상 장치) |
| 28 | RemoteController | 5.6 | `JoystickPort` |
| 29 | Joystick | 5.6 | `JoystickPort` |
| 30 | AbsoluteEncoder | 2.5 | `PositionFeedbackPort` |

#019 에 없던 것으로 이번에 더한 것: 구동 모듈 · 인휠(2.3) · 안전 컨트롤러(3.4) · E84 PIO(3.5 · `PioPort`) · 바닥 2D 코드 · 자기 테이프 · RFID(4.1 · `IdentificationPort`) · 리프트 · 컨베이어 구동(4.4 · `LiftPort` · `ConveyorPort`) · 그리퍼 · 매니퓰레이터(4.6) · 무선 리모컨 · 유선 조작반(5.6) · 3D 라이다 · 뎁스 카메라(1.2 · 1.3).

---

## 1. 감지 · 안전 센서

### 1.1 안전 레이저 스캐너

| 제조사 · 계열 | 인터페이스(안전 경로 / 측정 데이터) | 필드 세트 전환 수단 | 안전 등급 | 드라이버 생태계 | 시장 위치 | 근거 |
|---|---|---|---|---|---|---|
| **SICK microScan3**(Core · Pro) | 안전: 로컬 I/O · EFI-pro · EtherNet/IP CIP Safety · PROFINET PROFIsafe · EtherCAT FSoE(변형별) / 측정: 이더넷 변형의 UDP 스트림(설정 = TCP 2122 · CoLa2) | 안전 입력 또는 안전 필드버스 · Pro = 필드 128 · 동시 보호 필드 최대 8 | PL d · SIL 2 · Type 3 | ROS 2 공식 `sick_safetyscanners2` + ROS 없는 C++ `sick_safetyscanners_base`(필드 · 케이스는 읽기만 · 전환 API 없음) · Rust 없음 | AMR 의 사실상 표준 · 고급 | [제품군](https://www.sick.com/nl/en/c/g295657) · [FSoE](https://cdn.sick.com/us/en/microscan3-family-of-safety-laser-scanners-now-offering-ethercat-variants/w/press-microScan3etherCAT) · [ROS 2](https://github.com/SICKAG/sick_safetyscanners2) · [base](https://github.com/SICKAG/sick_safetyscanners_base) |
| **SICK nanoScan3**(Core · Pro) | I/O · EFI-pro · CIP Safety 확인(PROFIsafe · FSoE 변형 확인 못 함) | 안전 입력 · 안전 필드버스 · Pro = 필드 128 · 케이스 128 | PL d · SIL 2 · Type 3 | `sick_safetyscanners2` · Rust 없음 | 높이 약 8 cm · 소형 AMR 에 흔함 | [비교](https://blog.eandm.com/nanoscan3-vs.-microscan3-how-to-choose) · [I/O 매뉴얼](https://automation.yodify.com/Documentation/Document/R1rnWZ/operating-instructions-nanoscan3-i-o-en-im0087137.pdf) |
| **SICK outdoorScan3** | CIP Safety(DLR) + 로컬 I/O | 안전 입력 · CIP Safety · 필드 128 | PL d · SIL 2 · Type 3 · IEC/TS 62998 class D(실외) | `sick_safetyscanners2` · Rust 없음 | 실외 · 반실외 · 틈새 | [제품군](https://www.sick.com/nl/en/c/g503552) |
| **Keyence SZ-V**(V04 · V32 · V32N · V32NC) | OSSD · 안전 입력 · USB · V32N = PROFIsafe · UDP · V32NC = CIP Safety · UDP / 빔별 거리 = UDP | 「뱅크」를 안전 입력 · 안전 통신으로 전환(최대 4 · 32 · 16) | PL d · Cat. 3 · Type 3(SIL 값 확인 못 함) | ROS 확인 못 함 · UDP 형식은 매뉴얼에 · Rust 없음 | 아시아 공장 · AGV 에 흔함 | [사양](https://www.keyence.com/products/safety/laser-scanner/sz-v/specs/) |
| **Leuze RSL 400** | I/O + UDP 측정 데이터(공개 사양 `UM_RSLUDP`) · PROFIsafe 변형 | 안전 입력으로 필드 쌍 전환(10 – 100 쌍) | PL d · SIL 2 · Type 3 · 8.25 m · 270° | ROS 1 만(`leuze_ros_drivers` · 2019) · Rust 없음 | 유럽 AGV | [UDP 사양](https://files.leuze.com.cn/Volumes/Volume0/opasdata/d100001/medias/docus/421/$v4/UM_RSLUDP_en_50130122.pdf) · [ROS](https://index.ros.org/r/leuze_ros_drivers/) |
| **Pilz PSENscan** | 안전 I/O + 이더넷 UDP | 안전 입력(세부 확인 못 함) | PL 값 확인 못 함 | 공식 `psen_scan_v2`(ROS 2 는 Foxy 까지 확인) · Rust 없음 | 로봇 셀 · AGV | [ROS index](https://index.ros.org/p/psen_scan_v2/) |
| **Hokuyo UAM**(05LP · 02LP) | 안전 I/O · EtherCAT 변형 · 측정은 SCIP 2.2 계열로 보임 | 안전 입력 · **엔코더 입력(속도 · 방향으로 영역 자동 전환)** | UAM-05LP = Type 3 · SIL 2 · PL d Cat. 3 | 공식 `urg_node2` 시험 목록에 05LP · Rust 없음 | 일본 · 아시아 AGV 에 흔함 | [UAM-05LP](https://www.hokuyo-aut.jp/search/single.php?serial=173) · [urg_node2](https://github.com/Hokuyo-aut/urg_node2) |
| **Omron OS32C** | OSSD / 측정 · 존 상태 = EtherNet/IP(진단 전용 · 안전에 쓰지 말라고 명시) | 안전 입력 | PL d · Cat. 3 · Type 3 | ROS 1 만 · Rust 전용 없음 | 구형이지만 설치 기반이 넓음 | [데이터시트](https://assets.omron.com/m/fbf9384a45c46d9/original/OS32C-Safety-Laser-Scanner-Datasheet.pdf) |

- **필드 세트 전환은 모든 제조사가 안전 경로(안전 입력 · 엔코더 · CIP Safety / PROFIsafe / FSoE)로만 한다.** 이더넷 측정 데이터는 비안전이다. 그래서 포트는 세 몫으로 갈린다: ① 측정 스트림(읽기 · 비안전) ② 필드 세트 선택(안전 I/O · 안전 PLC 경유 출력) ③ 안전 상태(OSSD · 보호 필드 침입 · 오염 · 오류).
- 사실상 표준은 SICK microScan3 · nanoScan3 다. Rust crate 는 어느 제조사도 없어 UDP 디코더는 직접 쓴다(SICK C++ base 가 레퍼런스). CIP Safety 를 SW 가 직접 다루는 Rust 길은 미성숙(`ethernetip-safety` 0.1.1)이라, 안전 경로는 안전 PLC · 릴레이에 맡긴다.

### 1.2 주행 · 위치 추정용 라이다 (2D · 3D)

| 제조사 · 계열 | 통신 | 드라이버 생태계 | 시장 위치 | 근거 |
|---|---|---|---|---|
| **SICK TiM · LMS**(2D) · **picoScan100**(2D) · **multiScan100**(3D) | TCP SOPAS CoLa A/B · picoScan · multiScan = UDP Compact / MSGPACK | 공식 `sick_scan_xd`(Humble · Jazzy · ROS 없는 API) · **TiM2xx/5xx/7xx · LMS1xx 는 V3.9 이후 유지보수 종료** · Rust 없음 | TiM = 보급형 2D 의 오랜 표준 · picoScan = 후속 | [sick_scan_xd](https://github.com/SICKAG/sick_scan_xd) |
| **Pepperl+Fuchs R2000**(2D 고해상도) | 명령 = HTTP/JSON · 스캔 = TCP/UDP(공개 문서) | 공식 `pf_lidar_ros2_driver` · Rust 없음 | 정밀 위치 추정 · 고급 | [ROS 2](https://github.com/PepperlFuchs/pf_lidar_ros2_driver) · [프로토콜](https://files.pepperl-fuchs.com/webcat/navi/productInfo/doct/doct3469g.pdf) |
| **Hokuyo UST-10/20LX · UTM-30LX**(2D) | Ethernet TCP · SCIP 2.x 공개 프로토콜 | 공식 `urg_node2` · Rust 없음 | 연구 · AMR 2D 스테디셀러 | [urg_node2](https://github.com/Hokuyo-aut/urg_node2) |
| **Livox MID-360 · HAP**(3D) | Ethernet UDP · SDK2 · MID-360 은 IMU 내장 | 공식 `livox_ros_driver2` · **Rust 있음**: `livox2`(순수 Rust · async) · `livox-sdk2`(FFI) | 저가 3D 의 대표 | [livox2](https://crates.io/crates/livox2) |
| **Ouster OS0 / OS1**(3D) | Gigabit UDP · HTTP 설정 API | 공식 `ouster-ros` · Rust 전용 없음 | 고급 3D | [crates.io](https://crates.io/search?q=ouster) |
| **Hesai JT16 / JT128 · XT32** | UDP + PTC 제어 포트(TCP 9347) | 공식 `HesaiLidar_ROS_2.0` · Rust `cu-hesai`(XT32 만) | 보급 – 중급 3D · 로봇 시장 진입 중 | [JT 가이드](https://hesaitechnology.github.io/dev/docs/how_to_guides/fast-lio2-hesai-jt-quickstart/) |
| **RoboSense Airy · E1R · Helios** | UDP(MSOP · DIFOP) | 공식 `rslidar_sdk`(E1R 지원 확인 못 함) · Rust 없음 | 보급 – 중급 3D | [ROS index](https://index.ros.org/p/rslidar_sdk/) |
| **Slamtec RPLIDAR**(2D) | UART/USB(공개 프로토콜) | 공식 `rplidar_ros` · Rust `rplidar_drv_rs` 0.7 | 저가 · 교육용 · 산업 AMR 에는 드묾 | [프로토콜](https://bucket-download.slamtec.com/1cb3edd319c0fee6922fc5962e7765e887eccc36/LR001_SLAMTEC_lidar_protocol_v1.0_en.pdf) |

- 산업 AMR 은 주행용 2D 라이다를 따로 두기보다 **안전 스캐너의 측정 데이터를 겸용**하는 경우가 많다(microScan3 Pro 가 이 기능을 내세움).
- 드라이버 공통 몫: UDP 수신 · 패킷 재조립 · **센서 타임스탬프를 단조 시계로 옮기기** · 장착 외부 파라미터 · 연결 끊김 → 알람.
- Rust 로 바로 쓸 수 있는 것은 Livox · Hesai(XT32) · RPLIDAR 뿐이다. SCIP 2.x 와 R2000 HTTP + UDP 는 문서가 짧아 직접 구현하기 쉽다.

### 1.3 3D 카메라 · 뎁스 카메라 · 비전

| 제조사 · 계열 | 통신 | 드라이버 생태계 | 시장 위치 | 근거 |
|---|---|---|---|---|
| **RealSense D415 / D435i / D455 · D555(PoE)** | D4xx = USB 3 · D555 = PoE · librealsense | 공식 `realsense-ros` · Rust `realsense-rust` 1.3.0(FFI) · 2025-07 Intel 에서 분사(AMR · 휴머노이드 집중) | AMR 뎁스의 사실상 기준 | [분사 기사](https://www.pcworld.com/article/2846867/realsenses-depth-camera-tech-spins-off-from-intel.html) |
| **Orbbec Gemini 330 계열(335 · 335L · 335Lg)** | USB 3 · 335Lg = GMSL2/FAKRA(IP65) | ROS 2 · Isaac ROS 지원(제조사 표기) · Rust 커뮤니티 바인딩 0.x | RealSense 의 주 대안 · 빠르게 퍼짐 | [335Lg](https://www.orbbec.com/news/roscon-2024-orbbec-unveils-gmsl2-fakra-stereo-vision-3d-camera-gemini-335lg-for-amrs-and-robotic-arms/) |
| **Stereolabs ZED 2i · ZED X** | USB 3 · GMSL2 · SDK 는 NVIDIA GPU 필요 | 공식 `zed-ros2-wrapper` · Rust `zed-sdk`(FFI) | Jetson 기반 고급 · 실외 | [crate](https://crates.io/crates/zed-sdk) |
| **ifm O3R**(헤드 + VPU) | FPD-Link → VPU → Gigabit Ethernet · ifm3d | ROS 2 안내(저장소 이름 확인 못 함) · VPU 위 팔레트 감지(PDS) · Rust 없음 | 지게차형 AMR · 팔레트 운반 | [O3R](https://www.ifm.com/de/en/shared/technologies/o3d/o3r/perception-platform) |
| **Basler blaze-101(ToF) · ace2** | GigE · pylon | 공식 `pylon-ros-camera` · Rust `pylon-cxx` | 산업 비전 | [드라이버](https://github.com/basler/pylon-ros-camera) |
| **Luxonis OAK-D** | USB 3 / PoE · DepthAI | `depthai-ros` · Rust `depthai`(실험적) | 보급형 · 연구 | [crate](https://crates.io/crates/depthai) |
| **SICK Visionary-T Mini AP · safeVisionary2** | Ethernet · 장치 위 앱(팔레트 포켓 좌표) | ROS 확인 못 함 · Rust 없음 · safeVisionary2 = **PL c**(2 m) | 팔레트 · 낭떠러지 · 고소 장애물 | [safeVisionary2](https://www.sick.com/us/en/sick-launches-first-3d-time-of-flight-performance-level-c-safety-sensor-on-the-market/w/press-safevisionary2PR) |

- 기준은 RealSense D4xx, 대안은 Orbbec Gemini 330 이다. 진동 · 케이블 길이 때문에 USB 에서 GMSL2 · PoE 로 옮겨 가는 추세다.
- 거의 다 제조사 C/C++ SDK 에 묶여 있어 Rust 는 FFI 바인딩(커뮤니티 · 0.x)이 기본이다. 포트는 「뎁스 프레임 / 점군 + 내부 · 외부 파라미터 + 타임스탬프」로 추상화하고, SDK 를 감싸는 드라이버는 별도 프로세스 · 격리 경계로 둔다.
- 3D 는 정지를 줄이는 겹이지 최종 방어선이 아니다(안전 등급 3D 는 safeVisionary2 PL c 정도).

### 1.4 근접 · 감지 센서

| 제조사 · 계열 | 통신 | 안전 등급 | 드라이버 생태계 | 시장 위치 | 근거 |
|---|---|---|---|---|---|
| **Mayser Safety Bumper + SG-EFS**(접촉 안전 에지) | 저항 감시 2 선 → 제어 유닛 → 릴레이 / 안전 출력 → 안전 회로 · STO · SW 는 디지털 입력으로 상태만 | ISO 13856-3 · Cat. 3 PL d 가능 | 드라이버 불필요(디지털 I/O) | AGV 범퍼의 대표 | [브로슈어](https://bachofen.ch/download/mayser-safety-bumper-broschuere-en) |
| **Pepperl+Fuchs 초음파**(USi-safety · UC-L2M CAN · UCC 소형) | USi-safety = 안전 출력 · UC-L2M = CAN | USi-safety Cat. 3 PL d · UC-L2M PL c / SIL 1 | ROS 없음 · Rust = 범용 CANopen | 유리 · 투명체 · 측면 · 포크 보호 | [USi-safety](https://pepperl-fuchs.com/usa/en/ultrasonic_safety_sensor.htm) · [AGV 노트](https://files.pepperl-fuchs.com/webcat/navi/productInfo/doct/tdoct8562__eng.pdf) |
| **광전 센서**(SICK W4/W10 · Omron E3Z · Keyence PZ-G) | PNP/NPN 디지털 · IO-Link | 일반형은 없음 | I/O 보드 또는 IO-Link 마스터 · Rust tokio-modbus · ethercrab(성숙) · IO-Link crate(미성숙) | 어디에나 있음 | (제품 페이지는 따로 확인 안 함) |
| **팔레트 · 짐 감지**(ifm O3R PDS · SICK Pallet Pocket) | Ethernet · 포켓 좌표 출력 | 없음 | 제조사 앱 · Rust 없음 | 지게차형 AMR | 1.3 표의 링크 |
| (참고) 보급형 초음파 모듈(HC-SR04 · URM37) | GPIO · UART | 없음 | Rust `hcsr04` · `urm37`(no_std) | 교육 · 저가 서비스 로봇 | [crates.io](https://crates.io/search?q=ultrasonic) |

- 범퍼 · 안전 초음파는 SW 드라이버가 아니라 **안전 회로**의 대상이다. 로봇 SW 는 「눌림 · 해제 · 회로 이상」 디지털 입력을 읽어 알람 · 재개 절차에 쓴다.
- 광전 · 일반 초음파 · 짐 감지는 대부분 디지털 I/O 나 IO-Link 라서, 장치별 드라이버보다 **「I/O 백엔드(GPIO · Modbus TCP · EtherCAT · IO-Link 마스터) + 신호 이름 매핑」** 하나로 처리한다(= `IoMapPort` 의 자리).

**이 묶음의 기본 구성 권고**: SICK nanoScan3 Pro 또는 microScan3 Pro 를 대각선 두 모서리에 두어 360° 를 덮고, 이더넷 변형의 측정 데이터를 주행 · 위치 추정에 겸용한다. 필드 세트 전환은 안전 PLC / 안전 입력으로 하고, 로봇 SW 는 원하는 세트를 내고 실제 활성 세트를 되읽어 대조한다. 스캔 평면 위 장애물과 낭떠러지에는 전방 뎁스 카메라 1 대(Orbbec Gemini 335L(g) 또는 RealSense D455/D555). 앞뒤 안전 범퍼(제어 유닛 → STO)와 짐 유무 광전 센서는 디지털 입력으로 받는다.

## 2. 구동 · 모션

### 2.1 서보 드라이브: EtherCAT CiA 402 계열

| 제조사 · 계열 | 통신 | 핵심 사양 | 드라이버 생태계 | 시장 위치 | 근거 |
|---|---|---|---|---|---|
| Synapticon SOMANET Circulo 7 / 9 · Node · Integro | EtherCAT(CoE) · FSoE 선택 | 48 V · Circulo 7 = 24 A(약 700 W) · 9 = 60 A · STO · SBC = SIL 3 / PL e(FSoE 또는 안전 DI 2 개) · SBC 는 브레이크를 먼저 체결하고 설정 지연 뒤 STO | **공식 ROS 2 `synapticon_ros2_control`**(SOEM · CSP · CSV · CST 예제) · ESI = ETG 등재 · Rust 없음 · ethercrab 사례 확인 못 함 | AGV / AMR 전용 페이지가 있는 고급 일체형 | [AGV/AMR](https://www.synapticon.com/en/applications/agv-amr) · [STO · SBC](https://www.synapticon.com/en/motion-control-academy/safe-torque-off-sto-safe-brake-control-sbc) · [ROS 2](https://index.ros.org/p/synapticon_ros2_control) |
| Beckhoff ELM72xx(ELM7221-9016 · ELM7231-9018) | EtherCAT 단자형 | 48 V DC · 4.5 – 16 A · -9016 = STO · -9018 = Safe Motion | ESI 공개 · ethercrab 에 Beckhoff IO 예제(드라이브 예제는 아님) · ROS 2 공식 없음 | 고급 · 레일 장착형이라 소형 차체에 제약 | [ELM7xxx](https://www.beckhoff.com/en-en/products/i-o/ethercat-terminals/el-ed-elm7xxx-compact-drive-technology/) |
| Ingenia(Novanta) Everest S NET-E · Denali NET-E | EtherCAT · CANopen | 최대 80 V · 연속 45 A(Everest S) · 전류 루프 50 kHz · Denali = PCB 실장형 · Safe 판(STO 인증 범위 확인 못 함) | ESI = ETG 등재 · ROS 2 · Rust 확인 못 함 | 고급 소형 · AMR · 휴머노이드 관절 | [ETG](https://www.ethercat.org/en/products/034A7B2FC2C640008AE5221D16594D2E.htm) |
| Elmo Platinum / Gold Twitter | EtherCAT(CoE) · FSoE · CANopen | IEC 61800-5-2 SIL 3 · Bosch Rexroth ROKIT 휠 모듈 안에 들어감 | ESI · ROS 2 확인 못 함 · Rust 없음 | 고급 · 초소형 고출력 | [Control Design](https://www.controldesign.com/vendors/products/2020/elmo-motion-control-safe-servo-drives) |
| maxon EPOS4 / IDX | EtherCAT · CANopen | CSP · CSV · CST · STO 입력(데이터시트 재확인 필요) | maxon 이 `ros2_canopen` 기반 경로 안내 · EtherCAT 쪽은 커뮤니티뿐 · Rust 없음 | 중고급 · 소출력 휠 · 관절 | [maxon 지원](https://support.maxongroup.com/hc/en-us/articles/4414984147730) |
| Delta ASDA-D3(48 V DC) | EtherCAT 선택 | 48 V · 200 W 2 축 또는 400 W 1 축 · AGV/AMR 용 | ESI 있음 · ROS 2 · Rust 없음 | 보급 – 중급 · 아시아 AMR | [ASDA-D3](https://filecenter.deltaww.com/Products/materials/Products-202303090901020893.pdf) |
| Panasonic MINAS A6V(24 / 48 V DC) | EtherCAT · RTEX · RS485(형번별) | 50 – 266 W · 안전 기능 확인 못 함 | ESI 확인 못 함 · ROS 2 · Rust 없음 | 중급 · AGV · AMR 용 판매 | [A6V](https://industry.panasonic.eu/products/automation-devices-solutions/industrial-motors/servo-drives/minasa6/minas-a6v-servo-drives) |
| Kollmorgen AKD / AKD2G | EtherCAT · CANopen | AC 전원 계열 · AKD2G FS2 = STO · SS1 · SBC · SBT(FSoE · SIL 3) | **ethercrab 관리자의 시험 장비 · `akd.rs` 예제(0.7.1 에서 비활성)** · ESI 공개 | 고급 산업용 · AMR 은 리프트 · 매니퓰레이터 쪽 | [AKD2G 매뉴얼](https://www.kollmorgen.com/sites/default/files/public_downloads/907-200004-00%20AKD2G%20EtherCAT_CANopen%20Communications%20Manual%20EN%20REV%20A.pdf) |

### 2.2 서보 드라이브 · 모터 컨트롤러: CANopen · 저전압 DC 계열

| 제조사 · 계열 | 통신 | 핵심 사양 | 드라이버 생태계 | 시장 위치 | 근거 |
|---|---|---|---|---|---|
| ZLTECH ZLAC8015D(2 채널 허브 서보) | CANopen CiA 301/402(500 kbps) · RS485 Modbus-RTU | 24 – 48 V · 2 축 · STO 확인 못 함 | 커뮤니티 ROS 1 뿐 · 매뉴얼 공개 · Rust 없음 | **보급형 차동 AMR 의 사실상 표준**(허브모터 세트) | [ZLAC8015D 매뉴얼](https://fabacademy.org/2025/labs/rwanda/students/reginald-itiseng/Final_Project/motor%20driver%20data%20sheets/ZLAC8015D_help.pdf) |
| Roboteq(Nidec) FBL · SBL · GBL | CANopen(DS402 는 펌웨어 v1.9 beta 부터) · RoboCAN · RS232 · USB · Modbus | 최대 60 V 급 · STO 확인 못 함 | 공식 ROS 2 = 시리얼 방식 · EDS 를 ros_canopen 이 못 읽는다는 보고 · Rust 없음 | 북미 연구 · 소형 AMR | [Nidec ROS 2](https://roboteq.freshdesk.com/support/solutions/articles/70000680339-how-to-use-nidec-automation-ros-2-drivers) |
| Kinco FD1x5S(저전압 DC 서보) | CANopen · Modbus · EtherCAT(CiA 402) · PROFINET | 24 – 60 V · 200 W – 3 kW · 2 채널 STO | ESI · EDS 확인 못 함 · ROS 2 · Rust 없음 | 중국 AMR 에 흔함 | [Kinco DC](https://anaheimautomation.com/servo/servo-drives-controllers/Kinco%20DC%20Servo/) |
| Dunkermotoren BG dPro(모터 · 드라이브 일체) | CANopen · EtherCAT · PROFINET · EtherNet/IP | 48 V · 연속 1100 W · **dPro EC · 산업 이더넷 판은 STO 기본** | ESI = ETG 등재 · ROS 2 · Rust 없음 | 중고급 · AMR · 셔틀 | [ETG](https://ethercat.org/en/products/8A32882507054F68AC49824800A16030.htm) |
| Curtis 1232E/SE · F2-A · F4-A(AC 견인) | CANopen(VCL 프로그래밍) | 24 – 80 V · DS402 · EDS 공개 확인 못 함 | ROS · Rust 없음 | **지게차형 AGV 견인축의 표준** | [F4-A](https://alpatek.com/wp-content/uploads/2021/02/ACF4A_datasheet_en.pdf) |
| ZAPI ACE0 · ACE2 | CAN · CANopen(OEM 맞춤) | 24 – 80 V · ACE2 최대 9 kW · 인크리멘털 엔코더 필수 | ROS · Rust 없음 | 지게차 · 중량 AGV | [ZAPI AGV](https://www.atech-antriebstechnik.de/en/applications/electric-drive-technology-for-ftf-agv) |

- 48 V 급 고급 구동은 「EtherCAT + CiA 402(CSP · CSV · CST) + STO / SBC(SIL 3) 하드와이어 또는 FSoE」로 수렴한다. 보급형은 「CANopen CiA 402 + RS485」, 지게차형은 Curtis · ZAPI 의 제조사 고유 CANopen 이다.
- 드라이버 공통 몫: CiA 402 상태기계(0x6040 · 0x6041 · 0x6060 · 0x6061 · 0x603F · 0x605A) · PDO 매핑(0x1600 · 0x1A00 · 0x1C12 · 0x1C13) · DC SYNC0 · PRE-OP 에서 SDO 로 설정 주입 · SM 워치독으로 통신 단절 시 정지 · 브레이크 지연 같은 제조사 오브젝트 차이를 흡수하는 장치 프로필.
- **ethercrab 0.7.1 은 CiA 402 를 「기본 지원」으로만 적고 상위 DS402 API 는 미구현이며, 서보 예제(AKD · Leadshine EL7)는 모두 비활성이다**([examples](https://github.com/ethercrab-rs/ethercrab/tree/main/examples)). CiA 402 상태기계 · PDO 매핑 · ESI 처리는 Probe 가 직접 가져야 한다. 참고 crate = `taktora-cia402`(필드버스 무관 CiA 402 상태기계) · `taktora-ethercat-esi`(ESI 파서) · 둘 다 아직 젊다.

### 2.3 구동 모듈 · 인휠 · 조향 구동 유닛

| 제조사 · 계열 | 형태 · 통신 | 핵심 사양 | 시장 위치 | 근거 |
|---|---|---|---|---|
| Wittenstein cyber iTAS system 2 | 차동 구동 일체(모터 · 감속기 · 휠 · 브레이크 · 드라이브) · EtherCAT · CANopen · EtherNet/IP · PROFINET | 48 V · STO · SBC SIL 3 / PL e · EnDat FS 안전 위치 SIL 2 · 바퀴당 750 kg | 고급 | [iTAS 2](https://www.wittenstein-group.com/int-en/product/cyber-itas-system-2) |
| Bosch Rexroth ROKIT Motor | 휠 · 감속기 · 브레이크 · 모터 · 엔코더 · Elmo 드라이브 일체 · EtherCAT + FSoE | STO · SLS · SDI · PL d / SIL 2 | 고급 | [ROKIT](https://www.boschrexroth.com/en/au/c/rokit-motor/) |
| ebm-papst ArgoDrive | 구동 · 조향 일체(전방향) · 외장 드라이브 · SSI 조향각 엔코더 | 100 · 300 · 500 kg · 24 V 브레이크 | 조향 바퀴형 AGV · AMR 의 대표 | [ArgoDrive](https://ebmpapst.com/us/en/campaigns/product-campaigns/motors-and-drive-systems/argodrive.html) |
| maxon MW500 wheel drive | 휠 · 홀딩 브레이크 · 엔코더 일체 · CANopen 또는 EPOS4 | 예비 사양 | 중고급 | [MW500](https://www.maxongroup.com/medias/sys_master/root/8880995303454/Flyer-maxon-wheel-drive-MW500-EN-December-2020.pdf) |
| Kinco iWMC | 서보 휠 모듈 · CANopen 슬레이브 | 전압 · 안전 확인 못 함 | 보급 – 중급 | [iWMC](https://industrialtechnology.co.uk/integrated-servo-wheel-module-for-agvamr-applications) |
| Sumitomo smartris | AGV 구동 유닛 · CANopen · Modbus | 레졸버 · 앱솔루트 · 영구자석 브레이크 선택 | 중급 | [smartris](https://www.directindustry.com/prod/sumitomo-shi-cyclo-drive-germany-gmbh/product-317-2841535.html) |
| ZLTECH 허브 서보모터(ZLAC8015D 세트) | 허브모터 + 외장 드라이브 | 24 – 48 V | 보급형 차동 AMR 에서 가장 흔함 | 2.2 근거 |

- 모듈은 드라이브 내장형(iTAS 2 · ROKIT · iWMC = 2.1 · 2.2 의 버스 드라이버를 그대로 씀)과 모터만 있는 형(ArgoDrive · 허브모터 = 외장 드라이브 + 조향각 엔코더)으로 갈린다.
- 조향 휠은 「구동축 + 조향축(절대각) + 조향 원점」이 한 단위라, 포트를 축 하나가 아니라 **휠 모듈 하나**(구동 · 조향 · 브레이크 · 각도)로 묶으면 드라이버가 덜 갈라진다. Probe 의 `WheelDrive` 가 이미 이 단위다(조향 포함).

### 2.4 모터 브레이크

| 제조사 · 계열 | 형식 | 핵심 사양 | 해제 확인 | 근거 |
|---|---|---|---|---|
| Kendrion INTORQ BFK458 | 스프링 체결형(전원 차단 시 체결) | 코일 24 – 205 V DC · 운반차 · 기어모터용 | 수동 해제 감시 마이크로스위치 · 스위칭 · 마모 감시(사이즈 12 부터) | [BFK458](https://kendrion.com/en/products/industrial-brakes/spring-applied-brakes/intorq-bfk458) |
| Kendrion PM Line / Slim PM Line | 영구자석 홀딩(전원 차단 시 체결) | 24 V · 2.7 – 17 Nm · 서보 · 로봇용 | 확인 못 함(대개 없음) | [PM Line](https://kendrion.com/en/products/industrial-brakes/permanent-magnet-brakes/pm-line) |
| mayr ROBA-stop(안전 브레이크) | 스프링 체결형 | AMR 전용 형번 확인 못 함 | 마이크로스위치 또는 비접촉 근접센서 | [mayr](https://www.automation.com/article/mayr-introduces-contactless-monitoring-for-safety) |
| 모듈 · 드라이브 내장형(Synapticon · Wittenstein · ArgoDrive) | 체결형 내장 | 드라이브 SBC 출력으로 구동 | 드라이브 상태로 간접 확인 | 2.3 근거 |

- 표준은 「전원 차단 시 체결 + 드라이브 SBC 출력으로 해제」다. 해제 확인 스위치는 산업용 스프링 브레이크에는 선택 사양으로 흔하고, 서보용 영구자석 · 휠 모듈 내장형에는 대개 없다.
- 그래서 브레이크 포트는 「명령은 드라이브를 거쳐 · 스위치가 있으면 DI 로 읽고 · 없으면 명령 + 지연 + 드라이브 상태로 판정」을 기본으로 둔다(지금 `VirtualBrakeBank` 는 해제 스위치가 있는 꼴만 흉내 낸다).

### 2.5 엔코더

| 제조사 · 계열 | 인터페이스 | 핵심 사양 | 드라이버 생태계 | AMR 에서의 쓰임 | 근거 |
|---|---|---|---|---|---|
| Kübler Sendix 5868 · S5868FS2 | CANopen(CiA 406) · EtherCAT(CoE) · FS2 = EtherCAT + FSoE | 앱솔루트 멀티턴 · FS2 = SIL 2 / PL d | EDS · ESI 제조사 제공 · ROS · Rust 없음 | 조향축 절대각 · 리프트 | [5868 CANopen](https://www.kuebler.com/en/products/measurement/encoders/product-finder/product-details/5868_CANopen) |
| POSITAL IXARC | CANopen(DS-406) · J1939 · EtherCAT · SSI | 자기식 앱솔루트 | ESI · EDS 는 대리점 경유 | 조향각 · 이동 기계 | [IXARC CANopen](https://www.automate.org/motion-control/news/precision-magnetic-encoders-now-available-with-canopen-interface/boa) |
| RLS(Renishaw) AksIM-2 | BiSS-C · SSI · 비동기 시리얼 | 17 – 20 bit · 멀티턴 카운터 선택 | 드라이브가 읽음 | 로봇 관절 · 휠 축 | [AksIM-2](https://www.rls.si/eng/aksim-2) |
| Heidenhain EnDat 2.2(FS) · SICK Hiperface DSL | 드라이브 직결 | 안전 위치(EnDat FS = SIL 2) | 드라이브가 읽음 | 고급 모듈 내장 · 유럽 서보 | 2.3 근거 |
| 모터 내장 인크리멘털(A/B/Z · RS422) | 차동 펄스 | — | 드라이브가 읽음 | 저가 · 지게차형 | 2.2 · 2.3 근거 |
| ams AS5047 · AS5048(보드 실장) | SPI · I2C · ABI | 14 bit 급 | Rust `as5048a` 등 | 자체 제작 보드 · 조향 보조 | [crate](https://crates.io/crates/as5048a) |

- 구동축 엔코더는 거의 언제나 드라이브가 읽는다. Probe 는 CiA 402 의 위치 · 속도(0x6064 · 0x606C)로만 본다.
- Probe 가 직접 읽는 것은 조향축 · 리프트 같은 보조축의 절대 엔코더이고, 표준은 CANopen CiA 406 또는 EtherCAT CoE(DS406)다(= `PositionFeedbackPort` 의 자리). 공통 몫 = 분해능 · 단위 변환 · 멀티턴 원점 · 프리셋 · 단절 감지.

### 2.6 IMU

| 제조사 · 계열 | 인터페이스 | 드라이버 생태계 | 시장 위치 | 근거 |
|---|---|---|---|---|
| Xsens(Movella) MTi-3 · MTi-630 · MTi-680G | UART · RS232 · USB · CAN(600 시리즈) · Xbus · CAN 프로토콜 문서 공개 | ROS 2 = Xsens 지원 계정 저장소 · **Rust `xsens-mti` 0.7.0**(비공식 · no_std) | AMR 에서 가장 흔한 산업용 IMU | [ROS 2](https://github.com/xsenssupport/Xsens_MTi_ROS_Driver_and_Ntrip_Client) · [CAN 프로토콜](https://www.xsens.com/hubfs/Downloads/Manuals/MT%20CAN%20Protocol%20Documentation.pdf) · [crate](https://crates.io/crates/xsens-mti) |
| MicroStrain(HBK) 3DM-CV7 · GX5 · GQ7 | UART · USB(MIP · 공개 SDK) | **공식 ROS 2 `microstrain_inertial_driver`** · Rust `microstrain-inertial`(초기) | 중고급 | [ROS index](https://index.ros.org/p/microstrain_inertial_driver/) |
| Epson M-G370 · G366 | UART · SPI | **공식 ROS 2 `ess_imu_driver2`** · USB-UART 지연 경고(FTDI 16 ms) · Rust 없음 | 일본 · 아시아 AMR | [ROS index](https://index.ros.org/p/ess_imu_driver2) |
| VectorNav VN-100 · 200 · 300 | UART · SPI | 커뮤니티 ROS 2 · Rust 없음 | 고급 · 항법 · 실외 | [vectornav](https://github.com/dawonn/vectornav) |
| Analog Devices ADIS16470 · 16500(보드 실장) | SPI · Linux IIO | **공식 ROS 2 `adi_imu`** · Rust 없음 | 자체 보드 | [ROS index](https://index.ros.org/p/adi_imu/) |
| Bosch BMI088(보드 실장) | SPI · I2C | Rust `bmi088` · `linux_bmi088` | 보급형 · 자체 제작 | [crate](https://crates.io/crates/bmi088) |
| ACEINNA OpenIMU300RI · 335RI | CAN J1939 · UART · SPI | ROS 1 뿐 · Rust 없음 | 보급형 차량용 | [OpenIMU](https://openimu.readthedocs.io/en/stable/OpenIMU_Modules.html) |

- 독립형 IMU 는 「UART · USB 시리얼 + 제조사 이진 프로토콜(Xbus · MIP · Epson)」이 사실상 표준이다. 공통 몫 = 타임스탬프를 단조 시계로(USB-UART 지연 보정) · 출력률 · 필터 설정 주입 · 축 정렬 · 데이터 끊김 감지.
- 지금 `VirtualImu` 는 자이로스코프가 없는 정지 로봇만 흉내 낸다. 실물 IMU 는 거의 다 자이로를 갖는다.

**이 묶음의 기본 구성 권고**: 48 V 차동 2 륜이면 「EtherCAT CiA 402(주행 CSV · 조향 CSP) + STO / SBC 하드와이어」 드라이브를 기준 장치로 삼는다(첫 대상 Synapticon Circulo · 벤치 대체 Beckhoff ELM72xx). 보급형 두 번째 프로필은 ZLAC8015D(CANopen CiA 402)로 두어 같은 CiA 402 코어를 CANopen 운반층에서도 검증한다. 브레이크는 휠 모듈 내장 전원 차단 체결형을 드라이브 SBC 로 다루고 해제 확인 스위치가 없는 경우를 기본으로 설계한다. 조향축이 생기면 CANopen CiA 406 절대 엔코더. IMU 는 Xsens MTi-630(또는 보드형 MTi-3) · 공식 ROS 2 대조가 필요하면 MicroStrain 3DM-CV7.

## 3. 전원 · 안전 제어 · 설비 연동 · 표시

### 3.1 배터리 · BMS (48 V 급)

| 제조사 · 계열 | 통신 | 핵심 사양 | 드라이버 생태계 | AMR 에서의 위치 | 근거 |
|---|---|---|---|---|---|
| Inventus Power PROTRXion(M-48V60-TRX) · 24 V LiFePRO | CAN(48 V) · 24 V = CANopen / SMBus | 48 V · 3.2 kWh · 연속 60 A · 최대 10 팩 병렬 · 팩 안에 CAN 종단 저항 없음 | **ROS 2 있음**: `canopen_inventus_driver`(Clearpath · ros2_canopen 기반) · 프로토콜은 요청 · Rust 없음 | AGV · AMR 용 판매 팩 | [데이터시트](https://inventuspower.com/wp-content/uploads/IP_DS_M-48V60-TRX_Feb-2024_V1.pdf) · [ROS index](https://index.ros.org/p/canopen_inventus_driver/) |
| Orion BMS 2 | CAN 2.0B 2 채널 · OBD2 진단 질의 | 보내는 CAN 메시지 15 개를 사용자가 정의 | Utility 매뉴얼 공개 · Rust 없음 | 시제품 · 자체 팩 BMS(OBD2 질의는 제어용 비권장) | [사양](https://www.orionbms.com/downloads/documents/orionbms2_specifications.pdf) |
| REC BMS Q / 2Q(16S) | CAN · RS-485(프로토콜 공개) | 4 – 16 셀 · 48 V LiFePO4 | Rust 없음 | 태양광 · 선박 · RV · AMR 사례 확인 못 함 | [매뉴얼](https://communityarchive.victronenergy.com/storage/attachments/manual-for-rec-q-bms-victron-compatible.pdf) |
| 중국계 AGV 팩(예 Polinovel LEV4850) | CAN + Modbus RTU / RS-485 · CANopen 주장 | 48 V 50 Ah 급 | 발주 전 DBC 제공 주장 | 저가 AGV 팩의 전형 | [Polinovel](https://www.polinovelpowbat.com/info/agv-battery-can-bus-key-benefits-unveiled-103457364.html) |
| (참고) Roboteq BMS10x0 | CANopen · RS-485 | 40 / 80 V · 100 A | — | **신규 설계 비권장 · 재고 한정** | [데이터시트](https://www.sgbotic.com/products/datasheets/roboteq/bms10x0x-datasheet.pdf) |
| (참고) Daly · JK 저가 BMS | UART · RS-485 · CAN · BLE | 소형 MOSFET BMS | Rust `dalybms` · `jk_bms` | 연구 · 소형 로봇 | [daly_bms](https://github.com/RobotnikAutomation/daly_bms) |

- 48 V AMR 팩의 공통어는 **CAN** 이고, 그 위가 CANopen(CiA 418 배터리 · CiA 419 충전기 프로파일)과 제조사 고유 메시지(DBC)로 갈린다. RS-485 Modbus 는 보조, SMBus 는 24 V 이하 소형 팩뿐이다.
- 드라이버 공통 몫: SocketCAN 송수신 · **팩마다 다른 신호 매핑을 데이터(DBC · EDS)로 주입** · 하트비트 · 수신 시간 초과 감시 · 팩 병렬 시 노드 ID 충돌 처리. Rust 공통 부품 = `socketcan` · `can-dbc` · `canopen-rs`. 기존 [bms_requirements.md](bms_requirements.md) 가 이 묶음의 요구사항 문서다.

### 3.2 충전기 (무선 · 접촉식)

| 제조사 · 계열 | 통신 | 핵심 사양 | 드라이버 생태계 | AMR 에서의 위치 | 근거 |
|---|---|---|---|---|---|
| Wiferion(PULS Wireless) etaLINK 3000 | 차량 쪽 CAN(충전 시작 · 정지 · 배터리 상태) · 패드와 차량 사이 적외선 | 3 kW · 15 – 60 V · 60 A · 공극 15 – 40 mm · 멈추고 1 초 안에 충전 · CAN 없이도 충전 | **ROS 2 있음**: Clearpath `wiferion_charger` · CAN ID 비공개(요청) · Rust 없음 | 누적 8,000 대 이상(제조사) · AMR 무선 충전의 주축 | [제품](https://www.wiferion.com/en/products/etalink-3000-inductive-charging-with-3-kw/) · [Clearpath](https://docs.clearpathrobotics.com/docs/ros/config/yaml/sensors/charger) |
| Delta MOOVair 01 / 03 | CAN 2.0A 고유 프로토콜(요청) · BMS 가 충전 여부 · 전압 · 전류 지령 | 1 / 3.3 kW · 24 – 48 V · 공극 10 – 30 mm | ROS 2 확인 못 함 · Rust 없음 | AGV 사례 있음 | [매뉴얼](https://www.manualslib.com/manual/2873678/Delta-Moovair.html?page=25) |
| Conductix-Wampfler WirelessCharger 3.0 | Ethernet · CAN 2.0B / CANopen · 웹 설정 | 3 kW · 최대 60 A · 공극 10 – 40 mm | 웹 인터페이스 문서 공개 · Rust 없음 | AGV · 지게차 · 견인차 | [제품](https://www.conductix.ch/en/ch/charging-solutions/charging-systems/wireless-charging/wirelesscharger-30) |
| WiBotic TR-301 / 302 + OC-150 / 262 | 고유 무선 · 온보드 CAN API · REST | 최대 300 W | ROS 지원 문서 있다는 발언뿐 · Rust 없음 | 소형 로봇 · 드론(48 V 대형 AMR 에는 작음) | [FCC 가이드](https://fcc.report/FCC-ID/2AVQUOC25112ST/4816852.pdf) |
| Fronius Selectiva 4.0 · SelectION | Selectiva = 릴레이 보드 · 외부 시작 / 정지 · SelectION = CAN · OPC UA | 접촉식(슬라이딩 접점) | ROS 2 · Rust 없음 | AGV 접촉 충전 | [Fronius AGV](https://www.fronius.com/en-au/australia/battery-charging-technology/our-expertise/intralogistics/automated-guided-vehicles) |
| 접촉 패드: Roboteq RoboPads · Conductix KontaktCharger / Nano+ | RoboPads = 선택 무선 CAN · Nano+ = 순수 전력 접점 | RoboPads 최대 100 A · 정렬 ±5 mm | 통신 없음(전력 부품) | 바닥 · 벽 도킹 접점의 대표 | [RoboPads](https://cdn.robotshop.com/media/R/Rob/RB-Rob-156/pdf/robopad-base-contacts-90mm-wide-100a-datasheet3.pdf) |

- 무선 충전기는 거의 모두 **차량 쪽 CAN** 이고 프로토콜은 제조사 고유(요청)다. 접촉식은 릴레이 · DIO(시작 · 정지) 또는 최근 모델이면 CAN 이다.
- 충전 포트는 「도킹 · 결합 확인 · 충전 허가 · 정지 요청 · 전압 · 전류 상한(BMS 가 정함) · 실측 전류 · 오류 · 시간 초과」로 추상화하고 제품 차이는 드라이버 안에 가둔다. 공식 ROS 2 드라이버는 Wiferion(Clearpath) 하나다.
- Probe 의 `ChargerPort` 는 관제 쪽(충전소) 포트이고, 로봇 쪽 충전은 지금 PIO 핸드셰이크 + 충전 컨택터로 흉내 낸다([virtual_devices_and_ports.md](virtual_devices_and_ports.md) §4). 무선 충전기가 로봇 쪽 CAN 장치라는 점은 S3 이후 요구사항에서 다시 본다.

### 3.3 메인 컨택터 · 프리차지 · 차단

| 제조사 · 계열 | 인터페이스 | 핵심 사양 | AMR 에서의 위치 | 근거 |
|---|---|---|---|---|
| Albright SW80 / SW180 | 코일(DIO) · 보조 접점 | SW180: 48 V · 저항 200 A · 48 V 에서 1000 A 차단 | 전동 지게차 · 산업 차량의 표준 48 V 컨택터 · AMR 에도 그대로 | [SW180](https://intellaparts.ca/mm5/graphics/pdf/SW180.pdf) |
| Sensata Gigavac GV200 / GX12 / GV210 · P 계열 | 코일(12 · 24 · 48 V) | GV200 밀봉 500 A · 소형 팩 프리차지용 GV210 · P 계열 | 밀봉형 · 고신뢰 | [소형 팩 노트](https://WWW.SENSATA.COM/sites/default/files/a/sensata-gigavac-contactors-small-battery-pack-app-note.pdf) · [프리차지 백서](https://www.tti.com/content/dam/ttiinc/manufacturers/gigavac/resources/gigavac-designing-precharge-circuits-evs-whitepaper.pdf) |
| TE KILOVAC EV200 | 코일 · 보조 접점 선택(품번 H) | 500 A 이상 · 12 – 900 VDC | 48 V 에는 과한 정격이지만 흔함 | [데이터시트](https://www.mouser.com/datasheet/2/418/6/ENG_CS_5_1773450_5_sec7_EV200A_1120-1091743.pdf) |
| Schaltbau Eddicy | 코일 | 축전지 차단 전용 DC · 프리차지 변형 | 전용 DC 대안 | [Eddicy](https://2024.schaltbau.com/media/eddicy-products_en.pdf) |
| (부적합) Schneider TeSys D | 코일 · 보조 접점 | AC 모터용 · 48 V DC 차단 정격 확인 못 함 | 배터리 주 차단용으로는 부적합으로 판단 | [RS](https://ph.rs-online.com/web/p/contactors/8449866) |

- 통신하는 장치가 아니다: **DIO 출력(코일) + DIO 입력(보조 접점)** 이 전부다. 드라이버 공통 몫 = 「프리차지 → 전압 비율 확인 → 주 컨택터 투입」 순서 · 보조 접점으로 실제 상태 대조(지령과 다르면 융착 · 미투입 알람) · 투입 시간 초과 · 차단 순서. 지금 `VirtualContactorBank` 가 이 순서를 PLC 몫으로 흉내 낸다.

### 3.4 안전 컨트롤러 · 안전 PLC

| 제조사 · 계열 | 로봇 PC 와 대화하는 수단 | 핵심 사양 | 드라이버 생태계 | AMR 에서의 위치 | 근거 |
|---|---|---|---|---|---|
| SICK Flexi Soft + Drive Monitor FX3-MOC | 게이트웨이 FX0-GMOD(**Modbus TCP**) · GENT(EtherNet/IP) · GPNT(PROFINET) · GETC(EtherCAT) · **게이트웨이는 비안전 데이터만** | MOC = SS1 · SS2 · SOS · SSM · **SLS** · SDI · SBC · 증분 엔코더 입력 · AGV 의 「안전 속도 + 스캐너 필드 전환」 용도 | 전용 ROS 2 확인 못 함 · Rust `tokio-modbus` 로 직접 | **AGV 안전 구성의 대표 축** | [게이트웨이](https://cdn.sick.com/media/docs/8/18/218/operating_instructions_flexi_soft_gateways_hardware_en_im0033218.pdf) · [MOC](https://cdn.sick.com/media/familyoverview/3/13/813/familyOverview_Flexi-Soft-Drive-Monitor_g555813_en.pdf) |
| SICK Flexi Compact | FLX0-GETC100(EtherCAT) 등 · FSoE 확인 못 함 | 소형 · 저가 | 위와 같음 | 소형 AGV | [GETC1](https://cdn.sick.com/media/docs/1/31/431/operating_instructions_flexi_gateway_getc1_expansion_module_gateway_en_im0093431.pdf) |
| Pilz PNOZmulti 2 | Ethernet · PNOZ m EF EtherCAT FSoE · Profinet · Modbus TCP | 설정형 소형 안전 컨트롤러 | Rust tokio-modbus · ethercrab(FSoE 없음) | 산업 기계 일반 · AMR 사례 확인 못 함 | [FSoE](https://www.pilz.com/download/open/Fly_PNOZmulti2_EtherCAT_Safety_FSo_1006949-EN-01.pdf) |
| Omron G9SP / NX-SL5 | G9SP = FINS/UDP · EtherNet/IP · NX-SL5 = FSoE + CIP Safety | NX-SL5 PL e / SIL 3 | 전용 없음 | Omron 생태계 안 | [NX-SL5](https://www.ia.omron.com/products/family/3813/) |
| Banner SC10-2roe / XS26-2 | EtherNet/IP · Modbus TCP · PROFINET · XS26 = EtherCAT | 가상 상태 출력 256 | Rust tokio-modbus | 저가 · 단순 구성 | [SC10](https://www.farnell.com/datasheets/2843131.pdf) |
| Siemens ET 200SP F-CPU / S7-1500F | PROFINET / PROFIsafe | 분산형 안전 CPU | Rust 초기 단계(`pnio` · `rs-snap7`) | Siemens 라인 · 대형 AGV · AMR 기본 구성에는 무거움 | [Safety Integrated](https://assets.new.siemens.com/siemens/assets/api/uuid:c3dafb56-866e-4df7-86b6-b4a39cc1da86/safetyintegrated.pdf) |

- 사실상 표준은 **SICK Flexi Soft(+ Drive Monitor) + SICK 스캐너를 한 안전 고리로 묶고, 고리는 하드와이어 · 안전 필드버스로 닫는** 구성이다. 로봇 PC 는 **비안전 게이트웨이(Modbus TCP 가 가장 흔함)** 로 상태를 읽고 요청(리셋 · 필드 세트 선택)만 보낸다.
- FSoE · PROFIsafe 로 로봇 PC 가 안전 고리에 들어가는 Rust 구현은 없다. 그래서 드라이버 공통 몫 = 상태 비트 매핑(설정 파일) · 시간 초과 감시 · 리셋 요청 핸드셰이크 · 「읽기 + 비안전 요청」 경계. 이 구성은 도메인 원칙(최종 방어선 = 로봇의 하드웨어 안전 고리)과 맞는다.
- Probe 의 `ProtectiveStopPort` 는 「여러 스캐너 앞의 안전 컨트롤러」를 장치 하나로 받도록 되어 있다(E-Stop · 보호 · 경고 필드 · 필드 세트 대조 · 속도 감시 · 자가 시험). 런타임은 보호 정지 장치를 하나만 붙이므로, 스캐너 여러 대는 안전 컨트롤러가 묶어 대표한다. 리셋 버튼은 `SystemPanelPort`, 메인 컨택터 뒤 PLC 는 `ContactorPort` 다. 상세 = [safety_scanner_requirements.md](safety_scanner_requirements.md).

### 3.5 설비 연동 PIO · 문 · 엘리베이터

| 제조사 · 계열 | 인터페이스 | 핵심 사양 | AMR 에서의 위치 | 근거 |
|---|---|---|---|---|
| Hokuyo DMS-G/H-E · -V | 광(적외선) 8 bit 병렬 PIO → 로봇 쪽 DIO(NPN · PNP) · 일부 D-sub 25 핀(E84 배치) | SEMI E84 대응 · 전송 약 1 m(-E2 약 3 m) | 반도체 · 디스플레이 공장 AGV · OHT 의 E84 사실상 표준 부품 | [Hokuyo E84](https://www.hokuyo-aut.jp/products/data.php?id=93) |
| Hokuyo DMG · DMJ · DMH · DMM | 8 bit 병렬 + 로깅 · DMH = 전송 7 ms · DMM = 오픈 네트워크형 | 고급형 · 고속형 | 같은 곳 | [목록](https://www.hokuyo-aut.jp/search/?cap=D) |
| Get Control Inc. E84 | 광 송수신기 · RJ-11 로깅형 · 에뮬레이터 · 시험기 | 다른 E84 와 호환 주장 | 장비 쪽 · 시험 도구 | [GCI](https://manualshive.com/en/manual/gci/e84/3878420?page=8) |
| 문 · 엘리베이터: Advantech WISE-4000 · ADAM-6000 | Modbus TCP · REST · MQTT | 설비 쪽 원격 I/O | Open-RMF 문 · 엘리베이터 연동 사례 | [RMF 사례](https://trl-rmf.github.io/website/content/lift-door-integration.html) |
| Banner SureCross DX80 무선 I/O | 900 MHz / 2.4 GHz 무선 I/O 쌍 · Modbus RTU | 점대점 무선 I/O | 로봇 ↔ 설비 무선 핸드셰이크의 범용 대안(판단) | [DX80](https://info.bannerengineering.com/cs/groups/public/documents/literature/131933.pdf) |

- 공장 설비 PIO 는 **SEMI E84 + Hokuyo DMS 계열**이 사실상 표준이다. 로봇에서 보면 8 입력 · 8 출력 DIO 일 뿐이라, 드라이버의 본체는 장치가 아니라 **E84 상태 기계**(핸드셰이크 순서 · 시간 초과 · ES 즉시 중단 · 로그)다. Probe 는 이것을 이미 `probe-handshake` 규약 실행기(ADR-085)로 갖고 있고, `VirtualPio` 가 그 아래 DIO 몫을 흉내 낸다.
- E84 신호 이름 · 시간 초과(TA1 – TA3 · TP1 – TP6)는 SEMI E84 원문(유료)으로 확인하지 않았다.
- 문 · 엘리베이터는 표준 장치가 없다. 설비 쪽 Modbus TCP I/O 나 제조사 고유 패널이 흔해서, 로봇 쪽 포트보다 관제 쪽 연동이 맞는 경우가 많다(판단).

### 3.6 표시등 · 부저 · 스피커 · 바닥 투사

| 제조사 · 계열 | 제어 수단 | 핵심 사양 | 드라이버 생태계 | 근거 |
|---|---|---|---|---|
| Patlite LR6-USB · NHL · NHV4 / 6 | LR6-USB = USB(프로토콜 매뉴얼 공개) · NHL / NHV = Ethernet(HTTP · Modbus TCP · PNS · SNMP) · NHV 는 TTS 음성 | 빛 + 소리 + 음성 | Rust `rust-patlite-beacon` · `patlite-beacon-serv` | [LR6-USB](https://wolfautomation.com/content/patlite-lr6-usb-web-manual.pdf) |
| WERMA KombiSIGN 71 / 72 | DIO(24 V) · USB · ASi · IO-Link | 모듈형 타워 · IP65 | 없음 | [KombiSIGN 72](https://www.werma.com/en/Product/Signal-towers/KombiSIGN-72/) |
| Banner TL50 Pro · WLS15 Pro(띠형) | IO-Link(구간마다 색 · 점멸 · 회전) | 1 – 10 구간 RGB | IO-Link Rust 미성숙 | [IO-Link 표시](https://www.bannerengineering.com/ca/en/products/technologies/io-link-products/lighting-indication-with-io-link.html) |
| Qlight ST56EL-USB / -ETN · QDT50L-IOL | USB · Ethernet · IO-Link | — | 없음 | [ST56EL-ETN](https://cdn.shopify.com/s/files/1/0012/8886/3799/files/ST56EL-ETN.pdf) |
| 블루 스팟(바닥 투사): IronGuard Spotter · TYRI BluePoint · ECCO · Kemaro BlueSpot | 전원 ON / OFF(DIO · 릴레이)뿐 | 10 – 80 V 급 | 통신 없음 | [Kemaro](https://kemaro.ch/blog/enhanced-safety-with-new-bluespot-led-light) |

- 차체 표시는 **24 V DIO 직결이 가장 흔하고 단순하다**. 색 · 패턴을 많이 쓰면 IO-Link 지만 IO-Link 마스터가 따로 필요하고 Rust 스택이 미성숙하다. USB · Ethernet 은 주로 설비 · 관제 쪽 타워 램프다.
- 드라이버 공통 몫 = **의미 → 패턴 매핑**(주행 · 대기 · 경고 · 오류 · 충전 → 색 · 점멸 · 소리를 설정으로) · 우선순위 합성(오류가 주행 표시를 덮는다). 장치 쪽은 DIO 출력 몇 개면 된다.

**이 묶음의 기본 구성 권고**: 48 V LiFePO4 팩은 CANopen(CiA 418 계열)이나 DBC 가 문서화된 CAN 팩(기준점 = ROS 2 공식 드라이버까지 있는 Inventus PROTRXion). 충전은 접촉식(RoboPads · Conductix)이 기본, 무선이 필요하면 Wiferion etaLINK 3000. 주 회로는 Albright SW180 + 프리차지 + 보조 접점 피드백(DIO 만). 안전은 SICK Flexi Soft + Drive Monitor + SICK 스캐너로 고리를 하드웨어에 닫고, 로봇 SW 는 FX0-GMOD Modbus TCP 로 상태만 읽는다. E84 는 Hokuyo DMS(DIO 8 / 8) + E84 상태 기계. 표시등 · 블루 스팟 · 부저는 24 V DIO 직결. **장치를 고를 때 「프로토콜 문서를 받을 수 있는가」를 첫 판정 기준으로 둔다**(Wiferion · Delta · Orion · BMS DBC 는 대부분 요청해야 받는다).

## 4. 식별 · 위치 보정 · 이재 장치

### 4.1 바닥 2D 코드 · 위치 보정 센서

| 제조사 · 계열 | 통신 | 핵심 사양 | 드라이버 생태계 | AMR 에서의 위치 | 근거 |
|---|---|---|---|---|---|
| Pepperl+Fuchs PGV100(바닥 DataMatrix 태그 · 컬러 띠 · 코드 테이프 읽기 헤드) | 모델마다 하나: RS-485 · CANopen · PROFINET · EtherNet/IP | 정확도 ±0.2 mm(R4) · 시야 120 × 80 mm · 읽기 거리 100 mm · 통과 8 m/s · 사이클 10 ms | ROS 2 공식 없음(P+F 공식은 라이다용뿐) · 프로토콜은 매뉴얼에 공개 · Rust 없음 | 유럽 AGV · 셔틀의 그리드 내비게이션 · 정밀 정지에 흔함 | [제품군](https://pepperl-fuchs.com/usa/en/classid_9874.htm) · [PGV100-F200-R4](https://automatyka24.pl/file/116911,Optical-reading-head-PGV100-F200-R4-V19_karta_katalogowa.pdf) · [AGV 응용](https://pepperl-fuchs.com/korea/ko/47533.htm) |
| Pepperl+Fuchs PXV100(DataMatrix 코드 테이프 · 1 축 절대 위치) | RS-485 · SSI · IO-Link · PROFINET · EtherCAT | ±0.2 mm · 8 m/s · 테이프 최대 100 km | ROS 2 확인 못 함 · Rust 없음 | 리프트 높이 · 레일 위치용 직선 위치 센서 | [PXV100 데이터시트](https://manualmachine.com/pepperlfuchs/pxv100f200b17v1d/16847568-data-sheet) |
| SICK GLS611(Grid Localization) | 직렬(규격 확인 못 함) · CAN | 작업 거리 50 – 300 mm · X · Y · 각도 출력 · 멀티코드 라벨 | ROS 2 확인 못 함 · 설정 = SOPAS · Rust 없음 | P+F PGV 의 직접 경쟁 제품 | [GLS611 매뉴얼](https://cdn.sick.com/media/docs/5/55/855/operating_instructions_gls611_grid_localization_en_im0094855.pdf) |
| Hikrobot SC2000A 계열(AGV 위치용 코드 카메라) | 확인 못 함 | 확인 못 함 | 확인 못 함 | 짐 밑으로 들어가는(latent) 로봇은 대개 자사 하향 코드 카메라를 쓴다 | [재판매처](https://www.zhongpingtech.com/HIKVISION/4723.html) |
| Roboteq MGSW1600(자기 테이프 · MGS1600 후속) | RS-232 · USB · CAN · CANopen · 아날로그 · PWM | 감지 폭 160 mm · 높이 10 – 60 mm · 분기 명령 · 자이로 판 | ROS 2 커뮤니티(HarvestX/MGS1600GY-ROS2) · 프로토콜 공개 · Rust 없음 | 저가 자기 테이프 AGV 에 흔함 · SLAM AMR 에서는 줄어드는 추세 | [MGS1600 데이터시트](https://www.bipom.com/documents/roboteq/mgs1600_datasheet.pdf) · [MGSW1600](https://robotshop.com/products/roboteq-mgsw1600-all-metal-shock-resistant-160mm-wide-magnetic-track-sensor) |
| Balluff BIS M(바닥 RFID 태그 읽기 헤드) | IO-Link · PROFINET · EtherNet/IP | 헤드 사이 최소 간격 20 – 60 cm · 금속 프레임이면 거리 80 % | ROS 2 확인 못 함 · Rust = 일반 IO-Link crate(미성숙) | 정차 지점 · 속도 구역 표지 · 정밀도는 카메라 방식보다 낮음 | [AGV 응용](https://www.balluff.com/en-us/application-examples-and-solutions/control-driverless-transport-systems) · [BIS M 매뉴얼](https://assets.balluff.com/WebBinary1/MAN_BIS_M_4006_034_EN_J21_DOK_930505_01_000.pdf) |

- 사실상 표준은 「DataMatrix 바닥 태그 + 하향 카메라 헤드」(P+F PGV · SICK GLS)다. 둘 다 X · Y · 각도 · 태그 ID 를 한 프레임에 준다.
- 공식 ROS 2 드라이버가 없어 매뉴얼의 RS-485 · CANopen 프레임을 직접 구현한다.
- 드라이버 공통 몫: 태그 ID → 지도 좌표 표 · 센서 장착 오프셋 · 「태그 안 보임」 상태(알람 등급으로) · 측정 시각(단조 시계).

### 4.2 바코드 · QR 리더 (짐 · 랙 식별)

| 제조사 · 계열 | 통신 | 핵심 사양 | 드라이버 생태계 | AMR 에서의 위치 | 근거 |
|---|---|---|---|---|---|
| Cognex DataMan 370(고정형) | RS-232 · TCP/IP · PROFINET · EtherNet/IP · Modbus TCP | 1D · 2D · DPM | 공개 명령 프로토콜 DMCC(ASCII · TCP 23) · ROS 2 없음 · Rust 없음 | 산업 고정형 리더의 대표 · 랙 · 토트 식별 | [DM370](https://qualitrol.com/assets/Datasheet_DM370.pdf) · [DMCC](https://docs.cognex.com/dmst_625/web/EN/DMCC/Content/Topics/dmcc-main.html) |
| Keyence SR-X | TCP/IP · EtherNet/IP · PROFINET · OPC UA · RS-232C · PoE 판 | 읽기 거리 70 – 1000 mm · 자동 초점 · AI 디코딩 | ROS 2 없음 · Rust 없음 | 아시아 현장에서 흔함 · 거리가 들쭉날쭉한 짐에 강함 | [SR-X 사양](https://www.keyence.com/products/barcode/barcode-readers/sr-x/specs) |
| SICK Lector61x | TCP/IP · PROFINET · EtherNet/IP · RS-232 · CAN · CANopen | 이미지 기반 1D · 2D | ROS 2 없음 · Rust 없음 | CAN 하나로 묶는 차량에 맞음 | [개요](https://www.sick.com/media/productoverview/1/61/061/productoverview_Lector61x_g507061_en.pdf) · [매뉴얼](https://cdn.sick.com/media/docs/7/47/847/operating_instructions_lector_61x_image_based_code_reader_en_im0089847.pdf) |
| Datalogic Matrix 220 | Ethernet(PoE) · PROFINET · EtherNet/IP · RS-232 | 소형 고정형 | 확인 못 함 | 물류 컨베이어용 · AMR 탑재 사례 확인 못 함 | [Matrix 220](https://globos.de/en/produkt/datalogic-220-stationaerer-scanner) |
| Zebra FS40 | Ethernet · PoE · USB-C · RS-232 | 확인 못 함 | 확인 못 함 | 물류 고정형 | [FS40](https://www.zebra.com/us/en/products/spec-sheets/industrial-machine-vision-fixed-scanners/fixed-industrial-barcode-scanners/fs40.html) |
| (대안) 일반 카메라 + 소프트 디코딩 | USB · GigE | — | ROS 2 zbar_ros · Rust rxing 0.9.4(ZXing 이식) · rqrr · datamatrix | 카메라가 이미 있는 로봇에서 리더를 생략하는 길 | [zbar_ros](https://index.ros.org/p/zbar_ros/github-ros-drivers-zbar_ros) |

- 다섯 제조사 모두 「Ethernet TCP 위 ASCII 결과 문자열 + 트리거 명령」을 지원한다 → 드라이버 = TCP 줄 단위 읽기 + 트리거 + 읽기 실패(NoRead) 처리.
- PROFINET · EtherNet/IP 는 PLC 용이라 로봇 PC 드라이버에는 필요 없다. 공식 ROS 2 · Rust 드라이버는 없지만 프로토콜이 단순하다.

### 4.3 거리 센서 · 와이어 드로우 (리프트 높이 · 포크 위치)

| 제조사 · 계열 | 통신 | 핵심 사양 | 드라이버 생태계 | AMR 에서의 위치 | 근거 |
|---|---|---|---|---|---|
| SICK DT50-2 Pro | IO-Link · 아날로그 4 – 20 mA / 0 – 10 V · 스위칭 출력 | 최대 ~30 m · 정확도 ±7 mm · 반복 0.5 – 5 mm | ROS 2 없음 · Rust: 아날로그는 ADC · IO-Link crate 미성숙 | 포크 높이 · 짐 유무 · 선반 거리 | [Dx50-2](https://motionworld.com/assets/SICK-Dx50-2Series-Datasheet.pdf) |
| SICK DT35 · DT35-S(안전형) | 아날로그 · IO-Link | 반복 ≥ 0.5 mm · DT35-S 0.05 – 8.5 m | 위와 같음 | 짧은 거리 높이 | [Dx35](https://automation.yodify.com/Documentation/Document/pYlBn/familyOverview-Dx35-g261053-en-1.pdf) |
| SICK BCG · EcoLine · VarioLine(와이어 드로우) | CANopen · SAE J1939 | 측정 길이 · 분해능 확인 못 함 · 10 – 32 V | ROS 2 없음 · Rust canopen-rs(신생) · j1939 | 지게차형 마스트 높이에 흔함 · 반사 · 먼지 영향 없음 | [BCG13 CANopen](https://www.sick.com/media/pdf/2/02/402/dataSheet_BCG13-C1HM0521_1061034_en.pdf) |
| Pepperl+Fuchs VDM100(레이저 거리) | SSI/RS-422 · EtherNet/IP · RS-485 | 0.3 – 300 m · ±2.5 – 3.5 mm · 분해능 0.1 mm | ROS 2 없음 · Rust 없음 | 스태커 · 높은 마스트 · 소형 AMR 에는 과함 | [VDM100](https://files.pepperl-fuchs.com/webcat/navi/productInfo/pds/241265_eng.pdf) |
| Leuze ODS 9 · ODSL 9 · AMS 300i | IO-Link · EtherNet/IP · Modbus TCP · PROFINET · SSI | ODS 9 분해능 0.01 mm · 응답 8 ms | ROS 2 없음 · Modbus TCP 판은 tokio-modbus | 짧은 거리 정밀 측정 | [ODS 9](https://files.leuze.com.cn/Volumes/Volume0/opasdata/d100001/medias/docus/200/$v5/UM_ODS9_en_50138237.pdf) |

- 짧은 거리는 아날로그 · IO-Link 레이저(DT35 · DT50), 마스트 높이는 CANopen · J1939 와이어 드로우가 사실상 표준이다.
- 드라이버 공통 몫: 원시값 → mm 보정 · 범위 밖 · 신호 끊김 감지 · 측정 시각. IO-Link 는 마스터 장비가 따로 필요해서, 로봇 PC 에 직접 붙이기 쉬운 순서는 아날로그(ADC) > CANopen > IO-Link 다.

### 4.4 리프트 · 컨베이어 구동 (로봇 위 이재 장치)

| 제조사 · 계열 | 통신 | 핵심 사양 | 드라이버 생태계 | AMR 에서의 위치 | 근거 |
|---|---|---|---|---|---|
| Interroll RollerDrive EC5000 + MultiControl | EC5000 AI = 아날로그 속도 + 방향 · EC5000 BI = CANopen · MultiControl = EtherCAT · PROFINET · EtherNet/IP | 24 V / 48 V · 20 – 50 W · BI 는 위치 결정 | CANopen 설정 문서 공개 · ROS 2 없음 · Rust = 범용 CANopen | 롤러 탑 AMR 에 흔함 | [MultiControl BI](https://www.interroll.com/fileadmin/products/product_data/MultiControl-BI/MultiControl_BI_DE.pdf) · [EC5000](https://interroll.com/rollerdrive-ec5000) |
| Itoh Denki Power Moller 24 + 드라이버 카드 | HB-510 = 디지털 I/O · IB-E04F = EtherNet/IP | 24 V · 4 – 5 A | ROS 2 없음 · Rust 없음 | Interroll 의 대안 · 디지털 I/O 로 직접 구동 | [HB-510](https://www.ultimationinc.com/replacement-parts/24v-mdr/buy-itoh-denki/itoh-denki-hb-510-driver-card/) |
| LINAK LA36 IC(제어기 내장 리니어 액추에이터) | CANopen · SAE J1939 · Modbus RTU · Modbus TCP | 최대 6,800 N · 행정 100 – 1200 mm · 12 – 48 V · 위치 피드백 · 가상 리밋 · 전류 제한 | 프로토콜 매뉴얼 공개 · ROS 2 없음 · Rust tokio-modbus · canopen-rs · j1939 | 잭 리프트 · 상판 승강 | [LA36](https://linak.com/products/linear-actuators/la36) · [CANopen 판](https://www.linak.com/segments/techline/ic-integrated-controller/actuators-with-canopen/) |
| Thomson Electrak HD | CANopen 또는 SAE J1939 | 최대 10 kN · 행정 최대 1000 mm · 12 – 48 V | ROS 2 없음 · Rust = 범용 CAN | 무거운 짐의 리프트 · 틸트 | [카탈로그](https://micromech.co.uk/wp-content/uploads/2024/04/bren_0020_14_electrak_hd_catalogue.pdf) |
| (일반형) CiA 402 서보 + 잭 · 턴테이블 | CANopen CiA 402 · EtherCAT(CoE) | — | Rust ethercrab 0.7.1 · socketcan | latent 리프트 로봇은 주행과 같은 버스의 서보로 잭 · 회전을 구성한다고 판단(제품 근거 확인 못 함) | [ethercrab](https://crates.io/crates/ethercrab) |

- 로봇 위 이재 장치의 공통 버스는 CANopen(다음이 J1939 · Modbus)이다.
- 드라이버 공통 몫: CANopen 마스터(NMT · SDO · PDO · heartbeat · EDS) · 끝 리밋 · 존 센서 · 「통신 끊김 → 그 장치 정지 + 알람」.
- Rust CANopen 스택은 미성숙하다(canopen-rs 0.6.1 · 2026-07 공개). 이 스택 위에 얹을지 직접 만들지는 결정 항목이다.

### 4.5 유압 밸브 컨트롤러 (지게차형 AMR · 포크)

| 제조사 · 계열 | 통신 | 핵심 사양 | 드라이버 생태계 | AMR 에서의 위치 | 근거 |
|---|---|---|---|---|---|
| Danfoss PVG 32 + PVED-CC | CANopen(CiA 301 · CiA 408) · J1939/ISOBUS | 스풀 위치 폐루프 · 11 – 32 V · 램프 · 스케일 설정 | CiA 408 공개 프로파일 · ROS 2 없음 · Rust canopen-rs · j1939 | 모바일 유압의 사실상 표준 밸브 | [PVED-CC](https://www.danfoss.com/en/products/dps/valves-and-actuators/actuators/pve-electrohydraulic-actuators/pved-electrohydraulic-actuators/) |
| HAWE PSL-CAN · CAN-IO 14 · ESX | CAN · ESX 는 RS232 · CAN · Ethernet | ESX = 비례 증폭기 내장 PLC · PL d · SIL 2 | 프로토콜 공개 여부 확인 못 함 · ROS 2 없음 | 유럽 소 · 중형 모바일 유압 | [ESX](https://hawe.com/products/product-finder/electronics/mobile+controller/esx+-+mobile+controller) · [PSL-CAN](https://www.hawe.com/fi-fi/aiheista/psl-can-bus-on-board-directional-valve/) |
| Bosch Rexroth BODAS RC + 비례 밸브 | CAN · J1939 · CANopen · XCP | 범용 모바일 ECU · IEC 61131-3 | ECU 가 내는 CAN 메시지를 따름 · ROS 2 없음 | 큰 기계용 · AMR 에는 과함 | [Design World](https://www.designworldonline.com/electronic-controllers-fit-duty-mobile-hydraulic-applications/) |
| Curtis 1352 / 1353(CANopen 유압 I/O 확장) | CANopen | 비례 · 온오프 밸브 6 / 9 개 · 3 A PWM · 램프 | 매뉴얼에 전동 지게차 결선 예 · ROS 2 없음 · Rust canopen-rs | 전동 지게차를 개조한 AMR 에 가장 현실적이라고 판단 | [1353 매뉴얼](https://www.manualslib.com/manual/1489389/Curtis-1353.html) |

- 버스는 CAN 으로 수렴하고, 프로토콜은 CANopen(CiA 408 = 유압 프로파일)과 J1939 두 갈래다.
- 드라이버 공통 몫: heartbeat 감시 · 끊기면 중립(스풀 0) · 파라미터는 SDO 로 쓰고 기록 · 마스트 높이(4.3)와 묶은 폐루프.
- 밸브 자체의 통신 타임아웃 중립 복귀가 최종 방어선이어야 한다 → 장치 요구사항 문서에 넣을 항목이다.

### 4.6 그리퍼 · 매니퓰레이터 (모바일 매니퓰레이터)

| 제조사 · 계열 | 로봇 PC 와 대화하는 수단 | 드라이버 생태계 | AMR 에서의 위치 | 근거 |
|---|---|---|---|---|
| Universal Robots e-Series | RTDE(TCP 30004 · 최대 500 Hz) · Primary/Secondary · Dashboard · Modbus TCP | 공식 ROS 2(ur_robot_driver) · Rust ur-driver 0.1.0 · ur-script(초기판) | 모바일 매니퓰레이터에 가장 흔한 팔로 판단(점유율 확인 못 함) | [RTDE 가이드](https://universal-robots.com/articles/ur/real-time-data-exchange-rtde-guide) · [ur_robot_driver](https://index.ros.org/p/ur_robot_driver) |
| Doosan Robotics(M · H · A · E) | DRFL(C++ API · 독자 TCP) | 공식 ROS 2(doosan-robot2) · Rust 없음 | 한국 공급이 쉬움 | [ROS 2 매뉴얼](https://doosanrobotics.github.io/doosan-robotics-ros-manual/jazzy/overview/architecture.html) |
| Kinova Gen3 | Kortex API(Protobuf · UDP · TCP) | 공식 ROS 2(ros2_kortex) · Rust 없음 | 연구 · 경량 | [ros2_kortex](https://index.ros.org/r/ros2_kortex) |
| Robotiq 2F-85 / 2F-140(그리퍼) | Modbus RTU over RS-485 | ROS 2 ros2_robotiq_gripper · 레지스터 맵 공개 · Rust robotiq-rs 0.1.1 | UR 과 짝으로 가장 흔함 | [robotiq_driver](https://index.ros.org/p/robotiq_driver/) |
| SCHUNK EGU / EGK(전동 그리퍼) | PROFINET · EtherNet/IP · EtherCAT · Modbus RTU | 공식 ROS 2 · Rust 없음 | 산업 정밀 그리퍼 | [SCHUNK GitHub](https://github.com/SCHUNK-SE-Co-KG) |
| OnRobot(RG2 · RG6 · VG) + Compute Box | Modbus TCP · EtherNet/IP | ROS 2 확인 못 함 · Rust tokio-modbus 로 직접 | 여러 팔 제조사를 지원 | [Compute Box 인터페이스](https://onrobot.com/sites/default/files/documents/robot-compute-box-robot-controller-interface-description_-1.pdf) |

- 팔은 제조사 독자 TCP 프로토콜이고 공식 ROS 2 드라이버가 셋 다 있다. Rust 는 커뮤니티 초기판뿐이다.
- 그리퍼는 Modbus(RTU · TCP)가 공통이고 tokio-modbus 가 성숙해 있다.
- 드라이버 공통 몫: 팔은 「작업 단위 명령 + 상태 · 보호 정지 구독」(실시간 관절 제어가 아님) · 그리퍼는 「열기 · 닫기 · 파지 감지 · 통신 끊김」 네 상태.

**이 묶음의 기본 구성 권고**: 이재 장치와 높이 센서는 CANopen 하나로 묶는다(컨베이어 탑 = Interroll EC5000 BI · 리프트 탑 = LINAK LA36 CANopen 또는 CiA 402 서보 잭 · 높이 = SICK BCG 와이어 드로우 또는 DT35 아날로그). 식별은 Ethernet TCP 고정형 리더 하나(Cognex DataMan 또는 Keyence SR-X). 바닥 코드 헤드는 그리드 내비게이션이나 ±1 mm 급 정밀 도킹이 요구될 때만 P+F PGV100 을 넣는다.

## 5. 나머지 장치

### 5.1 모터 본체 (주행 · 조향 · 감속기 일체형)

| 제조사 · 계열 | 통신 | 핵심 사양 | 드라이버 생태계 | 시장 위치 | 근거 |
|---|---|---|---|---|---|
| Dunkermotoren BG 66 / 75 dMove · BG 95 dPro(구동기 내장 BLDC + 유성 감속기) | CANopen CiA 301/402 · BG 75 dMove 는 CANopen 이 끊길 때의 디지털 I/O 예비 경로 | 24 – 60 V · BG 95 dPro 연속 약 1,100 W | 전용 ROS 2 없음 · CiA 402 라 범용 `ros2_canopen` 으로 붙음 · Rust 전용 없음 | 유럽 물류 AMR 에 흔함 | [Control.com](https://control.com/news/dunkermotoren-expands-motor-control-platform-with-compact-solutions/) · [CiA 기고](https://old.can-cia.org/fileadmin/resources/documents/publications/cnlm_issues/march_2024/cnlm_24-1_p13_autonomous_mobile_robots_in_warehouses_stefanie_troendle_dunkermotoren.pdf) |
| maxon IDX · wheel drive MW250 / MW500(모터 + 감속기 + 브레이크 + 엔코더 + 바퀴) | CANopen · EtherCAT(EPOS4 또는 내장) | IP65 · 바퀴당 적재 ≤ 250 / ≤ 500 kg | 전용 ROS 2 없음 · EPOS 명령 라이브러리(Linux) | 고급 · 소형 AMR | [maxon 물류](https://www.maxongroup.com/en/market-solutions/mobility-solutions/logistics-automation) |
| ebm-papst ArgoDrive(주행 · 조향 일체형 · 전방향) | 외부 구동기: CANopen(STO) · EtherCAT · PROFINET/PROFIsafe(STO · SLS · SDI) | 적재 100 · 300 · 500 kg · 브레이크 24 V | ROS 2 확인 못 함 | 조향 바퀴형 AGV · AMR 의 대표 | [데이터시트](https://www.ebmpapst.com/content/dam/ebm-papst/products/driving-steering-system/ebm-papst_product-data-sheet_ArgoDrive_EN.pdf) |
| Nidec AGV 키트 · Nidec-Shimpo 휠 드라이브 | 구동기 통신 확인 못 함 | 키트 적재 500 – 2,000 kg · 최대 2.8 m/s · 48 V 518 W | ROS 2 확인 못 함 | 북미 AGV 키트 | [AGV Kits](https://moen.nidec.com/automation/Products/AGV-Solutions/AGV-Kits) |
| Oriental Motor BLV R type | Modbus RTU(RS-485) · CANopen | 60 – 400 W · 브레이크 판 · STO | 제조사 ROS 1 패키지만 · Modbus 문서 공개 · Rust tokio-modbus | 아시아 소 · 중형 AMR 에 흔함 | [BLV R](https://www.orientalmotor.com/brushless-dc-motors-gear-motors/brushless-dc-motors-gear-motors-blv-r-type.html) |
| Leadshine ELD2-CAN + ELVM · iSV2-CAN 일체형 | CANopen DS301/DSP402 · iSV2 는 Modbus RTU 도 | 24 – 70 V · 200 – 750 W · 2 축 구동기 | ROS 2 확인 못 함 · CiA 402 라 `ros2_canopen` | 중국산 저가 AMR · 셔틀 | [Leadshine AGV](https://www.leadshine.com/solution/details/application-of-leadshine-dc-servo-drive-in-avg&amr.html) |

- 사실상 표준은 CANopen CiA 402 이고, 다음이 EtherCAT CiA 402, 저가 · 일본계는 Modbus RTU 다. 모터는 서보 드라이브 포트 뒤에 있으므로 드라이버는 「CiA 402 범용 + 제조사별 EDS · 원점 복귀 · 브레이크 매개변수」로 만든다(2 장).

### 5.2 통신 게이트웨이 (이더넷 ↔ CANopen · Modbus · PROFINET)

| 제조사 · 계열 | 통신 | 드라이버 생태계 | 시장 위치 | 근거 |
|---|---|---|---|---|
| Hilscher netTAP NT 100(이더넷 ↔ CANopen) · NT 151(이더넷 ↔ 이더넷) | PROFINET · EtherCAT · EtherNet/IP · Modbus TCP 등(CANopen 은 NT 100 만) | 설정 = SYCON.net · 로봇 쪽은 바깥 프로토콜로만 말함 | 공장 PLC 연동 · AMR 차체 안에서는 드묾 | [NT 151](https://www.hilscher.com/products/gateways/real-time-ethernet-gateways/nt-151-re-re) |
| HMS Anybus X-gateway(CANopen 마스터 ↔ Modbus TCP · PROFINET) | 위와 같음 | 로봇 쪽 = Modbus TCP 클라이언트(tokio-modbus) | 산업 게이트웨이 상위 | [AB7307-B](https://hms-networks.com/p/ab7307-b-anybus-x-gateway-canopen-master-profinet-io-device) |
| HMS Ixxat CAN@net NT · USB-to-CAN V2 | 이더넷 TCP(VCI · ASCII · 브리지) · USB 판은 SocketCAN | Rust: USB 판 = `socketcan` · 네트워크 판 crate 없음 | CAN 분석 · 원격 접근 · 차체 안은 USB/PCIe-CAN 이 흔함 | [ECI vs SocketCAN](https://www.hms-networks.com/support/tech-support/kb-articles/8280046496530-What-is-the-difference-between-the-Ixxat-ECI-and-the-SocketCAN-driver-) |
| ADFweb HD67504 / 67505(CANopen ↔ Modbus TCP) | CANopen ↔ Modbus TCP | 전용 없음 | 저가 변환기 · 개조용 | [HD67505](https://www.wachendorff-prozesstechnik.de/en/product-groups/gateways-and-protocol-converters-repeaters-scanners-analyzers/products/canopen/according-to-modbus-tcp/Protocol-converter-gateway-CANopen-to-Modbus-HD67505/) |

- 게이트웨이는 로봇 SW 에서 보이지 않는 장치다. 포트를 따로 두기보다 Modbus TCP 클라이언트 · SocketCAN 같은 **전송 어댑터**로 본다. 공통 몫 = 매핑 표 · 게이트웨이 생존 감시. CiA 309-3 은 CANopen 을 ASCII over TCP 로 접근하는 표준이다.

### 5.3 산업용 무선 클라이언트 · AP (+ 5G · 사설 LTE)

| 제조사 · 계열 | 통신 | 로밍 | 관리 생태계 | 시장 위치 | 근거 |
|---|---|---|---|---|---|
| MOXA AWK-1161C(Wi-Fi 6 클라이언트) · AWK-1137C | 이더넷 1 포트 | Turbo Roaming(클라이언트 주도 · AP 제조사 무관) < 150 ms · 802.11r | SNMP v1/v2c/v3 + MIB · Rust `snmp2` | AGV · AMR 무선 클라이언트에서 가장 흔함 | [AWK-1161C](https://www.moxa.com/Products/INDUSTRIAL-NETWORK-INFRASTRUCTURE/Wireless-AP-Bridge-Client/WLAN-AP-Bridge-Client/AWK-1161C-Series) |
| Siemens SCALANCE WUM763-1 + WAM766 / 763 AP | 이더넷 4 포트 | iPCF / iPCF-2(라이선스) 핸드오버 ≤ 50 ms · 서로 호환 안 됨 | TIA Portal · 웹 · SNMP | Siemens · PROFINET 공장의 AGV 표준 | [IWLAN Wi-Fi 6](https://support.industry.siemens.com/dl/files/201/109825201/att_1286130/v1/IWLAN_Promotional_Package_WiFi6.pdf) |
| Cisco Catalyst IW9165E + IW9167E | WGB · URWB(Fluidity) · Wi-Fi 6E | URWB 핸드오프 최저 약 1 ms(제조사 주장 · 별도 라이선스) | SNMP 확인 못 함 | 대형 공장 · 항만 · 비쌈 | [IW9165](https://www.cisco.com/content/en/us/products/collateral/networking/industrial-wireless/catalyst-iw9165-series-ds.html) |
| Phoenix Contact FL WLAN 1100 / 1120 | 이더넷 · IP54 | 셀 전환 < 100 ms(일반 주장) | 웹 · SNMP | 독일 공장 AGV | [Industrial WLAN](https://www.phoenixcontact.com/en-ch/industrial-wlan) |
| Advantech EKI-6333AC · EKI-1361 | 이더넷 · EKI-1361 은 시리얼도 | 802.11r · 100 ms 빠른 로밍(사례 주장) | — | 아시아 AGV | [사례](https://www.advantech.com/en/resources/case-study/agv-fast-roaming-automobile) |
| 5G · 사설 LTE: Siemens SCALANCE MUM856-1 · Quectel RM520N-GL | 라우터 = 이더넷 · 모듈 = M.2(ModemManager · QMI/MBIM) | — | OS 망 인터페이스로 보임 | 시범 · 대형 공장 · Wi-Fi 와 병행 | [Siemens 사례](https://references.siemens.com/en/reference?id=35686) |

- 무선 클라이언트는 로봇 SW 에 투명한 L2 브리지다. 드라이버 몫은 **상태 감시**(RSSI · 연결 AP · 로밍 횟수 · 끊김)이고 공통 수단은 SNMP 다. 802.11r 은 타사 AP 와도 통하는 공통 바탕이고, 제조사 고유 로밍은 AP 를 같은 제조사로 맞출 때만 성립한다. 로봇 PC 내장 Wi-Fi 는 nl80211(Rust `netlink_wi` · `wpactrl`).

### 5.4 냉각 팬

| 제조사 · 계열 | 인터페이스 | 회전 감시 | 근거 |
|---|---|---|---|
| ebm-papst 콤팩트 축류(24 V) | 3 · 4 선: 전원 + 타코 또는 알람 + PWM / 0 – 10 V | 오픈 컬렉터 · 회전당 2 · 3 · 6 펄스 · **알람 극성이 모델마다 반대** | [8314/19H](https://mm.digikey.com/Volume0/opasdata/d220001/medias/docus/44/8314_19H.pdf) |
| Delta(AFB · FFB · PFB) | 3 선 FG 또는 RD · 4 선 PWM | 오픈 컬렉터(풀업 필요) · **선 색이 모델마다 다름** | [PFB0412EN](https://www.mouser.com/datasheet/2/632/PFB0412EN_E-2010181.pdf) |
| Sunon MagLev | 3 · 4 선(F = FG · R = RD · PWM 25 kHz) | 회전당 2 – 4 펄스 | [Sunon](https://www.farnell.com/datasheets/35120.pdf) |
| NMB(MinebeaMitsumi) | S = 잠김 감지 · P = 펄스 출력 | 계열 · 모델별 선택 | [NMB](https://product.minebeamitsumi.com/en/technology/fanmotor/dc_cat_001-03.html) |

- 표준은 오픈 컬렉터 타코(FG) 또는 잠김 알람(RD) 한 가닥 + 25 kHz PWM 이다. **회전당 펄스 수 · 출력 극성 · 풀업 · 멈춤 판정 시간**을 장치 매개변수로 빼야 한다(같은 제조사 안에서도 극성 · 선 색이 갈린다). 측정은 RTOS · MCU 의 타이머 캡처이고 전용 프로토콜 · crate 는 없다.

### 5.5 CCTV · PTZ 카메라

| 제조사 · 계열 | 통신 | 드라이버 생태계 | 시장 위치 | 근거 |
|---|---|---|---|---|
| Axis(F 계열 차량 탑재 · M · P · Q PTZ) | PoE · RTSP · HTTP API VAPIX · ONVIF | **공식 ROS 2 `axis_camera`**(PTZ 포함) · Rust `retina`(RTSP · 활발) · `oxvif`(ONVIF) | 로봇 탑재 IP 카메라 중 ROS 지원이 가장 좋음 | [onboard](https://whitepapers.axis.com/onboard-cameras) · [axis_camera](https://index.ros.org/r/axis_camera) |
| Hanwha Vision(Wisenet X · P · Q) | PoE · RTSP · SUNAPI · ONVIF S · G · T · M | ROS 2 없음 · 범용 ONVIF · RTSP | 감시 시장 상위 · AMR 사례 확인 못 함 | [Hanwha](https://hanwhavisionamerica.com/product/pno-a9311r/) |
| Bosch(AUTODOME IP 4000i / 5000i) | PoE · RTSP · RCP+ · ONVIF S · G(T) | ROS 2 없음 | 감시 시장 · AMR 사례 확인 못 함 | [데이터시트](https://cdn.commerce.boschsecurity.com/public/documents/AUTODOME_IP_4000i_Data_sheet_enUS_77707451915.pdf) |

- 표준은 RTSP(영상) + ONVIF Profile S(제어 · PTZ) / T(H.265)다. 드라이버는 「ONVIF 범용 + RTSP 수신」으로 시작하고 제조사 API 는 선택 확장으로 둔다.

### 5.6 원격 조종기 · 조이스틱 (정비용 수동 운전)

| 제조사 · 계열 | 수신기 출력 | 안전 등급 · 정지 | 드라이버 생태계 | 시장 위치 | 근거 |
|---|---|---|---|---|---|
| 표준 게임패드(Xbox · DualSense) | USB · Bluetooth HID | **안전 등급 없음** · 끊김 시 동작은 SW 가 정함 | ROS 2 `joy` + `teleop_twist_joy` · Rust **`gilrs`(Probe 가 쓰는 것)** | 개발 · 시연 · 연구 | [joy](https://index.ros.org/p/joy) |
| HBC-radiomatic(technos · spectrum) | CANopen · CANopen Safety · I/O | E-STOP PL d Cat. 3 | CANopen EDS | 크레인 · 이동 유압 1 위권 | [HBC](https://www.hbc-radiomatic.com/en/news/details/canopen-safety-safe-bus-communication-and-easy-integration-of-additional-safety-functions.html) |
| Autec(AIR · Dynamic · LK NEO) | CANopen · PROFINET · RS-485 · 릴레이 | 정지 PL e Cat. 4 / SIL 3 · **CANopen 수신기 MVRCAN 은 PL d 까지**(유통사 기준) | — | 산업 무선 리모컨 상위 | [Elma](https://www.elmatechnology.com/en/autec-radio-remote-controls/crs) |
| Scanreco(G5-CAN · G6) | CANopen · CANopen Safety · G5-CAN 은 정지를 별도 배선 | G6 정지 SIL 3 / PL e | — | 이동 유압 | [CiA](https://can-cia.org/s/0NHUi) |
| Hetronic(ERGO · NOVA) | CANopen(Safety) · J1939 · PROFINET · EtherCAT · Modbus | PL 확인 못 함 | — | 이동 장비 | [DirectIndustry](https://www.directindustry.com/prod/hetronic-inc/product-188359-2773918.html) |
| IKUSI(Danfoss 판매 · TM70 + R70) | CANopen 슬레이브 · J1939 · RS-232 | 정지 PL d Cat. 3(업계 목록 기준) | — | 크레인 · 이동 장비 | [Danfoss TM70](https://www.danfoss.com/en/products/dps/electronic-controls/human-machine-interfaces-hmi/plus1-remote-controls/transmitters/tm70-handheld-transmitters/) |
| 유선 조작반(3 단 enabling): Omron HD 펜던트 · Kollmorgen MCD8 HS · IDEC HE1G / HE1B | 안전 접점 이중 채널 → 안전 회로 · 조작 = I/O · CAN | Omron HD enabling PL d Cat. 3 · 3 단 규격 IEC 60947-5-8 | I/O 로 읽음 | 산업용 AMR 의 수동 모드 표준 | [IDEC 가이드](https://www.idec.com/en-us/solutions/safety/guide/safety05) · [MCD8 HS](https://www.kollmorgen.com/en-us/products/autonomous-mobile-solutions/mcd8-mcd8hs) |

- 산업용 무선 리모컨은 **CANopen(Safety) 수신기 + 하드와이어 정지 출력**이 표준이다. 같은 제조사도 CANopen 수신기 쪽 등급이 더 낮을 수 있다.
- 정지는 SW 드라이버가 아니라 안전 회로(STO · 안전 PLC)로 가는 하드와이어가 맡는다(최종 방어선 = 로봇). 게임패드는 안전 등급이 없으므로 개발 · 시뮬레이션 입력으로만 본다. 드라이버 공통 몫 = 송신기 생존 · 끊김 감시 · 데드맨 상태 · 축 정규화.
- Autec · Hetronic · IKUSI 의 등급 수치는 유통사 · 업계 목록 값이라 채택 전에 제조사 인증서로 확인한다.

### 5.7 시뮬레이터

| 이름 | 로봇 SW 와 붙는 방식 | 특징 | Rust | 근거 |
|---|---|---|---|---|
| Gazebo(Harmonic) | `ros_gz_bridge` · 자체 gz-transport(ZeroMQ + protobuf) | Nav2 검증의 기본 · Apache 2.0 | `gz-transport` · `gz-msgs` · `gz` = ROS 없이 직접 붙을 수 있음 | [Gazebo](https://webiano.digital/knowledge-base/robotics/simulation/gazebo/) |
| NVIDIA Isaac Sim | `isaacsim.ros2.bridge` | 사실적 렌더링 · 합성 데이터 · RTX GPU 필수 | ROS 2 경유(`r2r` · `rclrs`) | [Nav2 튜토리얼](https://docs.isaacsim.omniverse.nvidia.com/latest/ros2_tutorials/robot_control/tutorial_ros2_navigation.html) |
| Webots | `webots_ros2` | 설치 · 학습이 쉬움 · 생태계는 작음 | `webots`(정체) | [webots_ros2](https://index.ros.org/p/webots_ros2/) |

- Probe 는 자체 시뮬레이션(가상 장치 · 주행 시뮬레이션 서버)을 갖고 있다. 외부 시뮬레이터가 필요해지면(센서 시뮬레이션 = MS-013) ROS 없이 `gz-transport` 로 Gazebo 와 직접 말하는 길이 의존성을 가장 적게 만든다. 공통 몫 = 시뮬레이션 시계와 단조 시계의 구분 · 센서 · 구동기 토픽 매핑.

**이 묶음의 기본 구성 권고**: 주행 모터는 CANopen CiA 402 구동기 내장(또는 외장) BLDC + 감속기(Dunkermotoren BG dMove · 조향형이면 ebm-papst ArgoDrive). 무선은 MOXA AWK-1161C 급 Wi-Fi 6 클라이언트(802.11r + 클라이언트 주도 로밍) 1 대 + SNMP 감시. 정비용 수동 운전은 3 단 enabling 유선 조작반(PL d Cat. 3 이상)이 기본이고, 무선이 필요하면 CANopen 수신기 + 하드와이어 정지를 갖춘 산업용 리모컨. 팬은 FG 출력 · 4 선 PWM 을 RTOS 타이머 캡처로. 게이트웨이는 기본 구성에 넣지 않는다.

## 6. Rust 공통 기반 (crates.io · 2026-11-16)

| 용도 | crate | 판 · 누적 내려받기 | 판단 |
|---|---|---|---|
| CAN(SocketCAN) | `socketcan` | 4.0.0 · 약 1,058 만 | 성숙 · Linux 전용 |
| DBC 파싱 | `can-dbc` | 10.0 · 약 550 만 | 성숙 |
| CANopen | `canopen-rs` · `canopen-host` | 0.6.1 · 765 | 신생(2026-08) · CiA 301 SDO · PDO · NMT · EDS |
| J1939 | `j1939` | 0.3.0 · 약 3.2 만 | 소규모 |
| EtherCAT 마스터 | `ethercrab` | 0.7.1 · 약 9.7 만 | 순수 Rust · CiA 402 상위 API 없음 · 서보 예제 비활성 |
| CiA 402 · ESI | `taktora-cia402` · `taktora-ethercat-esi` | 0.1.5 · 0.5.3 · 수백 | 신생 |
| Modbus TCP / RTU | `tokio-modbus` | 0.17.0 · 약 204 만 | 성숙 |
| 직렬 | `serialport` · `tokio-serial` | 4.10 · 5.5 | 성숙 |
| IO-Link | `industrial-protocols-iolink` | 2.0.0 · 76 | 미성숙 |
| EtherNet/IP · PROFINET | `ethernetip-connections` · `pnio` | 0.1 | 신생 |
| CIP Safety | `ethernetip-safety` | 0.1.1 · 40 | 미성숙(안전 경로는 하드웨어로) |
| RTSP · ONVIF | `retina` · `oxvif` | 0.4.22 · 0.17.0 | 활발 |
| SNMP | `snmp2` | 0.5.3 · 약 145 만 | 성숙 |
| 게임패드 | `gilrs` | 0.11.2 · 약 1,020 만 | 성숙 · **Probe 의 `probe-device-gamepad` 가 씀** |
| 장치 전용 | `livox2` · `rplidar_drv_rs` · `realsense-rust` · `xsens-mti` · `bmi088` · `robotiq-rs` · `ur-driver` · `rust-patlite-beacon` · `dalybms` | 0.x 다수 | 커뮤니티 · 채택 전 코드 검토 |

## 7. AMR 1 대 기본 구성 (묶음별 권고를 모은 것)

조사에서 나온 「한 대를 지금 꾸민다면」의 기준 구성이다. 채택 결정이 아니라 S1 이후 요구사항 문서의 기준점이다.

| 자리 | 기준 장치 | 로봇 SW 가 붙는 길 | 근거 |
|---|---|---|---|
| 안전 스캐너 | SICK nanoScan3 Pro 또는 microScan3 Pro × 2(대각 모서리 · 360°) | 두 대를 안전 PLC 가 묶어 로봇에는 보호 정지 장치 하나로 보인다 · 필드 세트 = 안전 PLC 경유 · 활성 세트를 되읽어 대조 · 측정 = 스캐너마다 Ethernet UDP(주행 · 위치 추정 겸용) | 1.1 · [요구사항](safety_scanner_requirements.md) |
| 안전 PLC | SICK Flexi Soft + Drive Monitor(SLS · SS1) | FX0-GMOD Modbus TCP 로 상태만 읽고 리셋 · 필드 세트 요청만 | 3.4 |
| 주행 구동 | EtherCAT CiA 402 48 V 드라이브(Synapticon Circulo · 벤치 = Beckhoff ELM72xx) + 휠 모듈 내장 브레이크(SBC) · 보급형 두 번째 프로필 = ZLAC8015D(CANopen CiA 402) | `ethercrab` + Probe 의 CiA 402 상태기계 · STO / SBC 는 하드와이어 | 2.1 · 2.2 · 2.4 |
| IMU | Xsens MTi-630(또는 MTi-3) | 시리얼 Xbus(`xsens-mti` 참고) · 타임스탬프 보정 | 2.6 |
| 뎁스 카메라 | Orbbec Gemini 335L(g) 또는 RealSense D455 / D555 | 제조사 SDK FFI 를 별도 프로세스로 · 정지를 줄이는 겹 | 1.3 |
| 배터리 · BMS | 48 V LiFePO4 · CANopen(CiA 418) 또는 DBC 문서가 있는 CAN 팩(기준점 Inventus PROTRXion) | SocketCAN + 매핑 데이터 주입 | 3.1 · [bms_requirements.md](bms_requirements.md) |
| 주 회로 | Albright SW180 + 프리차지 + 보조 접점 | DIO 출력 · 입력 | 3.3 |
| 충전 | 접촉식(RoboPads · Conductix) · 무선이면 Wiferion etaLINK 3000 | 접촉식 = DIO · 무선 = CAN | 3.2 |
| 설비 연동 | Hokuyo DMS(E84 · DIO 8 / 8) | `PioPort` DIO + 규약 실행기(ADR-085) | 3.5 |
| 표시 | 24 V 타워 램프 · 부저 · 블루 스팟 | DIO + 의미 → 패턴 표 | 3.6 |
| 이재 장치 | 컨베이어 탑 = Interroll EC5000 BI · 리프트 탑 = LINAK LA36 CANopen 또는 CiA 402 서보 잭 · 높이 = SICK BCG(CANopen) 또는 DT35(아날로그) | CANopen 하나로 묶음 | 4.3 · 4.4 |
| 짐 식별 | Cognex DataMan 또는 Keyence SR-X(필요할 때) | Ethernet TCP ASCII | 4.2 |
| 무선 | MOXA AWK-1161C 급 Wi-Fi 6 클라이언트(802.11r · 클라이언트 주도 로밍) | SNMP 상태 감시만 | 5.3 |
| 수동 운전 | 3 단 enabling 유선 조작반(PL d Cat. 3 이상) · 무선이면 CANopen 수신기 + 하드와이어 정지 · 게임패드는 개발 · 시뮬레이션 전용 | I/O · CAN · 정지는 안전 회로 | 5.6 |

바닥 코드 헤드(P+F PGV100)는 그리드 내비게이션이나 ±1 mm 급 정밀 도킹이 요구될 때만, 3D 라이다(Livox MID-360)는 3D 위치 추정이나 넓은 실외가 필요할 때만, 유압 밸브(Curtis 135x · Danfoss PVED-CC)는 지게차형일 때만 더한다.

## 8. 확인 못 한 것

추측하지 않고 비운 칸이다. 해당 장치를 고를 때 제조사 자료로 채운다.

- **감지**: Keyence SZ-V 의 SIL 값 · nanoScan3 의 PROFIsafe / FSoE 변형 · Hokuyo UAM 측정 데이터 프로토콜 · Pilz PSENscan 의 PL 값 · RoboSense E1R 의 SDK 지원 · ifm 의 ROS 2 저장소 이름 · SICK Visionary 의 ROS 드라이버.
- **구동**: ethercrab 으로 48 V 저전압 드라이브를 돌린 공개 사례(찾은 것은 비활성 예제뿐) · Elmo · Ingenia · Panasonic A6V 의 사이클 타임 하한 · Ingenia Safe 판 STO 인증 범위 · Roboteq 의 STO · EDS · Curtis · ZAPI 의 DS402 지원 · ArgoDrive 데이터시트(링크 404) · Blickle · Schabmüller 자료 · Yaskawa Σ-7 · LS Electric 의 48 V DC EtherCAT 형번.
- **전원 · 안전 제어**: 대부분의 CAN 프로토콜 세부(CAN ID · 비트레이트 · 객체 사전 = 요청 문서) · SEMI E84 원문(유료 · 신호 이름 · 시간 초과는 일반 지식) · Flexi Compact 의 FSoE · Hetronic 수신기 PL 등급.
- **식별 · 부착물**: SICK GLS611 직렬 규격 · Hikrobot 바닥 코드 카메라 · Balluff BIS M 읽기 거리 · SICK BCG 측정 길이 · Zebra FS40 산업 프로토콜 · HAWE 의 CANopen · J1939 · ZAPI 밸브 드라이버 · OnRobot ROS 2 · Kinova 1 kHz 서보.
- **공통**: 모든 계열의 시장 점유율 수치.

