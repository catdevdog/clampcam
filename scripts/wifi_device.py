#!/usr/bin/env python3
"""폰이나 에뮬레이터의 앱을 QR 코드로 등록하고, Wi-Fi 연결과 케이블 전환을 확인.

준비: 앱을 설치한 기기 하나를 adb로 연결, cargo build --release, ffmpeg.
      기기의 후면 카메라에 파일의 내용(1280x720 YUYV 한 장)이 보여야 함.
      에뮬레이터는 가상 웹캠을 씀. 자동 빌드 설정 참고.
사용: scripts/wifi_device.py <PC 도구> <카메라가 보는 화면.yuv>
"""

import os
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from interop import decode
from lens import APP, adb, connect, open_app
from wifi import PC, Cable, Log, check, qr_image, swap
import wifi

VIEW = Path(sys.argv[2])


def show(pgm: bytes | None, folder: Path) -> None:
    """카메라가 보는 그림을 바꿈."""
    source = ["-f", "lavfi", "-i", "color=gray:s=380x380"]
    if pgm:
        (folder / "qr.pgm").write_bytes(pgm)
        source = ["-i", str(folder / "qr.pgm")]
    new = VIEW.with_name("new.yuv")
    # 에뮬레이터는 웹캠 화면의 왼쪽 405x720만 옆으로 돌려서 씀.
    fit = "scale=-1:380,pad=1280:720:(405-iw)/2:(oh-ih)/2:gray,format=yuyv422"
    subprocess.run(["ffmpeg", "-v", "error", "-y", *source, "-vf", fit, "-frames:v", "1", "-f", "rawvideo", new], check=True)
    new.replace(VIEW)


def picture(name: str) -> None:
    """폰 화면을 저장."""
    with VIEW.with_name(f"{name}.png").open("wb") as f:
        subprocess.run(["adb", "exec-out", "screencap", "-p"], stdout=f)


def battery(level: int, charging: bool) -> None:
    """폰이 배터리를 이 값으로 알게 함."""
    adb("shell", "dumpsys", "battery", "set", "level", str(level))
    # BatteryManager의 CHARGING과 DISCHARGING.
    adb("shell", "dumpsys", "battery", "set", "status", "2" if charging else "3")


def screen() -> str:
    return adb("exec-out", "uiautomator", "dump", "/dev/tty")


