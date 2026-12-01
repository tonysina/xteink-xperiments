#!/usr/bin/env python3
"""Bench runner. See README.md."""
import argparse, json, os, platform, random, subprocess, sys, tempfile, threading, time, tomllib, urllib.request
HERE = os.path.dirname(os.path.abspath(__file__))
IMG_LEN = 52272

def image(seed):  # deterministic seeded pattern
    return random.Random(seed).randbytes(IMG_LEN)

class Target:
    """A running build: lines from serial/stdout, a way to write commands, and HTTP."""
    def __init__(self, cfg, env_name):
        self.cfg, self.lines, self.lock, self.proc, self.fd = cfg, [], threading.Lock(), None, None
        self.host = cfg.get("host", "127.0.0.1")
        self.base = "http://%s:%d" % (self.host, cfg.get("port", 80))
        if env_name == "device":
            import termios, tty
            self.fd = os.open(cfg["serial"], os.O_RDWR | os.O_NOCTTY)  # open only; never flash
            tty.setraw(self.fd); self.rd = lambda: os.fdopen(os.dup(self.fd), "r", errors="replace")
            self.rd = self.rd()
        else:
            env = dict(os.environ, **{k: str(v) for k, v in cfg.get("env", {}).items()})
            cwd = os.path.normpath(os.path.join(HERE, cfg["cwd"])) if "cwd" in cfg else None
            self.proc = subprocess.Popen(cfg["cmd"], cwd=cwd, env=env, stdin=subprocess.PIPE,
                                         stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, bufsize=1)
            self.rd = self.proc.stdout
        threading.Thread(target=self._pump, daemon=True).start()
    def _pump(self):
        for l in self.rd:
            with self.lock: self.lines.append(l.rstrip("\r\n"))
    def send(self, s):
        if self.proc: self.proc.stdin.write(s + "\n"); self.proc.stdin.flush()
        else: os.write(self.fd, (s + "\n").encode())
    def wait(self, pred, timeout, start=0):
        """Block until pred(line) matches a line at index>=start; return (index, line) or None."""
        end, i = time.time() + timeout, start
        while time.time() < end:
            with self.lock: n = len(self.lines)
            while i < n:
                if pred(self.lines[i]): return i, self.lines[i]
                i += 1
            time.sleep(0.02)
    def mark(self):
        with self.lock: return len(self.lines)
    def http(self, path, data=None, timeout=10):
        return urllib.request.urlopen(urllib.request.Request(self.base + path, data=data, method="POST" if data is not None else "GET"), timeout=timeout).read()
    def wait_http(self, timeout):
        end = time.time() + timeout
        while time.time() < end:
            try: return self.http("/status", timeout=2)
            except Exception: time.sleep(0.2)
        raise TimeoutError("HTTP %s not up in %ss" % (self.base, timeout))
    def close(self):
        if self.proc:
            self.proc.terminate()
            try: self.proc.wait(5)
            except Exception: self.proc.kill()
        if self.fd is not None: os.close(self.fd)

def drive_bench(t, name, arg, timeout):
    cmd = "bench %s%s" % (name, " %s" % arg if arg is not None else "")
    i = t.mark(); t.send(cmd)
    if not t.wait(lambda l: l.startswith("@B start " + name), timeout, i): raise TimeoutError("no '@B start %s'" % name)
    r = t.wait(lambda l: l.startswith("@B end " + name), timeout, i)
    if not r: raise TimeoutError("no '@B end %s'" % name)
    if not r[1].startswith("@B end %s ok" % name): raise RuntimeError(r[1])

def sc_boot(t, a, to): 
    if not t.wait(lambda l: '"m":"boot_first_frame"' in l, to): raise TimeoutError("no boot_first_frame")
def sc_uploads(t, a, to):
    for k in range(a or 10): t.http("/image", image(k), to)
def sc_status(t, a, to):
    for _ in range(a or 50): t.http("/status", timeout=to)
