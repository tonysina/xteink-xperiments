#!/bin/sh
# End-to-end simulator test: start the host sim, upload an image with curl, check /status and a bad
# upload, press buttons, inject BLE text, then check the saved frames byte for byte.
set -eu
cd "$(dirname "$0")/.."
make -s -C host build/sim
PORT=${PORT:-18080}
rm -rf sim-out && mkdir -p sim-out
T=$(mktemp -d)
trap 'kill $SIM 2>/dev/null || true; rm -rf "$T"' EXIT
mkfifo "$T/in"
SIM_IDLE_MS=3000 host/build/sim "$PORT" < "$T/in" > sim-out/sim.log 2>&1 &
SIM=$!
exec 3> "$T/in"
for i in $(seq 50); do curl -s "http://127.0.0.1:$PORT/status" > /dev/null && break; sleep 0.1; done

# 52,272-byte test image: 1 = white; black diagonal bands every 66 rows.
python3 -I -c '
import sys
W,H=99,528
sys.stdout.buffer.write(bytes((0x00 if ((y//66)+(x//11))%2 else 0xFF) for y in range(H) for x in range(W)))' > "$T/img.bin"

code=$(curl -s -o /dev/null -w '%{http_code}' --data-binary @"$T/img.bin" "http://127.0.0.1:$PORT/image")
[ "$code" = 200 ] || { echo "FAIL upload: $code"; exit 1; }
head -c 100 "$T/img.bin" > "$T/short.bin"
code=$(curl -s -o /dev/null -w '%{http_code}' --data-binary @"$T/short.bin" "http://127.0.0.1:$PORT/image")
[ "$code" = 400 ] || { echo "FAIL wrong size not rejected: $code"; exit 1; }
curl -s "http://127.0.0.1:$PORT/status" > sim-out/status.json

echo "bench render 2" >&3; sleep 0.3  # bench: 6 render metrics, no frame
curl -s "http://127.0.0.1:$PORT/metrics" > sim-out/metrics.json
echo "btn back" >&3; sleep 0.3      # invert the uploaded image
echo "btn left" >&3; sleep 0.3      # previous image (splash)
echo "btn right" >&3; sleep 0.3     # back to the inverted upload
printf 'ble Hello X3!\\nBLE text: h\303\251llo \342\202\254 (UTF-8 -> ?)\n' >&3; sleep 0.3
echo "btn confirm" >&3; sleep 0.3   # full refresh of the BLE text
python3 -I -c 'print("ble " + "x"*201)' >&3; sleep 0.3   # > 200 bytes: rejected, no frame
exec 3>&-                            # stdin closed; the sim idles 3 s, then "sleeps"
wait $SIM

python3 -I - "$T/img.bin" <<'PY'
import glob, json, sys
img = open(sys.argv[1], 'rb').read()
frames = sorted(glob.glob('sim-out/[0-9]*.pbm'))
names = [f.split('/')[-1] for f in frames]
def px(f):  # PBM data (1 = black) back to our encoding (1 = white)
    d = open(f, 'rb').read(); assert d.startswith(b'P4\n792 528\n'); return bytes(~b & 0xFF for b in d[11:])
exp = ['01-splash-full', '02-http-image-fast', '03-btn-back-fast', '04-btn-left-fast', '05-btn-right-fast',
       '06-ble-text-fast', '07-btn-confirm-full']
assert [n[:-4] for n in names] == exp, names
splash, up, inv, left, right, ble, conf = map(px, frames)
assert up == img, 'uploaded frame differs from the POSTed bytes'
assert inv == bytes(~b & 0xFF for b in img), 'back did not invert'
assert left == splash and right == inv, 'left/right did not swap framebuffers'
assert ble == conf and ble != b'\xff' * 52272, 'BLE text frame missing'
s = json.load(open('sim-out/status.json'))
assert s['panel'] == 'SIM-UC8253' and s['last_refresh']['kind'] == 'fast' and s['battery_soc'] == 87, s
log = open('sim-out/sim.log').read()
m = json.load(open('sim-out/metrics.json'))
assert m['build'] == 'idf' and m['env'] == 'sim', m
have = {(x['m'], x['stage']) for x in m['metrics']}
assert {('render', 'text'), ('render', 'invert'), ('render', 'splash'), ('upload', ''), ('http_latency', ''),
        ('boot_first_frame', '')} <= have and not any(n.startswith('heap') for n, _ in have), have
lines = [l for l in log.splitlines() if l.startswith('@M ')]
assert all(list(json.loads(l[3:])) == ['m', 'v', 'u', 'stage', 't_ms', 'env', 'build'] for l in lines), lines
assert '@B start render' in log and '@B end render ok' in log and sum('"render"' in l for l in lines) == 6, log
assert 'write rejected: 201 > 200' in log and 'deep sleep' in log and 'commands:' not in log, log
print('e2e OK:', len(frames), 'frames:', ', '.join(names))
PY
