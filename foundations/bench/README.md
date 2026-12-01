# bench

Drives the idf (`ab-hybrid`) and rust (`c-rust-esphal`) builds with the same workload and collects the
`@M` / `@B` lines and `GET /metrics` of the benchmark contract. Python 3.11+ stdlib only (`bleak` for BLE only).

## Usage
    python3 run.py --selftest                                   # acceptance test (uses fake_target.py)
    python3 run.py --build idf --env sim --scenario uploads 20 --repeat 3
    python3 run.py --build rust --env qemu --scenario all --out results/
    python3 run.py --build idf --env device --device-ok --scenario ble 100 50
    python3 report.py results/*.jsonl > report.md

Scenarios: `boot`, `uploads N` (default 10), `status N` (50), `render N` (firmware-driven), `wifi-drop`,
`idle`, `ble <len> N` (device only, needs bleak, `ble_name` + `ble_char` in targets.toml), `all`
(boot, uploads 10, status 50, render 20, wifi-drop, idle; no ble). Each scenario of each repeat starts a
fresh target process (sim/qemu) so metrics are not carried over. Images: `random.Random(seed).randbytes(52272)`.
`--timeout` (default 60 s) bounds each wait; a timeout is recorded as a failed result and exit code 1.

## Device safety
`--env device` NEVER flashes. It only opens the serial tty of an already-flashed device and its IP, and refuses
without `--device-ok`. Flashing is a separate, manual, user-approved step.

## Adding a target (`targets.toml`)
Section `[build.env]`, e.g. `[idf.sim]`:
- `cmd` list (sim/qemu: process whose stdin takes `bench ...` lines and stdout carries `@M`/`@B`), `cwd` (relative to bench/),
  `env` table, `port` (HTTP), `host` (default 127.0.0.1; device: its IP), `serial` (device tty), `ble_name`, `ble_char`.
- Remove `placeholder = true` once filled from the build's `BENCH-READY.md`; placeholders are refused with a message.
- Note: QEMU serial on stdin needs the command to wire the UART to stdio (`-serial stdio`) and a forwarded HTTP port.

## Result format
One JSON-lines file per invocation: `results/<build>-<env>-<scenario>-<timestamp>.jsonl`
- `{"type":"meta", build, env, scenario, arg, repeat, git:{head,dirty}, timestamp, host, platform}` (first line)
- `{"type":"m", repeat, scenario, "m":{<raw @M object>}}` per metric line
- `{"type":"result", repeat, scenario, status:"ok|fail", reason, bench:[@B lines], metrics_endpoint:{/metrics JSON or null}}`

`report.py` prints one Markdown table per metric: per stage and env, n / median / p95 / min / max for idf and
rust side by side, plus the rust/idf median ratio (<1 means rust is lower).
