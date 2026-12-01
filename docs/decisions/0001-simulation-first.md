# 0001: Simulation first, flash when ready

Date: 2026-12-01. Status: accepted.

**Decision.** All work is tested in the host simulator and QEMU first. A build is flashed to a test X3 only after it
passes the ready-to-flash checklist and the owner approves. Flashing is deferred, not banned.

**Consequences.**
- Both builds keep a host simulator that runs the real app layer, and a QEMU build of the real firmware.
- QEMU runs use a patched Espressif QEMU (`foundations/qemu/`) and `-icount shift=3,sleep=off`.
- Radios, power and panel physics cannot be simulated; they are measured on the test X3 (milestone M3).
- Wokwi was considered for WiFi and peripheral simulation and rejected (paid service; custom parts not worth building now).
