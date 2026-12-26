#!/usr/bin/env python3
"""모의 폰의 영상이 가상 카메라를 거쳐 다른 앱까지 제대로 가는지 확인. Windows 11 전용.

준비: interop.py의 준비 항목과 cargo build --release --example capture, clampcam install
사용: scripts/vcam.py <clampcam.exe> <capture.exe> [다른 capture.exe ...]
"""

import re
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

from interop import PHONE

WIDTH, HEIGHT, FPS, LOOP = 1920, 1080, 30, 180
# 아래쪽 네 칸의 (Y, U, V).
COLOURS = [(63, 102, 240), (173, 42, 26), (32, 240, 118), (180, 128, 128)]
failed = False


def check(name: str, ok: bool, detail: str) -> None:
    global failed
    failed |= not ok
    print(f"{'통과' if ok else '실패'}  {name}: {detail}", flush=True)


def make_video(path: Path) -> None:
    """프레임 번호를 위쪽 12칸에 이진수로 그린 영상."""
    args = ["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "yuv420p"]
    args += ["-s", f"{WIDTH}x{HEIGHT}", "-r", str(FPS), "-i", "-", "-c:v", "libx264", "-preset", "ultrafast"]
    args += ["-b:v", "8M", "-x264-params", "aud=1:bframes=0:keyint=60:scenecut=0", "-f", "h264", str(path)]
    p = subprocess.Popen(args, stdin=subprocess.PIPE)
    bar, half = WIDTH // 12, WIDTH // 8
    lower = b"".join(bytes([y]) * (WIDTH // 4) for y, _, _ in COLOURS) * (HEIGHT * 3 // 4)
    chroma = b""
    for c in (1, 2):
        chroma += bytes([128]) * (WIDTH // 2 * (HEIGHT // 8))
        chroma += b"".join(bytes([v[c]]) * half for v in COLOURS) * (HEIGHT // 2 - HEIGHT // 8)
    for n in range(LOOP):
        upper = b"".join(bytes([220 if n >> i & 1 else 30]) * bar for i in range(12)) * (HEIGHT // 4)
        p.stdin.write(upper + lower + chroma)
    p.stdin.close()
    if p.wait():
        sys.exit("시험 영상을 만들 수 없음")


class Process:
    """출력을 모으면서 도는 프로그램."""

    def __init__(self, args: list) -> None:
        self.p = subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        self.lines: list[str] = []
        self.reader = threading.Thread(target=self.read, daemon=True)
        self.reader.start()

    def read(self) -> None:
        for line in self.p.stdout:
            self.lines.append(line.decode("utf-8", "replace").rstrip())

    def wait_for(self, pattern: str, limit: float = 20) -> re.Match:
        until = time.monotonic() + limit
        while time.monotonic() < until:
            for line in reversed(self.lines):
                if m := re.search(pattern, line):
                    return m
            time.sleep(0.05)
        sys.exit(f"{limit}초 안에 나오지 않음: {pattern}\n" + "\n".join(self.lines[-20:]))

    def finish(self, limit: float) -> int:
        try:
            code = self.p.wait(limit)
        except subprocess.TimeoutExpired:
            self.p.kill()
            code = -1
        self.reader.join(2)
        return code


class UserProcess(Process):
    """관리자 권한을 뺀 상태로 실행. 실제 사용자는 관리자 권한 없이 쓰므로."""

    def __init__(self, args: list, tmp: Path) -> None:
        self.log, self.name = tmp / "user.log", Path(args[0]).name
        self.log.touch()
        line = subprocess.list2cmdline(map(str, args))
        inner = f'cmd /c "whoami /groups & {line}" > {self.log} 2>&1'
        # 관리자가 만든 임시 폴더는 일반 권한으로 열 수 없음.
        subprocess.run(["icacls", tmp, "/grant", "*S-1-5-4:(OI)(CI)F"], check=True, stdout=subprocess.DEVNULL)
        batch = tmp / "user.cmd"
        batch.write_text(f"@{inner}\n")
        subprocess.run(["runas", "/trustlevel:0x20000", str(batch)], check=True, stdout=subprocess.DEVNULL)

    @property
    def lines(self) -> list[str]:
        return self.log.read_bytes().decode("utf-8", "replace").splitlines()

    def kill(self) -> None:
        subprocess.run(["taskkill", "/f", "/im", self.name], stdout=subprocess.DEVNULL)


class Capture:
    """카메라를 쓰는 앱 역할."""

    def __init__(self, exe: str, size: tuple[int, int], fps: int, seconds: int, tmp: Path) -> None:
        self.out = tmp / f"capture-{time.monotonic_ns()}.txt"
        self.seconds, self.fps = seconds, fps
        self.process = Process([exe, *map(str, size), str(fps), str(seconds), self.out])

    def frames(self) -> list[tuple[float, int | None, list[int]]]:
        """(받은 시각, 프레임 번호, 색 값). 시험 화면이 아니면 번호가 None."""
        code = self.process.finish(self.seconds + 30)
        if code:
            check("앱에서 카메라 읽기", False, f"종료 코드 {code}\n" + "\n".join(self.process.lines))
            return []
        result = []
        for line in self.out.read_text().splitlines():
            at, *v = map(int, line.split())
            bits, colours = v[:12], v[12:]
            near = all(abs(a - b) <= 6 for a, b in zip(colours, [x for c in COLOURS for x in c]))
            number = sum((b > 125) << i for i, b in enumerate(bits)) if near else None
            result.append((at / 1e6, number, colours))
        return result


def main() -> None:
    clampcam, *captures = sys.argv[1:]
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        tmp = Path(folder)
        video = tmp / "in.h264"
        make_video(video)
        phone = Process([*PHONE, video, "0"])
        port = phone.wait_for(r"대기 중: (\d+)")[1]
        camera = UserProcess([Path(clampcam).resolve(), "camera", "--addr", f"127.0.0.1:{port}"], tmp)
        try:
            try:
                camera.wait_for("송출 중")
            except SystemExit as e:
                check("일반 권한으로 실행", False, str(e))
                camera = Process([clampcam, "camera", "--addr", f"127.0.0.1:{port}"])
                camera.kill = camera.p.kill
                camera.wait_for("송출 중")
                camera.lines.append("S-1-5-32-544 대체 실행")
            admin = next(l for l in camera.lines if "S-1-5-32-544" in l)
            check("일반 권한으로 실행", "deny only" in admin, " ".join(admin.split()))
            began = int(phone.wait_for(r"재생 시작: (\d+)")[1]) / 1000
            for exe in captures:
                for size, fps in [((1920, 1080), 30), ((1280, 720), 30), ((640, 360), 30), ((1920, 1080), 60)]:
                    normal(Capture(exe, size, fps, 5, tmp), f"{Path(exe).stem} {size[1]}p{fps}", began)

            print("동시에 두 앱", flush=True)
            pair = [Capture(captures[i % len(captures)], (1920, 1080), 30, 5, tmp) for i in (0, 1)]
            for i, c in enumerate(pair):
                normal(c, f"앱 {i + 1}", began)

            phone = reconnect(captures[0], phone, video, port, tmp)
        finally:
            camera.kill()
            phone.p.kill()
        print("PC 도구 출력:", *(l for l in camera.lines if "S-1-" not in l), sep="\n  ", flush=True)
        time.sleep(2)
        after = Process([captures[0], "1920", "1080", "30", "1", tmp / "after.txt"])
        after.finish(20)
        check("끄면 목록에서 사라짐", any("Clampcam이 없음" in l for l in after.lines), " / ".join(after.lines))
    sys.exit(failed)


def normal(capture: Capture, name: str, began: float) -> None:
    frames = capture.frames()
    if not frames:
        return
    print("     ", " / ".join(capture.process.lines), flush=True)
    # 첫 0.5초는 카메라가 켜지는 동안이므로 뺌.
    frames = [f for f in frames if f[0] > frames[0][0] + 0.5]
    numbers = [n for _, n, _ in frames]
    span = frames[-1][0] - frames[0][0]
    good = [n for n in numbers if n is not None and n < LOOP]
    steps = [(b - a) % LOOP for a, b in zip(good, good[1:])]
    phone_fps = sum(steps) / span
    skipped = sum(s - 1 for s in steps if s > 1)
    gap = max(b[0] - a[0] for a, b in zip(frames, frames[1:]))
    # 앱이 받은 시각과, 모의 폰이 그 프레임을 보낸 시각의 차이.
    late = sorted(((at - began) * FPS - n) % LOOP / FPS * 1000 for at, n, _ in frames if n is not None)
    worst = max(abs(a - b) for f in frames for a, b in zip(f[2], [x for c in COLOURS for x in c]))
    check(f"{name} 화면 내용", len(good) == len(frames), f"{len(good)}/{len(frames)}, 색 오차 최대 {worst}")
    check(f"{name} 속도", abs((len(frames) - 1) / span - capture.fps) < 1.5, f"{(len(frames) - 1) / span:.1f}fps")
    check(f"{name} 폰 프레임", abs(phone_fps - FPS) < 1 and skipped <= 3, f"{phone_fps:.1f}fps, 빠짐 {skipped}")
    check(f"{name} 순서", all(s < 5 for s in steps), f"최대 {max(steps)}칸")
    print(f"      지연 p50 {late[len(late) // 2]:.0f}ms, p95 {late[len(late) * 95 // 100]:.0f}ms, 가장 긴 간격 {gap * 1000:.0f}ms")


def reconnect(exe: str, phone: Process, video: Path, port: str, tmp: Path) -> Process:
    """앱이 카메라를 쓰는 동안 폰이 끊겼다 돌아옴."""
    capture = Capture(exe, (1280, 720), 30, 14, tmp)
    capture.process.wait_for("첫 프레임까지")
    time.sleep(3)
    phone.p.kill()
    cut = time.time()
    time.sleep(5)
    phone = Process([*PHONE, video, port])
    frames = capture.frames()
    if not frames:
        return phone
    kinds = [(at - cut, n is not None) for at, n, _ in frames]
    notice = [at for at, video in kinds if not video]
    back = [at for at, video in kinds if video and notice and at > notice[-1]]
    check("끊긴 뒤 안내 화면", bool(notice) and 1.5 < notice[0] < 3, f"{notice[0]:.1f}초 뒤" if notice else "없음")
    check("다시 연결", len(back) > 60, f"{notice[-1]:.1f}초 뒤 복귀, {len(back)}프레임" if back else "안 됨")
    gap = max(b[0] - a[0] for a, b in zip(kinds, kinds[1:]))
    check("끊긴 동안에도 카메라 유지", gap < 0.3, f"가장 긴 간격 {gap * 1000:.0f}ms")
    return phone


if __name__ == "__main__":
    main()
