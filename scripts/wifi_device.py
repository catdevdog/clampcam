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
import threading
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
            got = subprocess.Popen(
                [PC, "receive", "--wifi", "--seconds", "12", "--out", out], env=env, stderr=subprocess.PIPE, encoding="utf-8"
            )
            time.sleep(9)
            picture("live")
            said = got.communicate()[1]
            frames, errors = decode(out)
            check("Wi-Fi 수신", "Wi-Fi로 연결됨" in said and frames > 20, f"{frames}프레임")
            check("Wi-Fi 화면 깨짐", not errors, errors.strip()[:200] or "없음")

            # 에뮬레이터는 1초에 7장 정도만 만들므로 기준을 늦춤.
            adb("logcat", "-G", "16M")
            near = float(adb("shell", "echo $EPOCHREALTIME").strip() or 0)
            print("폰 시계 차이", time.time() - near, flush=True)
            lines = []
            cat = subprocess.Popen(["adb", "logcat", "-v", "epoch", "-T", "1", "-s", "System.out"], stdout=subprocess.PIPE, encoding="utf-8", errors="replace")

            def read():
                for line in cat.stdout:
                    m = re.match(r"\s*(\d+\.\d+).*?Diag (.*)", line)
                    if m:
                        lines.append((float(m[1]), m[2]))

            threading.Thread(target=read, daemon=True).start()
            last = [0]

            def diag(text, gap, start):
                cams = lines[last[0]:]
                last[0] = len(lines)
                seen = [t for t, w in cams if w == "cam"]
                worst = max((b - a for a, b in zip(seen, seen[1:])), default=0)
                print(f"진단 {text}, 카메라 간격 최대 {worst * 1000:.0f}ms", flush=True)
                if gap > 1.2:
                    zero = time.time() - (time.perf_counter() - start)
                    time.sleep(0.5)
                    for t, w in list(lines):
                        if zero - 0.4 < t < zero + gap + 0.3:
                            print(f"    {(t - zero) * 1000:6.0f} {w}", flush=True)

            wifi.diag = diag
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
            print(adb("logcat", "-d", "-s", "Clampcam", "AndroidRuntime", "NsdService", "MdnsAdvertiser")[-6000:])
            raise
    sys.exit(wifi.failed)


if __name__ == "__main__":
    main()
