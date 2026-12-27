#!/usr/bin/env python3
"""실제 창 앱을 사람처럼 눌러 가며, 다른 앱의 카메라에 나오는 화면까지 확인. Windows 11 전용.

준비: vcam.py의 준비 항목, pip install playwright, 카메라는 등록하지 않은 상태, 관리자 권한 터미널
사용: scripts/app.py <clampcam.exe> <capture.exe> [화면 그림을 둘 폴더]
"""

import ctypes
import os
import re
import subprocess
import sys
import tempfile
import time
import winreg
from pathlib import Path

from playwright.sync_api import Page, expect, sync_playwright

import vcam
from interop import PHONE
from vcam import COLOURS, Capture, Process, UserProcess, check, cpu_seconds, make_video
from wifi import Cable

DEBUG_PORT = 9222
# 관리자로 실행한 앱의 WebView2는 환경 변수로 준 인자를 무시함.
POLICY = r"SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments"
CLASS = r"SOFTWARE\Classes\CLSID\{97209321-BB20-48C2-A2E9-C74DBBB23EA4}"
TEXT = {
    "en": {
        "add_title": "Add the camera to Windows", "add": "Add camera", "connect": "Connect your phone",
        "live": "Live", "usb": "Connected over USB", "wifi": "Connected over Wi-Fi", "front": "Front",
        "mirror": "Mirror", "stop": "Stop", "start": "Go live", "zoom": "Zoom", "again": "Start again",
        "settings": "Settings", "remove": "Remove", "not_added": "Not added", "quit": "Quit", "keep": "Stay live",
        "stopped": "Stopped on the phone", "off": "Not live",
    },
    "ko": {
        "add_title": "카메라를 Windows에 등록하세요", "add": "카메라 등록", "connect": "폰을 연결하세요",
        "live": "송출 중", "usb": "USB로 연결됨", "wifi": "Wi-Fi로 연결됨", "front": "전면",
        "mirror": "좌우 반전", "stop": "송출 중지", "start": "송출 시작", "zoom": "줌", "again": "다시 시작",
        "settings": "설정", "remove": "등록 해제", "not_added": "등록되지 않음", "quit": "끝내기", "keep": "계속 송출",
        "stopped": "폰에서 중지함", "off": "송출 꺼짐",
    },
}  # fmt: skip


class App:
    """창 앱과, 그 화면을 조작하는 손."""

    def __init__(self, playwright, exe: Path, tmp: Path, shots: Path, as_user: bool) -> None:
        self.tmp, self.shots = tmp, shots
        os.environ["WEBVIEW2_USER_DATA_FOLDER"] = str(tmp / ("web-user" if as_user else "web-admin"))
        if as_user:
            self.process = UserProcess([exe], tmp)
            self.pid = self.process.pid
        else:
            self.process = Process([exe])
            self.pid = self.process.p.pid
        until = time.monotonic() + 40
        while True:
            try:
                self.browser = playwright.chromium.connect_over_cdp(f"http://127.0.0.1:{DEBUG_PORT}")
                self.page: Page = self.browser.contexts[0].pages[0]
                break
            except Exception as e:
                if time.monotonic() > until:
                    log = tmp / "home/log.txt"
                    sys.exit(f"창 앱에 연결할 수 없음: {e}\n{log.read_text(encoding='utf-8') if log.exists() else ''}")
                time.sleep(0.3)
        self.page.set_default_timeout(15_000)
        self.page.locator("header").wait_for()
        self.t = TEXT[self.page.evaluate("document.documentElement.lang")]

    def button(self, name: str):
        return self.page.get_by_role("button", name=self.t[name], exact=True)

    def heading(self, name: str):
        return self.page.get_by_role("heading", name=self.t[name])

    def status(self, name: str, limit: float = 15) -> None:
        expect(self.page.locator(".tally")).to_contain_text(self.t[name], timeout=limit * 1000)

    def path(self, name: str, limit: float = 15) -> None:
        expect(self.page.locator(".facts")).to_contain_text(self.t[name], timeout=limit * 1000)

    def canvas(self, width: int, limit: float = 15) -> None:
        """미리보기가 이 너비로 재생될 때까지 기다림. 앱의 보안 정책 때문에 wait_for_function은 쓸 수 없음."""
        until = time.monotonic() + limit
        while (now := self.page.evaluate("document.querySelector('canvas')?.width")) != width:
            if time.monotonic() > until:
                raise TimeoutError(f"미리보기 너비가 {width}이 아니라 {now}")
            time.sleep(0.05)

    def shot(self, name: str) -> None:
        self.page.screenshot(path=self.shots / f"{name}.png")

    def ask_to_close(self) -> None:
        window = ctypes.windll.user32.FindWindowW(None, "Clampcam")
        ctypes.windll.user32.PostMessageW(window, 0x10, 0, 0)

    def running(self) -> bool:
        out = subprocess.run(["tasklist", "/fi", f"pid eq {self.pid}"], capture_output=True, text=True).stdout
        return str(self.pid) in out

    def ended(self, limit: float) -> float | None:
        """끝날 때까지 걸린 시간."""
        began = time.monotonic()
        while time.monotonic() - began < limit:
            if not self.running():
                return time.monotonic() - began
            time.sleep(0.1)
        return None


