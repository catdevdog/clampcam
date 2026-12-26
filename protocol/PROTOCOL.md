# Clampcam 통신 규격 v1

- 경로: USB(ADB), Wi-Fi
- 공용 테스트 데이터: `vectors.json`. Rust와 Kotlin 테스트가 같은 파일을 사용

## 연결

- 폰이 접속을 받고 PC가 접속함
- 동시에 PC 1대만 연결. 같은 PC는 여러 경로로 동시에 연결할 수 있음 ([경로 전환](#경로-전환))

### USB

- 폰은 추상 유닉스 소켓 `clampcam`에서 대기. PC는 `adb forward tcp:0 localabstract:clampcam`으로 접속
- 폰은 상대 프로세스의 UID가 shell(2000) 또는 root(0)일 때만 수락. 폰의 다른 앱은 접속 불가
- 암호화하지 않음. 폰에서 USB 디버깅을 허용한 PC만 연결할 수 있음
- 한계: `adb forward`가 여는 PC 포트는 같은 PC의 다른 프로그램도 접속 가능

### Wi-Fi

- 폰은 TCP 28470에서 대기. 다른 앱이 쓰고 있으면 임의의 포트
- TLS 1.3. 양쪽 모두 자체 서명 인증서를 냄. 이름과 유효 기간은 보지 않고 지문만 확인
- 기기 번호(`id`) = 인증서(DER)의 SHA-256. 16진수 소문자 64자
- 폰은 등록한 PC의 인증서만, PC는 등록한 폰의 인증서만 받아들임
- 폰은 등록한 PC가 있거나 등록하는 중일 때만 접속을 받음

폰은 mDNS로 `_clampcam._tcp`를 알림. 서비스 이름은 매번 바뀌는 임의의 값이며 폰 이름은 알리지 않음

| TXT | 내용 |
|---|---|
| `id` | 기기 번호의 앞 16자 |
| `pair` | 등록하는 중일 때만. [등록](#등록) 참고 |

- mDNS로 찾은 값은 누구나 흉내 낼 수 있으므로 접속할 주소를 고르는 데만 사용

## 등록

1. PC가 1회용 값 16바이트를 만들고 QR 코드를 표시: `clampcam:1:` + base64url(PC 기기 번호 32바이트 + 1회용 값 16바이트), 채움 문자 없음
2. 폰이 QR 코드를 읽고 mDNS의 `pair`에 SHA-256(`clampcam-find` + 1회용 값)의 앞 8바이트를 16진수로 알림
3. PC가 `pair`가 같은 폰에 접속하고 `pair: true`가 있는 HELLO를 보냄. 폰은 PC의 인증서가 QR 코드의 기기 번호와 같은지 확인
4. 폰이 HELLO의 `proof`에 HMAC-SHA256(키 = 1회용 값, `clampcam-pair` + PC 기기 번호 + 폰 기기 번호)를 16진수로 넣어 응답하고 PC를 저장
5. PC가 `proof`를 확인하고 폰을 저장

- 폰은 QR 코드를 읽은 뒤 5분이 지나면 등록을 그만둠

## 프레임

모든 정수는 빅엔디언.

| 위치 | 크기 | 내용 |
|---|---|---|
| 0 | 1 | 종류 |
| 1 | 1 | 플래그 |
| 2 | 2 | 예약. 보낼 때 0, 받을 때 무시 |
| 4 | 4 | 본문 길이 |
| 8 | n | 본문 |

- 본문 최대 길이: VIDEO 8MiB, 그 외 64KiB. 넘으면 연결 종료
- 모르는 종류는 본문을 읽고 버림

| 종류 | 이름 | 방향 | 본문 |
|---|---|---|---|
| 1 | HELLO | 양방향 | JSON |
| 2 | CONTROL | 양방향 | JSON. `t` 필드로 구분 |
| 3 | VIDEO_CONFIG | 폰 → PC | SPS, PPS (Annex B). 색은 BT.709, 16~235 범위 |
| 4 | VIDEO | 폰 → PC | 촬영 시각 u64(µs) + 액세스 유닛 1개 (Annex B). 플래그 비트 0 = 키프레임 |
| 5 | PING | PC → 폰 | PC 시각 u64(µs) |
| 6 | PONG | 폰 → PC | 받은 PC 시각 u64 + 폰 시각 u64(µs) |
| 7 | ERROR | 양방향 | JSON `{"code","message"}`. 보낸 뒤 연결 종료 |
| 8 | ACK | PC → 폰 | 처리를 시작한 마지막 VIDEO의 촬영 시각 u64(µs) |

HELLO

| 필드 | 보내는 쪽 | 내용 |
|---|---|---|
| `protocol`, `role`, `name`, `app` | 양쪽 | 규격 버전, `pc` 또는 `phone`, 기기 이름, 앱 버전 |
| `lenses` | 폰 | 렌즈 목록. 줌 범위, 크기, 최대 fps, 플래시 유무, 노출 범위(`ev_min`, `ev_max`. 바꿀 수 없으면 0), 초점과 색감을 고정할 수 있는지(`focus_lock`, `wb_lock`) |
| `id` | 양쪽 (선택) | 기기 번호. Wi-Fi에서는 인증서의 지문을 대신 사용 |
| `pair` | PC (선택) | 등록하려는 접속이면 `true` |
| `proof` | 폰 (선택) | 등록 응답 |

ERROR의 `code`

| `code` | 뜻 |
|---|---|
| `version` | 규격 버전이 다름 |
| `busy` | 폰이 다른 PC에 연결되어 있음 |

- 촬영 시각과 폰 시각은 같은 시계(부팅 후 경과 시간)를 사용

## 순서

1. PC가 HELLO를 보냄
2. 폰이 HELLO로 응답. 버전이 다르면 ERROR `version`
3. PC가 CONTROL `start`를 보냄
4. 폰이 `state`, VIDEO_CONFIG, VIDEO(키프레임)를 순서대로 보냄
5. PC는 1초마다 PING을 보냄. 3초 동안 아무 프레임도 받지 못하면 연결이 끊긴 것으로 처리

## 경로 전환

- 폰은 `id`가 같은 연결을 같은 PC로 봄. `id`가 없으면 전환하지 않음
- 새 연결에서 `start`가 오면 폰은 카메라를 끄지 않고 새 연결로 넘김. 요청이 지금 송출과 같으면 `state`, VIDEO_CONFIG, VIDEO(키프레임)를 바로 보냄
- PC는 새 연결에서 VIDEO_CONFIG를 받을 때까지 이전 연결의 영상을 쓰고, 그 뒤에 이전 연결을 닫음
- 송출 중에 마지막 연결이 끊기면 폰은 카메라를 켜 둔 채 3초 동안 같은 PC를 기다림

## CONTROL

PC → 폰

| `t` | 필드 |
|---|---|
| `start` | `lens`, `width`, `height`, `fps`, `bitrate` |
| `stop` | 없음 |
| `set` | `zoom`, `ev`, `focus_lock`, `wb_lock`, `torch`. 바꿀 값만 포함 |
| `keyframe` | 없음 |

폰 → PC

| `t` | 필드 |
|---|---|
| `state` | `streaming`, `lens`, `width`, `height`, `fps`, `zoom`, `ev`, `focus_lock`, `wb_lock`, `torch`, `reason`(선택) |

- 폰은 기기 방향과 관계없이 바로 선 가로 영상을 보냄. PC는 회전 정보를 받지 않음
- 폰에서 줌을 바꾸면 폰이 `state`를 보냄. PC가 `set`으로 바꾼 값은 다시 보내지 않음
- 카메라를 새로 열면(렌즈나 크기 변경) 줌, 고정, 플래시는 기본값으로 돌아가고 노출은 유지됨. 바뀐 값은 `state`로 알림
- `reason`: `camera_in_use`, `camera_error`, `permission`, `stopped_on_phone`

## 폰의 송신 규칙

- ACK를 받지 못한 VIDEO가 4개면 다음 VIDEO를 보내지 않음. `adb`와 OS 버퍼에 영상이 쌓여 지연이 늘어나는 것을 막기 위함
- 영상 대기열은 최대 2프레임
- 가득 차면 대기열을 비우고 키프레임을 요청. 키프레임이 올 때까지 다른 프레임은 버림
- 넘칠 때마다 비트레이트를 30% 낮춤 (1초에 1회까지, 최저 1Mbps). 10초간 넘치지 않으면 15% 올림 (요청값까지)
