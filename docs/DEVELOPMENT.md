# 빌드와 시험

명령은 저장소의 최상위 폴더에서 실행합니다. 전체 계획과 측정 결과는 [PLAN.md](PLAN.md), 통신 규격은 [PROTOCOL.md](../protocol/PROTOCOL.md)에 있습니다.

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

폰 앱은 에뮬레이터에서 시험합니다. 가상 웹캠으로 QR 코드를 비추는 방법은 [자동 빌드 설정](../.github/workflows/build.yml)의 `앱 시험`에 있습니다.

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

## 배포

- [자동 빌드](https://github.com/catdevdog/clampcam/actions/workflows/build.yml?query=branch%3Amain)가 `main`의 커밋마다 PC 앱과 폰 앱을 만듭니다. 릴리스에는 자동 시험을 통과한 이 파일을 그대로 씁니다.
- 폰 앱은 항상 같은 키로 서명해야 기존 앱 위에 설치됩니다. 자동 빌드는 저장소의 Actions 비밀 값 `ANDROID_KEYSTORE`(키 저장소 파일을 base64로 바꾼 것)와 `ANDROID_KEYSTORE_PASSWORD`로 서명하고, 아래 인증서와 맞는지 확인합니다. 등록되어 있지 않으면 임시 키로 서명하므로, 배포하기 전에 `apksigner`로 다시 서명해야 합니다.
- 배포용 인증서의 SHA-256은 `efb94faa51a4a2781ebb3dfbc6e192e3bae4b524ae7911e4b5db3fa1c41ff61c`입니다. 릴리스에 올리기 전에 확인합니다.

```
apksigner verify --print-certs clampcam.apk
```

- 포함된 오픈소스 라이브러리의 고지 `THIRD-PARTY.txt`를 만들어 PC 묶음에 넣고 릴리스에도 따로 올립니다.

```
python3 scripts/licenses.py THIRD-PARTY.txt
```

- 릴리스에 올리는 파일의 이름은 `clampcam-windows.zip`, `clampcam.apk`, `THIRD-PARTY.txt`로 유지합니다. README의 내려받기 링크가 이 이름을 씁니다.
