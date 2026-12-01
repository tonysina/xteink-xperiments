# Vendored freeink-sdk files

Copied **byte-for-byte unchanged** from `~/projects/interleaf/freeink-sdk` at commit `57cd928`
("perf: share icon assets and omit unused BMI270 code to reduce firmware size"), with
`git show 57cd928:<source>`. License: MIT, Copyright (c) 2026 FreeInk; see `LICENSE` and `NOTICE`
(NOTICE credits the OpenX4 community-sdk, MIT, for the UC8253 init sequence and LUTs).

Do not edit these files. To update: re-run `git show <commit>:<source>` for each row, update the table,
then run `./check-vendored.sh` (add `FREEINK_SDK=~/projects/interleaf/freeink-sdk` to also compare upstream).

The directory layout mirrors upstream so the vendored relative includes resolve unchanged:
`PanelDriver.h` includes `../bus/EpdBus.h`, which is not vendored; the compiler finds it through the
include path `native/compat` as `native/bus/EpdBus.h` (our native ESP-IDF bus).

| File | Source | Commit | SHA-256 |
|---|---|---|---|
| `FreeInkDisplay/include/GrayscaleCapabilities.h` | `libs/display/FreeInkDisplay/include/GrayscaleCapabilities.h` | `57cd928` | `f37cee3ec6f4035d8f2cd141c1cc9ad8bbfbc0ff43f11eb7c0f0d25fef01b855` |
| `FreeInkDisplay/src/driver/PanelDriver.h` | `libs/display/FreeInkDisplay/src/driver/PanelDriver.h` | `57cd928` | `97f859e9cdaabb5f48ed3120a63b63baf48141c32316c7d1cf52fff973681069` |
| `FreeInkDisplay/src/driver/Uc8253X3Driver.cpp` | `libs/display/FreeInkDisplay/src/driver/Uc8253X3Driver.cpp` | `57cd928` | `79b9fc481afc1f75c21c153d1bcd5f2e553ad168af9241bf27c4964e05e5b291` |
| `FreeInkDisplay/src/driver/Uc8253X3Driver.h` | `libs/display/FreeInkDisplay/src/driver/Uc8253X3Driver.h` | `57cd928` | `377a52c4a8a42f6129cef3dad94a627e9ef3c99e511e5f8f14072b545d8c8cc4` |
| `FreeInkDisplay/src/driver/Uc8279Driver.cpp` | `libs/display/FreeInkDisplay/src/driver/Uc8279Driver.cpp` | `57cd928` | `0d1bfd2b7f2541a68da46da319bd43d586cd1e5c95a79766aa7c6f4f06011389` |
| `FreeInkDisplay/src/driver/Uc8279Driver.h` | `libs/display/FreeInkDisplay/src/driver/Uc8279Driver.h` | `57cd928` | `7a322eca00db7b58e9b8e8f8d9be24af616123054277cc5247944fe00a905dd5` |
| `FreeInkDisplay/src/lut/Uc8253X3Luts.h` | `libs/display/FreeInkDisplay/src/lut/Uc8253X3Luts.h` | `57cd928` | `a677dd55e85a3c022e7cd0588b8fbb978f079b3ca3122f4c8ec0bceb098e780c` |
| `FreeInkDisplay/src/lut/Uc8279X3Luts.h` | `libs/display/FreeInkDisplay/src/lut/Uc8279X3Luts.h` | `57cd928` | `07af21c180d0ada248afd69716cdb98059f5253d4dfea62c6f797bfe2f510a9a` |
| `FreeInkDisplay/src/lut/UltraChipDirectGrayLuts.h` | `libs/display/FreeInkDisplay/src/lut/UltraChipDirectGrayLuts.h` | `57cd928` | `c25aefa4aad320d2f6c5cfdf6fe126dd9c6a3f022b3f00b1129b484ebac739e8` |
| `LICENSE` | `LICENSE` | `57cd928` | `17dea5079d9905fbbc8323cde7bfffd0f24185949c43a5daad5177022b796588` |
| `NOTICE` | `NOTICE` | `57cd928` | `05da677948873f09a5d52f449e99af462feed6c4cdaea244f098a6adc5eeb08a` |
