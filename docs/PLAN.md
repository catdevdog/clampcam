# Clampcam(가칭) 기획서

- 버전: 0.6, 2026-12-27
- 변경: v1.0은 Android만 지원. iPhone은 v1.1 이후로 이동
- 상태: M1 유선 전송과 Windows 11 가상 카메라, M2 Wi-Fi 연결, M3 PC 앱과 원격 조작, 연결 진단, USB 테더링 구현. 유선은 실제 폰 한 대와 Zoom에서 동작 확인. Wi-Fi 연결과 0.3.0은 실제 폰 한 대에서 동작 확인. 검증이 필요한 항목은 8장에 모음
- 표기: `[n]`은 12장 출처. **목표**로 적은 수치는 실측값이 아님

## 1. 결론

- 제품: Android 폰을 PC 웹캠으로 쓰는 오픈소스 앱. 유선과 무선 모두 지원
- 전제 수정: "무료, 무워터마크, 오픈소스 DroidCam 대안"은 이미 여러 개 존재. 이것만으로는 차별점이 안 됨
- 비어 있는 자리
  - 서명된 Windows 설치본을 제공한다고 밝힌 오픈소스를 조사 범위에서 찾지 못함. Telescope와 Plugcam은 미서명 [3][7]
  - 자체 iPhone 앱까지 갖춘 오픈소스는 미서명 IPA를 배포하는 CamSync뿐 [8]. v1.1 이후 목표
- Android만 지원하는 v1.0의 한계: 기능 목록은 Telescope, Owlmic과 대부분 겹침. 차이는 기능 수가 아니라 연결 성공률, 안정성, 설치 경험에서 만들어야 함
- 승부처 4개
  1. 서명된 설치본. 경고 없이 설치되는 상태를 목표로 함 (10장 조건 참고)
  2. 연결이 안 될 때 원인과 해결 행동을 화면이 직접 알려 줌
  3. 케이블을 꽂거나 뽑아도 화상회의 앱에서 카메라가 사라지지 않음
  4. 화면 하나로 끝나는 UI. 효과, 플러그인, 편집 기능은 넣지 않음
- 순서: Windows 11로 핵심을 검증한 뒤 Windows 10, Linux로 확장. 그 다음 iPhone, macOS

## 2. 경쟁 현황

| | DroidCam | Telescope | Owlmic | Plugcam | CamSync |
|---|---|---|---|---|---|
| 폰 | Android, iOS | Android. iPhone은 타사 앱 또는 브라우저 | Android | Android 12+ (폰 앱 없음) | Android, iOS(미서명 IPA) |
| PC | Windows 10+, Linux 베타. Mac은 OBS 플러그인 [5] | Windows, Linux | Windows, Linux | Windows, Linux | Windows |
| Android 유선 | USB 디버깅 필수 | USB 디버깅. Linux만 예외 경로 | USB 디버깅 또는 테더링 | USB 디버깅 필수 | ADB |
| Wi-Fi 암호화 | 공식 문서에 언급 없음 | TLS | AES-256-GCM | ADB 무선 디버깅 | README에 언급 없음 |
| 무료 화질 | SD. HD는 워터마크 | 제한 없음 | 1080p60 | 최대 4K | 최대 4K |
| Windows 서명 | 확인 안 함 | 미서명 | 확인 안 됨 | 미서명 | 확인 안 됨 |
| 라이선스 | PC 쪽만 공개 | AGPL-3.0 | MIT | Apache-2.0 | MIT |
| 출처 | [1][2] | [3][4][5] | [6] | [7] | [8] |

- 위 표는 각 프로젝트의 자체 문서 기준. 직접 설치해 확인한 값이 아님
- Telescope는 iPhone 앱과 macOS를 경쟁 앱이 더 나은 부분으로 직접 명시 [5]
- 대안: 새로 만들지 않고 Owlmic(MIT)에 기여하는 방법도 가능. 디자인과 제품 방향을 직접 통제하려면 신규 개발이 맞음

### DroidCam에서 확인된 불편

- Android 유선은 개발자 옵션과 USB 디버깅을 켜야 함 [1]
- 오디오는 제조사도 별도 마이크를 권장 [1]
- 줌, 노출, 초점 원격 조작은 유료 [1]
- 웹캠 출력은 1080p까지 [1]

