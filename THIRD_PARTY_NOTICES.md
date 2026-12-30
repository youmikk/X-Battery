# Third-party notices

## EVO80 and experimental Semico keyboard protocol research

- BatteryHub / Wireless-Device-Battery-Monitor, https://github.com/ferloom/Wireless-Device-Battery-Monitor, revision `e59c846989314d32b8e09a71fcb04bbd7fea5adf`, GPL-3.0-or-later: `src/drivers/via_dongle.rs` documents the `36B0:3002` VIA battery query and PMO session start/read/exit protocol. Its protocol sources credit the original C++ BatteryHub, pmohub.cn and HaloBattery.
- Octans, https://github.com/s0ng1v/Octans, revision `14f31a9f9bbd1cf9f6e7e41e569e6aa9142a7b65`, GPL-3.0-only: `engine/prototable.h` and `engine/family_request.c` provide the experimental `1A2C:7FFF` Semico `AA 55 CC 33 0E` query and response fields.

The Rust transport, admission, bounded queries, session cleanup, diagnostic integration and tests are independently implemented in `src/backends/wireless_keyboards.rs`. No brand assets are imported. Neither upstream table entries nor synthetic fixtures establish hardware acceptance for EVO80, AULA S99 or LANGTU GK65. See docs/PROTOCOLS.md for scope and uncertainties.

## Magic Trackpad 2 Bluetooth issue #48

MagicTrackpad2ForWindows, https://github.com/vitoplantamura/MagicTrackpad2ForWindows, release v2.3 at `3392291af4814efb33d0d2b8b99948eca33a77a1`: `AmtPtpHidFilter/Battery.c` and `Device.c` document Bluetooth Input report `90` and publication of a validated percentage on the physical device node using `DEVPKEY_Bluetooth_Battery` and `System.Devices.BatteryLife`. The release includes a driver with Bluetooth battery publication; the original imbushuo driver does not implement that path.

X-Battery independently reads those Windows properties and uses bounded native HID ancestry to associate addressless battery nodes with their Bluetooth device. No upstream driver implementation or binaries are incorporated, installed or redistributed. Tests use synthetic device trees and property values; the reporter's hardware remains unverified.

## ROG Impact II and Barracuda X issue references

- G-Helper, https://github.com/seerge/g-helper, GPL-3.0: `app/Peripherals/Mouse/Models/StrixImpactIIWireless.cs` documents `0B05:1949` / wired `1947` and 25% battery increments. Wireless-Device-Battery-Monitor, https://github.com/ferloom/Wireless-Device-Battery-Monitor, GPL-3.0-or-later: `src/drivers/asus_mouse.rs`, blob `e619d1683296a53a896779070814863aa0036f09`, corroborates these identities and step-based battery replies. Local raw energy/configuration bytes remain unchanged; display values are explicitly approximate.
- Wireless-Device-Battery-Monitor at `9aee18ba1a8e4c7d50720ba4a2ddef08e10cf055`, `src/drivers/barracuda_x.rs`, documents the Macronix `1532:0552` bridge and returning to local mode after an unacknowledged remote-mode request.
- barracuda-x-battery, https://github.com/nightdevx/barracuda-x-battery at `c9d2b2e377fd5225b0297c20de1f632fce4c8343`, MIT, `barracuda.py`, documents the bridge handshake, Airoha framing, remote acknowledgements and battery/cable GET fields. It credits mehdibouchami/razer-barracuda-x-battery for YS-Tech framing and KhromotozzDevOut/razer-barracuda-battery-tray plus leag/razer-barracuda for Macronix protocol research.

These protocol facts and the published 38% response inform an independent Rust adapter restricted to the exact Macronix receiver collection. No EQ, volume, gaming, standby or firmware-setting command is imported. Tests exercise synthetic failures and the public response; hardware and audio-coexistence acceptance remain pending.

## December 9 battery issue follow-up

