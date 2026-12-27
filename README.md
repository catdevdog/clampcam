# Clampcam

Android 폰을 Windows 11 PC의 카메라로 쓰는 앱입니다. 케이블이나 Wi-Fi로 연결하고 Zoom, OBS 등에서 Clampcam을 고르면 됩니다.

**[PC 앱 받기](https://github.com/catdevdog/clampcam/releases/latest/download/clampcam-windows.zip)** · **[폰 앱 받기](https://github.com/catdevdog/clampcam/releases/latest/download/clampcam.apk)** · [바뀐 점](https://github.com/catdevdog/clampcam/releases)

![PC 앱의 송출 화면. 영상 아래에 렌즈, 줌, 노출 등의 조작 버튼이 있음](docs/images/live.png)

- 최대 1080p60. 워터마크, 광고, 계정 없음
- 케이블을 꽂거나 뽑아도 송출이 이어짐
- PC에서 렌즈, 줌, 노출, 초점과 색감 고정, 플래시, 좌우 반전, 180° 회전 조작
- 연결이 안 되면 원인과 할 일을 화면에 표시
- 영상은 폰에서 PC로 바로 전송. Wi-Fi 연결은 TLS 1.3으로 암호화하고 등록한 기기끼리만 연결
- 한국어와 영어, 어두운 테마, 키보드 조작 지원

그림은 시험용 화면이라 영상과 지연 시간이 실제 값이 아닙니다.

## 필요한 것

- Android 10 이상 폰
- Windows 11 PC (x64)
- 케이블로 쓰려면 데이터 전송이 되는 USB 케이블, Wi-Fi로 쓰려면 폰과 PC가 같은 네트워크에 있어야 함

실제 기기로는 폰 한 대와 PC 한 대에서 확인했습니다. 되지 않는 기종이 있으면 PC 앱의 `로그 복사` 내용과 함께 [이슈](https://github.com/catdevdog/clampcam/issues)로 알려 주세요.

## 설치

**PC**

1. [clampcam-windows.zip](https://github.com/catdevdog/clampcam/releases/latest/download/clampcam-windows.zip)을 받아 계속 둘 폴더에 압축을 풉니다. 안의 파일은 함께 있어야 합니다.
2. `clampcam.exe`를 실행합니다. 아직 배포용 서명이 없어 `Windows의 PC 보호` 창이 나올 수 있습니다. `추가 정보`를 누르면 `실행` 버튼이 나옵니다.
3. `카메라 등록`을 누릅니다. 처음 한 번만 하면 되고, 관리자 권한을 묻는 창이 뜹니다.

**폰**

1. 폰에서 [clampcam.apk](https://github.com/catdevdog/clampcam/releases/latest/download/clampcam.apk)를 받아 엽니다. 이 앱의 설치를 허용할지 물으면 허용합니다.
2. Clampcam을 열고 카메라 권한을 허용합니다.

## 연결

PC와 폰에서 Clampcam을 열고 아래 가운데 하나를 합니다. 연결되면 바로 송출합니다.

![PC 앱의 연결 화면. 케이블과 Wi-Fi 가운데 고를 수 있음](docs/images/connect.png)

| 방법 | 할 일 |
|---|---|
| Wi-Fi | 폰의 앱에서 `QR 코드 스캔`을 눌러 PC 화면의 코드를 비춤. 한 번 등록하면 다음부터 자동으로 연결 |
| USB | 폰에서 USB 디버깅을 켜고 케이블을 꽂음. 켜는 방법은 PC와 폰 화면에 나옴. Google의 Android 도구가 필요하면 PC 앱이 내려받을지 물음 |
| USB 테더링 | USB 디버깅 없이 케이블을 쓰는 방법. 폰에서 USB 테더링을 켜고 QR 코드로 한 번 등록 |

그다음 Zoom, OBS 등의 카메라 목록에서 `Clampcam (Windows Virtual Camera)`를 고릅니다.

- 송출을 중지하거나 폰이 끊기면 카메라에는 안내 화면이 나옵니다. PC 앱의 창을 닫으면 카메라가 사라집니다.
- 연결만 하고 송출은 직접 시작하려면 PC 앱의 설정에서 바꿉니다.
- 테더링을 켜면 PC의 인터넷이 폰 데이터로 나갈 수 있습니다. 그렇게 되면 PC 화면에 표시합니다.

## 문제 해결

- **폰을 찾지 못함**: `IP로 연결`을 눌러 폰에 나온 주소를 입력합니다. 손님용 Wi-Fi처럼 기기끼리의 통신을 막는 네트워크에서는 연결할 수 없으므로 케이블을 씁니다.
- **카메라 목록에 늦게 나옴**: PC 앱을 켠 직후에는 5초쯤 걸릴 수 있습니다.
- **다른 앱에서 카메라가 열리지 않음**: 한 앱이 카메라를 혼자 쓰는 방식으로 열면 Windows가 다른 앱을 막습니다. 먼저 쓰던 앱의 카메라를 끕니다.
- **소리가 나오지 않음**: 소리는 전송하지 않습니다. PC의 마이크를 씁니다.

## 업데이트와 삭제

- PC: 새 파일로 바꾸고 `카메라 등록`을 다시 누릅니다.
- 폰: 새 APK를 설치합니다. 아직 서명 키가 빌드마다 달라 설치되지 않을 수 있습니다. 그때는 기존 앱을 지우고 설치한 뒤 폰을 다시 등록합니다.
- 지울 때는 PC 앱 설정의 `Windows 카메라`에서 `등록 해제`를 누른 뒤 폴더를 지웁니다. 등록한 폰과 설정은 `%APPDATA%\Clampcam`에 있습니다.

## 명령줄 도구

같은 폴더의 `clampcam-cli.exe`로 창 없이 쓸 수 있습니다. PC 앱과 동시에 카메라를 켤 수는 없습니다.

```
.\clampcam-cli.exe install
.\clampcam-cli.exe pair
.\clampcam-cli.exe camera
```

`view`는 카메라 없이 영상만 보여 줍니다. [FFmpeg](https://ffmpeg.org/download.html)가 필요하고 Linux에서도 됩니다. 다른 명령은 `--help`로 볼 수 있습니다.

## 개발

[![빌드](https://github.com/catdevdog/clampcam/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/catdevdog/clampcam/actions/workflows/build.yml?query=branch%3Amain)

- [빌드와 시험 방법](docs/DEVELOPMENT.md)
- [통신 규격](protocol/PROTOCOL.md)
- [기획과 측정 결과](docs/PLAN.md)

## 라이선스

[Apache-2.0](LICENSE). 글꼴은 IBM Plex Sans KR의 일부 글자만 추린 것이며 [SIL OFL 1.1](android/app/src/main/assets/licenses/ibm-plex-sans-kr-OFL.txt)을 따릅니다. 포함된 오픈소스 라이브러리는 릴리스의 `THIRD-PARTY.txt`에 있습니다.
