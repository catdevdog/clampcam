#!/usr/bin/env python3
"""폰이나 에뮬레이터에서 전면과 후면 카메라를 계속 바꾸며 앱이 종료되지 않는지 확인.

준비: 앱을 설치한 기기 하나를 adb로 연결
사용: scripts/lens.py [전환 횟수]
"""

import json
import random
import re
import socket
import struct
import subprocess
import sys
import threading
import time

APP = "app.clampcam"
HELLO, CONTROL, VIDEO, PING, ACK = 1, 2, 4, 5, 8
KEYFRAME = 1


def adb(*args: str) -> str:
    return subprocess.run(["adb", *args], capture_output=True, text=True, timeout=60).stdout.strip()


def open_app() -> None:
    adb("shell", "input", "keyevent", "KEYCODE_WAKEUP")
    adb("shell", "wm", "dismiss-keyguard")
    adb("shell", "am", "start", "-W", "-n", f"{APP}/.MainActivity")


class Phone:
    """PC 역할의 연결 하나."""

    def __init__(self, port: int) -> None:
        self.socket = socket.create_connection(("127.0.0.1", port), 5)
        self.socket.settimeout(10)
        self.lock, self.changed = threading.Lock(), threading.Condition()
        self.lens, self.reason, self.keyframes, self.frames, self.closed = None, None, 0, 0, False
        self.send(HELLO, {"protocol": 1, "role": "pc", "name": "렌즈 시험", "app": "0"})
        kind, _, body = self.read()
        if kind != HELLO:
            raise OSError("HELLO가 아님")
        self.hello = json.loads(body)
        threading.Thread(target=self.receive, daemon=True).start()
        threading.Thread(target=self.ping, daemon=True).start()

    def send(self, kind: int, body: dict | bytes) -> None:
        data = body if isinstance(body, bytes) else json.dumps(body).encode()
        with self.lock:
            self.socket.sendall(struct.pack(">BBHI", kind, 0, 0, len(data)) + data)

    def exactly(self, size: int) -> bytes:
        data = b""
        while len(data) < size:
            part = self.socket.recv(size - len(data))
            if not part:
                raise OSError("연결 끊김")
            data += part
        return data

    def read(self) -> tuple[int, int, bytes]:
        kind, flags, _, size = struct.unpack(">BBHI", self.exactly(8))
        return kind, flags, self.exactly(size)

    def receive(self) -> None:
        try:
            while True:
                kind, flags, body = self.read()
                if kind == VIDEO:
                    self.send(ACK, body[:8])
                with self.changed:
                    if kind == VIDEO:
                        self.frames += 1
                        self.keyframes += flags & KEYFRAME
                    elif kind == CONTROL:
                        state = json.loads(body)
                        self.lens = state["lens"] if state["streaming"] else None
                        self.reason, self.keyframes, self.frames = state.get("reason"), 0, 0
                    self.changed.notify_all()
        except OSError:
            with self.changed:
                self.closed = True
                self.changed.notify_all()

    def ping(self) -> None:
        try:
            while True:
                self.send(PING, struct.pack(">Q", time.monotonic_ns() // 1000))
                time.sleep(1)
        except OSError:
            pass

    def start(self, lens: str) -> None:
        self.send(CONTROL, {"t": "start", "lens": lens, "width": 1920, "height": 1080, "fps": 30, "bitrate": 8000000})

    def wait(self, lens: str) -> str | None:
        """그 렌즈의 영상이 나올 때까지 기다림. 안 되면 이유."""
        with self.changed:
            self.changed.wait_for(lambda: self.closed or self.reason or (self.lens == lens and self.keyframes), 15)
            if self.closed:
                return "연결 끊김"
            if self.reason:
                return self.reason
            return None if self.lens == lens and self.keyframes else "15초 동안 영상 없음"


def connect(port: int) -> Phone:
    """앱이 닫혀 있으면 열고 연결함."""
    for _ in range(20):
        try:
            return Phone(port)
        except OSError:
            open_app()
            time.sleep(1)
    sys.exit("앱에 연결할 수 없음\n" + adb("logcat", "-d", "-t", "80"))


def main() -> None:
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 100
    random.seed(1)
    adb("logcat", "-b", "all", "-c")
    adb("shell", "pm", "grant", APP, "android.permission.CAMERA")
    open_app()
    port = int(adb("forward", "tcp:0", "localabstract:clampcam"))
    phone = connect(port)
    lenses = [l["id"] for l in phone.hello["lenses"]]
    print("기기:", phone.hello["name"], adb("shell", "getprop", "ro.build.version.release"), json.dumps(phone.hello["lenses"]))
    if len(lenses) < 2:
        sys.exit("카메라가 하나뿐이라 시험할 수 없음")

    crashes, problems, times = 0, [], []
    pid = adb("shell", "pidof", APP)
    for i in range(count):
        lens = lenses[i % 2]
        began = time.monotonic()
        try:
            # 다섯 번에 한 번은 버튼을 연달아 누른 것처럼 기다리지 않고 바꿈.
            if i % 5 == 4:
                for quick in (lens, lenses[(i + 1) % 2]):
                    phone.start(quick)
                    time.sleep(random.uniform(0, 0.15))
            # 송출을 껐다 켤 때도 카메라를 닫음.
            if i % 5 == 2:
                phone.send(CONTROL, {"t": "stop"})
                time.sleep(random.uniform(0, 0.3))
            phone.start(lens)
            time.sleep(0.01)
            problem = phone.wait(lens)
        except OSError:
            problem = "연결 끊김"
        if problem:
            now = adb("shell", "pidof", APP)
            crashed = now != pid
            crashes += crashed
            problems.append(f"{i + 1}번째 ({lens}): {problem}" + (", 앱 종료됨" if crashed else ""))
            phone.socket.close()
            time.sleep(1)
            phone = connect(port)
            pid = adb("shell", "pidof", APP)
        else:
            times.append(time.monotonic() - began)
        # 프레임이 오는 여러 시점에 바꾸도록 간격을 흩뜨림.
        time.sleep(random.uniform(0, 0.4))

    final = adb("shell", "pidof", APP)
    log = adb("logcat", "-b", "crash", "-d")
    reasons = re.findall(r"(?:FATAL EXCEPTION|Fatal signal|java\.lang\.\S+Exception|signal \d+)[^\n]*", log)
    times.sort()
    print("\n".join("      " + p for p in problems))
    if times:
        print(f"      전환 시간: p50 {times[len(times) // 2]:.2f}초, 최대 {times[-1]:.2f}초")
    ok = not crashes and final == pid and not problems and not reasons
    print(f"{'통과' if ok else '실패'}  렌즈 전환: {count}번 중 앱 종료 {crashes}번, 영상이 나오지 않음 {len(problems) - crashes}번")
    if reasons:
        print("종료 기록:", *sorted(set(reasons)), sep="\n  ")
        print(log[:6000])
    adb("forward", "--remove", f"tcp:{port}")
    sys.exit(not ok)


if __name__ == "__main__":
    main()