- Wireless-Device-Battery-Monitor, https://github.com/ferloom/Wireless-Device-Battery-Monitor, GPL-3.0-or-later: `src/drivers/razer.rs` at `7d2a810802731fc4542155b592195f39eb7d48ec` documents battery mailbox retries and busy polling; `src/drivers/mchose_glw.rs` at `e59c846989314d32b8e09a71fcb04bbd7fea5adf` documents the G75 V2 offset-zero configuration read, checksum and battery field, crediting the original BatteryHub / M HUB research.
- OpenRazer, https://github.com/openrazer/openrazer, GPL-2.0: `driver/razermouse_driver.c` at `ea55c1b5bda0b4112fcef91dd38395675151af33` corroborates Viper Ultimate wireless battery transaction `FF`, class `07`, command `80` and the second argument battery byte.
- HaloBattery, https://github.com/HeyOkay/HaloBattery, MIT: `providers/mchose.py` at `0a0fb7a2c324c8e8e3e044da44acb9f942bd4317` documents repeated command `06` requests and 120ms waits for the `5253:1020` receiver family.
- mac-precision-touchpad, https://github.com/imbushuo/mac-precision-touchpad at `29d277880f167a3cead6c1fe8b4eba58bc168a05`: `src/AmtPtpDevice.Settings/MainPage.xaml.cs` and `DataObjects/Mt2BatteryStatusReport.cs` document `05AC:0265`, usage `FF00:0014`, Input report `90`, and the three-byte battery response. Only these protocol facts inform an independent Rust implementation; no upstream C# source or driver code is incorporated.

The adapters preserve local descriptor admission, bounded I/O and settings-write restrictions. New fixtures are synthetic and do not establish hardware acceptance. See docs/ISSUE_REVIEW_2026-12-09.md for unresolved devices and verification limits.

## MCHOSE AX5 issue #29 protocol references

Klegus/mchose-macos, https://github.com/Klegus/mchose-macos at `7fd17a6664c59053de75facee3ee2fce7d631eea`, MIT: `README.md` and `mchose_config.py` document the DriverCore.exe Ver2066 device table, `2023:F024`, interface 2, Feature0/65 transport and A1 success marker. Its hardware validation covers A5 Pro + 4K; AX5 testing is listed as pending.

Mightling/vigil-watt, https://github.com/Mightling/vigil-watt at `81660ffd7dd6a1bce3d70732108b21c430ebd7c2`, MIT: `src/VigilWatt.Core/Plugins/Mchose/MchoseMouseCodec.cs` documents the A5/AX5 IDs, battery query `00 00 00 02 02 00 83`, and charge/percentage at Windows-frame bytes 7/8. These protocol facts inform our independent extension of the existing Rust battery reader; no C# or Python implementation is copied. Admission uses issue #29's exact product/interface shape rather than importing upstream's broader device or bootloader table. Synthetic tests do not establish AX5 hardware acceptance; see docs/PROTOCOLS.md for evidence and limits.

## MCHOSE V9 PRO issue #25 protocol correction

Wireless-Device-Battery-Monitor (BatteryHub), https://github.com/ferloom/Wireless-Device-Battery-Monitor at `9aee18ba1a8e4c7d50720ba4a2ddef08e10cf055`, GPL-3.0-or-later, `src/drivers/mchose_v9.rs`: read-only Output `55 65 01`, FF90-first collection fallback, bounded retries, charge/full/offline states. HaloBattery, https://github.com/HeyOkay/HaloBattery at `bd54c9af4e37b6edba99f594df82996d13da7703`, MIT, `providers/mchose_v9.py` and PR #248 report real V9 PRO levels rising from 20% to 60% while charging with status `00`. Both credit JoaoKSS/MCHOSE_v9_PRO_Controller, `mchose_qt.py`, revision `79724bf9c9f4405bbf08d5522f6006f5a044b257`.

Protocol facts inform our independent implementation. The alternate route is restricted to the same Windows receiver/interface group and a descriptor-proven FF82 Report `55/64`; no settings, EQ, firmware updates or generic vendor-page probes are used. Tests reconstruct protocol responses and do not establish hardware acceptance.

## Sony MDR protocol references

Wireless-Device-Battery-Monitor (BatteryHub), https://github.com/ferloom/Wireless-Device-Battery-Monitor, revision `829aaf2f84895d19dd862cbfea503090c57c4fd7`, GPL-3.0-or-later: `src/drivers/sony_mdr.rs`, `bt_link.rs`. Protocol facts include two service UUIDs, battery-only framing/queries, per-device scheduling, upstream WH-1000XM5 PR #868 by GooDAnDReaDY and the WF-1000XM5 report in `2b5ed56`. Upstream credits original C++ BatteryHub, Gadgetbridge, Sony Tray and SonyHeadphonesClient.

SonyHeadphonesClient / libmdr, https://github.com/mos9527/SonyHeadphonesClient at `6d6296ad48e02d58a9d1eb65a6f546a3a8069824`, MIT: `libmdr/include/mdr/Generated/ProtocolV2T1.hpp` and `libmdr/src/HeadphonesV2.cpp` corroborate charge enums, power inquiries and full threshold response layouts. Our Rust socket transport, frame parser, worker cache and integration are independently implemented from protocol facts. The complete public WH-1000XM5 15% frame is a replay fixture; other cases are synthetic. No hardware-compatibility claim is inferred solely from tests.

