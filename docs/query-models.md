# 固定电量查询模板

由 `x-battery-adapt.exe query-table` 生成。列出已登记的精确 VID/PID，不代表逐台实测。仅内置的分组不能通过签名包新增型号。可追加的分组仍须满足接口、产品名称、报告长度和冲突检查。

| 协议配置 | VID | Page | Usage | MI | 设备 | 独立包 | 登记数 |
| --- | --- | --- | --- | --- | --- | --- | ---: |
| ajazz-hechi-363c | 363C | FFA0 | 0002 | 任意 | Mouse | 可追加 | 37 |
| ajazz-hechi-373b | 373B | FFA0 | 0002 | 任意 | Mouse | 仅内置 | 2 |
| chaos-usb-1915 | 1915 | FF00 | 0001 | 任意 | Mouse | 可追加 | 4 |
| chaos-wireless-1915 | 1915 | FF0A | 0001 | 任意 | Mouse | 仅内置 | 8 |
| cherry-0-046a | 046A | FF1C | 0092 | 任意 | Keyboard | 可追加 | 1 |
| cherry-1-046a | 046A | FF1C | 0092 | 任意 | Keyboard | 可追加 | 1 |
| cherry-2-046a | 046A | FF1C | 0092 | 任意 | Keyboard | 可追加 | 6 |
| cherry-3-046a-mi0 | 046A | FF1C | 0092 | 00 | Keyboard | 可追加 | 1 |
| cherry-3-046a-mi1 | 046A | FF1C | 0092 | 01 | Keyboard | 可追加 | 1 |
| compx17-3537 | 3537 | FF02 | 0002 | 任意 | Mouse | 仅内置 | 1 |
| compx17-35bb | 35BB | FF02 | 0002 | 任意 | Mouse | 仅内置 | 3 |
| compx17-3710 | 3710 | FF02 | 0002 | 任意 | Mouse | 可追加 | 3 |
| compx17-391d | 391D | FF02 | 0002 | 任意 | Mouse | 仅内置 | 9 |
| eweadn-beiyin-372e | 372E | FF00 | 0001 | 任意 | Mouse | 可追加 | 9 |
| eweadn-beiyin-374a | 374A | 厂商页 | 0001 | 任意 | Mouse | 可追加 | 13 |
| gwolves-usb-33e4 | 33E4 | 厂商页 | 任意 | 任意 | Mouse | 仅内置 | 18 |
| gwolves-wireless-33e4 | 33E4 | 厂商页 | 任意 | 任意 | Mouse | 仅内置 | 22 |
| jabra-04-u1-0b0e | 0B0E | FF00 | 0001 | 任意 | Headset | 可追加 | 5 |
| jabra-04-u5-0b0e | 0B0E | FF00 | 0005 | 任意 | Headset | 可追加 | 4 |
| jabra-08-u1-0b0e | 0B0E | FF00 | 0001 | 任意 | Headset | 可追加 | 3 |
| jabra-08-u5-0b0e | 0B0E | FF00 | 0005 | 任意 | Headset | 可追加 | 3 |
| jbl-v3-0ecb | 0ECB | FF12 | 任意 | 任意 | Headset | 可追加 | 14 |
| kp40-dual-20bc | 20BC | 00FF / FF00 | 0003 | 任意 | Gamepad | 可追加 | 2 |
| kp40-dual-20dd | 20DD | 00FF / FF00 | 0003 | 任意 | Gamepad | 可追加 | 2 |
| kp40-plain-20bc | 20BC | 00FF / FF00 | 0003 | 任意 | Gamepad | 可追加 | 25 |
| kp40-plain-20dd | 20DD | 00FF / FF00 | 0003 | 任意 | Gamepad | 可追加 | 24 |
| kp40-scrambled-20bc | 20BC | 00FF / FF00 | 0003 | 任意 | Gamepad | 可追加 | 10 |
| kp40-scrambled-20dd | 20DD | 00FF / FF00 | 0003 | 任意 | Gamepad | 可追加 | 10 |
| ninjutso-compact-1915 | 1915 | FFA0 | 0001 | 任意 | Mouse | 可追加 | 2 |
| ninjutso-standard-1915 | 1915 | FFA0 | 0001 | 任意 | Mouse | 可追加 | 12 |
| nordic-ff0a-1915 | 1915 | FF0A | 0001 | 任意 | Mouse | 仅内置 | 1 |
| nordic-ff0a-3434 | 3434 | FF0A | 0001 | 任意 | Mouse | 可追加 | 5 |
| nordic-ffc1-3434 | 3434 | FFC1 | 0001 | 任意 | Mouse | 可追加 | 1 |
| rawm-usb-1915 | 1915 | FF00 | 0001 | 任意 | Mouse | 可追加 | 4 |
| rawm-wireless-1915 | 1915 | FF00 | 0001 | 任意 | Mouse | 可追加 | 10 |
| rongyuan-f7-keyboard-3151-mi2 | 3151 | 厂商页 | 0002 | 02 | Keyboard | 仅内置 | 5 |
| rongyuan-f7-keyboard-391d-mi2 | 391D | 厂商页 | 0002 | 02 | Keyboard | 仅内置 | 2 |
| rongyuan-f7-mouse-3151 | 3151 | 厂商页 | 0002 | 任意 | Mouse | 仅内置 | 1 |
| rongyuan-f7-mouse-374a-mi2 | 374A | 厂商页 | 0002 | 02 | Mouse | 仅内置 | 1 |
| sinowealth65-258a | 258A | FFA0 | 任意 | 任意 | Mouse | 仅内置 | 1 |
| sinowealth65-33e4 | 33E4 | 厂商页 | 任意 | 任意 | Mouse | 仅内置 | 20 |
| sinowealth65-3973 | 3973 | FFA0 | 0002 | 任意 | Mouse | 可追加 | 3 |
| skn-8k-362d | 362D | FFC1 | 0001 | 任意 | Mouse | 可追加 | 2 |
| skn-8k-391d | 391D | FFC1 | 0001 | 任意 | Mouse | 仅内置 | 9 |
| skn-8k-391d-mi1 | 391D | FFC1 | 0001 | 01 | Mouse | 仅内置 | 8 |
| skn-8k-391d-mi2 | 391D | FFC1 | 0001 | 02 | Mouse | 仅内置 | 1 |

