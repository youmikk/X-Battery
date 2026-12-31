//! Receivers and cables that speak a protocol another driver here already reads: one row per exact USB
//! id, with the family whose collection and read-only battery query it takes.
//!
//! The ids and the collections come from other open projects, facts only: the original C++ BatteryHub
//! (GPL-3.0, src/drivers/known_receivers.cpp and misc_mice.cpp, from device requests), HaloBattery (MIT)
//! and OpenMouse's BITMOUSE list for ATK / VXE (a mouse on its own cable is asked on target 0, captured
//! on the VXE R1 NK), VGN's own client as SETTMetter lists it, and Octans' table (HECATE, CROCIRIS, SCYROX,
//! Delux, Thunderobot). None was tried on hardware here, so a device is listed only once it answers with a
//! valid level. Left out where an owner got no reply: 39A5:3D21, 2B89:0043, 35BB:A009 / A209.
//!
//! It runs after every driver of its own, so a row never takes a device from one. A keyboard is asked
//! every ten minutes at most, to let it sleep, and so is an id that stayed silent from the start.
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::autodetect::{compx_layout, drivercore_layout, raigor_layout, raigor_read, semico_layout, sinowealth_layout};
use super::{atk, compx, crociris, darmoshark_m3pro, delux, drivercore, evision, headsets_55, hecate, mad_g, mchose_g3, ml903_nearlink, pressplay, requested, scyrox, semico, sinowealth, xiberia};
use crate::device::{DeviceKind, DeviceStatus, PollContext};
use crate::hid::{self, HidColl};
use crate::util::hex4;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Family {
    Compx,
    Bitmouse,
    BitmouseCable,
    Holtek,
    DriverCore,
    /// The same query on a Thunderobot receiver's FFA0:0002.
    DriverCoreNear,
    Launcher,
    Icarus,
    Raigor,
    Telink,
    Sinowealth,
    NearLink,
    Yjx,
    /// EVision mice, request byte 02.
    EvisionMouse,
    /// HECATE's mice on EVision receivers, the G3M Pro's request.
    HecateMouse,
    Crociris,
    Scyrox,
    DeluxM800,
    SemicoMouse,
    Evision,
    /// EVision keyboards of ATK and VGN, request byte 06.
    EvisionAtk,
    Semico,
    Hecate,
    Blk,
    Xiberia,
}
use Family::*;

struct Row {
    id: (u16, u16),
    family: Family,
    /// Empty: the receiver's own product name.
    name: &'static str,
    cable: bool,
}

const fn row(vid: u16, pid: u16, family: Family, name: &'static str, cable: bool) -> Row {
    Row { id: (vid, pid), family, name, cable }
}