## AULA SC580 protocol references

Wireless-Device-Battery-Monitor (BatteryHub), https://github.com/ferloom/Wireless-Device-Battery-Monitor, revision `7f78da506cb7bb12904d1a8e988191854e781ede`, GPL-3.0-or-later, `src/drivers/aula_sc580.rs`; upstream credits noonomyen's SC580 research.

Original protocol documentation: https://github.com/noonomyen/aula-sc580-cli/blob/4820c99b38b1a1288784842b64fcd4a59f09db9d/PROTOCOL.md. The repository did not declare a license in the reviewed metadata. Only protocol facts and the documented trace prefix/checksum inform our independent Rust adapter and reconstructed tests; no implementation code is copied. The public trace omits padding, and our reconstruction is not a full raw capture or this project's hardware acceptance.

## Current issue protocol corrections

Wireless-Device-Battery-Monitor (BatteryHub), revision `7f78da506cb7bb12904d1a8e988191854e781ede`, GPL-3.0-or-later: `sonix.rs`, `logitech.rs`, `mchose_glw.rs` provide MAX102 admission/query, HID++ voltage and GLW function-config protocol references. Upstream credits the original C++ BatteryHub, SONiX community tools, MCHOSE's M HUB protocol and Solaar.

Solaar, https://github.com/pwr-Solaar/Solaar, revision `e7304c4c451cc9bb4f206a914844525e67856a28`, GPL-3.0-or-later: `lib/logitech_receiver/hidpp20.py`, `estimate_battery_level_percentage` supplies calibration points for our bounded integer interpolation. All derived percentages are marked approximate.

FerrisPulse, https://github.com/Ferris-echo/FerrisPulse, revision `457be39fddfc0f5061bd52c46db587572b35e5e5`: `src/Hardware/MchoseDeviceHelper.cs`, `docs/HARDWARE_PROTOCOLS.md` and K99 V3 records (#68 / #74, credited to MattiaBinotto19) corroborate command05 byte40 and the frozen-on-external-power limitation. Protocol facts only; no C# implementation is copied. Rust transport, admission/checksum checks, instance isolation and synthetic tests are independently maintained. See docs/PROTOCOLS.md for validation limits.

## Further BatteryHub protocol references

Wireless-Device-Battery-Monitor, https://github.com/ferloom/Wireless-Device-Battery-Monitor, revision `7f78da506cb7bb12904d1a8e988191854e781ede`, GPL-3.0-or-later: `src/drivers/nuphy.rs`, `rainy75v2.rs`, `endgame_we.rs`, `compx.rs`, `aula.rs`, `mchose_x9.rs`. Used as protocol documentation for NuPhyIO, Rainy75 V2, Endgame Gear WE split-collection reads, G98 receiver identities and MCHOSE V9 Turbo. The upstream project credits the original C++ BatteryHub authors for NuPhyIO, WOBKEY's WOBHub and issue #1126 contributors for Rainy75 V2, OpenMouse's protocol documentation for Endgame Gear, and HaloBattery / HeadsetControl / contributor seanluo-dev (#1055) for MCHOSE headset research.

X-Battery's transports, descriptor checks, instance pairing, parsers and tests are independently implemented from these protocol facts. No OpenMouse AGPL source implementation was imported or translated. Upstream observations and synthetic fixtures are not this project's hardware acceptance; see docs/PROTOCOLS.md for exact scope and remaining validation.

## Additional MCHOSE protocol references

Wireless-Device-Battery-Monitor: https://github.com/ferloom/Wireless-Device-Battery-Monitor at `7f78da506cb7bb12904d1a8e988191854e781ede`, GPL-3.0-or-later; `aula.rs`, `mchose.rs`, `mchose_a5.rs`, `mchose_g3.rs`, `mchose_modern.rs`. Used as protocol documentation for BY FF02 admission, additional 4D IDs, G3 V2 battery reads, first-generation A5 and selected inverted Feature status families. Upstream credits Jstdi001/MCHOSE-Monitor, z750sasr/mchose-a5-pro-max-web-driver, HeyOkay/HaloBattery, Klegus/mchose-macos, alexfrih/mchose-linux and HifumiDaisuki01/MchoseBatteryTray for protocol research.

