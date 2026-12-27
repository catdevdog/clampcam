#!/usr/bin/env python3
"""모의 폰과 PC 도구로 Wi-Fi 등록, 연결, 케이블이나 USB 테더링으로 오가는 전환을 확인.

준비: cargo build --release, android에서 ./gradlew :fakephone:installDist, ffmpeg, java
사용: scripts/wifi.py [PC 도구 실행 파일]
"""

import json
import os
import re
import socket
import subprocess
import sys
import tempfile
import threading
import time
from collections.abc import Callable
from pathlib import Path

from interop import PHONE, Pauses, decode, make_video

ROOT = Path(__file__).resolve().parent.parent
PC = str(Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/clampcam-cli").resolve())
SWAPS = 20
state = None
failed = False


def check(name: str, ok: bool, detail: object) -> None:
    global failed
    failed |= not ok
    print(f"{'통과' if ok else '실패'}  {name}: {detail}", flush=True)


class Log:
    """프로그램이 출력한 줄을 모으고, 원하는 줄이 나올 때까지 기다림."""

    def __init__(self, stream) -> None:
        self.lines: list[tuple[float, str]] = []
        self.changed = threading.Condition()
        threading.Thread(target=self.read, args=(stream,), daemon=True).start()

    def read(self, stream) -> None:
        for line in stream:
            with self.changed:
                self.lines.append((time.perf_counter(), line.rstrip()))
                self.changed.notify_all()

    def wait(self, pattern: str, start: int = 0, limit: float = 15) -> tuple[int, re.Match, float]:
        """찾은 줄의 다음 번호, 내용, 시각."""
        until = time.perf_counter() + limit
        with self.changed:
            while True:
                for i in range(start, len(self.lines)):
                    if found := re.search(pattern, self.lines[i][1]):
                        return i + 1, found, self.lines[i][0]
                if not self.changed.wait(until - time.perf_counter()) and time.perf_counter() >= until:
                    sys.exit(f"'{pattern}'이(가) 나오지 않음:\n{self.text()}")

    def text(self) -> str:
        return "\n".join(l for _, l in self.lines[-30:])


class Cable:
    """adb와 USB 케이블을 흉내 냄."""

    def __init__(self, folder: Path, phone_port: int) -> None:
        self.phone_port = phone_port
        self.plugged = folder / "plugged"
        self.links: list[socket.socket] = []
        self.server = socket.create_server(("127.0.0.1", 0))
        threading.Thread(target=self.accept, daemon=True).start()
        script = folder / "adb.py"
        script.write_text(
            "import pathlib, sys\n"
            f"on = pathlib.Path({str(self.plugged)!r}).exists()\n"
            "a = sys.argv[1:]\n"
            "if a[:1] == ['devices']:\n"
            "    print('List of devices attached')\n"
            "    if on: print('FAKE1 device product:x model:Fake_Phone')\n"
            "elif 'forward' in a and '--remove' not in a:\n"
            f"    print({self.server.getsockname()[1]}) if on else sys.exit('error: device not found')\n",
            encoding="utf-8",
        )
        if os.name == "nt":
            self.adb = folder / "adb.bat"
            self.adb.write_text(f'@"{sys.executable}" "{script}" %*\n', encoding="utf-8")
        else:
            self.adb = folder / "adb"
            self.adb.write_text(f'#!/bin/sh\nexec "{sys.executable}" "{script}" "$@"\n')
            self.adb.chmod(0o755)

    def accept(self) -> None:
        while True:
            pc, _ = self.server.accept()
            phone = socket.create_connection(("127.0.0.1", self.phone_port))
            for s in (pc, phone):
                s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            self.links += [pc, phone]
            for a, b in ((pc, phone), (phone, pc)):
                threading.Thread(target=self.copy, args=(a, b), daemon=True).start()

    @staticmethod
    def copy(a: socket.socket, b: socket.socket) -> None:
        try:
            while data := a.recv(65536):
                b.sendall(data)
        except OSError:
            pass
        for s in (a, b):
            try:
                s.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass

    def plug(self) -> None:
        self.plugged.touch()

    def unplug(self) -> None:
        self.plugged.unlink()
        links, self.links = self.links, []
        for s in links:
            try:
                s.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass


class Tether:
    """폰이 USB 테더링으로 연결됐을 때 생기는 주소를 흉내 냄."""

    def __init__(self, phone_port: int) -> None:
        self.phone_port = phone_port
        self.links: list[socket.socket] = []
        self.server = socket.create_server(("127.0.0.1", 0))
        self.port = self.server.getsockname()[1]
        self.on = False
        threading.Thread(target=self.accept, daemon=True).start()

    def accept(self) -> None:
        while True:
            pc, _ = self.server.accept()
            if not self.on:
                pc.close()
                continue
            phone = socket.create_connection(("127.0.0.1", self.phone_port))
            for s in (pc, phone):
                s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            self.links += [pc, phone]
            for a, b in ((pc, phone), (phone, pc)):
                threading.Thread(target=Cable.copy, args=(a, b), daemon=True).start()

    def plug(self) -> None:
        self.on = True

    def unplug(self) -> None:
        self.on = False
        links, self.links = self.links, []
        for s in links:
            try:
                s.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass


def qr_image(drawn: str) -> bytes:
    """터미널에 나온 QR 코드를 카메라로 찍은 것처럼 그림으로 만듦."""
    tops = {"█": (1, 1), "▀": (1, 0), "▄": (0, 1), " ": (0, 0)}
    rows = []
    for line in drawn.splitlines():
        cells = [tops[c] for c in line]
        rows += [[top for top, _ in cells], [bottom for _, bottom in cells]]
    scale, margin = 6, 40
    width = len(rows[0]) * scale + margin * 2
    dark = bytes([40]) * width
    pixels = [dark] * margin
    for row in rows:
        line = bytes([40]) * margin + b"".join(bytes([225 if c else 30]) * scale for c in row) + bytes([40]) * margin
        pixels += [line] * scale
    pixels += [dark] * margin
    return f"P5 {width} {len(pixels)} 255\n".encode() + b"".join(pixels)


def main() -> None:
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        folder = Path(tmp)
        video = folder / "in.h264"
        make_video(video)
        phone = subprocess.Popen([*PHONE, video, "0"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding="utf-8")
        log = Log(phone.stdout)

        def tell(line: str) -> None:
            phone.stdin.write(line + "\n")
            phone.stdin.flush()

        cable = Cable(folder, int(log.wait(r"대기 중: (\d+)")[1][1]))
        env = {**os.environ, "CLAMPCAM_HOME": str(folder / "pc"), "CLAMPCAM_ADB": str(cable.adb)}

        def run(*args: str, **kwargs) -> subprocess.CompletedProcess:
            return subprocess.run([PC, *args], env=env, capture_output=True, encoding="utf-8", timeout=30, **kwargs)

        try:
            # 등록
            none = run("receive", "--wifi")
            check("등록 전 안내", none.returncode != 0 and "clampcam-cli pair" in none.stderr, none.stderr.splitlines()[-1])
            ok, took = register(env, folder, log, tell)
            check("QR 코드로 등록", ok, f"스캔 뒤 {took:.1f}초")

            # Wi-Fi
            out = folder / "out.h264"
            began = time.perf_counter()
            wifi = run("receive", "--wifi", "--seconds", "5", "--out", str(out))
            frames, errors = decode(out)
            check("Wi-Fi 수신", "Wi-Fi로 연결됨" in wifi.stderr and frames >= 130, f"{frames}프레임")
            check("Wi-Fi 화면 깨짐", not errors, errors.strip()[:200] or "없음")
            latency = max(int(m) for m in re.findall(r"p95 (\d+)ms", wifi.stderr))
            check("Wi-Fi 전송 지연 p95", latency <= 60, f"{latency}ms")

            # 등록하지 않은 PC가 폰의 주소를 알아도 접속할 수 없음.
            other = folder / "other"
            other.mkdir()
            (other / "phones.json").write_bytes((folder / "pc/phones.json").read_bytes())
            stranger = subprocess.run(
                [PC, "receive", "--wifi"], env={**env, "CLAMPCAM_HOME": str(other)}, capture_output=True, encoding="utf-8"
            )
            check("등록하지 않은 PC 거부", "등록되어 있지 않습니다" in stranger.stderr, stranger.stderr.splitlines()[0])

            swap("케이블", cable, "USB로", SWAPS, env, folder)

            # USB 테더링
            _, port, _ = log.wait(r"Wi-Fi 대기 중: \S+:(\d+)")
            tether = Tether(int(port[1]))
            tethered = {**env, "CLAMPCAM_TETHER": f"127.0.0.1:{tether.port}"}
            swap("테더링", tether, "USB 테더링으로", 5, tethered, folder)
            saved = json.loads((folder / "pc/phones.json").read_text(encoding="utf-8"))[0]["addr"]
            check("Wi-Fi 주소를 테더링 주소로 덮지 않음", not saved.endswith(f":{tether.port}"), "유지")

            # 처음 쓰는 PC를 테더링으로 등록
            tether.plug()
            new = {**tethered, "CLAMPCAM_HOME": str(folder / "new")}
            ok, took = register(new, folder, log, tell)
            check("테더링으로 등록", ok, f"스캔 뒤 {took:.1f}초")
            saved = json.loads((folder / "new/phones.json").read_text(encoding="utf-8"))[0]["addr"]
            check("테더링 주소를 저장하지 않음", not (saved or "").endswith(f":{tether.port}"), saved or "주소 없음")
            tether.unplug()

            seen = len(log.lines)
            tell("forget")
            log.wait("등록한 PC 0대", seen)
            gone = run("receive", "--wifi")
            check("폰에서 등록을 지운 뒤 거부", "clampcam-cli pair" in gone.stderr, gone.stderr.splitlines()[0])
        finally:
            phone.kill()
    sys.exit(failed)


def register(env: dict, folder: Path, log: Log, tell: Callable[[str], None]) -> tuple[bool, float]:
    """PC가 보여 준 QR 코드를 폰으로 읽어 등록. 성공했는지와 스캔한 뒤 걸린 시간."""
    pair = subprocess.Popen(
        [PC, "pair", "--seconds", "30"], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, encoding="utf-8"
    )
    image = folder / "qr.pgm"
    # QR 코드는 한 번에 나오고, 안내는 표준 오류로 나옴.
    pair_log = Log(pair.stderr)
    pair_log.wait("QR 코드 스캔")
    if os.name != "nt":
        os.set_blocking(pair.stdout.fileno(), False)
    image.write_bytes(qr_image(os.read(pair.stdout.fileno(), 65536).decode("utf-8")))
    began = time.perf_counter()
    seen = len(log.lines)
    tell(f"scan {image}")
    log.wait("QR 코드: 읽음", seen)
    _, _, done = pair_log.wait("등록했습니다", limit=30)
    return pair.wait(5) == 0, done - began


def swap(kind: str, cable: Cable | Tether, usb: str, count: int, env: dict, folder: Path, limit: float = 1) -> None:
    """받는 동안 케이블이나 테더링을 끊고 잇기를 반복하며, 영상이 멈춘 시간을 잼."""
    cable.plug()
    pauses = Pauses()
    pc = subprocess.Popen([PC, "receive", "--out", "-"], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    arrivals: list[float] = []
    out = folder / "swap.h264"

    def save() -> None:
        with out.open("wb") as f:
            while chunk := pc.stdout.read1(1 << 20):
                arrivals.append(time.perf_counter())
                f.write(chunk)

    threading.Thread(target=save, daemon=True).start()
    log = Log(io_text(pc.stderr))
    seen, _, _ = log.wait(f"{usb} 연결됨")
    log.wait("송출 중", seen)
    time.sleep(1)
    gaps: dict[str, list[float]] = {"끊을 때": [], "이을 때": []}
    for _ in range(count):
        for name, act, path in (("끊을 때", cable.unplug, "Wi-Fi로"), ("이을 때", cable.plug, usb)):
            began = time.perf_counter()
            act()
            if state:
                while time.perf_counter() - began < 1.3 and not any(f"{path} 연결됨" in l for _, l in log.lines[seen:]):
                    time.sleep(0.01)
                if not any(f"{path} 연결됨" in l for _, l in log.lines[seen:]):
                    print(f"진단 {name} 1.3초 동안 연결 안 됨\n멈춘 순간:", state()[-30000:], flush=True)
            seen, _, _ = log.wait(f"{path} 연결됨", seen)
            time.sleep(0.6)
            times = [began, *(t for t in list(arrivals) if t >= began - 0.05), time.perf_counter()]
            gap, start = max((b - a, a) for a, b in zip(times, times[1:]))
            gaps[name].append(gap - pauses.within(start, start + gap))
    alive = pc.poll() is None
    pc.kill()
    pc.wait()
    cable.unplug()
    for name, found in gaps.items():
        found.sort()
        middle = found[len(found) // 2]
        check(f"{kind} {name} 멈춤", found[-1] <= limit, f"{len(found)}번, 가운데 {middle * 1000:.0f}ms, 최대 {found[-1] * 1000:.0f}ms")
    frames, errors = decode(out)
    check(f"{kind} 전환하는 동안 수신 유지", alive, f"{frames}프레임")
    # 끊긴 순간의 프레임은 잘렸을 수 있지만, 그 뒤는 키프레임부터 다시 시작함.
    check(f"{kind} 전환 뒤 화면 깨짐", not errors, errors.strip()[:300] or "없음")


def io_text(stream):
    import io

    return io.TextIOWrapper(stream, encoding="utf-8")


if __name__ == "__main__":
    main()