## 3. 범위

### v1.0에 포함

| 기능 | 완료 조건 |
|---|---|
| 가상 카메라 | Zoom, Teams, Discord, OBS, Chrome, Windows 카메라 앱에서 선택과 송출 확인 |
| 유선 | USB 디버깅 경로와 테더링 경로 모두 동작 |
| 무선 | 같은 네트워크에서 자동 발견. 실패 시 IP 입력 |
| 페어링 | QR 1회. 이후 자동 재연결 |
| 화질 | 720p, 1080p. 30fps, 기기가 허용하면 60fps |
| 원격 조작 | 렌즈, 줌, 노출, 초점 고정, 화이트밸런스, 플래시, 좌우 반전, 회전 |
| 경로 전환 | 송출 중 케이블을 꽂거나 뽑아도 카메라 장치 유지 |
| 폰 화면 끄기 | 화면을 꺼도 송출. 막는 기종은 앱 안에서 어둡게 표시 |
| 마이크 | Linux는 자체 가상 마이크. Windows는 설치된 가상 케이블 사용 |
| 언어 | 한국어, 영어 |

### v1.1 이후

- iPhone 앱. 유선은 usbmuxd, 배포는 App Store. Apple Developer Program 필요
- macOS 앱 (Android 폰을 Mac 카메라로 쓰는 용도. iPhone은 macOS 연속성 카메라가 이미 있음)
- 4K, HEVC
- 화상회의 앱이 카메라를 열 때만 폰 카메라 시작
- 폰 여러 대

### 만들지 않음

- 배경 흐림, 필터, 색보정, 자동 프레이밍, 플러그인: Telescope가 이미 제공. 화상회의 앱에도 있음
- 계정, 클라우드 중계, 원격 접속, 광고, 사용 통계 수집

## 4. 유선/무선 연결

### 경로

| 순위 | 경로 | 폰에서 할 일 | PC 요구 사항 | 비고 |
|---|---|---|---|---|
| 1 | USB (ADB) | USB 디버깅 켜기 1회 | adb 동봉 또는 설치 안내 | 네트워크 설정에 영향 없음 |
| 2 | USB (테더링) | USB 테더링 켜기 | OS 기본 드라이버. 일부 기종은 인식 실패 사례 있음 [9] | 디버깅 불필요. PC 인터넷이 폰 데이터로 나갈 수 있어 경고 필요 |
| 3 | Wi-Fi | 없음 | 같은 네트워크 | 5GHz 이상 권장 |

- 모든 경로에서 폰이 접속을 받고 PC가 접속함. 경로가 달라도 프로토콜은 하나
- 효과: PC가 접속을 기다리지 않으므로 Windows 방화벽 허용 창을 피할 수 있음 (8장 S5에서 검증)
- AOA(Android Open Accessory) 제외 사유: USB 디버깅은 필요 없지만 [10], Windows에서 드라이버 교체가 필요할 것으로 판단. 1.0 이후 재검토
- Android 14 QPR1+ 기본 웹캠 모드는 제조사가 지원 여부를 정함 [11]. 보조 안내로만 언급

### 경로 전환

1. 새 경로로 두 번째 연결을 먼저 맺음
2. 새 경로에서 키프레임을 받은 시점에 화면을 넘김
3. 이전 연결을 닫음
4. 대체 경로가 없으면 마지막 화면을 2초 유지한 뒤 "다시 연결하는 중" 화면을 출력
5. 가상 카메라 장치는 어떤 경우에도 제거하지 않음

### 연결 진단

실패 메시지마다 원인 하나와 행동 하나를 표시. 원인을 모르면 모른다고 표시하고 로그 복사 버튼을 제공.