The new Rust transports, per-report descriptor checks, instance isolation and lifecycle integration are independently implemented from those facts. One first-generation A5 Ultra regression vector is the public reply documented in upstream issue #1135. Other new fixtures are synthetic and are not hardware acceptance. See docs/PROTOCOLS.md for admitted identities and excluded variants.

## VigilWatt

Repository: https://github.com/evren-oct/vigil-watt
Revision: c97adc389b60b0e945a62cddacbaaace39887723

Protocol parsing/transport research and recorded regression fixtures for THUNDEROBOT ML903 NearLink Se and AKG N9 Hybrid refer to VigilWatt's Thunderobot and Akg modules, tests and hardware documentation. Upstream credits KNA7022 (PR #25) and endermiteDOTcn (PR #44). Our hardware transport, UI and integration are maintained separately. See docs/PROTOCOLS.md for evidence and validation boundaries.

LANGTU T98 protocol research and reconstructed battery prefixes refer to VigilWatt's Langtu module and hardware documentation, credited upstream to YyingnLL / haloneko. The local Rust adapter and lifecycle integration are independently implemented; reconstructed vectors are distinguished from complete recorded frames.

GANSS GS3104T-Pro protocol research and the recorded 97% regression fixture refer to VigilWatt's Ganss module and hardware documentation, credited upstream to luze258 (PR #15). The local adapter extends the existing independently implemented AULA status transport.

Pulsar X2 V2 protocol research and recorded STATUS/POWER fixtures refer to VigilWatt's Pulsar module, tests and hardware documentation. The Rust transport, discovery and lifecycle integration are independently maintained.

Inphic ZHEN protocol research and recorded 85% discharging / 84% charging payloads refer to VigilWatt's Inphic module and hardware documentation. Tests prepend the documented report ID; other transport and lifecycle cases are synthetic.

Inphic IN9 protocol research and the complete 81% discharging / charging-placeholder fixtures refer to VigilWatt's Inphic IN9 module, tests, hardware documentation and contributor YyingnLL's issue #40 capture notes. The Rust adapter, per-device scheduling and lifecycle integration are independently maintained; boundary and transport tests use synthetic cases.

MOJHON GALE2 protocol research and recorded identity/battery fixtures refer to VigilWatt's Mojhon module, hardware documentation and USB capture records. Tests add the documented Windows zero report-ID slot and transfer padding. The Rust adapter and lifecycle integration are independently maintained.

DELUX M900 Pro protocol research and the contributor-recorded 89% discharging / charging vectors refer to VigilWatt’s Delux module, tests and hardware documentation. The Rust read-only transport and per-receiver filter are independently maintained; all other vectors and HID paths are synthetic.

HECATE Wireless Receiver (35BB:D3FB) protocol research and complete STATUS / 50% POWER fixtures refer to VigilWatt’s HecateWireless module, HecateWirelessFrameTests, PulsarCodec and HECATE hardware notes, credited upstream to 22469. The Rust transport, admission checks and lifecycle integration are independently maintained; charging semantics remain unknown and all boundary/interface fixtures are synthetic.

HECATE G5M Pro (35BB:D00B) protocol research and reconstructed status/heartbeat prefixes refer to VigilWatt’s Hecate module, codec tests and HECATE hardware notes, credited upstream to xliu. The Rust adapter and per-receiver query scheduling are independently maintained; zero-filled fixtures are reconstructions, not complete recorded captures.