def tap(text: str) -> None:
    """화면에서 글자를 찾아 누름."""
    until = time.monotonic() + 30
    while time.monotonic() < until:
        found = re.search(rf'(?:text|content-desc)="{re.escape(text)}"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', screen())
        if found:
            x1, y1, x2, y2 = map(int, found.groups())
            adb("shell", "input", "tap", str((x1 + x2) // 2), str((y1 + y2) // 2))
            return
        time.sleep(1)
    sys.exit(f"화면에 '{text}'이(가) 없음\n{screen()}")


class Pulse:
    """폰이 통째로 멈춘 시간을 잼. 앱만 멈추면 재지 않음."""

    def __init__(self) -> None:
        command = ["adb", "shell", "while cat /proc/uptime; do sleep 0.2; done"]
        self.process = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, encoding="utf-8")

    def longest(self) -> float:
        self.process.terminate()
        times = [float(line.split()[0]) for line in self.process.communicate()[0].splitlines(keepends=True) if line.endswith("\n")]
        return max((b - a for a, b in zip(times, times[1:])), default=0)


def phone_log() -> str:
    """연결에 관한 기록만 돌려주고, 전체 기록은 그림 옆에 저장."""
    VIEW.with_name("phone.txt").write_text(adb("logcat", "-b", "all", "-d", "-v", "threadtime"), encoding="utf-8")
    return adb("logcat", "-d", "-s", "Clampcam", "AndroidRuntime", "NsdService", "MdnsAdvertiser")[-6000:]


def main() -> None:
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        folder = Path(tmp)
        show(None, folder)
        for permission in ("CAMERA", "POST_NOTIFICATIONS"):
            adb("shell", "pm", "grant", APP, f"android.permission.{permission}")
        adb("logcat", "-b", "all", "-c")
        open_app()
        cable = Cable(folder, int(adb("forward", "tcp:0", "localabstract:clampcam")))
        # 에뮬레이터의 네트워크는 밖에서 접속할 수 없어, adb로 폰의 네트워크 포트에 이어 줌.
        network = int(adb("forward", "tcp:0", "tcp:28470"))
        phone = connect(cable.phone_port)
        print("렌즈:", phone.hello["lenses"], flush=True)
        phone.socket.close()
        env = {**os.environ, "CLAMPCAM_HOME": str(folder / "pc"), "CLAMPCAM_ADB": str(cable.adb)}
        try:
            pair = subprocess.Popen(
                [PC, "pair", "--seconds", "90", "--addr", f"127.0.0.1:{network}"],
                env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, encoding="utf-8",
            )
            log = Log(pair.stderr)
            log.wait("QR 코드 스캔")
            tap("Scan QR code")
            time.sleep(3)
            picture("scan")
            began = time.perf_counter()
            show(qr_image(os.read(pair.stdout.fileno(), 65536).decode()), folder)
            _, _, done = log.wait("등록했습니다", limit=60)
            check("카메라로 QR 코드를 찍어 등록", pair.wait(5) == 0, f"코드를 보여 준 뒤 {done - began:.1f}초")

            services = adb("shell", "dumpsys", "servicediscovery")
            # Android 10은 이름 없이 요청의 종류(등록 = 0x60009)만 보여 줌.
            shown = re.findall(r"clampcam-\w+", services)[-1:] or re.findall(rf"type {0x60009}", services)
            check("네트워크에 알림", bool(shown), " ".join(shown) or "없음")

            out = folder / "out.h264"
            # Android 10 에뮬레이터는 스캔이 끝나고 가상 웹캠의 해상도를 바꿀 때 통째로 4초쯤 멈출 수 있음.
            # PC는 3초 동안 응답이 없으면 끊으므로, 그때만 한 번 다시 함.
            for last in (False, True):
                battery(37, charging=False)
                pulse = Pulse()
                got = subprocess.Popen(
                    [PC, "receive", "--wifi", "--seconds", "12", "--out", out], env=env, stderr=subprocess.PIPE, encoding="utf-8"
                )
                time.sleep(4)
                battery(36, charging=True)
                time.sleep(5)
                picture("live")
                said = got.communicate()[1]
                stopped = pulse.longest()
                frames, errors = decode(out)
                ok = "Wi-Fi로 연결됨" in said and frames > 20
                print(f"      폰이 통째로 멈춘 시간: 최대 {stopped:.1f}초", flush=True)
                if ok or last or stopped < 2.5:
                    break
                print("      에뮬레이터가 멈춰 끊겼으므로 다시 시험", flush=True)
            check("Wi-Fi 수신", ok, f"{frames}프레임" + ("" if ok else f"\n{said[-1000:]}{phone_log()}"))
            levels = re.findall(r"폰 배터리 (.+)", said)
            # 최근 Android는 바뀐 값을 늦게 알려 줘, 바꾸기 전의 값이 먼저 올 수 있음.
            ok = "37%" in levels and levels[-1] == "36%, 충전 중"
            check("폰 배터리", ok, " → ".join(levels) or "없음")
            adb("shell", "dumpsys", "battery", "reset")
            check("Wi-Fi 화면 깨짐", not errors, errors.strip()[:200] or "없음")

            # 에뮬레이터는 1초에 7장 정도만 만들므로 기준을 늦춤.
            swap("케이블", cable, "USB로", wifi.SWAPS, env, folder, limit=2.5)

            time.sleep(4)
            picture("paired")
            tap("Remove")
            time.sleep(1)
            gone = subprocess.run([PC, "receive", "--wifi"], env=env, capture_output=True, encoding="utf-8", timeout=30)
            check("등록을 해제한 뒤 거부", gone.returncode != 0, gone.stderr.strip().splitlines()[0])
            crash = adb("logcat", "-b", "crash", "-d")
            check("앱 종료", not crash, crash[:3000] or "없음")
        except SystemExit:
            picture("failed")
            print(phone_log())
            raise
    sys.exit(wifi.failed)


if __name__ == "__main__":
    main()
