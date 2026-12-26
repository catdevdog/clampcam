#!/usr/bin/env python3
"""모의 폰의 영상이 가상 카메라를 거쳐 다른 앱까지 제대로 가는지 확인. Windows 11 전용.

준비: interop.py의 준비 항목과 cargo build --release --example capture, clampcam-cli install
사용: scripts/vcam.py [--minutes <분> | --repeat <횟수>] <clampcam-cli.exe> <capture.exe> [다른 capture.exe ...]

--minutes는 오래 켜 두는 시험만, --repeat는 카메라를 켜자마자 여는 시험만 반복함.
"""

import ctypes
import itertools
import msvcrt
import os
import re
import subprocess
import sys
import tempfile
import threading
import time
from ctypes import wintypes
from pathlib import Path

from interop import PHONE, Pauses

WIDTH, HEIGHT, FPS, LOOP = 1920, 1080, 30, 180
# 아래쪽 네 칸의 (Y, U, V).
COLOURS = [(63, 102, 240), (173, 42, 26), (32, 240, 118), (180, 128, 128)]
NUMBERS = itertools.count()
failed = False


def check(name: str, ok: bool, detail: str) -> None:
    global failed
    failed |= not ok
    print(f"{'통과' if ok else '실패'}  {name}: {detail}", flush=True)