## 已登记型号

| VID:PID | 型号 | 协议配置 |
| --- | --- | --- |
| 363C:EA00 | AUSDOM M06 Pro | ajazz-hechi-363c |
| 363C:EA01 | AUSDOM M06 Pro | ajazz-hechi-363c |
| 363C:EA03 | AUSDOM M05 Pro | ajazz-hechi-363c |
| 363C:ED00 | AJAZZ AJ200 | ajazz-hechi-363c |
| 363C:ED05 | AJAZZ AJ200 | ajazz-hechi-363c |
| 363C:ED08 | AJAZZ AJ200 | ajazz-hechi-363c |
| 363C:ED0A | AJAZZ AJ200 | ajazz-hechi-363c |
| 363C:ED0C | AJAZZ AJ200 | ajazz-hechi-363c |
| 363C:ED1C | AJAZZ AJ200P | ajazz-hechi-363c |
| 363C:ED1E | AJAZZ AJ200 | ajazz-hechi-363c |
| 363C:ED26 | AJAZZ AJ200 | ajazz-hechi-363c |
| 363C:FC08 | AJAZZ AJ200 | ajazz-hechi-363c |
| 363C:FC0A | AJAZZ AJ200 | ajazz-hechi-363c |
| 363C:FC0C | AJAZZ AJ200 | ajazz-hechi-363c |
| 363C:FC1C | AJAZZ AJ200P | ajazz-hechi-363c |
| 363C:FC1E | AJAZZ AJ200 | ajazz-hechi-363c |
| 363C:FC26 | AJAZZ AJ200 | ajazz-hechi-363c |
| 363C:FD01 | AUSDOM G03 SE | ajazz-hechi-363c |
| 363C:FD02 | AUSDOM G03 SE | ajazz-hechi-363c |
| 363C:FD05 | AUSDOM G03 GT | ajazz-hechi-363c |
| 363C:FD06 | AUSDOM G03 GT | ajazz-hechi-363c |
| 363C:FD07 | AUSDOM G02 | ajazz-hechi-363c |
| 363C:FD08 | AUSDOM G02 | ajazz-hechi-363c |
| 363C:FD09 | AUSDOM G02 Max | ajazz-hechi-363c |
| 363C:FD0A | AUSDOM G02 Max | ajazz-hechi-363c |
| 363C:FF92 | AUSDOM G04 AIR Nearlink | ajazz-hechi-363c |
| 363C:FF93 | AUSDOM G04 AIR | ajazz-hechi-363c |
| 363C:FF94 | AUSDOM G03 AIR | ajazz-hechi-363c |
| 363C:FF95 | AUSDOM G03 AIR | ajazz-hechi-363c |
| 363C:FF98 | AUSDOM G03 Pro | ajazz-hechi-363c |
| 363C:FF99 | AUSDOM G03 Pro | ajazz-hechi-363c |
| 363C:FF9A | AUSDOM G04 Pro | ajazz-hechi-363c |
| 363C:FF9B | AUSDOM G04 Pro | ajazz-hechi-363c |
| 363C:FF9C | AUSDOM G04 Ultra | ajazz-hechi-363c |
| 363C:FF9D | AUSDOM G04 Ultra | ajazz-hechi-363c |
| 363C:FF9E | AUSDOM G03 Ultra | ajazz-hechi-363c |
| 363C:FF9F | AUSDOM G03 Ultra | ajazz-hechi-363c |
| 373B:1196 | ATK A9 PRO MAX 8K | ajazz-hechi-373b |
| 373B:1148 | ATK HECHI 1K Mouse | ajazz-hechi-373b |
| 1915:520B | CHAOS M1 | chaos-usb-1915 |
| 1915:530B | CHAOS M1 PRO | chaos-usb-1915 |
| 1915:540B | CHAOS M2 PRO | chaos-usb-1915 |
| 1915:550B | CHAOS M3 PRO | chaos-usb-1915 |
| 1915:520C | CHAOS M1 | chaos-wireless-1915 |
| 1915:521C | CHAOS M1 | chaos-wireless-1915 |
| 1915:530C | CHAOS M1 PRO | chaos-wireless-1915 |
| 1915:531C | CHAOS M1 PRO | chaos-wireless-1915 |
| 1915:540C | CHAOS M2 PRO | chaos-wireless-1915 |
| 1915:541C | CHAOS M2 PRO | chaos-wireless-1915 |
| 1915:550C | CHAOS M3 PRO | chaos-wireless-1915 |
| 1915:551C | CHAOS M3 PRO | chaos-wireless-1915 |
| 046A:0144 | CHERRY XTRFY K63W Pro | cherry-0-046a |
| 046A:01AC | CHERRY MX 2.0S Wireless | cherry-1-046a |
| 046A:00EA | CHERRY MX 3.0S Wireless | cherry-2-046a |
| 046A:00E3 | CHERRY MX 3.0S Wireless | cherry-2-046a |
| 046A:01C3 | CHERRY MX 8.2 Xaga | cherry-2-046a |
| 046A:01CF | CHERRY MX 3.0S Pokemon | cherry-2-046a |
| 046A:01DA | CHERRY MX 8.3 | cherry-2-046a |
| 046A:01DB | CHERRY MX 8.3 | cherry-2-046a |
| 046A:00EC | CHERRY MX 8.2 TKL Wireless | cherry-3-046a-mi0 |
| 046A:01E8 | CHERRY PIXIU98 | cherry-3-046a-mi1 |
| 3537:2106 | VXE R1 Wireless | compx17-3537 |
| 35BB:D013 | HECATE G5M Pro / Ultra | compx17-35bb |
| 35BB:D017 | HECATE G5M Ultra | compx17-35bb |
| 35BB:D011 | HECATE G2M Pro | compx17-35bb |
| 3710:3414 | Pulsar X2 CrazyLight Mini (USB) | compx17-3710 |
| 3710:5406 | Pulsar X2 CrazyLight Mini | compx17-3710 |
| 3710:5501 | Pulsar Link 8K Dongle | compx17-3710 |
| 391D:1005 | VGN Dragonfly 3 Master (USB) | compx17-391d |
| 391D:102D | VGN Dragonfly F2 MasterGT | compx17-391d |
| 391D:1039 | VGN Dragonfly 3 MINI SE+ | compx17-391d |
| 391D:1A05 | VGN Dragonfly 3 Master | compx17-391d |
| 391D:1A1A | VGN Dragonfly 3 MasterGT | compx17-391d |
| 391D:1A2F | VGN Dragonfly Y2 V2 MasterGT | compx17-391d |
| 391D:1A30 | VGN Dragonfly F2 Turbo | compx17-391d |
| 391D:1A31 | VGN Dragonfly F2 Turbo+ | compx17-391d |
| 391D:1A32 | VGN Dragonfly F1 V2 SE+ | compx17-391d |
| 372E:1027 | EWEADN 2.4G 鼠标 | eweadn-beiyin-372e |
| 372E:1029 | EWEADN 2.4G 鼠标 | eweadn-beiyin-372e |
| 372E:103D | EWEADN 2.4G 鼠标 | eweadn-beiyin-372e |
| 372E:105E | EWEADN 2.4G 鼠标 | eweadn-beiyin-372e |
| 372E:106E | EWEADN 2.4G 鼠标 | eweadn-beiyin-372e |
| 372E:107B | EWEADN 2.4G 鼠标 | eweadn-beiyin-372e |
| 372E:107C | EWEADN 2.4G 鼠标 | eweadn-beiyin-372e |
| 372E:108A | EWEADN 2.4G 鼠标 | eweadn-beiyin-372e |
| 372E:108D | EWEADN 2.4G 鼠标 | eweadn-beiyin-372e |
| 374A:A301 | Valkyrie M1 PRO | eweadn-beiyin-374a |
| 374A:A302 | Valkyrie M1 PRO | eweadn-beiyin-374a |
| 374A:A304 | Valkyrie M2 | eweadn-beiyin-374a |
| 374A:A305 | Valkyrie M2 | eweadn-beiyin-374a |
| 374A:A307 | Valkyrie M2 Pro | eweadn-beiyin-374a |
| 374A:A308 | Valkyrie M2 Pro | eweadn-beiyin-374a |
| 374A:A312 | Valkyrie M3 | eweadn-beiyin-374a |
| 374A:A313 | Valkyrie M3 | eweadn-beiyin-374a |
| 374A:A315 | Valkyrie M3 PRO | eweadn-beiyin-374a |
| 374A:A316 | Valkyrie M3 PRO | eweadn-beiyin-374a |
| 374A:A324 | Valkyrie M5 PRO | eweadn-beiyin-374a |
| 374A:A325 | Valkyrie M5 PRO | eweadn-beiyin-374a |
| 374A:A327 | Valkyrie M5 PRO | eweadn-beiyin-374a |
| 33E4:2708 | G-Wolves HTX Mini (USB) | gwolves-usb-33e4 |
| 33E4:3508 | G-Wolves Fenrir (USB) | gwolves-usb-33e4 |
| 33E4:3708 | G-Wolves Fenrir Max (USB) | gwolves-usb-33e4 |
| 33E4:3908 | G-Wolves VUK (USB) | gwolves-usb-33e4 |
| 33E4:5308 | G-Wolves HTS Ultra (USB) | gwolves-usb-33e4 |
| 33E4:5404 | G-Wolves HTS Plus ACE (USB) | gwolves-usb-33e4 |
| 33E4:5408 | G-Wolves HTS Plus (USB) | gwolves-usb-33e4 |
| 33E4:5704 | G-Wolves HTX ACE (USB) | gwolves-usb-33e4 |
| 33E4:5708 | G-Wolves HTX (USB) | gwolves-usb-33e4 |
| 33E4:5804 | G-Wolves HSK Pro ACE (USB) | gwolves-usb-33e4 |
| 33E4:5808 | G-Wolves HSK Pro (USB) | gwolves-usb-33e4 |
| 33E4:5904 | G-Wolves HSK Plus ACE (USB) | gwolves-usb-33e4 |
| 33E4:5908 | G-Wolves HSK Plus (USB) | gwolves-usb-33e4 |
| 33E4:7204 | G-Wolves HSK Lite (USB) | gwolves-usb-33e4 |
| 33E4:7704 | G-Wolves HTR (USB) | gwolves-usb-33e4 |
| 33E4:7708 | G-Wolves HTR Pro (USB) | gwolves-usb-33e4 |
| 33E4:7904 | G-Wolves HT-S2 (USB) | gwolves-usb-33e4 |
| 33E4:7908 | G-Wolves HT-S2 Pro (USB) | gwolves-usb-33e4 |
| 33E4:2717 | G-Wolves HTX Mini | gwolves-wireless-33e4 |
| 33E4:3517 | G-Wolves Fenrir | gwolves-wireless-33e4 |
| 33E4:3717 | G-Wolves Fenrir Max | gwolves-wireless-33e4 |
| 33E4:3917 | G-Wolves VUK | gwolves-wireless-33e4 |
| 33E4:5317 | G-Wolves HTS Ultra | gwolves-wireless-33e4 |
| 33E4:5403 | G-Wolves HTS Plus ACE | gwolves-wireless-33e4 |
| 33E4:5417 | G-Wolves HTS Plus | gwolves-wireless-33e4 |
| 33E4:5407 | G-Wolves HTS Plus | gwolves-wireless-33e4 |
| 33E4:5703 | G-Wolves HTX ACE | gwolves-wireless-33e4 |
| 33E4:5717 | G-Wolves HTX | gwolves-wireless-33e4 |
| 33E4:5707 | G-Wolves HTX | gwolves-wireless-33e4 |
| 33E4:5803 | G-Wolves HSK Pro ACE | gwolves-wireless-33e4 |
| 33E4:5817 | G-Wolves HSK Pro | gwolves-wireless-33e4 |
| 33E4:5807 | G-Wolves HSK Pro | gwolves-wireless-33e4 |
| 33E4:5903 | G-Wolves HSK Plus ACE | gwolves-wireless-33e4 |
| 33E4:5917 | G-Wolves HSK Plus | gwolves-wireless-33e4 |
| 33E4:5907 | G-Wolves HSK Plus | gwolves-wireless-33e4 |
| 33E4:7203 | G-Wolves HSK Lite | gwolves-wireless-33e4 |
| 33E4:7713 | G-Wolves HTR | gwolves-wireless-33e4 |
| 33E4:7717 | G-Wolves HTR Pro | gwolves-wireless-33e4 |
| 33E4:7913 | G-Wolves HT-S2 | gwolves-wireless-33e4 |
| 33E4:7917 | G-Wolves HT-S2 Pro | gwolves-wireless-33e4 |
| 0B0E:24C7 | Jabra Link 380 | jabra-04-u1-0b0e |
| 0B0E:24C8 | Jabra Link 380 | jabra-04-u1-0b0e |
| 0B0E:24C9 | Jabra Link 380 | jabra-04-u1-0b0e |
| 0B0E:24CA | Jabra Link 380 | jabra-04-u1-0b0e |
| 0B0E:24E9 | Jabra Link 380 | jabra-04-u1-0b0e |
| 0B0E:2E57 | Jabra Link 390 | jabra-04-u5-0b0e |
| 0B0E:2E50 | Jabra Link 390 | jabra-04-u5-0b0e |
| 0B0E:2E51 | Jabra Link 390 | jabra-04-u5-0b0e |
| 0B0E:2E56 | Jabra Link 390 | jabra-04-u5-0b0e |
| 0B0E:2517 | Jabra Evolve2 65 Flex | jabra-08-u1-0b0e |
| 0B0E:2518 | Jabra Evolve2 65 Flex | jabra-08-u1-0b0e |
| 0B0E:2519 | Jabra Evolve2 65 Flex | jabra-08-u1-0b0e |
| 0B0E:2546 | Jabra Evolve3 75 | jabra-08-u5-0b0e |
| 0B0E:2547 | Jabra Evolve3 75 | jabra-08-u5-0b0e |
| 0B0E:2548 | Jabra Evolve3 75 | jabra-08-u5-0b0e |
| 0ECB:2125 | JBL Quantum 650 Wireless | jbl-v3-0ecb |
| 0ECB:2126 | JBL Quantum 650 Wireless (USB) | jbl-v3-0ecb |
| 0ECB:213B | JBL Quantum 650X Wireless | jbl-v3-0ecb |
| 0ECB:213D | JBL Quantum 650X Wireless (USB) | jbl-v3-0ecb |
| 0ECB:2127 | JBL Quantum 950 Wireless | jbl-v3-0ecb |
| 0ECB:2128 | JBL Quantum 950 Wireless (USB) | jbl-v3-0ecb |
| 0ECB:213E | JBL Quantum 950X Wireless | jbl-v3-0ecb |
| 0ECB:2140 | JBL Quantum 950X Wireless (USB) | jbl-v3-0ecb |
| 0ECB:218D | JBL Quantum 520 Wireless | jbl-v3-0ecb |
| 0ECB:218E | JBL Quantum 520 Wireless (USB) | jbl-v3-0ecb |
| 0ECB:21A7 | JBL Quantum 520X Wireless | jbl-v3-0ecb |
| 0ECB:21A9 | JBL Quantum 520X Wireless (USB) | jbl-v3-0ecb |
| 0ECB:219A | JBL Quantum 850 Wireless | jbl-v3-0ecb |
| 0ECB:219B | JBL Quantum 850 Wireless (USB) | jbl-v3-0ecb |
| 20BC:5125 | BETOP Kunpeng 40 | kp40-dual-20bc |
| 20BC:5127 | BETOP Kunpeng 40 | kp40-dual-20bc |
| 20DD:5125 | BETOP Kunpeng 40 | kp40-dual-20dd |
| 20DD:5127 | BETOP Kunpeng 40 | kp40-dual-20dd |
| 20BC:515C | Beitong KP40D | kp40-plain-20bc |
| 20BC:512F | BETOP Gamepad | kp40-plain-20bc |
| 20BC:5130 | BETOP Gamepad | kp40-plain-20bc |
| 20BC:5133 | BETOP Gamepad | kp40-plain-20bc |
| 20BC:5134 | BETOP Gamepad | kp40-plain-20bc |
| 20BC:5149 | BETOP Gamepad | kp40-plain-20bc |
| 20BC:514A | BETOP Gamepad | kp40-plain-20bc |
| 20BC:5150 | BETOP Gamepad | kp40-plain-20bc |
| 20BC:5151 | BETOP Gamepad | kp40-plain-20bc |
| 20BC:5152 | BETOP Gamepad | kp40-plain-20bc |
| 20BC:5153 | BETOP Gamepad | kp40-plain-20bc |
| 20BC:5158 | BETOP Gamepad | kp40-plain-20bc |
| 20BC:5159 | BETOP Gamepad | kp40-plain-20bc |
| 20BC:515B | BETOP Kunpeng 40 | kp40-plain-20bc |
| 20BC:515F | BETOP Gamepad | kp40-plain-20bc |
| 20BC:5160 | BETOP Gamepad | kp40-plain-20bc |
| 20BC:5163 | BETOP Kunpeng 40 | kp40-plain-20bc |
| 20BC:5164 | BETOP Kunpeng 40 | kp40-plain-20bc |
| 20BC:5165 | BETOP Kunpeng 40 | kp40-plain-20bc |
| 20BC:5166 | BETOP Kunpeng 40 | kp40-plain-20bc |
| 20BC:516D | BETOP Gamepad | kp40-plain-20bc |
| 20BC:516E | BETOP Gamepad | kp40-plain-20bc |
| 20BC:516F | BETOP Gamepad | kp40-plain-20bc |
| 20BC:5170 | BETOP Gamepad | kp40-plain-20bc |
| 20BC:5174 | BETOP Kunpeng 70C | kp40-plain-20bc |
| 20DD:512F | BETOP Gamepad | kp40-plain-20dd |
| 20DD:5130 | BETOP Gamepad | kp40-plain-20dd |
| 20DD:5133 | BETOP Gamepad | kp40-plain-20dd |
| 20DD:5134 | BETOP Gamepad | kp40-plain-20dd |
| 20DD:5149 | BETOP Gamepad | kp40-plain-20dd |
| 20DD:514A | BETOP Gamepad | kp40-plain-20dd |
| 20DD:5150 | BETOP Gamepad | kp40-plain-20dd |
| 20DD:5151 | BETOP Gamepad | kp40-plain-20dd |
| 20DD:5152 | BETOP Gamepad | kp40-plain-20dd |
| 20DD:5153 | BETOP Gamepad | kp40-plain-20dd |
| 20DD:5158 | BETOP Gamepad | kp40-plain-20dd |
| 20DD:5159 | BETOP Gamepad | kp40-plain-20dd |
| 20DD:515B | BETOP Kunpeng 40 | kp40-plain-20dd |
| 20DD:515C | BETOP Kunpeng 40 | kp40-plain-20dd |
| 20DD:515F | BETOP Gamepad | kp40-plain-20dd |
| 20DD:5160 | BETOP Gamepad | kp40-plain-20dd |
| 20DD:5163 | BETOP Kunpeng 40 | kp40-plain-20dd |
| 20DD:5164 | BETOP Kunpeng 40 | kp40-plain-20dd |
| 20DD:5165 | BETOP Kunpeng 40 | kp40-plain-20dd |
| 20DD:5166 | BETOP Kunpeng 40 | kp40-plain-20dd |
| 20DD:516D | BETOP Gamepad | kp40-plain-20dd |
| 20DD:516E | BETOP Gamepad | kp40-plain-20dd |
| 20DD:516F | BETOP Gamepad | kp40-plain-20dd |
| 20DD:5170 | BETOP Gamepad | kp40-plain-20dd |
| 20BC:5126 | BETOP Kunpeng 20 | kp40-scrambled-20bc |
| 20BC:5128 | BETOP Kunpeng 20 | kp40-scrambled-20bc |
| 20BC:5145 | BETOP Kunpeng 40 | kp40-scrambled-20bc |
| 20BC:5146 | BETOP Kunpeng 40 | kp40-scrambled-20bc |
| 20BC:5154 | BETOP Kunpeng 40 | kp40-scrambled-20bc |
| 20BC:5155 | BETOP Kunpeng 40 | kp40-scrambled-20bc |
| 20BC:515D | BETOP Kunpeng 40 | kp40-scrambled-20bc |
| 20BC:515E | BETOP Kunpeng 40 | kp40-scrambled-20bc |
| 20BC:5169 | BETOP Kunpeng 40 | kp40-scrambled-20bc |
| 20BC:516A | BETOP Kunpeng 40 | kp40-scrambled-20bc |
| 20DD:5126 | BETOP Kunpeng 20 | kp40-scrambled-20dd |
| 20DD:5128 | BETOP Kunpeng 20 | kp40-scrambled-20dd |
| 20DD:5145 | BETOP Kunpeng 40 | kp40-scrambled-20dd |
| 20DD:5146 | BETOP Kunpeng 40 | kp40-scrambled-20dd |
| 20DD:5154 | BETOP Kunpeng 40 | kp40-scrambled-20dd |
| 20DD:5155 | BETOP Kunpeng 40 | kp40-scrambled-20dd |
| 20DD:515D | BETOP Kunpeng 40 | kp40-scrambled-20dd |
| 20DD:515E | BETOP Kunpeng 40 | kp40-scrambled-20dd |
| 20DD:5169 | BETOP Kunpeng 40 | kp40-scrambled-20dd |
| 20DD:516A | BETOP Kunpeng 40 | kp40-scrambled-20dd |
| 1915:AE8A | Ninjutso Sora V2 8K | ninjutso-compact-1915 |
| 1915:AE8C | Ninjutso Sora V2 8K | ninjutso-compact-1915 |
| 1915:AE1C | Ninjutso Sora V2 | ninjutso-standard-1915 |
| 1915:AE11 | Ninjutso Sora V2 | ninjutso-standard-1915 |
| 1915:AE12 | Ninjutso Sora V2 | ninjutso-standard-1915 |
| 1915:AE13 | Ninjutso Sora V2 | ninjutso-standard-1915 |
| 1915:AE14 | Ninjutso Sora V2 | ninjutso-standard-1915 |
| 1915:AE15 | Ninjutso Sora V2 | ninjutso-standard-1915 |
| 1915:AE16 | Ninjutso Sora V2 | ninjutso-standard-1915 |
| 1915:AC11 | Sprime PM1 (USB) | ninjutso-standard-1915 |
| 1915:AC12 | Sprime PM1 (USB) | ninjutso-standard-1915 |
| 1915:AC13 | Sprime PM1 (USB) | ninjutso-standard-1915 |
| 1915:AC1C | Sprime PM1 | ninjutso-standard-1915 |
| 1915:AD8C | Sprime PM1 | ninjutso-standard-1915 |
| 1915:0728 | Waizowl OGM 8K | nordic-ff0a-1915 |
| 3434:D03C | Keychron M3 4K | nordic-ff0a-3434 |
| 3434:D037 | Keychron M3 Mini 4K | nordic-ff0a-3434 |
| 3434:D041 | Keychron M3 Mini 4K | nordic-ff0a-3434 |
| 3434:D045 | Keychron M3 Mini 4K | nordic-ff0a-3434 |
| 3434:D046 | Keychron M6 4K | nordic-ff0a-3434 |
| 3434:D049 | Keychron Wireless Mouse 8K | nordic-ffc1-3434 |
| 1915:232C | RAWM SA-MH01 | rawm-usb-1915 |
| 1915:2348 | RAWM Wireless Mouse | rawm-usb-1915 |
| 1915:2349 | RAWM Wireless Mouse | rawm-usb-1915 |
| 1915:2352 | RAWM Wireless Mouse | rawm-usb-1915 |
| 1915:232A | RAWM SA-MH01 | rawm-wireless-1915 |
| 1915:232B | RAWM Wireless Mouse | rawm-wireless-1915 |
| 1915:2328 | RAWM Wireless Mouse | rawm-wireless-1915 |
| 1915:2335 | RAWM Wireless Mouse | rawm-wireless-1915 |
| 1915:2336 | RAWM Wireless Mouse | rawm-wireless-1915 |
| 1915:233B | RAWM Wireless Mouse | rawm-wireless-1915 |
| 1915:233C | RAWM Wireless Mouse | rawm-wireless-1915 |
| 1915:2346 | RAWM Wireless Mouse | rawm-wireless-1915 |
| 1915:2347 | RAWM Wireless Mouse | rawm-wireless-1915 |
| 1915:234B | RAWM Wireless Mouse | rawm-wireless-1915 |
| 3151:4011 | AJAZZ AK870 | rongyuan-f7-keyboard-3151-mi2 |
| 3151:502B | CAROTMAS Mars68 | rongyuan-f7-keyboard-3151-mi2 |
| 3151:502F | ZAP68 | rongyuan-f7-keyboard-3151-mi2 |
| 3151:5038 | MonsGeek M2 V5 HE | rongyuan-f7-keyboard-3151-mi2 |
| 3151:5055 | VGN Neon75 Extreme | rongyuan-f7-keyboard-3151-mi2 |
| 391D:2A05 | VGN Neon75 Air | rongyuan-f7-keyboard-391d-mi2 |
| 391D:2A07 | VGN Neon75 Turbo | rongyuan-f7-keyboard-391d-mi2 |
| 3151:5043 | WOB Rainy S1 | rongyuan-f7-mouse-3151 |
| 374A:0331 | Valkyrie VK M3 Basic | rongyuan-f7-mouse-374a-mi2 |
| 258A:2022 | Glorious Model O Wireless | sinowealth65-258a |
| 33E4:3608 | G-Wolves Fenrir Pro (USB) | sinowealth65-33e4 |
| 33E4:3617 | G-Wolves Fenrir Pro | sinowealth65-33e4 |
| 33E4:3808 | G-Wolves HTM Plus (USB) | sinowealth65-33e4 |
| 33E4:3817 | G-Wolves HTM Plus | sinowealth65-33e4 |
| 33E4:5608 | G-Wolves HTXU (USB) | sinowealth65-33e4 |
| 33E4:5617 | G-Wolves HTXU | sinowealth65-33e4 |
| 33E4:6808 | G-Wolves HSK Pro 2.0 (USB) | sinowealth65-33e4 |
| 33E4:6817 | G-Wolves HSK Pro 2.0 | sinowealth65-33e4 |
| 33E4:5418 | G-Wolves Mouse (USB) | sinowealth65-33e4 |
| 33E4:5419 | G-Wolves Mouse (USB) | sinowealth65-33e4 |
| 33E4:5219 | G-Wolves Mouse (USB) | sinowealth65-33e4 |
| 33E4:4718 | G-Wolves Mouse (USB) | sinowealth65-33e4 |
| 33E4:4719 | G-Wolves Mouse (USB) | sinowealth65-33e4 |
| 33E4:5618 | G-Wolves Mouse (USB) | sinowealth65-33e4 |
| 33E4:5619 | G-Wolves Mouse (USB) | sinowealth65-33e4 |
| 33E4:3619 | G-Wolves Mouse (USB) | sinowealth65-33e4 |
| 33E4:3519 | G-Wolves Mouse (USB) | sinowealth65-33e4 |
| 33E4:2719 | G-Wolves Mouse (USB) | sinowealth65-33e4 |
| 33E4:4219 | G-Wolves Mouse (USB) | sinowealth65-33e4 |
| 33E4:3854 | G-Wolves Mouse (USB) | sinowealth65-33e4 |
| 3973:0210 | ThundeRobot X7s Pro | sinowealth65-3973 |
| 3973:0214 | ThundeRobot X7s Ultra | sinowealth65-3973 |
| 3973:0215 | ThundeRobot X7s Ultra | sinowealth65-3973 |
| 362D:D028 | SKN Ultra-Link 8K | skn-8k-362d |
| 362D:D107 | 京造 JZ M5 | skn-8k-362d |
| 391D:1023 | VGN Dragonfly 3 Turbo | skn-8k-391d |
| 391D:1024 | VGN Dragonfly 3 Turbo+ | skn-8k-391d |
| 391D:1025 | VGN Dragonfly F1 V5 Turbo | skn-8k-391d |
| 391D:1026 | VGN Dragonfly F1 V5 Turbo+ | skn-8k-391d |
| 391D:103C | VGN Dragonfly 3 MINI Turbo | skn-8k-391d |
| 391D:103D | VGN Dragonfly 3 MINI Turbo+ | skn-8k-391d |
| 391D:1042 | VGN Dragonfly F1 V5 Air Turbo | skn-8k-391d |
| 391D:1043 | VGN Dragonfly F1 V5 Air Turbo+ | skn-8k-391d |
| 391D:1045 | VGN Dragonfly 3 RT+ | skn-8k-391d |
| 391D:1A20 | VGN 蜻蜓 3 Turbo | skn-8k-391d-mi1 |
| 391D:1A21 | VGN 蜻蜓 3 Turbo+ | skn-8k-391d-mi1 |
| 391D:1A22 | VGN 蜻蜓 F1 V5 Turbo | skn-8k-391d-mi1 |
| 391D:1A23 | VGN 蜻蜓 F1 V5 Turbo+ | skn-8k-391d-mi1 |
| 391D:1A35 | VGN 蜻蜓 3 MINI Turbo | skn-8k-391d-mi1 |
| 391D:1A36 | VGN 蜻蜓 3 MINI Turbo+ | skn-8k-391d-mi1 |
| 391D:1A3B | VGN 蜻蜓 F1 V5 Air Turbo | skn-8k-391d-mi1 |
| 391D:1A3C | VGN 蜻蜓 F1 V5 Air Turbo+ | skn-8k-391d-mi1 |
| 391D:1A3E | VGN 蜻蜓 3 RT+ | skn-8k-391d-mi2 |