| 감지한 상태 | 화면 문구 | 버튼 |
|---|---|---|
| USB 장치 없음 | 폰이 감지되지 않습니다. 충전 전용 케이블일 수 있습니다. | 다른 방법으로 연결 |
| ADB `unauthorized` | 폰 화면에서 USB 디버깅을 허용하세요. | 다시 요청 |
| 디버깅 꺼짐 | USB 디버깅이 꺼져 있습니다. | 켜는 방법 / 테더링으로 연결 |
| 폰 발견 안 됨 | 같은 네트워크에서 폰을 찾지 못했습니다. | IP로 연결 / 케이블로 연결 |
| 가상 카메라 미등록 | 카메라 장치가 등록되지 않았습니다. | 다시 등록 (관리자 권한) |

## 5. 기술 설계

```text
[폰] 카메라 → 하드웨어 H.264 인코더 → TCP (네트워크는 TLS 1.3)
                                         │  ADB · 테더링 · Wi-Fi
[PC] 수신 → 하드웨어 디코더 → 회전·반전·크기 → 공유 메모리 → 가상 카메라 → Zoom 등
                                         └→ 축소 미리보기 → UI
```

### 스택

| 영역 | 선택 | 이유 |
|---|---|---|
| PC 코어 | Rust | Windows, Linux, macOS 공용. 단일 실행 파일 |
| PC UI | Tauri 2 + Svelte + TypeScript | OS 웹뷰 사용으로 설치본이 작음. Plugcam이 같은 구성으로 6.6MB [7] |
| Android | Kotlin, Compose, Camera2, MediaCodec | 렌즈와 노출 제어에 Camera2 필요. 최소 Android 10 |
| 디코딩 | Windows: Media Foundation. Linux: VA-API, 실패 시 OpenH264 | OS 코덱을 우선 사용 |

- 프로토콜은 OS에 의존하지 않게 설계. 나중에 iPhone 앱이 같은 규격을 그대로 사용
- Flutter, React Native 제외: 핵심인 카메라, 인코더, 백그라운드 서비스가 모두 네이티브 코드. 공용화되는 부분은 화면 몇 개뿐

### 가상 카메라

| OS | 방식 | 확인된 조건 |
|---|---|---|
| Windows 11 | `MFCreateVirtualCamera` | 빌드 22000 이상 [12]. DLL은 HKLM에 등록하므로 설치 시 관리자 권한 1회 [13] |
| Windows 10 | DirectShow 필터 (x64, x86) | Windows 데스크톱 중 25.6% [14] |
| Linux | v4l2loopback | Secure Boot 환경은 모듈 서명 등록 필요 [7] |
| macOS (v1.1) | CMIOExtension | macOS 12.3+ [15]. Apple Developer 계정 필요 |

