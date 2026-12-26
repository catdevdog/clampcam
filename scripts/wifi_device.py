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
            print("TRACE", services[-1500:])
            import socket, struct
            s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.settimeout(3)
            s.sendto(bytes.fromhex("000100000001000000000000") + b"\x09_clampcam\x04_tcp\x05local\x00" + b"\x00\x0c\x80\x01", ("224.0.0.251", 5353))
            try: print("TRACE 밖에서 찾기", s.recvfrom(4096))
            except OSError as e: print("TRACE 밖에서 찾기", e)
            check("네트워크에 알림", "_clampcam._tcp" in services, re.findall(r"clampcam-\w+", services)[-1:])

            out = folder / "out.h264"
            got = subprocess.Popen(
                [PC, "receive", "--wifi", "--seconds", "12", "--out", out], env=env, stderr=subprocess.PIPE, encoding="utf-8"
            )
            time.sleep(9)
            picture("live")
            said = got.communicate()[1]
            print("TRACE", said)
            frames, errors = decode(out)
            check("Wi-Fi 수신", "Wi-Fi로 연결됨" in said and frames > 20, f"{frames}프레임")
            check("Wi-Fi 화면 깨짐", not errors, errors.strip()[:200] or "없음")

            swap(cable, env, folder)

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
