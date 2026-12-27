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


def phone_log() -> str:
    return adb("logcat", "-d", "-s", "Clampcam", "AndroidRuntime", "NsdService", "MdnsAdvertiser")[-6000:]


def state() -> str:
    """앱의 스레드와 소켓이 무엇을 기다리는지."""
    script = (
        "date +%s.%N; P=$(pidof app.clampcam); cat /proc/net/tcp /proc/net/tcp6 | grep -i ':6F36' ; "
        "for t in /proc/$P/task/*; do echo $(cat $t/comm) $(cat $t/wchan) $(grep State $t/status); done; "
        "kill -3 $P; sleep 0.4; F=$(ls -t /data/anr/* | head -1); cat $F; date +%s.%N"
    )
    text = adb("shell", script)
    host = subprocess.run("ss -tinp | grep -A1 -E 'adb|clampcam'", shell=True, capture_output=True, encoding="utf-8").stdout
    keep, block = [], []
    for part in re.split(r"\n\n", text):
        if re.search(r'^"', part) and not re.search(r"clampcam|main|Codec|Camera|GL", part.splitlines()[0]):
            continue
        keep.append(part)
    return "\n\n".join(keep) + "\nHOST\n" + host


def main() -> None:
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        folder = Path(tmp)
        show(None, folder)
        for permission in ("CAMERA", "POST_NOTIFICATIONS"):
            adb("shell", "pm", "grant", APP, f"android.permission.{permission}")
        adb("logcat", "-b", "all", "-c")
        adb("root")
        time.sleep(3)
        adb("wait-for-device")
        open_app()
        cable = Cable(folder, int(adb("forward", "tcp:0", "localabstract:clampcam")))
        # 에뮬레이터의 네트워크는 밖에서 접속할 수 없어, adb로 폰의 네트워크 포트에 이어 줌.
        network = int(adb("forward", "tcp:0", "tcp:28470"))
        phone = connect(cable.phone_port)
        print("렌즈:", phone.hello["lenses"], flush=True)
        phone.socket.close()
        env = {**os.environ, "CLAMPCAM_HOME": str(folder / "pc"), "CLAMPCAM_ADB": str(cable.adb)}
        try:
            bad = {}
            swaps = os.environ["KIND"] == "swap"
            for turn in range(1 if swaps else 16):
                kind = "둘 다"
                adb("logcat", "-c")
                if turn:
                    adb("shell", "am", "force-stop", APP)
                    adb("shell", "pm", "clear", APP)
                    (folder / "pc/phones.json").unlink(missing_ok=True)
                    for permission in ("CAMERA", "POST_NOTIFICATIONS"):
                        adb("shell", "pm", "grant", APP, f"android.permission.{permission}")
                    open_app()
                    time.sleep(1)
                show(None, folder)
                pair = subprocess.Popen(
                    [PC, "pair", "--seconds", "90", "--addr", f"127.0.0.1:{network}"],
                    env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, encoding="utf-8",
                )
                log = Log(pair.stderr)
                log.wait("QR 코드 스캔")
                tap("Scan QR code")
                time.sleep(3)
                if kind != "dumpsys":
                    picture("scan")
                show(qr_image(os.read(pair.stdout.fileno(), 65536).decode()), folder)
                log.wait("등록했습니다", limit=60)
                pair.wait(5)
                if kind != "screencap":
                    adb("shell", "dumpsys", "servicediscovery")
                out = folder / "out.h264"
                out.unlink(missing_ok=True)
                got = subprocess.Popen([PC, "receive", "--wifi", "--seconds", "5", "--out", out], env=env, stderr=subprocess.PIPE, encoding="utf-8")
                start = time.perf_counter()
                first = None
                caught = ""
                while got.poll() is None:
                    now = time.perf_counter() - start
                    if first is None and out.exists() and out.stat().st_size:
                        first = now
                    if first is None and now > 1.7 and not caught:
                        caught = state()
                    time.sleep(0.02)
                said = got.stderr.read()
                ok = first is not None and got.returncode == 0
                bad.setdefault(kind, []).append(not ok)
                print(f"진단 {turn} ({kind}): {'정상' if ok else '문제'}, 첫 영상 {first and round(first, 2)}초", flush=True)
                if caught:
                    print("멈춘 순간:", caught[-30000:], flush=True)
                if not ok:
                    print("PC:", said[-1200:], phone_log(), flush=True)
                if not swaps:
                    continue
                wifi.state = state
                swap("케이블", cable, "USB로", 100, env, folder, limit=2.5)
            for kind, found in bad.items():
                check(f"등록 직후 송출 ({kind})", not any(found), f"{len(found)}번 가운데 {sum(found)}번 실패")
        except SystemExit:
            picture("failed")
            print(phone_log())
            raise
    sys.exit(wifi.failed)


if __name__ == "__main__":
    main()