- Windows 11의 DLL은 로그인 사용자와 분리된 서비스(LocalService)에서 실행
  - DLL이 `Global\` 공유 메모리를 만들고 PC 도구가 열어서 씀. `Global\` 이름은 일반 사용자가 만들 수 없으므로 반대로는 안 됨
  - 카메라를 켤 때 Windows가 PC 도구 안에서도 DLL을 한 번 불러옴. 그래서 공유 메모리는 영상을 시작할 때 만듦
  - PC 도구가 사용자의 SID를 카메라 속성으로 넘기면, DLL은 그 사용자와 서비스만 열 수 있게 메모리를 만듦
  - NV12 칸 3개를 번갈아 쓰고, 읽는 동안 덮어써진 프레임은 다시 읽음
- 앱에 제공하는 형식: NV12 1080p, 720p(30, 60fps), 360p(30fps). 폰 영상과 크기나 속도가 다르면 DLL이 맞춤
- Windows가 이름 뒤에 `(Windows Virtual Camera)`를 붙임

### 전송과 지연

- v1은 모든 경로에서 TCP. ADB가 TCP 스트림만 제공하기 때문 (v1.1의 iPhone usbmuxd도 같음)
- 지연 누적 방지 규칙
  - 인코더 B프레임 끔, `TCP_NODELAY` 사용
  - PC가 처리하지 않은 영상이 4프레임이면 전송을 멈춤. `adb`와 OS 버퍼에 영상이 쌓이는 것을 막음 (3Mbps 모의 회선에서 p95 3.7초 → 0.4초)
  - 송신 대기열은 최대 2프레임. 넘치면 버리고 키프레임부터 재개
  - 대기열이 넘치면 비트레이트를 낮추고, 안정되면 단계적으로 올림
- UDP 도입 조건: 손실 2%, 지터 30ms 모의 환경에서 p95 지연이 200ms를 넘으면 Wi-Fi 경로만 UDP로 교체

### 보안

- 네트워크 경로는 TLS 1.3 상호 인증. 기기별 자체 서명 인증서를 페어링 때 고정
- USB 디버깅 경로는 암호화하지 않음. 폰에서 디버깅을 허용한 PC만 연결됨
- QR에는 PC 인증서 지문과 1회용 토큰만 포함. 스캔한 폰이 mDNS로 자신을 알리면 PC가 접속해 서로 확인
- QR을 못 쓰면 양쪽에 같은 6자리 숫자를 표시하고 사용자가 비교. 아직 구현하지 않음
- 폰은 페어링되지 않은 접속을 거부. 송출 중에는 폰에 항상 표시

### 마이크

- Windows 가상 마이크는 커널 드라이버가 필요. 직접 만들면 드라이버 서명 비용과 심사가 추가됨
- v1은 이미 설치된 VB-CABLE 등을 감지해 사용. 없으면 공식 설치 페이지로 안내하고 동봉하지 않음

## 6. UI/UX

시안: 별도 디자인 캔버스 (PC 3종, 폰 3종). 화면 속 수치는 예시

### 원칙

- 영상이 화면의 주인공. PC 창은 영상과 조작 줄 하나로 구성
- 색은 상태에만 사용. 송출 중 빨강 하나. 나머지는 무채색
  - 이유: 화이트밸런스를 맞출 때 주변 UI 색이 판단을 방해하지 않게 함
- 상태는 아이콘만으로 표시하지 않고 글자를 함께 씀
- 측정값만 표시. "초저지연", "스튜디오급" 같은 표현 금지
- 설정은 한 화면. 기본값으로 송출까지 가능해야 함

### 쓰지 않는 것

- 보라색 그라데이션, 유리 효과, 네온, 장식용 3D, 이모지 아이콘
- 카드 안의 카드, 의미 없는 통계 타일, 환영 슬라이드
- 동작하지 않는 기능의 "출시 예정" 표시

### 화면

| 화면 | 핵심 |
|---|---|
| PC 첫 연결 | 케이블과 Wi-Fi를 한 화면에 표시. 케이블을 꽂으면 자동 진행. 설명 페이지 없음 |
| PC 송출 | 영상, 렌즈, 줌, 노출, 반전, 회전, 초점과 색감 고정, 플래시, 송출 버튼. 상단에 기기명과 현재 경로 |
| PC 문제 발생 | 영상 자리에 원인과 행동 하나 |
| 폰 대기 | QR 스캔 버튼, 페어링된 PC 목록 |
| 폰 송출 | 미리보기, 렌즈, 정지. 10초 후 어두운 화면으로 전환 |
| 설정 | 화질, 시작 방식, 페어링 기기, 로그 복사 |

### 첫 실행 목표

- Wi-Fi: PC 앱 실행부터 송출까지 60초 이내, 사용자 조작 4회 이하
- 접근성: 키보드만으로 모든 조작, 대비 WCAG AA, 화면 낭독기 이름표, 동작 줄이기 설정 반영

### 토큰

| 항목 | 라이트 | 다크 |
|---|---|---|
| 배경 | `#F3F3F2` | `#161616` |
| 면 | `#FFFFFF` | `#212121` |
| 글자 | `#161616` | `#F1F1F0` |
| 보조 글자 | `#5C5C5A` | `#A9A9A6` |
| 송출 중 | `#C9281C` | `#FF6A5C` |

- 글꼴: IBM Plex Sans KR (한글, 영문). 숫자는 고정폭 숫자 옵션
- 모서리 6px, 간격 4px 단위, 그림자는 떠 있는 메뉴에만 사용

## 7. 성능 목표와 측정

