# Clampcam

[![빌드](https://github.com/catdevdog/clampcam/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/catdevdog/clampcam/actions/workflows/build.yml?query=branch%3Amain)

Android 폰을 PC 카메라로 쓰는 앱입니다.

> **개발 중입니다.** 지금은 USB나 Wi-Fi로 연결한 폰을 Windows 11에서 카메라로 쓰는 단계까지 구현되어 있습니다.
> 실제 폰으로 확인한 것은 한 대의 USB와 Wi-Fi 연결, Zoom뿐입니다. 0.3.0에서 새로 생긴 PC 앱 화면, 원격 조작, USB 테더링은 모의 폰으로만 확인했습니다. OBS에서는 아직 확인하지 않았습니다.

| 기능 | 상태 |
|---|---|
| 폰 → USB → PC 영상 전송 (H.264, 최대 1080p60) | 구현. 실제 폰 한 대에서 확인 |
| Windows 11 가상 카메라 (최대 1080p60) | 구현. Zoom에서 확인. 모의 폰으로 자동 시험 중 |
| Wi-Fi 연결 (QR 코드로 등록, TLS 1.3) | 구현. 실제 폰 한 대에서 확인 |
| 송출 중 USB와 Wi-Fi 전환 | 구현. 모의 폰과 에뮬레이터로 자동 시험 중. 실제 폰에서 확인 필요 |
| PC 앱 화면 | 구현. Windows 11과 Server 2025에서 모의 폰으로 자동 시험 중 |
| PC에서 렌즈, 줌, 노출, 초점과 색감 고정, 플래시 조작 | 구현. 실제 폰에서 확인 필요 |
| USB 테더링 연결 (USB 디버깅 없이 케이블 사용) | 구현. 모의 폰으로 자동 시험 중. 실제 폰에서 확인 필요 |

전체 계획은 [docs/PLAN.md](docs/PLAN.md), 통신 규격은 [protocol/PROTOCOL.md](protocol/PROTOCOL.md)에 있습니다.

## 사용해 보기

필요한 것

- Android 10 이상 폰
- Windows 11 PC (x64). ARM PC용 파일은 아직 배포하지 않습니다.
- Wi-Fi로 쓰려면 폰과 PC가 같은 네트워크에 있어야 합니다.
- USB로 쓰려면 데이터 전송이 되는 케이블이 필요합니다.

### 설치

1. [자동 빌드](https://github.com/catdevdog/clampcam/actions/workflows/build.yml?query=branch%3Amain+is%3Asuccess) 목록의 맨 위 항목을 열고, 아래쪽 Artifacts에서 `clampcam-android`와 `clampcam-windows`를 받아 압축을 풉니다. GitHub 로그인이 필요합니다. 직접 [빌드](#빌드)해도 됩니다.
2. 폰에 `app-debug.apk`를 설치하고 앱을 열어 카메라 권한을 허용합니다.
3. PC에서 압축을 푼 폴더의 `clampcam.exe`를 실행하고 `카메라 등록`을 누릅니다. 처음 한 번만 필요하고, 관리자 권한을 묻는 창이 뜹니다. 폴더 안의 파일은 함께 두어야 합니다.

### 연결

PC와 폰에서 Clampcam을 열고 아래 가운데 하나를 합니다.

- **Wi-Fi**: 폰의 앱에서 `QR 코드 스캔`을 눌러 PC 화면의 코드를 비춥니다. 등록은 한 번만 하면 되고, 다음부터는 자동으로 연결됩니다.
- **USB**: 폰에서 USB 디버깅을 켜고 케이블을 꽂습니다. 켜는 방법은 폰 앱의 `USB 케이블`과 PC 화면에 나옵니다. Google의 Android 도구가 없으면 PC 앱이 내려받을지 묻습니다.
- **USB 테더링**: USB 디버깅을 켜지 않고 케이블을 쓰는 방법입니다. 폰에서 USB 테더링을 켜고 QR 코드로 한 번 등록합니다. PC의 인터넷이 폰 데이터로 나갈 수 있고, 그렇게 되면 PC 화면에 표시합니다.

연결되면 바로 송출합니다. Zoom, OBS 등에서 `Clampcam (Windows Virtual Camera)`를 고르세요. 연결만 하고 송출은 직접 시작하려면 설정에서 바꿉니다.

- 케이블이 있으면 케이블을, 없으면 Wi-Fi를 씁니다. 등록한 폰이면 송출 중에 케이블을 꽂거나 뽑아도 이어집니다.
- 송출을 중지하거나 폰이 끊기면 카메라에는 안내 화면이 나옵니다. 창을 닫으면 카메라가 사라집니다.
- 폰을 찾지 못하면 `IP로 연결`을 눌러 폰에 나온 주소를 입력합니다. 공유기가 기기끼리의 통신을 막는 네트워크(손님용 Wi-Fi 등)에서는 연결할 수 없습니다.
- 카메라가 켜진 직후에 앱을 열면 카메라 목록이 5초쯤 늦게 나올 수 있습니다.
- 한 앱이 카메라를 쓰는 동안 다른 앱에서는 열리지 않을 수 있습니다. 앱이 카메라를 혼자 쓰는 방식으로 열면 Windows가 다른 앱을 막습니다.
- 새 버전을 받으면 `카메라 등록`을 다시 누릅니다. 지울 때는 설정의 `Windows 카메라`에서 `등록 해제`를 누른 뒤 폴더를 지웁니다. 등록한 폰과 설정은 `%APPDATA%\Clampcam`에 있습니다.
- 자동 빌드의 APK는 빌드마다 서명이 다릅니다. 새 APK를 설치할 때 오류가 나면 기존 앱을 먼저 삭제하세요. 삭제하면 Wi-Fi 등록도 지워지므로 다시 등록해야 합니다.

### 명령줄 도구

같은 폴더의 `clampcam-cli.exe`로 창 없이 쓸 수 있습니다. `clampcam.exe`와 동시에 카메라를 켤 수는 없습니다.

```
.\clampcam-cli.exe install
.\clampcam-cli.exe pair
.\clampcam-cli.exe camera
```

`clampcam-cli view`는 카메라 없이 영상만 보여 줍니다. [FFmpeg](https://ffmpeg.org/download.html)가 필요하고 Linux에서도 됩니다. 다른 명령은 `--help`로 볼 수 있습니다.

## 빌드

명령줄 도구와 가상 카메라 (Rust stable)

```
cargo build --release
```

PC 앱 (위에 더해 Node.js 22 이상. Linux에서는 `libwebkit2gtk-4.1-dev`)

```
(cd app && npm ci && npm run build)
cargo build --release -p clampcam-app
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

PC 앱의 화면은 모든 상태를 한국어와 영어, 밝은 테마와 어두운 테마, 가장 작은 창으로 그려 접근성, 넘침, 키보드 조작을 확인합니다. Chrome이 필요하고, 그림은 `app/test/out`에 남습니다.

```
cd app && npm run build && npm run check && npm test
```

폰 없이 전체 연결을 시험하려면 PC 도구와 모의 폰을 빌드한 뒤 실행합니다. FFmpeg와 Java가 필요합니다.

```
cargo build --release
(cd android && ./gradlew :fakephone:installDist)
python3 scripts/interop.py
```

Wi-Fi 등록과 연결, 케이블이나 USB 테더링을 잇고 끊을 때의 전환은 따로 시험합니다.

```
python3 scripts/wifi.py
```

Windows 11에서는 가상 카메라까지 시험할 수 있습니다. 관리자 권한 터미널에서 실행합니다.

```
cargo build --release --workspace --lib --bins --example capture
target\release\clampcam-cli.exe install
python scripts\vcam.py target\release\clampcam-cli.exe target\release\examples\capture.exe
```

PC 앱도 같은 곳에서 시험합니다. 실제 창의 버튼을 눌러 등록부터 종료까지 하고, 다른 앱의 카메라에 나오는 화면을 확인합니다.

```
target\release\clampcam-cli.exe uninstall
pip install playwright
python scripts\app.py target\release\clampcam.exe target\release\examples\capture.exe
```

폰 앱은 에뮬레이터에서 시험합니다. 가상 웹캠으로 QR 코드를 비추는 방법은 [자동 빌드 설정](.github/workflows/build.yml)의 `앱 시험`에 있습니다.

```
python3 scripts/wifi_device.py target/release/clampcam-cli view.yuv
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
| `core` | PC 쪽 연결, 연결 진단, adb, 지연 측정 |
| `app` | PC 앱. 화면은 Svelte, `src-tauri`는 연결과 카메라 제어 |
| `vcam` | Windows 11 가상 카메라 DLL, H.264 디코딩 |
| `cli` | 명령줄 도구 |
| `protocol` | 통신 규격과 양쪽이 함께 쓰는 시험 데이터 |

## 라이선스

[Apache-2.0](LICENSE). 앱에 포함된 글꼴은 IBM Plex Sans KR의 일부 글자만 추린 것이며 [SIL OFL 1.1](android/app/src/main/assets/licenses/ibm-plex-sans-kr-OFL.txt)을 따릅니다.
