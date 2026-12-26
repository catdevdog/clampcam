# Clampcam

[![빌드](https://github.com/catdevdog/clampcam/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/catdevdog/clampcam/actions/workflows/build.yml?query=branch%3Amain)

Android 폰을 PC 카메라로 쓰는 앱입니다.

> **개발 중입니다.** 지금은 USB나 Wi-Fi로 연결한 폰을 Windows 11에서 카메라로 쓰는 단계까지 구현되어 있습니다.
> USB 연결은 실제 폰 한 대와 Zoom에서 동작을 확인했습니다. Wi-Fi 연결도 실제 폰 한 대에서 확인했습니다. 송출 중에 USB와 Wi-Fi를 오가는 것은 모의 폰과 에뮬레이터에서만 확인했습니다. OBS에서는 아직 확인하지 않았습니다. PC 앱 화면은 없습니다.

| 기능 | 상태 |
|---|---|
| 폰 → USB → PC 영상 전송 (H.264, 최대 1080p60) | 구현. 실제 폰 한 대에서 확인 |
| Windows 11 가상 카메라 (최대 1080p60) | 구현. Zoom에서 확인. 모의 폰으로 자동 시험 중 |
| Wi-Fi 연결 (QR 코드로 등록, TLS 1.3) | 구현. 실제 폰 한 대에서 확인 |
| 송출 중 USB와 Wi-Fi 전환 | 구현. 모의 폰과 에뮬레이터로 자동 시험 중. 실제 폰에서 확인 필요 |
| PC 앱 화면 | 예정. 지금은 명령줄 도구만 있음 |

전체 계획은 [docs/PLAN.md](docs/PLAN.md), 통신 규격은 [protocol/PROTOCOL.md](protocol/PROTOCOL.md)에 있습니다.

## 사용해 보기

필요한 것

- Android 10 이상 폰
- Windows 11 PC. Linux에서는 영상 확인만 됩니다.
- Wi-Fi로 쓰려면 폰과 PC가 같은 네트워크에 있어야 합니다.
- USB로 쓰려면 데이터 전송이 되는 케이블과 [Android platform-tools](https://developer.android.com/tools/releases/platform-tools)가 필요합니다. 받은 폴더에서 `adb.exe`, `AdbWinApi.dll`, `AdbWinUsbApi.dll`을 `clampcam.exe` 옆에 복사하거나 폴더를 PATH에 추가합니다.

### 설치

1. [자동 빌드](https://github.com/catdevdog/clampcam/actions/workflows/build.yml?query=branch%3Amain+is%3Asuccess) 목록의 맨 위 항목을 열고, 아래쪽 Artifacts에서 `clampcam-android`와 `clampcam-windows`를 받아 압축을 풉니다. GitHub 로그인이 필요합니다. 직접 [빌드](#빌드)해도 됩니다.
2. 폰에 `app-debug.apk`를 설치하고 앱을 열어 카메라 권한을 허용합니다.
3. PC에서 압축을 푼 폴더의 터미널에 입력합니다. 처음 한 번만 필요하고, 관리자 권한을 묻는 창이 뜹니다.

   ```
   .\clampcam.exe install
   ```

### Wi-Fi로 연결

1. PC에서 `.\clampcam.exe pair`를 실행합니다. 터미널에 QR 코드가 나옵니다.
2. 폰의 앱에서 `QR 코드 스캔`을 눌러 코드를 비춥니다. 등록은 한 번만 하면 됩니다.

- 폰을 찾지 못하면 폰에 나온 주소를 PC에 입력합니다. 공유기가 기기끼리의 통신을 막는 네트워크(손님용 Wi-Fi 등)에서는 연결할 수 없습니다.
- 등록한 폰은 `.\clampcam.exe devices`로 보고 `.\clampcam.exe unpair <이름>`으로 지웁니다. 폰에서는 앱의 `등록 해제`를 누릅니다.

### USB로 연결

1. 폰의 앱에서 `USB 케이블`을 고르고 화면에 나오는 순서대로 USB 디버깅을 켭니다.
2. 케이블로 PC에 연결하고, 폰에 뜨는 USB 디버깅 허용 창에서 허용을 누릅니다.

### 카메라 켜기

1. PC에서 실행합니다. 창을 닫거나 Ctrl+C를 누르면 꺼집니다.

   ```
   .\clampcam.exe camera
   ```

2. Zoom, OBS 등에서 `Clampcam (Windows Virtual Camera)`를 고릅니다.

- 케이블이 있으면 USB를, 없으면 Wi-Fi를 씁니다. 등록한 폰이면 송출 중에 케이블을 꽂거나 뽑아도 이어집니다. 하나만 쓰려면 `--usb`나 `--wifi`를 붙입니다.
- 카메라를 켜자마자 앱을 열면 카메라 목록이 5초쯤 늦게 나올 수 있습니다.
- 폰에서 송출을 중지하면 카메라에 안내 화면이 나옵니다. PC 터미널에서 Enter를 누르면 다시 시작합니다.
- 한 앱이 카메라를 쓰는 동안 다른 앱에서는 열리지 않을 수 있습니다. 앱이 카메라를 혼자 쓰는 방식으로 열면 Windows가 다른 앱을 막습니다.
- 새 버전을 받으면 `install`을 다시 실행합니다. 지울 때는 `.\clampcam.exe uninstall`을 실행합니다.
- 자동 빌드의 APK는 빌드마다 서명이 다릅니다. 새 APK를 설치할 때 오류가 나면 기존 앱을 먼저 삭제하세요. 삭제하면 Wi-Fi 등록도 지워지므로 다시 등록해야 합니다.
- 카메라 없이 영상만 보려면 [FFmpeg](https://ffmpeg.org/download.html)를 설치하고 `clampcam view`를 실행합니다. Linux에서도 됩니다.

다른 옵션은 `--help`로 볼 수 있습니다.

## 빌드

PC 도구 (Rust stable)

```
cargo build --release
```

Android 앱 (JDK 17 이상, Android SDK 36)

```
cd android
./gradlew :app:assembleDebug
```

## 시험

```
cargo test
cd android && ./gradlew test lint
```

폰 없이 전체 연결을 시험하려면 PC 도구와 모의 폰을 빌드한 뒤 실행합니다. FFmpeg와 Java가 필요합니다.

```
cargo build --release
(cd android && ./gradlew :fakephone:installDist)
python3 scripts/interop.py
```

Wi-Fi 등록과 연결, 케이블을 꽂고 뽑을 때의 전환은 따로 시험합니다.

```
python3 scripts/wifi.py
```

Windows 11에서는 가상 카메라까지 시험할 수 있습니다. 관리자 권한 터미널에서 실행합니다.

```
cargo build --release --workspace --example capture
target\release\clampcam.exe install
python scripts\vcam.py target\release\clampcam.exe target\release\examples\capture.exe
```

실제 앱은 에뮬레이터에서 시험합니다. 가상 웹캠으로 QR 코드를 비추는 방법은 [자동 빌드 설정](.github/workflows/build.yml)의 `앱 시험`에 있습니다.

```
python3 scripts/wifi_device.py target/release/clampcam view.yuv
```

렌즈를 계속 바꿔도 앱이 종료되지 않는지는 앱을 설치한 폰이나 에뮬레이터를 adb로 연결하고 시험합니다.

```
python3 scripts/lens.py
```

## 구조

| 폴더 | 내용 |
|---|---|
| `android/app` | 폰 앱. 카메라, 인코더, 화면 |
| `android/link` | 폰 쪽 연결 코드. Android에 의존하지 않음 |
| `android/fakephone` | 영상 파일을 보내는 모의 폰 |
| `core` | PC 쪽 연결, adb, 지연 측정 |
| `vcam` | Windows 11 가상 카메라 DLL, H.264 디코딩 |
| `cli` | 명령줄 도구 |
| `protocol` | 통신 규격과 양쪽이 함께 쓰는 시험 데이터 |

## 라이선스

[Apache-2.0](LICENSE). 앱에 포함된 글꼴은 IBM Plex Sans KR의 일부 글자만 추린 것이며 [SIL OFL 1.1](android/app/src/main/assets/licenses/ibm-plex-sans-kr-OFL.txt)을 따릅니다.