| 항목 | 목표 | 측정 방법 |
|---|---|---|
| 유선 지연 (1080p30) | p95 120ms 이하 | 화면의 밀리초 시계를 폰으로 찍고, 원본과 출력을 함께 고속 촬영 |
| Wi-Fi 지연 (5GHz, 같은 방) | p95 180ms 이하 | 위와 같음 |
| 연속 송출 | 4시간 중단 0회 | 지원 기종별 1회 이상 |
| 경로 전환 | 화면 멈춤 1초 이하 | 케이블 탈착 20회 |
| PC CPU (1080p30, 창 닫음) | 3% 이하 | 기준 PC에서 10분 평균 |
| 음성과 영상 차이 | ±60ms 이내 | 박수 영상 |

- 측정 스크립트와 원본 결과를 저장소에 공개. README에는 실측값만 기재

## 8. 미검증 항목과 위험

### 개발 전에 확인할 항목

| ID | 질문 | 통과 기준 | 실패 시 |
|---|---|---|---|
| S1 | Win11 가상 카메라로 일반 권한 앱의 영상을 넘길 수 있나 | 1080p30, 10분간 끊김 없음 | 파일 기반 공유 메모리로 변경 |
| S2 | Win11 카메라가 DirectShow 앱(32비트 포함)에도 보이나 | OBS, Zoom, 32비트 앱 1종 | Win11에도 DirectShow 필터 추가 |
| S3 | 미서명 DLL을 Defender와 Smart App Control이 막나 | 기본 설정에서 등록 성공 | 서명을 첫 배포의 선행 조건으로 지정 |
| S4 | 테더링 시 PC 인터넷 경로가 바뀌나 | 기존 인터넷 유지 | 경고 표시 후 사용자 선택 |
| S5 | PC에 방화벽 창이 뜨지 않나 | 새 Windows 11에서 0회 | 설치 때 규칙 등록 |
| S6 | Android 화면을 끈 채 송출되나 | 삼성, 픽셀 각 1시간 | 어두운 화면 방식으로 대체 |

확인 결과 (2026-12-26, GitHub Actions의 Windows 11 빌드 26200 ARM과 Server 2025 빌드 26100 x64, 모의 폰 1080p30)

- S1: 러너에서는 통과. 10분 연속 시험 다섯 번(ARM 두 번, x64 세 번)에서 30.0fps, 약 18,000프레임 중 빠진 프레임 0~3, 색 오차 0, 가장 긴 멈춤 64~184ms
  - CPU: `clampcam.exe`는 코어 하나의 14~22%, 카메라 서비스는 1.3~1.7%
  - 우선순위를 높이기 전 x64에서 4.6초 멈춤 1회. 그때는 가상 머신이 멈춘 시간을 재지 않아 원인을 구분하지 못함
  - ARM에서 앱이 카메라를 열지 못한 경우 1회(`0xC00D3E82`). 켜자마자 여는 시험 240번에서는 다시 나오지 않음. 원인 모름
- S2: 64비트와 32비트 프로그램 모두 DirectShow와 Media Foundation 목록에 나옴. 64비트와 32비트 Media Foundation으로 영상 수신 확인. 실제 PC의 Zoom에서도 동작 확인. OBS는 확인 필요
  - 카메라를 켠 뒤 약 5초 안에 DirectShow 목록을 처음 읽으면 4~5초 걸림. 12초 뒤에 읽으면 0.1초 미만. Media Foundation 목록은 항상 0.1초 미만
- 두 앱 동시 사용: 공유 방식으로 열면 둘 다 정상. 한 앱이 혼자 쓰는 방식으로 열면 다음 앱은 `0xC00D3704`로 거부됨
- PC 쪽 지연 (모의 폰이 보낸 때부터 앱이 받을 때까지): 30fps 형식 p50 5~9ms, p95 6~9ms. 폰 30fps를 1080p60으로 고른 앱은 p95 22~24ms. 폰 카메라와 인코더의 지연은 포함하지 않음
- S3: 실제 PC 한 대에서 미서명 DLL 등록과 사용 성공. Smart App Control이 켜진 PC에서는 확인 필요
- S4: PC 앱이 인터넷이 폰을 거치는지 확인해 화면에 표시하도록 구현. 실제로 경로가 바뀌는지는 실제 폰에서 확인 필요
- S5, S6은 실제 기기가 있어야 확인 가능
- 렌즈 전환 (Android 10, 14, 16 에뮬레이터): 실제 폰에서 전환할 때 앱이 가끔 종료되는 문제가 발견됨. 카메라를 닫은 뒤 늦게 실행된 프레임 알림이 원인. 고치기 전에는 100번 중 20번(Android 10), 45번(14), 47번(16) 종료, 고친 뒤에는 모두 0번
  - 고치기 전 Android 10의 종료 중 3번은 `SIGSEGV`이고 위치가 기록되지 않아 같은 원인인지 확정하지 못함. 고친 뒤에는 나오지 않음