/// Cables stand before the receivers of their family.
const ROWS: &[Row] = &[
    // Compx
    row(0x35BB, 0xD018, Compx, "HECATE G3M Ultra", true),
    row(0x35BB, 0xD012, Compx, "HECATE G5M Pro", true),
    row(0x35BB, 0xD016, Compx, "HECATE G5M Ultra", true),
    row(0x35BB, 0xD010, Compx, "HECATE G2M Pro", true),
    row(0x379A, 0x3907, Compx, "HATOR Pulsar 3", false),
    row(0x379A, 0x3906, Compx, "HATOR Pulsar 3", false),
    row(0x379A, 0x3930, Compx, "HATOR Pulsar 4", false),
    row(0x379A, 0x0CEF, Compx, "HATOR Quasar 3", false),
    row(0x379A, 0x3331, Compx, "HATOR Quasar 3S Pro", false),
    row(0x379A, 0xA202, Compx, "HELLYBERRY HM47", false),
    row(0x260D, 0x1257, Compx, "DAREU AE7", false),
    row(0x260D, 0x1118, Compx, "DAREU A950G", false),
    row(0x260D, 0x1112, Compx, "DAREU A950 Pro", false),
    row(0x260D, 0x1334, Compx, "DAREU A950 WING", false),
    row(0x260D, 0x1227, Compx, "", false),
    row(0x260D, 0x1219, Compx, "", false),
    row(0x260D, 0x1288, Compx, "", false),
    row(0x260D, 0x1108, Compx, "", false),
    row(0x35BB, 0xD011, Compx, "HECATE G2M Pro", false),
    row(0x35BB, 0xD013, Compx, "HECATE G5M Pro", false),
    row(0x35BB, 0xD017, Compx, "HECATE G5M Ultra", false),
    row(0x3299, 0x00A6, Compx, "ENDORFY LIV Plus Wireless", false),
    row(0x3738, 0x00B1, Compx, "ENDORFY LIV Wireless", false),
    row(0x3738, 0x00B2, Compx, "ENDORFY LIV Wireless", false),
    row(0x25AA, 0x400F, Compx, "Philips Evnia mouse", false),
    row(0x35BB, 0xD019, Compx, "HECATE G3M Ultra", false),
    // Bitmouse
    row(0x373B, 0x124C, Bitmouse, "VXE R1 NK", true),
    row(0x373B, 0x1290, Bitmouse, "ATK / VXE mouse", false),
    row(0x373B, 0x1291, Bitmouse, "ATK / VXE mouse", false),
    row(0x373B, 0x12AF, Bitmouse, "ATK / VXE mouse", false),
    row(0x373B, 0x12D1, Bitmouse, "ATK / VXE mouse", false),
    row(0x373B, 0x12EA, Bitmouse, "ATK / VXE mouse", false),
    row(0x373B, 0x1302, Bitmouse, "ATK / VXE mouse", false),
    row(0x373B, 0x1315, Bitmouse, "ATK / VXE mouse", false),
    row(0x373B, 0x1332, Bitmouse, "ATK / VXE mouse", false),
    row(0x373B, 0x133E, Bitmouse, "ATK / VXE mouse", false),
    row(0x373B, 0x1346, Bitmouse, "ATK / VXE mouse", false),
    row(0x373B, 0x1347, Bitmouse, "ATK / VXE mouse", false),
    row(0x373B, 0x1348, Bitmouse, "ATK / VXE mouse", false),
    row(0x373B, 0x134B, Bitmouse, "ATK / VXE mouse", false),
    row(0x373B, 0x1375, Bitmouse, "ATK / VXE mouse", false),
    // BitmouseCable
    row(0x373B, 0x11DB, BitmouseCable, "ATK A9 Pro Max 2.0 NK", true),
    row(0x373B, 0x1264, BitmouseCable, "ATK A9 Pro Max 2.0 NK", true),
    row(0x373B, 0x1224, BitmouseCable, "ATK A9 Plus 2.0 NK", true),
    row(0x373B, 0x1263, BitmouseCable, "ATK A9 Plus 2.0 NK", true),
    row(0x373B, 0x1223, BitmouseCable, "ATK A9 2.0 NK", true),
    row(0x373B, 0x1305, BitmouseCable, "ATK A9 3.0 NK", true),
    row(0x373B, 0x1312, BitmouseCable, "ATK Phantom Ultimate", true),
    row(0x373B, 0x12DC, BitmouseCable, "VXE R1 SE+", true),
    row(0x373B, 0x1211, BitmouseCable, "ATK A9 Ultimate 3.0", true),
    row(0x373B, 0x1213, BitmouseCable, "VXE V3 NK", true),
    row(0x373B, 0x1214, BitmouseCable, "VXE V3 Pro NK", true),
    row(0x373B, 0x1215, BitmouseCable, "VXE V3 Plus", true),
    row(0x373B, 0x1222, BitmouseCable, "ATK A9 SE NK", true),
    row(0x373B, 0x123A, BitmouseCable, "ATK Ghost Ultimate", true),
    row(0x373B, 0x124D, BitmouseCable, "VXE R1 S NK", true),
    row(0x373B, 0x1251, BitmouseCable, "ATK A9 Mini+", true),
    row(0x373B, 0x1268, BitmouseCable, "ATK A9 Mini", true),
    row(0x373B, 0x127B, BitmouseCable, "VXE V3 Pro Max", true),
    row(0x373B, 0x1287, BitmouseCable, "ATK A9 Ultimate+", true),
    row(0x373B, 0x1288, BitmouseCable, "ATK A9 Air+", true),
    row(0x373B, 0x128F, BitmouseCable, "ATK A9 Ultra Max 2.0+", true),
    row(0x373B, 0x1299, BitmouseCable, "ATK X1 SE Nearlink", true),
    row(0x373B, 0x129A, BitmouseCable, "VXE R1 Pro Max 2.0 NK", true),
    row(0x373B, 0x129E, BitmouseCable, "ATK Zero+", true),
    row(0x373B, 0x12A3, BitmouseCable, "ATK mouse", true),
    row(0x373B, 0x12B1, BitmouseCable, "VXE R2 SE NK", true),
    row(0x373B, 0x12CE, BitmouseCable, "ATK Phantom Ultimate", true),
    row(0x373B, 0x12D0, BitmouseCable, "ATK A9 NB Ultra", true),
    row(0x373B, 0x12D2, BitmouseCable, "VXE V3 NK", true),
    row(0x373B, 0x12D8, BitmouseCable, "ATK mouse", true),
    row(0x373B, 0x12D9, BitmouseCable, "ATK X1 Ultimate 2.0+", true),
    row(0x373B, 0x12DE, BitmouseCable, "ATK X1 Ultra Max 2.0+ Tri-Mode", true),
    row(0x373B, 0x12E1, BitmouseCable, "ATK mouse", true),
    row(0x373B, 0x12E3, BitmouseCable, "ATK U2 Plus NK", true),
    row(0x373B, 0x12EC, BitmouseCable, "ATK X1 Air+", true),
    row(0x373B, 0x12F1, BitmouseCable, "ATK A9 Ultimate+", true),
    row(0x373B, 0x1300, BitmouseCable, "ATK A9 Plus NK", true),
    row(0x373B, 0x1301, BitmouseCable, "ATK A9 Pro Max 2.0 NK", true),
    row(0x373B, 0x1304, BitmouseCable, "ATK F1 V3 Ultimate+", true),
    row(0x373B, 0x1306, BitmouseCable, "VXE V3 Pro NK", true),
    row(0x373B, 0x1307, BitmouseCable, "ATK F1 V3 Ultra Max", true),
    row(0x373B, 0x1308, BitmouseCable, "ATK F1 V3 Ultimate+", true),
    row(0x373B, 0x130B, BitmouseCable, "ATK mouse", true),
    row(0x373B, 0x130E, BitmouseCable, "ATK X1 SE NK", true),
    row(0x373B, 0x130F, BitmouseCable, "ATK A9 SE 3.0 NK", true),
    row(0x373B, 0x1310, BitmouseCable, "VXE R1 S NK", true),
    row(0x373B, 0x1311, BitmouseCable, "VXE R1 NK", true),
    row(0x373B, 0x1314, BitmouseCable, "ATK A9 Ultimate", true),
    row(0x373B, 0x1324, BitmouseCable, "ATK mouse", true),
    row(0x373B, 0x1325, BitmouseCable, "ATK mouse", true),
    row(0x373B, 0x1326, BitmouseCable, "ATK mouse", true),
    row(0x373B, 0x1331, BitmouseCable, "ATK Zero+ Gengar Edition", true),
    row(0x373B, 0x1337, BitmouseCable, "ATK A9 Plus 3.0 NK", true),
    row(0x373B, 0x1338, BitmouseCable, "ATK A9 Pro Max 3.0 NK", true),
    row(0x373B, 0x133C, BitmouseCable, "ATK mouse", true),
    row(0x373B, 0x133D, BitmouseCable, "ATK mouse", true),
    row(0x373B, 0x1343, BitmouseCable, "ATK A9 Air", true),
    row(0x373B, 0x1344, BitmouseCable, "ATK F1 V3 Ultimate", true),
    row(0x373B, 0x1345, BitmouseCable, "ATK F1 V3 Ultimate+", true),
    row(0x373B, 0x134C, BitmouseCable, "ATK mouse", true),
    row(0x373B, 0x134D, BitmouseCable, "ATK A9 SE 3.0 NK", true),
    row(0x373B, 0x134E, BitmouseCable, "ATK A9 3.0 NK", true),
    row(0x373B, 0x134F, BitmouseCable, "ATK A9 Plus 3.0 NK", true),
    row(0x373B, 0x1350, BitmouseCable, "ATK A9 Pro Max 3.0 NK", true),
    row(0x373B, 0x1357, BitmouseCable, "ATK mouse", true),
    row(0x373B, 0x135A, BitmouseCable, "ATK mouse", true),
    row(0x373B, 0x135B, BitmouseCable, "VXE R1 S NK", true),
    row(0x373B, 0x135C, BitmouseCable, "VXE R1 NK", true),
    row(0x373B, 0x135D, BitmouseCable, "VXE V3 NK", true),
    row(0x373B, 0x135E, BitmouseCable, "ATK mouse", true),
    row(0x373B, 0x1366, BitmouseCable, "VXE V3 Silent NK", true),
    row(0x373B, 0x1367, BitmouseCable, "VXE V3 Pro Silent NK", true),
    row(0x373B, 0x1368, BitmouseCable, "VXE R1 SE+", true),
    row(0x373B, 0x1369, BitmouseCable, "ATK mouse", true),
    row(0x373B, 0x1371, BitmouseCable, "ATK mouse", true),
    row(0x373B, 0x1372, BitmouseCable, "ATK mouse", true),
    row(0x373B, 0x1374, BitmouseCable, "ATK mouse", true),
    row(0x373B, 0x1376, BitmouseCable, "ATK X1 V3 SE NK", true),
    row(0x373B, 0x137E, BitmouseCable, "ATK Phantom Ultimate", true),
    row(0x373B, 0x1385, BitmouseCable, "ATK mouse", true),
    // Holtek
    row(0x373B, 0x112D, Holtek, "ATK A9 Pro", true),
    row(0x373B, 0x10EC, Holtek, "ATK U2 Pro", true),
    row(0x373B, 0x10D8, Holtek, "ATK X1", true),
    row(0x046A, 0x0133, Holtek, "CHERRY MW 5500", false),
    // DriverCore
    row(0x2022, 0x2867, DriverCore, "Thunderobot ML903", true),
    row(0x3662, 0x2004, DriverCore, "Pwnage StormBreaker", false),
    row(0x3662, 0x2006, DriverCore, "Pwnage Trinity CF", false),
    row(0x2022, 0x2865, DriverCore, "Thunderobot ML903", false),
    row(0x2022, 0x2869, DriverCore, "Thunderobot ML903", false),
    row(0x2023, 0xF024, DriverCore, "MCHOSE AX5", false),
    row(0x2023, 0xF006, DriverCore, "Darmoshark 4K dock mouse", false),
    row(0x2023, 0xF038, DriverCore, "Noir M2 Pro", false),
    row(0x35AB, 0x0004, DriverCore, "", false),
    row(0x35AB, 0x0005, DriverCore, "", false),
    row(0x3842, 0x2402, DriverCore, "EVGA X20", false),
    // DriverCoreNear
    row(0x3973, 0x0210, DriverCoreNear, "Thunderobot X7s Pro", false),
    row(0x3973, 0x0211, DriverCoreNear, "Thunderobot X7s Pro", false),
    row(0x3973, 0x0214, DriverCoreNear, "Thunderobot X7s Ultra", false),
    row(0x3973, 0x0215, DriverCoreNear, "Thunderobot X7s Ultra", false),
    // Launcher
    row(0x1915, 0x07A3, Launcher, "WAIZOWL OGM Cloud XS", false),
    row(0x1915, 0x073A, Launcher, "Darmoshark M3 Pro Max", false),
    row(0x1915, 0x073E, Launcher, "Darmoshark M3 Micro Pro", false),
    row(0x1915, 0x0809, Launcher, "Darmoshark M3 Micro V2", false),
    row(0x1915, 0x0810, Launcher, "Beast One Pro", false),
    row(0x1915, 0x074E, Launcher, "HM420", false),
    row(0x1915, 0x0724, Launcher, "Lethal Gaming Gear LA-1", false),
    row(0x1915, 0x3301, Launcher, "TRIAINA 8K", false),
    row(0x0DB0, 0xE52E, Launcher, "MSI VERSA WIRELESS MLG", false),
    // Icarus
    row(0x7768, 0x642C, Icarus, "Inphic IN9 SLE", false),
    row(0x12D1, 0x10E5, Icarus, "", false),
    row(0x12D1, 0x10E3, Icarus, "HUAWEI Mouse HH26K", false),
    // Raigor
    row(0x32C2, 0x0012, Raigor, "", false),
    row(0x32C2, 0x0025, Raigor, "", false),
    row(0x32C2, 0xFF00, Raigor, "", false),
    row(0x1EA7, 0x0169, Raigor, "", false),
    row(0x1EA7, 0x0067, Raigor, "", false),
    row(0x1EA7, 0x0002, Raigor, "", false),
    row(0x276D, 0x1101, Raigor, "HyeKu keyboard", false),
    row(0x276D, 0x3507, Raigor, "HP Engineer 1", false),
    row(0x276D, 0x2068, Raigor, "Vandrox Rush", false),
    row(0x276D, 0x1902, Raigor, "Rexus QZ10", false),
    row(0x276D, 0x3501, Raigor, "", false),
    row(0x09DA, 0x0025, Raigor, "", false),
    row(0x2B89, 0x6209, Raigor, "UGREEN MU006", false),
    row(0x2B89, 0x0912, Raigor, "", false),
    row(0x2B89, 0x6206, Raigor, "", false),
    row(0x03F0, 0x6341, Raigor, "HP 330 combo", false),
    row(0x03F0, 0x6241, Raigor, "", false),
    row(0x03F0, 0x0066, Raigor, "HP M290", false),
    row(0x145F, 0x0326, Raigor, "Trust GXT 929 HELOX", false),
    row(0x145F, 0x0343, Raigor, "Trust VAIYA Keyboard", false),
    row(0x1956, 0x3005, Raigor, "", false),
    row(0x17EF, 0x6242, Raigor, "Lenovo KN210", false),
    row(0x046A, 0xC124, Raigor, "CHERRY MW 2300", false),
    row(0x056E, 0x10AD, Raigor, "ELECOM Silent Keyboard", false),
    row(0x056E, 0x01C8, Raigor, "ELECOM Precisionist", false),
    row(0x3285, 0x0F04, Raigor, "Nacon GM-190", false),
    row(0x3938, 0x1283, Raigor, "", false),
    row(0x3044, 0xEAC6, Raigor, "", false),
    row(0x2717, 0x5023, Raigor, "", false),
    row(0x339B, 0x4702, Raigor, "", false),
    // Telink
    row(0x248A, 0xFF4B, Telink, "RAKK Kaptan", false),
    // Sinowealth
    row(0x258A, 0x002E, Sinowealth, "HATOR Pulsar", false),
    row(0x258A, 0x009A, Sinowealth, "Lenovo Legion M500", false),
    row(0x17EF, 0x617E, Sinowealth, "Lenovo Legion M5", false),
    row(0x17EF, 0x618B, Sinowealth, "Lenovo Legion M5 Pro", false),
    row(0x17EF, 0x6166, Sinowealth, "Lenovo Legion M7", false),
    row(0x145F, 0x0320, Sinowealth, "Trust REDEX V2", false),
    // NearLink
    row(0x369B, 0x0043, NearLink, "Machenike L8 Max", true),
    row(0x369B, 0x0014, NearLink, "L8 Max 8K", false),
    row(0x369B, 0x0023, NearLink, "Thunderobot ML903", false),
    row(0x369B, 0x0044, NearLink, "L8 Max", false),
    row(0x369B, 0x0144, NearLink, "L8 Max", false),
    row(0x369B, 0x00B3, NearLink, "Metapanda P1", false),
    row(0x369B, 0x0184, NearLink, "IQUNIX Q101 MS", false),
    row(0x369B, 0x0304, NearLink, "BlackShark mouse", false),
    row(0x24AE, 0x186A, NearLink, "Rapoo NearLink mouse", false),
    row(0x12D1, 0x10D8, NearLink, "HUAWEI Mouse CD26-R", false),
    row(0x3973, 0x0213, NearLink, "Thunderobot X7s Pro Max", false),
    row(0xA8A9, 0x2222, NearLink, "", false),
    row(0x369B, 0x0123, NearLink, "Machenike L8 Max", false),
    row(0x369B, 0x00F3, NearLink, "Thunderobot ML9 mini", false),
    row(0x369B, 0x0114, NearLink, "Thunderobot ML9 mini", false),
    row(0x3973, 0x0212, NearLink, "Thunderobot X7s Pro Max", false),
    // Yjx
    row(0x25AA, 0x2010, Yjx, "Philips Evnia mouse", false),
    row(0x04E8, 0x7021, Yjx, "Armaggeddon GMK-100", false),
    row(0xA8A6, 0x3353, Yjx, "Firewing K81", false),
    row(0xA8A8, 0x3355, Yjx, "", false),
    row(0x1209, 0x3A88, Yjx, "EXX 8K mouse", false),
    row(0x1209, 0x5A87, Yjx, "EWEADN 8K mouse", false),
    // EvisionMouse
    row(0x320F, 0x226D, EvisionMouse, "Delux M900 Pro+", true),
    row(0x320F, 0x225A, EvisionMouse, "Delux M800/M600 Ultra", true),
    row(0x320F, 0x2271, EvisionMouse, "Delux M700 Pro+", true),
    row(0x320F, 0x2289, EvisionMouse, "Delux M800 Ultra", true),
    row(0x320F, 0x225B, EvisionMouse, "", false),
    row(0x320F, 0x228A, EvisionMouse, "Delux M700 Pro+", false),
    row(0x320F, 0x2260, EvisionMouse, "", false),
    row(0x320F, 0x2284, EvisionMouse, "L8 Max", false),
    row(0x320F, 0x225F, EvisionMouse, "L8 Max", false),
    row(0x320F, 0x2261, EvisionMouse, "", false),
    row(0x320F, 0x227C, EvisionMouse, "", false),
    row(0x320F, 0x222F, EvisionMouse, "", false),
    row(0x320F, 0x2298, EvisionMouse, "Kondor SG7", false),
    row(0x320F, 0x22B5, EvisionMouse, "CB Umbra", false),
    row(0x320F, 0x22AF, EvisionMouse, "", false),
    row(0x320F, 0x2275, EvisionMouse, "AJAZZ AJ199 Pro", false),
    row(0x17EF, 0x6197, EvisionMouse, "Lenovo Legion M410", false),
    row(0x17EF, 0x6198, EvisionMouse, "Lenovo Legion M410", false),
    row(0x17EF, 0x627F, EvisionMouse, "Lenovo Legion M220", false),
    row(0x320F, 0x22B6, EvisionMouse, "AULA X9 Ultra", false),
    row(0x38EE, 0x000D, EvisionMouse, "", false),
    row(0x12D1, 0x10D1, EvisionMouse, "HUAWEI Mouse CD26 SE", false),
    row(0x320F, 0x221D, EvisionMouse, "Delux M618XSD", false),
    // HecateMouse
    row(0x320F, 0x7065, HecateMouse, "HECATE mouse", false),
    row(0x320F, 0x7063, HecateMouse, "HECATE mouse", false),
    row(0x320F, 0x7067, HecateMouse, "HECATE G4K", false),
    row(0x35BB, 0xD00B, HecateMouse, "HECATE G5M Pro", false),
    row(0x35BB, 0xD00F, HecateMouse, "HECATE RX01", false),
    row(0x320F, 0x7062, HecateMouse, "HECATE G3M Pro", false),
    row(0x320F, 0x706A, HecateMouse, "HECATE G3M Pro", false),
    row(0x320F, 0x706F, HecateMouse, "HECATE G3M Pro", false),
    row(0x320F, 0x7064, HecateMouse, "HECATE G4M Pro", false),
    // Crociris
    row(0x36F9, 0xAA10, Crociris, "CROCIRIS X7", true),
    row(0x36F9, 0xAA21, Crociris, "CROCIRIS X7S", true),
    row(0x36F9, 0xAA23, Crociris, "CROCIRIS X7 Pro Max", true),
    row(0x36F9, 0xAA25, Crociris, "CROCIRIS X7 Ultra Max", true),
    row(0x36F9, 0xAA22, Crociris, "CROCIRIS X7S", false),
    // Scyrox
    row(0x395A, 0x0003, Scyrox, "SCYROX V12L", true),
    row(0x395A, 0x0005, Scyrox, "SCYROX V12M", true),
    row(0x395A, 0x0007, Scyrox, "SCYROX V12L Ultra", true),
    row(0x395A, 0x0009, Scyrox, "SCYROX V12M Ultra", true),
    row(0x395A, 0x000B, Scyrox, "SCYROX V6S", true),
    row(0x395A, 0x000D, Scyrox, "SCYROX V8s", true),
    row(0x395A, 0x000F, Scyrox, "SCYROX V10", true),
    row(0x395A, 0x0011, Scyrox, "SCYROX LX08", true),
    row(0x395A, 0x0004, Scyrox, "SCYROX V12L", false),
    row(0x395A, 0x0008, Scyrox, "SCYROX V12L Ultra", false),
    row(0x395A, 0x000C, Scyrox, "SCYROX V6S", false),
    row(0x395A, 0x000E, Scyrox, "SCYROX V8s", false),
    row(0x395A, 0x0010, Scyrox, "SCYROX V10", false),
    row(0x395A, 0x0012, Scyrox, "SCYROX LX08", false),
    // DeluxM800
    row(0x17EF, 0x61AF, DeluxM800, "Lenovo Legion M6X", false),
    row(0x17EF, 0x61B7, DeluxM800, "Lenovo Legion M6X Pro", false),
    row(0x17EF, 0x61B8, DeluxM800, "Lenovo Legion M6X Pro", false),
    // SemicoMouse
    row(0x17EF, 0x61E7, SemicoMouse, "Lenovo MK9 Pro", false),
    // Evision
    row(0x3738, 0x00BD, Evision, "ENDORFY Celeris 1800", false),
    row(0x3738, 0x00C1, Evision, "ENDORFY Thock V2 TKL Wireless", false),
    row(0x3738, 0x00C3, Evision, "ENDORFY Thock V2 Compact Wireless", false),
    row(0x3738, 0x00C7, Evision, "ENDORFY Thock V2 Wireless", false),
    row(0x320F, 0x511C, Evision, "", false),
    row(0x320F, 0x22AA, Evision, "", false),
    row(0x320F, 0x5152, Evision, "", false),
    row(0x320F, 0x50BD, Evision, "FL ESPORTS CMK NX108", false),
    row(0x320F, 0x50C1, Evision, "", false),
    row(0x320F, 0x50A0, Evision, "", false),
    row(0x320F, 0x50E5, Evision, "", false),
    row(0x320F, 0x5125, Evision, "", false),
    row(0x3783, 0x9001, Evision, "", false),
    row(0x3233, 0x0018, Evision, "Ducky One X", false),
    row(0x3233, 0x001A, Evision, "Ducky One X", false),
    row(0x3233, 0x001C, Evision, "Ducky One X Mini", false),
    row(0x379A, 0x0903, Evision, "HATOR Icefall Mecha TKL", false),
    row(0x17EF, 0x614B, Evision, "Lenovo Legion K7", false),
    row(0x17EF, 0x61A2, Evision, "Lenovo XiaoXin K5 Pro", false),
    row(0x2717, 0x50A9, Evision, "Xiaomi MK71 Pro", false),
    row(0x24AE, 0x407B, Evision, "Rapoo V500Pro", false),
    // EvisionAtk
    row(0x373B, 0x1028, EvisionAtk, "VGN S87", true),
    row(0x320F, 0x22FB, EvisionAtk, "", false),
    row(0x320F, 0x22FC, EvisionAtk, "", false),
    row(0x320F, 0x22FD, EvisionAtk, "", false),
    row(0x320F, 0x22FE, EvisionAtk, "", false),
    row(0x373B, 0x1029, EvisionAtk, "VGN S87", false),
    // Semico
    row(0x1A2C, 0xA047, Semico, "", false),
    row(0x1A2C, 0x8FF0, Semico, "", false),
    // Hecate
    row(0x35BB, 0xA23E, Hecate, "HECATE G5 Max V2", true),
    row(0x35BB, 0xA229, Hecate, "HECATE G5 Max", true),
    row(0x35BB, 0xA22C, Hecate, "HECATE G4 Max", true),
    row(0x35BB, 0xA225, Hecate, "HECATE G3 Max", true),
    row(0x35BB, 0xA22A, Hecate, "HECATE G3 Max", true),
    row(0x35BB, 0xA21F, Hecate, "HECATE G3", true),
    row(0x35BB, 0xA238, Hecate, "HECATE G2 Max", true),
    row(0x35BB, 0xA232, Hecate, "HECATE V5 Max", true),
    row(0x35BB, 0xA234, Hecate, "HECATE V3 Max", true),
    row(0x35BB, 0xA249, Hecate, "HECATE G2 Max", true),
    row(0x35BB, 0xA008, Hecate, "HECATE G5", false),
    row(0x35BB, 0xA22B, Hecate, "HECATE G3 Max", false),
    row(0x35BB, 0xA22D, Hecate, "HECATE G4 Max", false),
    row(0x35BB, 0xA239, Hecate, "HECATE G2 Max", false),
    row(0x35BB, 0xA213, Hecate, "HECATE AIR 3", false),
    row(0x35BB, 0xA217, Hecate, "HECATE GX03 Ultra", false),
    row(0x35BB, 0xA220, Hecate, "HECATE G3", false),
    row(0x35BB, 0xA221, Hecate, "HECATE GX05 Master", false),
    row(0x35BB, 0xA250, Hecate, "HECATE SX50", false),
    row(0x35BB, 0xA23F, Hecate, "HECATE G5 Max V2", false),
    row(0x35BB, 0xA233, Hecate, "HECATE V5 Max", false),
    row(0x35BB, 0xA235, Hecate, "HECATE V3 Max", false),
    row(0x35BB, 0xA24A, Hecate, "HECATE G2 Max", false),
    row(0x35BB, 0xA22F, Hecate, "HECATE GX07 Ultra", false),
    // Blk
    row(0x0D8C, 0x0343, Blk, "MCHOSE V9 Pro", false),
    row(0x0D8C, 0x05C7, Blk, "MCHOSE G9 Pro", false),
    row(0x0D8C, 0x0331, Blk, "XIBERIA S21GS Pro", false),
    row(0x0D8C, 0x0347, Blk, "XIBERIA K03S Wireless 7.1", false),
    row(0x0D8C, 0x0379, Blk, "Graphite 2 Pro", false),
    row(0x2B0D, 0x0168, Blk, "Lomz Clear W", false),
    row(0x3299, 0x2725, Blk, "Crave Pro Wireless", false),
    row(0x1B1C, 0x2A13, Blk, "Corsair HS35 v3 Wireless", false),
    row(0x10D6, 0x0019, Blk, "VXE V1", false),
    row(0x38A6, 0x0020, Blk, "AULA A8", false),
    // Xiberia
    row(0x36F9, 0xF009, Xiberia, "CROCIRIS T7 GT", false),
    row(0x36F9, 0xF027, Xiberia, "XIBERIA K03S V2 Pro", false),
    row(0x36F9, 0xC004, Xiberia, "XIBERIA DM01 Max", false),
    row(0x36F9, 0xC006, Xiberia, "XIBERIA WG600S", false),
    row(0x36F9, 0xC007, Xiberia, "XIBERIA WG800", false),
    row(0x36F9, 0xC009, Xiberia, "XIBERIA K03S", false),
    row(0x36F9, 0xC010, Xiberia, "XIBERIA K03S", false),
    row(0x36F9, 0xD009, Xiberia, "XIBERIA WG550", false),
];

