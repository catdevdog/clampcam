# Clampcam

[![빌드](https://github.com/catdevdog/clampcam/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/catdevdog/clampcam/actions/workflows/build.yml?query=branch%3Amain)

Android 폰을 PC 카메라로 쓰는 앱입니다.

> **개발 중입니다.** 지금은 폰 영상을 USB로 PC에 보내는 단계까지 구현되어 있습니다.
> Zoom이나 OBS에서 카메라로 선택하는 기능과 Wi-Fi 연결은 아직 없습니다.

| 기능 | 상태 |
|---|---|
| 폰 → USB → PC 영상 전송 (H.264, 최대 1080p60) | 구현. 실제 기기 검증 전 |
| Windows 11 가상 카메라 | 예정 |
| Wi-Fi 연결 | 예정 |
| PC 앱 화면 | 예정. 지금은 명령줄 도구만 있음 |

전체 계획은 [docs/PLAN.md](docs/PLAN.md), 통신 규격은 [protocol/PROTOCOL.md](protocol/PROTOCOL.md)에 있습니다.

## 사용해 보기

필요한 것

- Android 10 이상 폰, 데이터 전송이 되는 USB 케이블
- PC에 [Android platform-tools](https://developer.android.com/tools/releases/platform-tools)와 [FFmpeg](https://ffmpeg.org/download.html). 둘 다 PATH에 추가

순서

1. [자동 빌드](https://github.com/catdevdog/clampcam/actions/workflows/build.yml?query=branch%3Amain+is%3Asuccess) 목록의 맨 위 항목을 열고, 아래쪽 Artifacts에서 `clampcam-android`와 `clampcam-windows`(또는 `clampcam-linux`)를 받아 압축을 풉니다. GitHub 로그인이 필요합니다. 직접 [빌드](#빌드)해도 됩니다.
2. 폰에 `app-debug.apk`를 설치하고 앱을 엽니다. 화면에 나오는 순서대로 카메라 권한과 USB 디버깅을 켭니다.
3. 케이블로 PC에 연결하고, 폰에 뜨는 USB 디버깅 허용 창에서 허용을 누릅니다.
4. PC에서, 실행 파일이 있는 폴더의 터미널에 입력합니다.

Windows

```
.\clampcam.exe view
```

Linux

```
chmod +x clampcam && ./clampcam view
```

자동 빌드의 APK는 빌드마다 서명이 다릅니다. 새 APK를 설치할 때 오류가 나면 기존 앱을 먼저 삭제하세요.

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

## 구조

| 폴더 | 내용 |
|---|---|
| `android/app` | 폰 앱. 카메라, 인코더, 화면 |
| `android/link` | 폰 쪽 연결 코드. Android에 의존하지 않음 |
| `android/fakephone` | 영상 파일을 보내는 모의 폰 |
| `core` | PC 쪽 연결, adb, 지연 측정 |
| `cli` | 명령줄 도구 |
| `protocol` | 통신 규격과 양쪽이 함께 쓰는 시험 데이터 |

## 라이선스

[Apache-2.0](LICENSE). 앱에 포함된 글꼴은 IBM Plex Sans KR의 일부 글자만 추린 것이며 [SIL OFL 1.1](android/app/src/main/assets/licenses/ibm-plex-sans-kr-OFL.txt)을 따릅니다.
