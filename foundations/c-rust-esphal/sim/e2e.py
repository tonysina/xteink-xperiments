#!/usr/bin/env python3
"""End-to-end sim test: boot, curl uploads (good + bad), /status, buttons, BLE text, idle sleep.
Run from the project root after `cargo build -p x3-sim --target aarch64-apple-darwin`."""
import json, os, pathlib, shutil, socket, subprocess, sys, time

ROOT = pathlib.Path(__file__).resolve().parent.parent
BIN = pathlib.Path(os.environ["X3_SIM"]) if os.environ.get("X3_SIM") else ROOT / "target/aarch64-apple-darwin/debug/x3-sim"
OUT = ROOT / "sim-out/e2e"
PORT = os.environ.get("PORT", "18080")
URL = f"http://127.0.0.1:{PORT}"
W, H, N = 792, 528, 52272

def curl(*args):
    r = subprocess.run(["curl", "-s", "-o", "/dev/stderr", "-w", "%{http_code}", *args], capture_output=True, text=True)
    return int(r.stdout), r.stderr

def frame(path):
    data = path.read_bytes()
    header = f"P4\n{W} {H}\n".encode()
    assert data.startswith(header) and len(data) == len(header) + N, path
    return bytes(b ^ 0xFF for b in data[len(header):])  # back to 1 = white

def wait_for(pred, what, timeout=5):
    end = time.time() + timeout
    while time.time() < end:
        if pred():
            return
        time.sleep(0.05)
    sys.exit(f"FAIL: timeout waiting for {what}")

shutil.rmtree(OUT, ignore_errors=True)
env = dict(os.environ, X3_OUT=str(OUT), SIM_IDLE_MS="1500")
sim = subprocess.Popen([BIN, PORT], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, env=env)
frames = lambda: sorted(OUT.glob("*.pbm"))
def send(line, expect):
    sim.stdin.write(line + "\n"); sim.stdin.flush()
    wait_for(lambda: len(frames()) >= expect, line)

wait_for(lambda: curl(f"{URL}/status")[0] == 200, "HTTP up")
image = bytes((x * 37 + y) & 0xFF for y in range(H) for x in range(99))  # deterministic pattern
img = OUT / "upload.bin"; img.write_bytes(image)
short = OUT / "short.bin"; short.write_bytes(image[:-1])

checks = []
def check(name, ok):
    checks.append((name, ok)); print(("PASS " if ok else "FAIL ") + name)

check("POST /image 52271 bytes -> 400", curl("--data-binary", f"@{short}", f"{URL}/image")[0] == 400)
check("POST /image 52272 bytes -> 200", curl("--data-binary", f"@{img}", f"{URL}/image")[0] == 200)
code, body = curl(f"{URL}/status")
st = json.loads(body)
check("GET /status JSON fields", code == 200 and all(k in st for k in
      ["free_heap", "min_free_heap", "uptime_ms", "battery_soc", "battery_ma", "temp_c", "panel",
       "last_refresh", "boot_to_first_frame_ms"]) and st["last_refresh"]["kind"] == "fast")
check("GET /nope -> 404", curl(f"{URL}/nope")[0] == 404)
send("btn back", 3)
send("btn left", 4)
send("ble Hello from BLE!\\n" + "x" * 150, 5)
send("ble " + "y" * 201, 5)  # over 200 bytes: rejected, no frame
send("btn confirm", 6)

f = frames()
names = [p.name for p in f]
print("\n".join(names))
splash, upload, inverted, left, text, full = (frame(p) for p in f[:6])
check("splash drawn (not blank)", any(b != 0xFF for b in splash))
check("uploaded frame == uploaded bytes", upload == image)
check("back inverts", inverted == bytes(b ^ 0xFF for b in image))
check("left shows previous (splash)", left == splash)
check("BLE text drawn, bottom rows white", text != splash and all(b == 0xFF for b in text[-99 * 40:]))
check("confirm = full refresh of same image", full == text and names[5].endswith("-full.pbm"))
check("modes: splash full, upload fast", names[0] == "01-splash-full.pbm" and names[1] == "02-http-image-fast.pbm" and len(names) == 6)
# Issue #10: good upload, then one that breaks off after half the body, then left (shows the back buffer):
# the previous image is gone, so left must refresh the current one and never show the partial body.
image2 = image[::-1]; img2 = OUT / "upload2.bin"; img2.write_bytes(image2)
check("second POST /image -> 200", curl("--data-binary", f"@{img2}", f"{URL}/image")[0] == 200)
wait_for(lambda: len(frames()) >= 7, "second upload frame")
with socket.create_connection(("127.0.0.1", int(PORT))) as s:
    s.sendall(b"POST /image HTTP/1.1\r\nHost: x\r\nContent-Length: 52272\r\n\r\n" + bytes(N // 2))
time.sleep(0.3)
send("btn left", 8)
f = frames()
check("broken-off upload: left keeps the current image", frame(f[6]) == image2 and frame(f[7]) == image2
      and f[7].name.endswith("btn-left-fast.pbm"))
for line in ["bench render 2", "bench snapshot", "bench wifi-drop", "bench nope", "bench idle"]:
    sim.stdin.write(line + "\n"); sim.stdin.flush()
time.sleep(0.3)
code, body = curl(f"{URL}/metrics")
mj = json.loads(body)
keys = {(m["m"], m["stage"]) for m in mj["metrics"]}
check("GET /metrics latest per name+stage", code == 200 and mj["build"] == "rust" and mj["env"] == "sim"
      and {("render", "text"), ("render", "invert"), ("render", "splash"), ("upload", ""), ("http_latency", ""),
           ("refresh", "fast"), ("refresh", "full"), ("boot_first_frame", ""), ("ble_write", "")} <= keys
      and not any(m["m"].startswith("heap") for m in mj["metrics"]))
out, _ = sim.communicate(timeout=10)
ms = [json.loads(l[3:]) for l in out.splitlines() if l.startswith("@M ")]
check("@M lines: key order, fixed units", all(list(m) == ["m", "v", "u", "stage", "t_ms", "env", "build"] for m in ms)
      and sum(m["m"] == "render" for m in ms) == 6 and all(m["u"] == "us" for m in ms if m["m"] == "render"))
check("bench start/end lines", all(x in out for x in ["@B start render", "@B end render ok",
      "@B end snapshot ok", "@B end wifi-drop fail", "@B end nope fail", "@B start idle", "@B end idle ok"]))
check("idle_to_sleep emitted", any(m["m"] == "idle_to_sleep" for m in ms))  # no input for 1.5 s -> idle deep sleep exits the sim
check("idle sleep after X3_IDLE_MS", "[sleep]" in out and sim.returncode == 0)
check("instrumentation logged", "[instr] boot-to-first-frame" in out)
check("201-byte BLE write rejected", "write rejected: 201 > 200" in out)
print(out)
failed = [n for n, ok in checks if not ok]
print(f"{len(checks) - len(failed)}/{len(checks)} passed")
sys.exit(1 if failed else 0)