/// (level, charging); an inner None: the receiver answered, its device is off or asleep.
type Reading = Option<(i32, bool)>;

impl Family {
    fn matches(self, c: &HidColl) -> bool {
        let shape = |page, usage, input, output| c.page() == page && c.usage() == usage && c.in_len() == input && c.out_len() == output;
        match self {
            Compx => compx_layout(c),
            Bitmouse | BitmouseCable => shape(0xFF05, 0x0001, 64, 64),
            Holtek => shape(0xFF10, 0x0001, 65, 65) && c.feat_len() == 9,
            DriverCore => drivercore_layout(c),
            DriverCoreNear => c.page() == 0xFFA0 && c.usage() == 0x0002 && c.feat_len() == 65,
            Launcher | Crociris => shape(0xFF0A, 0x0001, 65, 65),
            Icarus => shape(0xFFB2, 0x0001, 64, 64),
            Raigor => raigor_layout(c),
            Telink => shape(0x008C, 0x0001, 33, 33) && c.feat_len() == 1001,
            Sinowealth => sinowealth_layout(c),
            NearLink => shape(0xFFA0, 0x0002, 64, 64) || shape(0xFFA0, 0x0002, 64, 256),
            Yjx => shape(0xFF01, 0x0010, 65, 65),
            Evision | EvisionAtk | EvisionMouse | HecateMouse => shape(0xFF1C, 0x0092, 64, 64),
            Scyrox => shape(0xFF00, 0x0002, 64, 64),
            DeluxM800 => c.page() == 0xFF00 && c.usage() == 0x0001 && c.feat_len() == 33,
            Semico | SemicoMouse => semico_layout(c),
            Hecate => shape(0xFF02, 0x0002, 64, 64),
            Blk | Xiberia => shape(0xFF90, 0x0001, 64, 64),
        }
    }