def sc_ble(t, a, to):
    import asyncio; from bleak import BleakScanner, BleakClient  # imported only here
    length, n = a
    uuid = t.cfg["ble_char"]
    async def go():
        dev = await BleakScanner.find_device_by_name(t.cfg["ble_name"], timeout=to)
        if not dev: raise TimeoutError("BLE device not found")
        async with BleakClient(dev) as c:
            for k in range(n): await c.write_gatt_char(uuid, image(k)[:length], response=True)
    asyncio.run(go())
def scn(name): return lambda t, a, to: drive_bench(t, name, a, to)
SCEN = {"boot": sc_boot, "uploads": sc_uploads, "status": sc_status, "render": scn("render"),
        "wifi-drop": scn("wifi-drop"), "idle": scn("idle"), "snapshot": scn("snapshot"), "ble": sc_ble}
RUNNER_DRIVEN = ("boot", "uploads", "status", "ble")
ALL = [("boot", None), ("uploads", 10), ("status", 50), ("render", 20), ("wifi-drop", None), ("idle", None)]

def parse(lines):
    """Extract @M metric dicts and @B events; everything else is ignored."""
    ms, bs = [], []
    for l in lines:
        if l.startswith("@M "):
            try: ms.append(json.loads(l[3:]))
            except ValueError: pass
        elif l.startswith("@B "): bs.append(l[3:])
    return ms, bs

def git_status():
    try:
        g = lambda *a: subprocess.run(["git", *a], cwd=HERE, capture_output=True, text=True, timeout=10).stdout.strip()
        return {"head": g("rev-parse", "HEAD"), "dirty": bool(g("status", "--porcelain"))}
    except Exception: return None

def load_cfg(path, build, env):
    cfg = tomllib.load(open(path, "rb")).get(build, {}).get(env)
    if cfg is None: sys.exit("run.py: no target [%s.%s] in %s" % (build, env, path))
    if cfg.get("placeholder"): sys.exit("run.py: target [%s.%s] in %s is still a placeholder; fill it in from BENCH-READY.md" % (build, env, path))
    return cfg

def run(build, env, scenario, sarg, repeat, out, cfg, timeout=60):
    names = ALL if scenario == "all" else [(scenario, sarg)]
    os.makedirs(out, exist_ok=True)
    ts = time.strftime("%Y%m%dT%H%M%S")
    path = os.path.join(out, "%s-%s-%s-%s.jsonl" % (build, env, scenario, ts))
    meta = {"type": "meta", "build": build, "env": env, "scenario": scenario, "arg": sarg, "repeat": repeat,
            "cmd": cfg.get("cmd"), "env_overrides": cfg.get("env"), "git": git_status(), "timestamp": ts, "host": platform.node(), "platform": platform.platform()}
    failures = 0
    with open(path, "w") as f:
        f.write(json.dumps(meta) + "\n")
        for r in range(repeat):
            for name, arg in names:
                t = Target(cfg, env); status, reason = "ok", ""
                try:
                    if cfg.get("ready") and not t.wait(lambda l: cfg["ready"] in l, timeout):  # console up (no HTTP to poll)
                        raise TimeoutError("no ready line %r" % cfg["ready"])
                    t.wait_http(timeout) if name not in ("boot", "render", "wifi-drop", "idle", "snapshot") or cfg.get("port") else None
                    SCEN[name](t, arg, timeout)
                    if name in RUNNER_DRIVEN: drive_bench(t, "snapshot", None, timeout)  # contract 5
                    time.sleep(0.2)
                except Exception as e: status, reason = "fail", "%s: %s" % (type(e).__name__, e); failures += 1
                snap = None
                try: snap = json.loads(t.http("/metrics", timeout=5))
                except Exception: pass
                with t.lock: lines = list(t.lines)
                t.close()
                ms, bs = parse(lines)
                for m in ms: f.write(json.dumps({"type": "m", "repeat": r, "scenario": name, "m": m}) + "\n")
                f.write(json.dumps({"type": "result", "repeat": r, "scenario": name, "status": status, "reason": reason, "bench": bs, "metrics_endpoint": snap}) + "\n")
                print("%s %s/%s %s repeat %d: %s %s" % (build, env, name, arg or "", r, status, reason))
    print("wrote", path)
    return path, failures