### 플랫폼 제약

- Android: 카메라 서비스는 백그라운드에서 시작할 수 없음 [17]. 폰 앱을 한 번은 열어야 함
- 삼성 등 일부 기종은 외부 앱에 30fps만 허용 [1]
- Android 개발자 인증: 2026-09-30부터 4개국에서 시행, 2027년에 전 세계로 확대 [18]. APK를 GitHub로만 배포하면 설치 경고나 추가 절차 발생

## 9. 단계

| 단계 | 내용 | 완료 기준 |
|---|---|---|
| M0 검증 | S1~S6 | 결과를 문서로 기록하고 설계 확정 |
| M1 유선 | Android + Windows 11, ADB, 송출과 정지 | Zoom에서 1080p30 30분 송출 |
| M2 무선 | QR 페어링, TLS, 자동 발견, 경로 전환 | 케이블 탈착 20회 통과 |
| M3 조작과 UI | 원격 조작, 진단, 접근성, 테더링 | 처음 쓰는 사람 5명이 도움 없이 송출 |
| M4 확장 | Windows 10, Linux, 마이크 | 3장 완료 조건 전체 통과 |
| 1.0 배포 | 서명 설치본, 스토어 등록, 문서 | 7장 측정 결과 공개 |

- 공개 베타는 M2 이후

M1 진행 상황 (2026-12-26)

- 구현: 통신 규격, PC 연결 코드와 명령줄 도구, Android 앱, Windows 11 가상 카메라
- 확인: 모의 폰에서 가상 카메라를 거쳐 앱까지 전체 경로, 단위 시험, 화면 렌더링
- 실기기: 폰 한 대와 Zoom에서 동작 확인
- 렌즈 전환 때 종료되던 문제: 고친 앱을 실제 폰에서 확인
- 남음: OBS, 다른 기종, Zoom 30분 연속 송출 확인

M2 진행 상황 (2026-12-26)

- 구현: QR 등록, TLS 1.3 상호 인증, mDNS 자동 발견, 주소 직접 입력, USB와 Wi-Fi 전환
- 완료 기준인 케이블 탈착 20회를 모의 폰으로 통과. 멈춘 시간은 아래와 같음. 모의 adb로 연결을 끊고 이은 값이며, 실제 케이블은 PC가 USB 장치를 인식하는 시간이 더 걸림

| 환경 | 뽑을 때 가운데 / 최대 | 꽂을 때 가운데 / 최대 |
|---|---|---|
| Windows 11 (ARM) | 113 / 244ms | 35 / 57ms |
| Windows Server 2025 (x64) | 92 / 106ms | 34 / 38ms |
| Linux | 43 / 53ms | 34 / 38ms |

- 실제 앱은 Android 10과 16 에뮬레이터에서 확인. 가상 웹캠으로 QR 코드를 비춰 등록하고 케이블 탈착 20회 통과
  - 멈춘 시간은 최대 1.3초. 에뮬레이터가 1초에 몇 장만 만들어 실제 폰의 값으로 볼 수 없으므로 통과 기준을 2.5초로 둠
  - 에뮬레이터는 PC와 다른 네트워크에 있어 주소를 직접 넣어 접속함. 실제 앱을 PC가 자동으로 찾는지는 확인하지 못함. 자동 찾기는 모의 폰으로만 확인
- 시험에서 찾아 고친 문제
  - 코드가 화면을 크게 채우면 QR을 읽지 못함. 모의 이미지에서 60장 중 20~27장만 읽던 크기를 모두 읽게 됨
  - Android 10에서 카메라 화면이 창 전체를 지워 상태 줄이 사라짐
  - 폰이 닿지 않는 주소도 알리면 연결이 주소마다 1.5초씩 늦어짐
  - Windows Server 2025에서 폰의 주소를 따로 물으면 답이 오지 않음. 찾기 응답에 담긴 주소를 바로 쓰도록 변경