    fn read(self, c: &HidColl, cable: bool) -> Option<Reading> {
        match self {
            Compx => compx::autodetect_read(c),
            Bitmouse => atk::read(c, 1).map(Some),
            BitmouseCable => atk::read(c, 0).map(Some),
            Holtek => mad_g::read(c),
            DriverCore | DriverCoreNear => drivercore::autodetect_read(c),
            Launcher => darmoshark_m3pro::read(c).map(Some),
            Icarus => pressplay::read(c).map(Some),
            Raigor => raigor_read(c),
            Telink => requested::telink(c).map(Some),
            Sinowealth => sinowealth::autodetect_read(c),
            NearLink => ml903_nearlink::read(c).map(|level| Some((level, false))),
            Yjx => mchose_g3::read(c).map(Some),
            EvisionMouse => evision::ask(c, 0x02).map(Some),
            HecateMouse => evision::g3m_read(c, cable).map(Some),
            Evision => evision::ask(c, 0x00).map(Some),
            EvisionAtk => evision::ask(c, 0x06).map(Some),
            Crociris => crociris::read(c).map(|(level, charging, _)| Some((level, charging))),
            Scyrox => scyrox::read(c).map(Some),
            // While charging it gives no level, only the charger's voltage.
            DeluxM800 => delux::query(c).map(|r| r.percent.map(|level| (level, r.charging))),
            Semico | SemicoMouse => semico::autodetect_read(c),
            Hecate => hecate::read(c, if cable { 0xE0 } else { 0xD0 }).map(Some),
            Blk => headsets_55::stated_read(c).map(Some),
            Xiberia => xiberia::read(c, c.pid).map(|level| (level, false)).or_else(|| headsets_55::stated_read(c)).map(Some),
        }
    }

