# Clampcam 통신 규격 v1

- 상태: 유선(ADB) 경로만 구현. TLS와 페어링은 M2에서 추가
- 공용 테스트 데이터: `vectors.json`. Rust와 Kotlin 테스트가 같은 파일을 사용

## 연결

- 폰이 접속을 받고 PC가 접속함
- 유선: 폰은 추상 유닉스 소켓 `clampcam`에서 대기. PC는 `adb forward tcp:0 localabstract:clampcam`으로 접속
- 폰은 상대 프로세스의 UID가 shell(2000) 또는 root(0)일 때만 수락. 폰의 다른 앱은 접속 불가
- 동시에 PC 1대만 연결

### 알려진 한계 (M1)

- `adb forward`가 여는 PC 포트는 같은 PC의 다른 프로그램도 접속 가능. M2의 상호 인증으로 해결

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

- 촬영 시각과 폰 시각은 같은 시계(부팅 후 경과 시간)를 사용

## 순서

1. PC가 HELLO를 보냄
2. 폰이 HELLO로 응답. 버전이 다르면 ERROR `version`
3. PC가 CONTROL `start`를 보냄
4. 폰이 `state`, VIDEO_CONFIG, VIDEO(키프레임)를 순서대로 보냄
5. PC는 1초마다 PING을 보냄. 3초 동안 아무 프레임도 받지 못하면 연결이 끊긴 것으로 처리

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
| `state` | `streaming`, `lens`, `width`, `height`, `fps`, `zoom`, `reason`(선택) |

- 폰은 기기 방향과 관계없이 바로 선 가로 영상을 보냄. PC는 회전 정보를 받지 않음
- `reason`: `camera_in_use`, `camera_error`, `permission`, `stopped_on_phone`

## 폰의 송신 규칙

- ACK를 받지 못한 VIDEO가 4개면 다음 VIDEO를 보내지 않음. `adb`와 OS 버퍼에 영상이 쌓여 지연이 늘어나는 것을 막기 위함
- 영상 대기열은 최대 2프레임
- 가득 차면 대기열을 비우고 키프레임을 요청. 키프레임이 올 때까지 다른 프레임은 버림
- 넘칠 때마다 비트레이트를 30% 낮춤 (1초에 1회까지, 최저 1Mbps). 10초간 넘치지 않으면 15% 올림 (요청값까지)