- S5(방화벽 창): PC가 접속을 기다리지 않고 폰 찾기는 Windows 기능을 쓰므로 뜨지 않을 것으로 예상. 러너에서는 창을 확인할 수 없어 실제 PC에서 확인 필요
- 실제 폰 한 대와 PC에서 Wi-Fi 연결 동작 확인
- 남음: 실제 폰에서 자동 찾기(주소를 입력하지 않은 연결인지), 실제 케이블 탈착, 방화벽 창 확인
- 6자리 숫자 비교는 구현하지 않음. 폰의 카메라를 쓰는 앱이라 QR을 못 쓰는 경우가 드묾

M3 진행 상황 (2026-12-26)

- 구현: PC 앱, 원격 조작(렌즈, 줌, 노출, 초점과 색감 고정, 플래시, 반전, 180° 회전), 연결 진단, USB 테더링
- 화면 시험: 화면 24가지를 한국어, 어두운 테마, 영어, 가장 작은 창으로 그려 WCAG AA 검사, 글자 넘침, Tab 이동을 확인. 문제 0개
- 실제 앱 시험: Windows 11(ARM)과 Server 2025(x64) 모두 통과. 창의 버튼을 눌러 카메라 등록, QR 등록, 송출, 케이블 전환, 반전, 줌, 렌즈, 중지, 종료를 확인하고 다른 프로그램이 받은 카메라 영상과 비교
  - 창 앱의 CPU: 720p30 모의 영상을 송출하고 미리보기를 켠 상태에서 코어 하나의 8~12%. WebView2의 사용량은 포함하지 않음
- 테더링과 Wi-Fi 전환 멈춤(모의 폰, Linux, 20번): 끊을 때 최대 70ms, 이을 때 최대 35ms
- 시험에서 찾아 고친 문제
  - 큰 프레임 바로 뒤에 작은 프레임이 붙어 도착하면 Wi-Fi 연결이 끊김. 0.2.0에도 있던 문제. PC가 TLS로 푼 내용을 넘기기 전에 한도 이상 풀려고 한 것이 원인
  - 폰에서 테더링을 켜도 앱이 알아채지 못할 수 있음. 시스템과 다른 UID에서 보내는 알림을 받지 못하게 등록한 것이 원인. 실제 폰에서 확인 필요
- 완료 기준인 "처음 쓰는 사람 5명이 도움 없이 송출"은 아직 확인하지 않음
- 실제 폰 한 대와 PC에서 0.3.0 동작 확인 (2026-12-27). 항목별 결과와 측정값은 기록하지 않음
- 0.3.0 배포 뒤 자동 시험에서 찾은 문제
  - 첫 Wi-Fi 접속이 응답 없이 실패하면 1.5초를 기다린 뒤 1초를 더 쉬어, 다시 이어질 때까지 3초쯤 걸림. 바로 다시 시도하도록 고침. 다음 버전에 포함
  - 고친 뒤에도 느린 Android 10 에뮬레이터 한 대에서 케이블을 뺄 때 2.8초 멈춤이 한 번 있었음(시험 기준 2.5초). 이어서 에뮬레이터 5대에서 100번씩 전환했을 때는 최대 1.4초
  - 원인을 모르는 문제: Android 10 에뮬레이터에서 QR 등록 직후 첫 Wi-Fi 송출에 영상이 오지 않고 실패함. 자동 시험 38번(Android 10과 16) 중 4번 발생했고 모두 Android 10. 기록이 남은 한 번은 송출을 시작한 뒤 3초 동안 응답이 없어 끊긴 것. 등록과 송출만 421번 반복했을 때는 재현되지 않음. PC 앱은 끊기면 스스로 다시 연결하고, 명령줄 도구는 오류를 내고 끝남
- 0.3.0 뒤에 추가: PC 화면 상단에 폰의 배터리 잔량과 충전 여부 표시. 폰과 PC 앱이 모두 새 버전이어야 보임. 0.3.0과 섞어 써도 연결은 됨
- 남음: 다른 기종, 장시간 송출, 새 PC에서 Android 도구 내려받기, 테더링 때 Windows가 표시하는 장치 이름과 인터넷 경로 기록

