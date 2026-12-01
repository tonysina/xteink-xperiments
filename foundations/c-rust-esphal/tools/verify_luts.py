#!/usr/bin/env python3
"""Compare every ported LUT/init byte in core/src against the FreeInk C++ headers (read-only)."""
import re, sys, pathlib
# The ESP-IDF build vendors the same reference headers byte-for-byte (hash-checked by its check-vendored.sh).
LUT = pathlib.Path(__file__).resolve().parents[2] / "ab-hybrid/components/freeink-x3/vendor/FreeInkDisplay/src/lut"
here = pathlib.Path(__file__).resolve().parent.parent / "core/src"
hexes = lambda t: [int(x, 0) for x in re.findall(r"\b0x[0-9A-Fa-f]+\b|\b\d+\b", re.sub(r"//.*", "", t))]

def c_array(text, name):
    return hexes(re.search(r"\b%s\b[^=]*=\s*\{(.*?)\};" % re.escape(name), text, re.S).group(1))

def c_rows(text, name):
    body = re.search(r"\b%s\[5\]\[43\]\s*=\s*\{(.*?)\n\};" % name, text, re.S).group(1)
    return [hexes(r) for r in re.findall(r"\{([^}]*)\}", body)]

def rust_rows(text, name):
    body = re.search(r"pub const %s: \[\[u8; \d+\]; 5\] = \[(.*?)\n\];" % name, text, re.S).group(1)
    return [hexes(r) for r in re.findall(r"\[([^\]]*)\]", body)]

fails = checked = 0
def check(label, rust, c):
    global fails, checked
    checked += len(rust)
    if rust != c:
        fails += 1
        print("MISMATCH", label, rust, c)

h53, r53 = (LUT / "Uc8253X3Luts.h").read_text(), (here / "luts.rs").read_text()
for bank in ["normal", "half", "fast", "full"]:
    rows = rust_rows(r53, bank.upper())
    for i, reg in enumerate(["vcom", "ww", "bw", "wb", "bb"]):
        c = c_array(h53, "lut_x3_%s_%s" % (reg, bank))
        check("8253 %s %s" % (bank, reg), rows[i], c[:42])  # driver sends lutLen = 42

h79, r79 = (LUT / "Uc8279X3Luts.h").read_text(), (here / "luts8279.rs").read_text()
for c_name, r_name in [("kUc8279X3_BwGc", "BW_GC"), ("kUc8279X3_BwDu", "BW_DU")]:
    for i, (r, c) in enumerate(zip(rust_rows(r79, r_name), c_rows(h79, c_name))):
        check("8279 %s row %d" % (r_name, i), r, c + [0] * (43 - len(c)))  # C zero-fills short initializers
check("8279 INIT", hexes(re.search(r"pub const INIT: \[u8; \d+\] = \[(.*?)\];", r79, re.S).group(1)),
      c_array(h79, "kUc8279X3_Init"))
for n, v in [("CdiFirst", "CDI_FIRST"), ("CdiLater", "CDI_LATER")]:
    check("8279 " + n, hexes(re.search(r"%s: u8 = (0x\w+)" % v, r79).group(1)),
          hexes(re.search(r"kUc8279X3_%s = (0x\w+)" % n, h79).group(1)))
print("%d bytes compared, %d mismatching tables" % (checked, fails))
sys.exit(1 if fails else 0)
