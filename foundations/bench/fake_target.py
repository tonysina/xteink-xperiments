"""Tiny fake target speaking the bench contract. Env: FAKE_PORT, FAKE_BUILD, FAKE_ENV."""
import json, os, sys, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
B, ENV, T0 = os.environ.get("FAKE_BUILD", "idf"), os.environ.get("FAKE_ENV", "sim"), time.time()
LATEST, LOCK = {}, threading.Lock()
def m(name, v, u, stage=""):
    d = {"m": name, "v": v, "u": u, "stage": stage, "t_ms": int((time.time() - T0) * 1000), "env": ENV, "build": B}
    with LOCK:
        LATEST[(name, stage)] = d
        print("@M " + json.dumps(d, separators=(",", ":")), flush=True)
class H(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def _send(self, body):
        b = json.dumps(body).encode(); self.send_response(200); self.send_header("Content-Length", str(len(b))); self.end_headers(); self.wfile.write(b)
    def do_GET(self):
        t = time.time()
        if self.path == "/metrics":
            with LOCK: return self._send({"build": B, "env": ENV, "metrics": list(LATEST.values())})
        self._send({"ok": 1}); m("http_latency", round((time.time() - t) * 1000, 3), "ms")
    def do_POST(self):
        t = time.time(); n = int(self.headers.get("Content-Length", 0)); self.rfile.read(n)
        if n != 52272: self.send_response(400); self.send_header("Content-Length", "0"); self.end_headers(); return
        self._send({"ok": 1}); m("upload", round((time.time() - t) * 1000 + 1, 3), "ms")
def bench(a):
    s, n = a[0], int(a[1]) if len(a) > 1 else 1
    print("@B start " + s, flush=True)
    if s == "hang": return
    if s == "render":
        for _ in range(n):
            for st in ("text", "invert", "splash"): m("render", 100 + len(st), "us", st)
    elif s == "wifi-drop": m("wifi_reconnect", 250, "ms")
    elif s == "idle": m("idle_to_sleep", 500, "ms")
    elif s == "snapshot": m("stack_hwm", 4096, "B", "main")
    else: return print("@B end %s fail unknown scenario" % s, flush=True)
    m("heap_free", 100000, "B", "scenario_end")
    print("@B end %s ok" % s, flush=True)
def main():
    srv = ThreadingHTTPServer(("127.0.0.1", int(os.environ.get("FAKE_PORT", "8099"))), H)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    print("noise line, ignored", flush=True); m("boot_first_frame", 300, "ms")
    for line in sys.stdin:
        p = line.split()
        if p and p[0] == "bench" and len(p) > 1: bench(p[1:])
main()