def make_video(path: Path, width: int, height: int) -> None:
    """프레임 번호를 위쪽 12칸에 이진수로 그린 영상."""
    args = ["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "yuv420p"]
    args += ["-s", f"{width}x{height}", "-r", str(FPS), "-i", "-", "-c:v", "libx264", "-preset", "ultrafast"]
    args += ["-b:v", "8M", "-x264-params", "aud=1:bframes=0:keyint=60:scenecut=0", "-f", "h264", str(path)]
    p = subprocess.Popen(args, stdin=subprocess.PIPE)
    bar, half = width // 12, width // 8
    lower = b"".join(bytes([y]) * (width // 4) for y, _, _ in COLOURS) * (height * 3 // 4)
    chroma = b""
    for c in (1, 2):
        chroma += bytes([128]) * (width // 2 * (height // 8))
        chroma += b"".join(bytes([v[c]]) * half for v in COLOURS) * (height // 2 - height // 8)
    for n in range(LOOP):
        row = b"".join(bytes([220 if n >> i & 1 else 30]) * bar for i in range(12))
        upper = row.ljust(width, row[-1:]) * (height // 4)
        p.stdin.write(upper + lower + chroma)
    p.stdin.close()
    if p.wait():
        sys.exit("시험 영상을 만들 수 없음")


class Process:
    """출력을 모으면서 도는 프로그램."""

    def __init__(self, args: list) -> None:
        self.p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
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
    """관리자 권한을 뺀 상태로 실행. 실제로는 그렇게 쓰므로."""

    def __init__(self, args: list, tmp: Path) -> None:
        # 관리자가 만든 임시 폴더는 일반 권한으로 열 수 없음.
        subprocess.run(["icacls", tmp, "/grant", "*S-1-5-4:(OI)(CI)F"], check=True, stdout=subprocess.DEVNULL)
        self.log = tmp / "user.log"
        output = self.log.open("wb")
        keys, self.keyboard = os.pipe()
        handles = [msvcrt.get_osfhandle(f) for f in (keys, output.fileno())]
        self.pid = start_as_user(subprocess.list2cmdline(map(str, args)), *handles)
        os.close(keys)

    def press_enter(self) -> None:
        os.write(self.keyboard, b"\r\n")

    @property
    def lines(self) -> list[str]:
        return self.log.read_bytes().decode("utf-8", "replace").splitlines()

    def finish(self, limit: float) -> None:
        time.sleep(limit)
        self.kill()

    def kill(self) -> None:
        subprocess.run(["taskkill", "/f", "/pid", str(self.pid)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def start_as_user(line: str, keys: int, output: int) -> int:
    """`runas /trustlevel`과 같은 권한에 무결성 수준까지 보통으로 낮춰 실행."""
    api, kernel = ctypes.WinDLL("advapi32", use_last_error=True), ctypes.WinDLL("kernel32", use_last_error=True)

    def ok(result: int) -> None:
        if not result:
            raise ctypes.WinError(ctypes.get_last_error())

    class Label(ctypes.Structure):
        _fields_ = [("sid", ctypes.c_void_p), ("attributes", wintypes.DWORD)]

    class Startup(ctypes.Structure):
        _fields_ = [("size", wintypes.DWORD), ("names", ctypes.c_void_p * 3), ("numbers", wintypes.DWORD * 7)]
        _fields_ += [("flags", wintypes.DWORD), ("reserved", ctypes.c_void_p * 2), ("io", wintypes.HANDLE * 3)]

    class Started(ctypes.Structure):
        _fields_ = [("process", wintypes.HANDLE), ("thread", wintypes.HANDLE), ("pid", wintypes.DWORD)]
        _fields_ += [("tid", wintypes.DWORD)]

    level, token, sid = wintypes.HANDLE(), wintypes.HANDLE(), ctypes.c_void_p()
    ok(api.SaferCreateLevel(2, 0x20000, 1, ctypes.byref(level), None))
    ok(api.SaferComputeTokenFromLevel(level, None, ctypes.byref(token), 0, None))
    ok(api.ConvertStringSidToSidW("S-1-16-8192", ctypes.byref(sid)))
    label = Label(sid, 0x20)
    ok(api.SetTokenInformation(token, 25, ctypes.byref(label), ctypes.sizeof(label)))
    for handle in (keys, output):
        ok(kernel.SetHandleInformation(wintypes.HANDLE(handle), 1, 1))
    startup, started = Startup(flags=0x100, io=(keys, output, output)), Started()
    startup.size = ctypes.sizeof(startup)
    text = ctypes.create_unicode_buffer(line)
    args = (None, text, None, None, True, 0x08000000, None, None, ctypes.byref(startup), ctypes.byref(started))
    ok(api.CreateProcessAsUserW(token, *args))
    return started.pid


def cpu_seconds(pid: int) -> float:
    out = subprocess.run(["powershell", "-c", f"(Get-Process -Id {pid}).CPU"], capture_output=True, text=True)
    return float(out.stdout.strip().replace(",", ".") or 0)


def service_pid() -> int:
    out = subprocess.run(["sc", "queryex", "FrameServer"], capture_output=True, text=True).stdout
    return int(re.search(r"PID\s*:\s*(\d+)", out)[1])


class Capture:
    """카메라를 쓰는 앱 역할."""

    def __init__(self, exe: str, size: tuple[int, int], fps: int, seconds: int, tmp: Path, *mode: str) -> None:
        self.out = tmp / f"capture-{next(NUMBERS)}.txt"
        self.seconds, self.fps = seconds, fps
        self.process = Process([exe, *map(str, size), str(fps), str(seconds), self.out, *mode])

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


PAUSES = Pauses()


def main() -> None:
    args = sys.argv[1:]
    options = {args.pop(0): int(args.pop(0)) for _ in range(2) if args[0].startswith("--")}
    minutes, repeat = options.get("--minutes", 0), options.get("--repeat", 0)
    clampcam, *captures = args
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        tmp = Path(folder)
        video = tmp / "in.h264"
        make_video(video, WIDTH, HEIGHT)
        front = tmp / "front.h264"
        make_video(front, 1280, 720)

        who = UserProcess(["whoami", "/groups"], tmp)
        who.wait_for("S-1-16-")
        time.sleep(0.5)
        groups = "\n".join(who.lines)
        check("관리자 권한 없이 실행", "deny only" in groups and "S-1-16-8192" in groups, "보통 무결성 수준")

        phone = Process([*PHONE, video, "0", front])
        port = phone.wait_for(r"대기 중: (\d+)")[1]
        if repeat:
            reopen([Path(clampcam).resolve(), "camera", "--addr", f"127.0.0.1:{port}"], captures, repeat, tmp)
            phone.p.kill()
            sys.exit(failed)
        camera = UserProcess([Path(clampcam).resolve(), "camera", "--addr", f"127.0.0.1:{port}"], tmp)
        try:
            camera.wait_for("송출 중")
            phone.wait_for("재생 시작")
            if minutes:
                long_run(Capture(captures[0], (1920, 1080), 30, minutes * 60, tmp), camera.pid, phone)
            else:
                for exe in captures:
                    for size, fps in [((1920, 1080), 30), ((1280, 720), 30), ((640, 360), 30), ((1920, 1080), 60)]:
                        normal(Capture(exe, size, fps, 5, tmp), f"{Path(exe).stem} {size[1]}p{fps}", phone)
                pair = [Capture(captures[i % len(captures)], (1920, 1080), 30, 5, tmp, "shared") for i in (0, 1)]
                for i, c in enumerate(pair):
                    normal(c, f"두 앱 동시에, {i + 1}번", phone)
                switch_lens(captures[0], phone, tmp)
                phone = reconnect(captures[0], phone, video, port, tmp)
                stop_on_phone(captures[0], phone, camera, tmp)
        finally:
            camera.kill()
            phone.p.kill()
        print("PC 도구 출력:", *camera.lines, sep="\n  ", flush=True)
        time.sleep(2)
        after = Process([captures[0], "1920", "1080", "30", "1", tmp / "after.txt"])
        after.finish(20)
        check("끄면 목록에서 사라짐", any("Clampcam이 없음" in l for l in after.lines), " / ".join(after.lines))
    sys.exit(failed)


def reopen(command: list, captures: list[str], times: int, tmp: Path) -> None:
    """켜자마자 앱이 여는 경우. 반은 목록에 나오는 즉시, 반은 송출이 시작된 뒤에 엶."""
    good = 0
    for i in range(times):
        camera = UserProcess(command, tmp)
        camera.wait_for("카메라를 켰습니다" if i % 2 else "송출 중")
        capture = Capture(captures[i // 2 % len(captures)], (1920, 1080), 30, 1, tmp)
        code = capture.process.finish(20)
        good += code == 0
        if i < 6:
            print("     ", " / ".join(l for l in capture.process.lines if "ms" in l), flush=True)
        if code:
            print(f"      {i + 1}번째 실패 ({time.perf_counter():.1f}초):", " / ".join(capture.process.lines), flush=True)
        camera.kill()
        time.sleep(0.5)
    check("켜자마자 열기", good == times, f"{good}/{times}")


def long_run(capture: Capture, pid: int, phone: Process) -> None:
    capture.process.wait_for("첫 프레임까지")
    pids = {"clampcam-cli.exe": pid, "카메라 서비스": service_pid()}
    start, before = time.monotonic(), {k: cpu_seconds(p) for k, p in pids.items()}
    time.sleep(capture.seconds - 10)
    span = time.monotonic() - start
    for name, p in pids.items():
        print(f"      {name} CPU: 코어 하나의 {(cpu_seconds(p) - before[name]) / span * 100:.1f}%", flush=True)
    normal(capture, f"{capture.seconds // 60}분 연속", phone)


def normal(capture: Capture, name: str, phone: Process) -> None:
    frames = capture.frames()
    if not frames:
        return
    print("     ", " / ".join(capture.process.lines), flush=True)
    # 첫 0.5초는 카메라가 켜지는 동안이므로 뺌.
    fps = int(m[1]) if (m := re.search(r"지금 형식: \S+@(\d+)", "\n".join(capture.process.lines))) else capture.fps
    frames = [f for f in frames if f[0] > frames[0][0] + 0.5]
    numbers = [n for _, n, _ in frames]
    span = frames[-1][0] - frames[0][0]
    good = [n for n in numbers if n is not None and n < LOOP]
    steps = [(b - a) % LOOP for a, b in zip(good, good[1:])]
    phone_fps = sum(steps) / span
    pause = PAUSES.within(frames[0][0], frames[-1][0])
    # 머신이 멈춘 동안의 프레임은 빠지는 것이 맞음. 나머지는 1000장에 한 장까지 허용.
    skipped, allowed = sum(s - 1 for s in steps if s > 1), max(3, len(frames) // 1000) + int(pause * FPS)
    gap = max(b[0] - a[0] for a, b in zip(frames, frames[1:]))
    # 앱이 받은 시각과, 모의 폰이 그 프레임을 보낸 시각의 차이.
    # 전송이 밀리면 폰은 다음 키프레임으로 건너뛰므로 기준 시각이 바뀜.
    starts = [(int(m[2]) / 1e9, int(m[1]) / 1e9) for l in phone.lines if (m := re.match(r"재생 시작: (\d+), (\d+)부터", l))]
    began = lambda at: max((s for s in starts if s[0] <= at), default=starts[0])[1]
    late = sorted(((at - began(at)) * FPS - n) % LOOP / FPS * 1000 for at, n, _ in frames if n is not None)
    p50, p95 = late[len(late) // 2], late[len(late) * 95 // 100]
    worst = max(abs(a - b) for f in frames for a, b in zip(f[2], [x for c in COLOURS for x in c]))
    check(f"{name} 화면 내용", len(good) == len(frames), f"{len(good)}/{len(frames)}, 색 오차 최대 {worst}")
    check(f"{name} 속도", abs((len(frames) - 1) / span - fps) < 1.5, f"{(len(frames) - 1) / span:.1f}/{fps}fps")
    check(f"{name} 폰 프레임", abs(phone_fps - FPS) < 1 and skipped <= allowed, f"{phone_fps:.1f}fps, 빠짐 {skipped}")
    check(f"{name} 지연", p95 < 100, f"p50 {p50:.0f}ms, p95 {p95:.0f}ms, 가장 긴 간격 {gap * 1000:.0f}ms")
    long = [(a[0], b[0]) for a, b in zip(frames, frames[1:]) if b[0] - a[0] > 0.1]
    for a, b in long:
        machine = PAUSES.within(a, b)
        print(f"      {a - frames[0][0]:.1f}초에 {(b - a) * 1000:.0f}ms 멈춤. 그중 머신 정지 {machine * 1000:.0f}ms", flush=True)


def switch_lens(exe: str, phone: Process, tmp: Path) -> None:
    """앱이 카메라를 쓰는 동안 폰에서 렌즈를 바꿈. 전면은 720p라 영상 크기도 바뀜."""
    capture = Capture(exe, (1920, 1080), 30, 10, tmp)
    capture.process.wait_for("첫 프레임까지")
    time.sleep(1)
    changes = 10
    for _ in range(changes):
        phone.p.stdin.write(b"lens\n")
        phone.p.stdin.flush()
        time.sleep(0.6)
    frames = capture.frames()
    if not frames:
        return
    good = [n for _, n, _ in frames if n is not None and n < LOOP]
    # 렌즈가 바뀌면 영상이 처음부터 다시 나오므로 번호가 줄어듦.
    restarts = sum(b < a for a, b in zip(good, good[1:]))
    gap = max(b[0] - a[0] for a, b in zip(frames, frames[1:]))
    check("렌즈 전환 화면 내용", len(good) == len(frames), f"{len(good)}/{len(frames)}")
    check("렌즈 전환 횟수", restarts >= changes, f"{changes}번 바꾸고 {restarts}번 새로 시작")
    pause = PAUSES.within(frames[0][0], frames[-1][0])
    check("렌즈 전환 중 카메라 유지", gap < 0.3 + pause, f"가장 긴 간격 {gap * 1000:.0f}ms")


def reconnect(exe: str, phone: Process, video: Path, port: str, tmp: Path) -> Process:
    """앱이 카메라를 쓰는 동안 폰이 끊겼다 돌아옴."""
    capture = Capture(exe, (1280, 720), 30, 14, tmp)
    capture.process.wait_for("첫 프레임까지")
    time.sleep(3)
    phone.p.kill()
    cut = time.perf_counter()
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
    check("끊긴 동안에도 카메라 유지", gap < 0.3 + PAUSES.within(frames[0][0], frames[-1][0]), f"가장 긴 간격 {gap * 1000:.0f}ms")
    return phone


def stop_on_phone(exe: str, phone: Process, camera: UserProcess, tmp: Path) -> None:
    """앱이 카메라를 쓰는 동안 폰에서 중지했다가 PC에서 다시 시작함."""
    capture = Capture(exe, (1280, 720), 30, 11, tmp)
    capture.process.wait_for("첫 프레임까지")
    time.sleep(3)
    cut = time.perf_counter()
    phone.p.stdin.write(b"stop\n")
    phone.p.stdin.flush()
    time.sleep(4)
    camera.press_enter()
    kinds = [(at - cut, n is not None) for at, n, _ in capture.frames()]
    notice = [at for at, video in kinds if not video]
    if not notice:
        return check("폰에서 중지", False, "안내 화면이 나오지 않음")
    late = [at for at, video in kinds if video and notice[0] < at < 4]
    back = [at for at, video in kinds if video and at > notice[-1]]
    check("폰에서 중지", notice[0] < 0.5 and not late, f"{notice[0] * 1000:.0f}ms 뒤 안내 화면, 그 뒤 영상 {len(late)}장")
    check("PC에서 다시 시작", len(back) > 45, f"Enter를 누르고 {notice[-1] - 4:.1f}초 뒤, {len(back)}프레임")


if __name__ == "__main__":
    main()
