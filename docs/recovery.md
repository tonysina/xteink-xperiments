# X3 recovery plan (ready-to-flash item 10)

Status: **approved by the user on 2026-12-02.** The user allows test builds to overwrite Interleaf entirely, as long as the restore stays reliable.

## The backup

- File: `backups/x3_interleaf_20261202-1202_b.bin` (16,777,216 bytes, gitignored).
- SHA-256: `adaad33087f0545dfa5e8d2e03c114f80b6e4dce694a3d4f844a287a724c4fd2`.
- Contents: Interleaf with its bootloader, partition table, NVS settings, fonts and spiffs, as of 2026-12-02.
- Proven: written back in full and booted on 2026-12-02 (`ready-to-flash.md` item 9).
- Keep a second copy off this Mac. Before each restore, check the hash: `shasum -a 256 <file>`.

## What a test flash changes

The ESP-IDF build (`foundations/ab-hybrid`) uses the `SINGLE_APP_LARGE` partition table.
`idf.py flash` writes three regions: the bootloader at 0x0, the partition table at 0x8000 and the app at 0x10000.
- Interleaf's bootloader, partition table and the start of its app are overwritten.
- If NVS fails to open, the build erases it (`main/net.c:126`). That loses Interleaf's NVS settings.
- The build does not touch Interleaf's fonts (0x810000) or spiffs (0xfb0000) regions.
- The SD card is not touched. The ESP-IDF build has no SD code.

A full restore puts every region back.

## Restore (normal case)

1. Make sure nothing else holds the port: `lsof /dev/cu.usbmodem*`. If something does, stop it first.
2. Make sure the X3 is awake. The ESP-IDF build enters deep sleep after 5 minutes idle, and in deep sleep the USB port disappears. Press Power to wake it.
3. `esptool --port /dev/cu.usbmodem* write-flash 0x0 backups/x3_interleaf_20261202-1202_b.bin`
4. Expect `Hash of data verified.` If you do not see it, run step 3 again.
5. Watch serial: expect `boot: Loaded app from partition at offset 0x10000`, then Interleaf's `[BOOT]` lines.
6. Check the screen: Interleaf draws its home screen.

Time: about 75 s.

## If esptool cannot connect

Try these in order. Stop when one works.

1. Another process holds the port. Run `lsof`, then stop that process.
2. The device is asleep. Press Power, then run esptool within a few seconds.
3. The new build is in a crash loop. The USB-Serial-JTAG reset still works during a boot loop. Retry the restore 2–3 times.
4. Connection: plug the X3 directly into the Mac, not through the dock. Reseat the cable.
5. ROM download mode by hand: hold the X3's boot strap (GPIO9) low during reset. The user recalls that one rocker button plus Power does this, but nobody has confirmed it. Try holding each rocker button while you press Power. You are in download mode when `esptool chip-id` connects and the screen does not change. When this works, write down which button it was.

The eFuses do not block any of these steps. Download mode and USB-Serial-JTAG are enabled, and secure boot and flash encryption are off (`backups/x3_efuse_20261202.txt`).

## Never

- Never run `espefuse burn-*` or anything else that writes eFuses. eFuse writes are permanent.
- Never run `erase-flash` without a verified backup on disk.
- Never restore a file whose SHA-256 does not match the value above.

## Stop rule

Stop the device session at the first unexpected error. Restore the backup. Report what happened before trying again.