    fn slow(self) -> bool {
        matches!(self, Evision | EvisionAtk | Semico)
    }

    fn kind(self) -> DeviceKind {
        match self {
            Evision | EvisionAtk | Semico => DeviceKind::Keyboard,
            Hecate | Blk | Xiberia => DeviceKind::Headset,
            _ => DeviceKind::Mouse,
        }
    }
}

/// A mouse on its cable and on its receiver is one device when both rows name it.
fn key(r: &Row) -> String {
    if !r.name.is_empty() && ROWS.iter().any(|o| o.name == r.name && o.cable != r.cable) {
        return format!("known:{}", r.name.to_lowercase());
    }
    format!("known:{}:{}", hex4(r.id.0), hex4(r.id.1))
}

const ASK_EVERY: Duration = Duration::from_secs(10 * 60);
const FIRST_TRIES: u32 = 5;

#[derive(Default)]
struct Pace {
    misses: u32,
    answered: bool,
    next: Option<Instant>,
    /// The last status of a slow family, shown until it is asked again.
    last: Option<DeviceStatus>,
}

static PACES: Mutex<Option<HashMap<(u16, u16), Pace>>> = Mutex::new(None);

impl Pace {
    /// Notes the outcome of one try; true when the next one is ten minutes away.
    fn note(&mut self, answered: bool, slow: bool, now: Instant) -> bool {
        self.misses = if answered { 0 } else { self.misses + 1 };
        self.answered |= answered;
        let wait = if self.answered { slow } else { self.misses >= FIRST_TRIES };
        self.next = wait.then(|| now + ASK_EVERY);
        wait
    }
}