## 10. 공개 저장소와 배포

```text
clampcam/
├─ core/       Rust: 프로토콜, 연결, 디코딩
├─ app/        Tauri 앱
├─ cli/        명령줄 도구
├─ vcam/       windows-mf, windows-dshow
├─ android/
├─ protocol/   규격 문서, 공용 테스트 데이터
└─ docs/
```

- 라이선스: Apache-2.0. 특허 조항 포함
  - Telescope(AGPL), DroidCam 클라이언트(GPL) 코드는 복사하지 않음
- CI: GitHub Actions로 Windows, Linux, Android 빌드와 테스트
- Windows 서명: SignPath Foundation 신청 [19]. 조건은 OSI 라이선스, 공개 저장소, 서명 정책 문서, 다중 인증. 승인 보장 없음
  - Azure Artifact Signing은 개인 개발자의 경우 미국, 캐나다만 가능 [20]
  - 서명해도 초기에는 SmartScreen 경고가 나올 수 있음 [20]
- 라이브러리 라이선스: 실행 파일과 APK에 들어간 오픈소스 라이브러리의 고지는 `scripts/licenses.py`로 만들어 릴리스에 넣음
- Android: Google Play와 GitHub APK 병행
- 이름: "Clampcam"은 웹 검색 1회에서 동명 제품을 찾지 못함. 상표와 스토어 검색은 하지 않음

## 11. 결정 사항

| 항목 | 상태 | 비고 |
|---|---|---|
| iPhone 지원 | 확정: v1.0에서 제외 | v1.1 이후 재검토 |
| 첫 대상 | 가정: Windows 11 + Android | 보유 기기가 다르면 M0 대상 변경 |
| 이름 | 미정: Clampcam은 가칭 | 스토어 등록 전 확정 |

## 12. 출처

1. DroidCam 도움말: https://www.droidcam.app/help/
2. DroidCam: https://www.droidcam.app/ , Windows: https://www.droidcam.app/windows/ , Linux: https://www.droidcam.app/linux/
3. Telescope README: https://github.com/LunarKittyy/Telescope
4. Telescope 연결 문서: https://telescope.webcam/reference/connection/
5. Telescope 비교 문서 (2026-12-19 기준): https://telescope.webcam/compare/
6. Owlmic README: https://github.com/diveshpatil9104/owlmic
7. Plugcam README: https://github.com/Qwinty/plugcam
8. CamSync README: https://github.com/ramsforge/CamSync
9. Windows 11 USB 네트워크 인식 실패 사례 (Jolla 폰의 RNDIS): https://forum.sailfishos.org/t/jolla-phone-2026-windows-11-has-anyone-successfully-used-usb-developer-mode-rndis/30616
10. AOA 규격: https://source.android.com/docs/core/interaction/accessories/aoa
11. Android 웹캠 모드: https://source.android.com/docs/core/camera/webcam
12. MFCreateVirtualCamera: https://learn.microsoft.com/en-us/windows/win32/api/mfvirtualcamera/nf-mfvirtualcamera-mfcreatevirtualcamera
13. VCamSample: https://github.com/smourier/VCamSample
14. StatCounter, 2026년 11월: https://gs.statcounter.com/os-version-market-share/windows/desktop/worldwide
15. Apple WWDC22, Camera Extensions: https://developer.apple.com/videos/play/wwdc2022/10022/
16. (v1.1 참고) AVCaptureSession 백그라운드 중단: https://developer.apple.com/documentation/avfoundation/avcapturesession/interruptionreason/videodevicenotavailableinbackground
17. Android 포그라운드 서비스: https://developer.android.com/develop/background-work/services/fgs/changes
18. Android 개발자 인증: https://developer.android.com/developer-verification/guides
19. SignPath 조건: https://signpath.org/terms
20. Windows 서명 방법: https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options

출처 표기가 없는 기술 판단(AOA의 Windows 드라이버, Windows 가상 마이크의 커널 드라이버)은 일반 지식 기준이며 이번 조사에서 원문을 확인하지 않음.
