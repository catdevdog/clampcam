#!/usr/bin/env python3
"""모의 폰(Kotlin)과 PC 도구(Rust)를 실제로 연결해 확인.

준비: cargo build --release, android에서 ./gradlew :fakephone:installDist, ffmpeg, java
사용: scripts/interop.py [PC 도구 실행 명령]
"""

import re
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# 실행 스크립트를 거치지 않고 바로 실행해야 Windows에서도 끝낼 수 있음.
PHONE = [
    "java",
    "-Dfile.encoding=UTF-8",
    "-Dstdout.encoding=UTF-8",
    "-cp",
    str(ROOT / "android/fakephone/build/install/fakephone/lib/*"),
    "app.clampcam.fakephone.MainKt",
]
PC = sys.argv[1:] or [ROOT / "target/release/clampcam-cli"]
SECONDS = 8


class Pauses:
    """시험 머신 자체가 멈춘 시간. 가상 머신은 가끔 통째로 멈춤."""

    def __init__(self) -> None:
        self.found: list[tuple[float, float]] = []
        threading.Thread(target=self.watch, daemon=True).start()

    def watch(self) -> None:
        last = time.perf_counter()
        while True:
            time.sleep(0.01)
            now = time.perf_counter()
            if now - last > 0.06:
                self.found.append((last, now))
            last = now

    def within(self, start: float, end: float) -> float:
        return sum(b - a for a, b in self.found if a < end and b > start)


def make_video(path: Path) -> None:
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=1920x1080:r=30:d=6"]
        + ["-vf", "noise=alls=12:allf=t", "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p"]
        + ["-b:v", "8M", "-maxrate", "8M", "-bufsize", "1M", "-x264-params", "aud=1:bframes=0:keyint=60:scenecut=0"]
        + ["-f", "h264", str(path)],
        check=True,
    )


def decode(path: Path) -> tuple[int, str]:
    """디코딩된 프레임 수와 오류 메시지."""
    run = subprocess.run(
        ["ffmpeg", "-v", "error", "-f", "h264", "-i", str(path), "-f", "framemd5", "-"],
        capture_output=True,
        encoding="utf-8",
        errors="replace",
    )
    return sum(1 for l in run.stdout.splitlines() if not l.startswith("#")), run.stderr


def receive(port: int, out: Path, limit_mbps: float | None) -> list[str]:
    """받은 영상을 저장. limit_mbps를 주면 그 속도로만 읽어 느린 회선을 흉내 냄."""
    args = [*PC, "receive", "--addr", f"127.0.0.1:{port}", "--seconds", str(SECONDS), "--out", "-"]
    p = subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    log: list[str] = []
    reader = threading.Thread(target=lambda: log.extend(l.decode() for l in p.stderr))
    reader.start()
    began, total = time.monotonic(), 0
    with out.open("wb") as f:
        while chunk := p.stdout.read1(16384):
            f.write(chunk)
            total += len(chunk)
            if limit_mbps:
                ahead = total * 8 / (limit_mbps * 1e6) - (time.monotonic() - began)
                if ahead > 0:
                    time.sleep(ahead)
    p.wait()
    reader.join()
    if p.returncode != 0:
        sys.exit(f"PC 도구 실패:\n{''.join(log)}")
    return log


def p95(log: list[str]) -> int:
    found = [int(m[1]) for l in log if (m := re.search(r"p95 (\d+)ms", l))]
    if not found:
        sys.exit(f"지연 측정값이 없음:\n{''.join(log)}")
    return max(found)


def main() -> None:
    failed = False

    def check(name: str, ok: bool, detail: str) -> None:
        nonlocal failed
        failed |= not ok
        print(f"{'통과' if ok else '실패'}  {name}: {detail}")

    with tempfile.TemporaryDirectory() as tmp:
        video, out = Path(tmp) / "in.h264", Path(tmp) / "out.h264"
        make_video(video)
        phone = subprocess.Popen([*PHONE, video, "0"], stdout=subprocess.PIPE, encoding="utf-8")
        try:
            port = next(int(m[1]) for l in phone.stdout if (m := re.search(r"대기 중: (\d+)", l)))
            summary = lambda: next(l.strip() for l in phone.stdout if "연결 끝남" in l)

            pauses, began = Pauses(), time.perf_counter()
            log = receive(port, out, None)
            frames, errors = decode(out)
            worst = p95(log)
            pause = int(pauses.within(began, time.perf_counter()) * 1000)
            check("정상 회선, 프레임 수", abs(frames - SECONDS * 30) <= 5, f"{frames}/{SECONDS * 30}")
            check("정상 회선, 화면 깨짐", not errors, errors.strip()[:200] or "없음")
            check("정상 회선, 전송 지연 p95", worst <= 20 + pause, f"{worst}ms, 시험 머신 정지 {pause}ms")
            check("폰 배터리", any("배터리 76%" in l for l in log), "76%")
            print("     ", summary())

            log = receive(port, out, 3.0)
            frames, errors = decode(out)
            worst = p95(log)
            check("3Mbps 회선, 화면 깨짐", not errors, errors.strip()[:200] or "없음")
            check("3Mbps 회선, 송출 유지", frames >= SECONDS * 5, f"{frames}프레임")
            # 막힌 채 쌓이면 수 초까지 늘어남.
            check("3Mbps 회선, 전송 지연 p95", worst <= 600, f"{worst}ms")
            print("     ", summary())
        finally:
            phone.kill()
    sys.exit(failed)


if __name__ == "__main__":
    main()