pub fn poll(ctx: &mut PollContext) {
    let mut guard = PACES.lock().unwrap_or_else(|e| e.into_inner());
    let paces = guard.get_or_insert_with(HashMap::new);
    for r in ROWS {
        let (vid, pid) = r.id;
        if ctx.is_claimed(vid, pid) {
            continue;
        }
        let colls = ctx.find(vid, pid, |c| r.family.matches(c));
        if colls.is_empty() {
            paces.remove(&r.id); // unplugged: asked at once when it is back
            continue;
        }
        let key = key(r);
        if ctx.out.iter().any(|o| o.key == key) {
            ctx.claim(vid, pid); // already read over the cable
            continue;
        }
        let pace = paces.entry(r.id).or_default();
        let now = Instant::now();
        if pace.next.is_some_and(|t| now < t) {
            if let Some(s) = pace.last.clone() {
                ctx.add(s, vid, pid);
            }
            continue;
        }
        let found = colls.iter().find_map(|c| r.family.read(c, r.cable).map(|reading| (c, reading)));
        pace.note(found.is_some(), r.family.slow(), now);
        let Some((c, reading)) = found else {
            if let Some(s) = pace.last.as_mut() {
                s.asleep = true;
                ctx.add(s.clone(), vid, pid);
            }
            continue;
        };
        let Some((percent, charging)) = reading.filter(|(level, _)| (1..=100).contains(level)) else {
            ctx.claim(vid, pid); // the app keeps the last level
            continue;
        };
        let kind = match (r.family, hid::kind_from_collections(&ctx.colls, vid, pid)) {
            (Raigor, DeviceKind::Keyboard) => DeviceKind::Keyboard, // these receivers are sold with keyboards too
            _ => r.family.kind(),
        };
        let name = match (r.name, hid::product_string(c)) {
            ("", product) if !product.trim().is_empty() => product.trim().into(),
            ("", _) if kind == DeviceKind::Keyboard => "Wireless keyboard".into(),
            ("", _) => "Wireless mouse".into(),
            (name, _) => name.into(),
        };
        let s = DeviceStatus {
            key,
            name,
            kind,
            via: if r.cable { "USB cable" } else { "2.4 GHz receiver" }.into(),
            hw: Some(r.id),
            grace_sec: 1800,
            percent,
            charging,
            ..Default::default()
        };
        if r.family.slow() {
            pace.last = Some(s.clone());
        }
        ctx.add(s, vid, pid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_id_stands_once() {
        let mut ids: Vec<_> = ROWS.iter().map(|r| r.id).collect();
        ids.sort();
        let all = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), all);
        // Owners got no reply from these.
        assert!(![(0x39A5, 0x3D21), (0x2B89, 0x0043), (0x35BB, 0xA009), (0x35BB, 0xA209)].iter().any(|id| ids.contains(id)));
    }

    #[test]
    fn a_cable_shares_the_key_of_its_receiver() {
        let key_of = |id| key(ROWS.iter().find(|r| r.id == id).unwrap());
        assert_eq!(key_of((0x35BB, 0xD012)), key_of((0x35BB, 0xD013)));
        assert_ne!(key_of((0x373B, 0x1290)), key_of((0x373B, 0x1291))); // two shared receivers
        assert_ne!(key_of((0x373B, 0x12D8)), key_of((0x373B, 0x12E1)));
        // The cable is asked first.
        for r in ROWS.iter().filter(|r| !r.cable) {
            let at = |x: &Row| ROWS.iter().position(|o| o.id == x.id);
            assert!(ROWS.iter().filter(|o| o.cable && o.name == r.name && !r.name.is_empty()).all(|o| at(o) < at(r)), "{}", r.name);
        }
    }

    #[test]
    fn silent_ids_and_keyboards_are_left_alone() {
        let now = Instant::now();
        let mut silent = Pace::default();
        assert!((0..4).all(|_| !silent.note(false, false, now)));
        assert!(silent.note(false, false, now));
        let mut mouse = Pace::default();
        mouse.note(true, false, now);
        assert!((0..9).all(|_| !mouse.note(false, false, now))); // asleep: asked again as usual
        assert!(Pace::default().note(true, true, now)); // a keyboard
    }
}