def qr_photo(path: str, size: int) -> bytes:
    """화면의 QR 코드를 폰으로 찍은 그림."""
    dark = {(int(x) + i, int(y)) for x, y, n in re.findall(r"M(\d+) (\d+)h(\d+)", path) for i in range(int(n))}
    scale, quiet, table = 6, 4, 40
    rows = []
    for y in range(-quiet, size + quiet):
        row = b"".join(bytes([30 if (x, y) in dark else 225]) * scale for x in range(-quiet, size + quiet))
        rows += [bytes([70]) * table + row + bytes([70]) * table] * scale
    edge = [bytes([70]) * len(rows[0])] * table
    pixels = edge + rows + edge
    return f"P5 {len(pixels[0])} {len(pixels)} 255\n".encode() + b"".join(pixels)


def seen(capture: Capture) -> list[tuple[float, str]]:
    """다른 앱이 받은 화면의 종류가 바뀐 순서."""
    flat = [v for c in COLOURS for v in c]
    mirrored = [v for c in reversed(COLOURS) for v in c]
    kinds: list[tuple[float, str]] = []
    frames = capture.frames()
    for at, _, colours in frames:
        # 첫 0.5초는 카메라가 켜지는 동안이므로 뺌.
        if at < frames[0][0] + 0.5:
            continue
        near = lambda want: all(abs(a - b) <= 6 for a, b in zip(colours, want))
        kind = "그대로" if near(flat) else "반전" if near(mirrored) else "안내"
        if not kinds or kinds[-1][1] != kind:
            kinds.append((at, kind))
    return kinds


def registered() -> bool:
    try:
        winreg.CloseKey(winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, CLASS))
        return True
    except FileNotFoundError:
        return False


def register(app: App) -> None:
    app.heading("add_title").wait_for()
    app.shot("1-register")
    app.button("add").click()
    app.heading("connect").wait_for()
    check("버튼으로 카메라 등록", registered(), "연결 화면으로 넘어감")
    app.ask_to_close()
    took = app.ended(6)
    check("송출하지 않을 때는 바로 닫힘", took is not None, f"{took or 6:.1f}초")


def use(app: App, phone: Process, cable: Cable, capture_exe: str, tmp: Path) -> None:
    page = app.page

    def tell(line: str) -> None:
        phone.p.stdin.write(line.encode() + b"\n")
        phone.p.stdin.flush()

    # 화면의 QR 코드를 폰으로 찍음
    app.heading("connect").wait_for()
    code = page.locator(".code svg")
    code.wait_for()
    size = int(code.get_attribute("viewBox").split()[2]) - 8
    photo = tmp / "qr.pgm"
    photo.write_bytes(qr_photo(code.locator("path").get_attribute("d"), size))
    app.shot("2-connect")
    began = time.monotonic()
    tell(f"scan {photo}")
    phone.wait_for("QR 코드: 읽음")
    app.status("live", 30)
    app.path("wifi")
    check("QR 코드로 등록하고 바로 송출", True, f"{time.monotonic() - began:.1f}초")

    # 미리보기가 실제로 재생됨
    app.canvas(1920)
    pixel = "(x) => { const c = document.querySelector('canvas'); return [...c.getContext('2d').getImageData(c.width * x, c.height * 0.7, 1, 1).data].slice(0, 3) }"
    reds = [page.evaluate(pixel, x) for x in (0.12, 0.38)]
    check("미리보기 재생", reds[0][0] > reds[0][2] + 80 and reds[1][1] > 120, f"색 {reds}")
    app.shot("3-live-wifi")

    battery = page.locator(".battery")
    expect(battery).to_have_text("76%")
    began = time.monotonic()
    cable.plug()
    app.path("usb")
    check("송출 중 케이블로 전환", True, f"{time.monotonic() - began:.1f}초")
    expect(battery).to_have_text("76%", timeout=1)
    tell("battery 75")
    expect(battery).to_have_text("75%")
    check("폰 배터리 표시", True, battery.get_attribute("aria-label"))

    # 다른 앱이 카메라를 쓰는 동안 눌러 봄
    capture = Capture(capture_exe, (1920, 1080), 30, 13, tmp)
    capture.process.wait_for("첫 프레임까지")
    time.sleep(2)
    for name in ("mirror", "mirror", "stop"):
        app.button(name).click()
        time.sleep(2)
    app.status("off")
    app.shot("4-off")
    app.button("start").click()
    app.status("live")
    kinds = seen(capture)
    order = [k for _, k in kinds]
    check("다른 앱에 나온 화면", order == ["그대로", "반전", "그대로", "안내", "그대로"], " → ".join(order))

    # 원격 조작
    zoom = page.get_by_role("slider", name=app.t["zoom"])
    zoom.focus()
    for _ in range(20):
        page.keyboard.press("ArrowRight")
    found = phone.wait_for(r"Set\(zoom=(1\.1[0-9]+)")
    check("줌이 폰에 전달됨", True, f"{float(found[1]):.2f}배, 화면 {zoom.get_attribute('aria-valuetext')}")
    app.button("front").click()
    phone.wait_for(r"State\(streaming=true, lens=front")
    app.canvas(1280)
    check("렌즈를 바꾸면 미리보기도 바뀜", True, "1920 → 1280")
    app.shot("5-front")

    # CPU. 기준 없이 기록만 함.
    before, start = cpu_seconds(app.pid), time.monotonic()
    time.sleep(5)
    print(f"      창 앱 CPU: 코어 하나의 {(cpu_seconds(app.pid) - before) / (time.monotonic() - start) * 100:.1f}%", flush=True)

    tell("stop")
    app.status("stopped")
    app.button("again").click()
    app.status("live")
    check("폰에서 중지한 뒤 PC에서 다시 시작", True, "됨")

    # 닫기
    app.ask_to_close()
    app.button("keep").click()
    app.status("live")
    app.ask_to_close()
    app.button("quit").wait_for()
    app.shot("6-quit")
    app.button("quit").click()
    took = app.ended(8)
    check("물어본 뒤 끝냄", took is not None, f"{took or 8:.1f}초")
    after = Process([capture_exe, "1920", "1080", "30", "1", tmp / "after.txt"])
    after.finish(20)
    check("끝내면 카메라 목록에서 사라짐", any("Clampcam이 없음" in l for l in after.lines), " / ".join(after.lines))