AULA G9 protocol research and reconstructed status fields refer to VigilWatt’s AulaG9 module, AulaG9L9AndVgnV98Tests and AULA hardware notes, credited upstream to wx2995 (PR #31). The Rust read-only transport and lifecycle integration are independently maintained; zero-filled fixtures are reconstructions, not complete raw captures.

AULA L9 Ultra protocol research and reconstructed status fields refer to VigilWatt’s AulaL9Codec, Aula plugin, AulaG9L9AndVgnV98Tests and AULA hardware notes, credited upstream to wx2995 (PR #31). Local transport and scheduling are independently maintained; fixtures reconstruct documented fields rather than complete raw captures.

MCHOSE A5 V2 Ultra protocol research and the published 100% reply vector refer to VigilWatt’s MchoseA5Codec, MchoseMouseProtocol, codec tests and MCHOSE hardware notes, credited upstream to kaniu. The Rust exact-length transfer, notification gating and lifecycle integration are independently maintained.

Razer Kraken V4 protocol research and complete 63% battery / not-charging replies refer to VigilWatt’s RazerKraken module, codec tests and device notes, credited upstream to kaniu. The Rust alternating query scheduler pairs samples conservatively and preserves the battery measurement time.

MIT License

Copyright (c) 2026 evren

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## zowie-battery-tray & Wireless-Device-Battery-Monitor

- Repository: https://github.com/IgnacioBarb/zowie-battery-tray (MIT License)
- Repository: https://github.com/ferloom/Wireless-Device-Battery-Monitor (GPL-3.0-or-later)

BenQ ZOWIE wireless mouse read-only battery protocol research (DW series `04A5:800A`, U2 `04A5:8008`, and EC-CW series `04A5:8005` / `04A5:8006` report layouts, LED voltage curve, and dock charging heuristic) references public findings from `zowie-battery-tray` and `Wireless-Device-Battery-Monitor`. X-Battery's `src/backends/zowie.rs` transport, descriptor admission, dual-receiver isolation, silent backoff, and lifecycle integration are independently implemented.

## HyperHeadset

Repository: https://github.com/LennardKittner/HyperHeadset
Revision: 45757661fdd7bfcd53601f4ca347c5cf7b505a9d

Cloud II Wireless 20-byte request research uses cloud_ii_wireless_dts.rs. Local Rust transport, descriptor checks and integration are independently maintained.

MIT License

Copyright (c) 2023 Lennard Kittner

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## mouse-battery-tray

Repository: https://github.com/minghao680/mouse-battery-tray
Revision: c94144bdc24bfcabb01badbbcabcf36b30ecdfa3

Inphic 1EA7:0064 protocol and read-before-output ordering refer to MouseBatteryTray.cs. The local adapter uses the existing cancellable Rust HID transport and stricter response validation.

MIT License

Copyright (c) 2026 huanghao680

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## Rapoo and ROG protocol references

- Wireless-Device-Battery-Monitor: https://github.com/ferloom/Wireless-Device-Battery-Monitor at `7f78da506cb7bb12904d1a8e988191854e781ede`, GPL-3.0-or-later, `rapoo.rs`. Used for VT3 PRO MAX receiver identity, seven-byte passive status and battery/charge fields.
- G-Helper: https://github.com/seerge/g-helper at `ddece35f5cb3b19b46ad88db1e06d3db036f511f`, GPL-3.0, `Azoth.cs`, `AsusKeyboard.cs` and `PeripheralsProvider.cs`. Used for OMNI pairing, keyboard collection identity and Azoth battery fields.

The local Rust adapters, descriptor admission, scheduling and lifecycle integration are independently implemented. Protocol fixtures are reconstructed synthetic tests, not complete recorded captures or this project's hardware acceptance. No implementation from zbndev/rapoo_battery was imported. See docs/PROTOCOLS.md for scope and validation limits.

## Rapoo 2-in-1 mouse receiver

- Wireless-Device-Battery-Monitor (BatteryHub), GPL-3.0-or-later, https://github.com/ferloom/Wireless-Device-Battery-Monitor/blob/c023afc9ad0bcd4cea747b6e31e39ff00ea09537/src/drivers/rapoo.rs and https://github.com/ferloom/Wireless-Device-Battery-Monitor/issues/1048 document the 24AE:1235 combo receiver, its seven-byte FF00:0002 mouse report, three-second cadence and owner-confirmed battery level. X-Battery reuses its existing passive decoder. No upstream driver code is included.

## BatteryHub v3.1 read-only compatibility and issue #190

The selected battery request encoders and decoders under
`src/backends/readonly_table/batteryhub/` and `batteryhub.rs` are adapted
from the Rust drivers in [ferloom/Wireless-Device-Battery-Monitor](https://github.com/ferloom/Wireless-Device-Battery-Monitor/tree/b63efa738d2f1b9d32ac91a65ed9c79b48d667cf/src/drivers)
(v3.1, GPL-3.0-or-later). The machine-readable receiver table comes from
`src/drivers/known_receivers.rs`. Its snapshot and individual file revisions
are recorded in `protocols/upstream/batteryhub/source.json`. The upstream
authors credit the original C++ BatteryHub and device protocol contributors.
X-Battery supplies its own discovery, transport, scheduling and access controls.

Thanks to the contributor of [X-Battery #190](https://github.com/youmikk/X-Battery/issues/190)
for the customized source based on X-Battery 1.6.1. The GM3323D extension
of the shared receiver follows its BatteryHub reader and GM3323D.md.
The physical-pixel text rendering and taskbar measurement changes adapt
its X-Battery modifications under GPL-3.0-only. No third-party icon artwork,
hover card, focus guard or noncommercial taskbar renderer is included.
