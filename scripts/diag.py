import os, socket, subprocess, sys, tempfile, time
from pathlib import Path
sys.path.insert(0, "scripts"); sys.argv = ["x", "target/release/clampcam.exe"]
import wifi
from interop import PHONE, make_video
tmp = Path(tempfile.mkdtemp()); make_video(tmp / "v.h264")
phone = subprocess.Popen([*PHONE, tmp / "v.h264", "0"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding="utf-8")
log = wifi.Log(phone.stdout); log.wait("대기 중")
env = {**os.environ, "CLAMPCAM_HOME": str(tmp / "pc"), "CLAMPCAM_TRACE": "1"}
pair = subprocess.Popen([wifi.PC, "pair", "--seconds", "45"], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, encoding="utf-8")
plog = wifi.Log(pair.stderr); plog.wait("QR 코드 스캔")
(tmp / "q.pgm").write_bytes(wifi.qr_image(os.read(pair.stdout.fileno(), 65536).decode()))
phone.stdin.write(f"scan {tmp/'q.pgm'}\n"); phone.stdin.flush()
_, m, _ = log.wait(r"Wi-Fi 대기 중: ([\d.]+)"); lan = m[1]; print("LAN", m.string, flush=True)
q = bytes.fromhex("000100000001000000000000") + b"\x09_clampcam\x04_tcp\x05local\x00" + b"\x00\x0c\x80\x01"
for bind in (lan, "127.0.0.1", "0.0.0.0"):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.bind((bind, 0)); s.settimeout(2)
    if bind != "0.0.0.0": s.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_IF, socket.inet_aton(bind))
    try: s.sendto(q, ("224.0.0.251", 5353)); d, a = s.recvfrom(4096); print("직접 질의", bind, "응답", a, len(d), flush=True)
    except OSError as e: print("직접 질의", bind, "실패", e, flush=True)
time.sleep(12)
print(plog.text(), "\n--- 장치 지정", flush=True)
index = subprocess.run(["pwsh", "-c", f"(Get-NetIPAddress -IPAddress {lan}).InterfaceIndex"], capture_output=True, encoding="utf-8").stdout.strip()
print("장치 번호", index, flush=True)
p2 = subprocess.Popen([wifi.PC, "pair", "--seconds", "14"], env={**env, "CLAMPCAM_IF": index, "CLAMPCAM_HOME": str(tmp / "pc2")}, stdout=subprocess.PIPE, stderr=subprocess.PIPE, encoding="utf-8")
print(p2.communicate()[1], flush=True)
for c in ("Resolve-DnsName _clampcam._tcp.local -Type PTR -ErrorAction Continue | Format-List | Out-String", "Get-NetUDPEndpoint -LocalPort 5353 | ft LocalAddress,OwningProcess | Out-String"):
    print(subprocess.run(["pwsh", "-c", c], capture_output=True, encoding="utf-8", errors="replace"))
print(plog.text()); phone.kill(); pair.kill()