def remove(app: App) -> None:
    app.button("settings").click()
    app.shot("7-settings")
    app.button("remove").click()
    app.page.get_by_text(app.t["not_added"], exact=True).wait_for()
    check("설정에서 카메라 등록 해제", not registered(), "레지스트리에서도 지워짐")
    app.ask_to_close()
    app.ended(6)


def main() -> None:
    exe, capture_exe = Path(sys.argv[1]).resolve(), sys.argv[2]
    shots = Path(sys.argv[3] if len(sys.argv) > 3 else "app-shots")
    shots.mkdir(exist_ok=True)
    if registered():
        sys.exit("먼저 clampcam-cli uninstall을 실행하세요.")
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder, sync_playwright() as playwright:
        tmp = Path(folder)
        back, front = tmp / "back.h264", tmp / "front.h264"
        make_video(back, 1920, 1080)
        make_video(front, 1280, 720)
        phone = Process([*PHONE, back, "0", front])
        cable = Cable(tmp, int(phone.wait_for(r"대기 중: (\d+)")[1]))
        os.environ["CLAMPCAM_HOME"] = str(tmp / "home")
        os.environ["CLAMPCAM_ADB"] = str(cable.adb)
        with winreg.CreateKey(winreg.HKEY_LOCAL_MACHINE, POLICY) as key:
            winreg.SetValueEx(key, exe.name, 0, winreg.REG_SZ, f"--remote-debugging-port={DEBUG_PORT}")
        app = None
        try:
            # 관리자 권한을 묻는 창은 누를 수 없으므로 등록과 해제만 관리자로 실행함.
            register(app := App(playwright, exe, tmp, shots, as_user=False))
            (tmp / "home/log.txt").unlink(missing_ok=True)
            use(app := App(playwright, exe, tmp, shots, as_user=True), phone, cable, capture_exe, tmp)
            print("앱의 기록:", (tmp / "home/log.txt").read_text(encoding="utf-8"), sep="\n", flush=True)
            (tmp / "home/log.txt").unlink(missing_ok=True)
            remove(app := App(playwright, exe, tmp, shots, as_user=False))
        except Exception:
            if app and app.running():
                app.shot("failed")
            log = tmp / "home/log.txt"
            print("앱의 기록:", log.read_text(encoding="utf-8") if log.exists() else "없음", sep="\n", flush=True)
            print("폰 출력:", *phone.lines[-15:], sep="\n  ", flush=True)
            raise
        finally:
            with winreg.CreateKey(winreg.HKEY_LOCAL_MACHINE, POLICY) as key:
                winreg.DeleteValue(key, exe.name)
            if app and app.running():
                subprocess.run(["taskkill", "/f", "/pid", str(app.pid)], stdout=subprocess.DEVNULL)
            phone.p.kill()
    sys.exit(vcam.failed)


if __name__ == "__main__":
    main()