def selftest():
    import report
    fake = os.path.join(HERE, "fake_target.py")
    ms, bs = parse(["junk", '@M {"m":"x","v":1,"u":"B","stage":"","t_ms":1,"env":"sim","build":"idf"}', "@M {bad", "@B start x"])
    assert len(ms) == 1 and bs == ["start x"], "parse"
    assert image(1) == image(1) and len(image(1)) == IMG_LEN and image(1) != image(2), "image"
    with tempfile.TemporaryDirectory() as d:
        paths = []
        for i, b in enumerate(("idf", "rust")):
            cfg = {"cmd": [sys.executable, fake], "port": 18099 + i, "env": {"FAKE_PORT": 18099 + i, "FAKE_BUILD": b}}
            p, fl = run(b, "sim", "all", None, 2, d, cfg, timeout=10); assert fl == 0, "all scenarios must pass"
            recs = [json.loads(l) for l in open(p)]
            names = {r["m"]["m"] for r in recs if r["type"] == "m"}
            assert {"boot_first_frame", "upload", "http_latency", "render", "wifi_reconnect", "idle_to_sleep"} <= names, names
            assert sum(1 for r in recs if r["type"] == "m" and r["m"]["m"] == "upload") == 20, "upload count"
            assert recs[0]["type"] == "meta" and recs[0]["build"] == b
            snaps = [r for r in recs if r["type"] == "result" and r["scenario"] in RUNNER_DRIVEN]
            assert snaps and all("end snapshot ok" in r["bench"] for r in snaps), "snapshot after runner-driven scenarios"
            paths.append(p)
        cfg = {"cmd": [sys.executable, fake], "port": 18110, "env": {"FAKE_PORT": 18110}}
        p, fl = run("idf", "sim", "all", None, 1, d, cfg, timeout=10)  # sanity: reuse after close
        SCEN["hang"] = scn("hang"); t0 = time.time()
        p, fl = run("idf", "sim", "hang", None, 1, d, cfg, timeout=1)
        assert fl == 1 and time.time() - t0 < 8, "timeout must be recorded as failure"
        cfg2 = {"cmd": [sys.executable, "-c", "import time;time.sleep(30)"], "port": 18111}
        _, fl = run("idf", "sim", "boot", None, 1, d, cfg2, timeout=1); assert fl == 1, "dead target"
        md = report.report(paths)
        assert "upload" in md and "ratio" in md and "| sim |" in md, md
        print(md)
    print("SELFTEST OK")

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--build", choices=["idf", "rust"]); ap.add_argument("--env", choices=["sim", "qemu", "device"])
    ap.add_argument("--scenario", nargs="+", help="name [N] | ble <len> N | all")
    ap.add_argument("--repeat", type=int, default=1); ap.add_argument("--out", default=os.path.join(HERE, "results"))
    ap.add_argument("--targets", default=os.path.join(HERE, "targets.toml")); ap.add_argument("--timeout", type=float, default=60)
    ap.add_argument("--device-ok", action="store_true"); ap.add_argument("--selftest", action="store_true")
    a = ap.parse_args()
    if a.selftest: return selftest()
    if not (a.build and a.env and a.scenario): ap.error("--build, --env and --scenario are required")
    name, rest = a.scenario[0], [int(x) for x in a.scenario[1:]]
    if name not in SCEN and name != "all": ap.error("unknown scenario " + name)
    if name == "ble" and (a.env != "device" or len(rest) != 2): ap.error("ble <len> N needs --env device")
    if a.env == "device" and not a.device_ok:
        sys.exit("run.py: --env device needs --device-ok. This runner NEVER flashes: it only opens the serial port and IP of an\n"
                 "already-flashed device. Flashing is a separate, manual, user-approved step.")
    if name == "all" and a.env == "device": pass  # ble excluded from all
    cfg = load_cfg(a.targets, a.build, a.env)
    arg = tuple(rest) if name == "ble" else (rest[0] if rest else None)
    _, fl = run(a.build, a.env, name, arg, a.repeat, a.out, cfg, a.timeout)
    sys.exit(1 if fl else 0)
if __name__ == "__main__": main()
