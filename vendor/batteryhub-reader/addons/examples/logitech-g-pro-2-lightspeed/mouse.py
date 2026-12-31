"""A driver for the Logitech G PRO 2 LIGHTSPEED, for BatteryHub: battery, DPI levels and polling rate.
Other Logitech wireless mice with the same features work with it too.

Nothing about a mouse is written down here: it is asked for its name, type and unit number, and
Windows for how it is connected.
HID++ 2.0: "root" (0x0000) finds the features. 0x0005 name and type, 0x0003 unit number, 0x1004 unified battery, 0x2202 / 0x2201 DPI,
0x8061 report rate, 0x8100 onboard profiles: the mouse keeps its DPI levels and polling rate in a
profile of its own, which is read, checked by its CRC, changed and written back, and put back as it
was when the mouse does not have it afterwards. Facts from Solaar, libratbag and OpenMouse.

An example to start your own from (docs/ADDONS.md, "An add-on for a device, step by step"). Run
"python mouse.py --once" to see what it tells BatteryHub.
"""
import ctypes, json, os, queue, re, sys, threading, time
from ctypes import byref, c_ubyte, c_ulong, c_ushort, c_void_p, wintypes

k32 = ctypes.WinDLL("kernel32", use_last_error=True)
hid = ctypes.WinDLL("hid")
cfg = ctypes.WinDLL("cfgmgr32")
k32.CreateFileW.restype = k32.CreateEventW.restype = wintypes.HANDLE
k32.CreateFileW.argtypes = [wintypes.LPCWSTR, c_ulong, c_ulong, c_void_p, c_ulong, c_ulong, c_void_p]
k32.CreateEventW.argtypes = [c_void_p, wintypes.BOOL, wintypes.BOOL, wintypes.LPCWSTR]
for f in (k32.ReadFile, k32.WriteFile):
    f.argtypes = [wintypes.HANDLE, c_void_p, c_ulong, c_void_p, c_void_p]
k32.GetOverlappedResult.argtypes = [wintypes.HANDLE, c_void_p, c_void_p, wintypes.BOOL]
k32.WaitForSingleObject.argtypes = [wintypes.HANDLE, c_ulong]
k32.CancelIo.argtypes = k32.CloseHandle.argtypes = [wintypes.HANDLE]
hid.HidD_GetPreparsedData.argtypes = [wintypes.HANDLE, c_void_p]
hid.HidP_GetCaps.argtypes = [c_void_p, c_void_p]
hid.HidD_FreePreparsedData.argtypes = [c_void_p]
hid.HidD_GetProductString.argtypes = [wintypes.HANDLE, c_void_p, c_ulong]

BAD = wintypes.HANDLE(-1).value
PENDING = 997
SOFTWARE = 0x0A                                 # tells our answers from those of other programs


class Overlapped(ctypes.Structure):
    _fields_ = [("a", c_void_p), ("b", c_void_p), ("offset", c_ulong), ("high", c_ulong), ("event", wintypes.HANDLE)]


class Channel:
    """A channel for long messages (20 bytes), to the device `index` behind it."""

    def __init__(self, path, index=1):
        self.index = index
        self.h = k32.CreateFileW(path, 0xC0000000, 3, None, 3, 0x40000000, None)
        if self.h == BAD:
            raise OSError(ctypes.get_last_error())
        self.event = k32.CreateEventW(None, True, False, None)

    def close(self):
        k32.CloseHandle(self.event)
        k32.CloseHandle(self.h)

    def move(self, how, buf, ms):
        o, n = Overlapped(event=self.event), c_ulong()
        if not how(self.h, buf, len(buf), None, byref(o)) and ctypes.get_last_error() != PENDING:
            return 0
        if k32.WaitForSingleObject(self.event, ms) != 0:
            k32.CancelIo(self.h)
        # Waits for the end of a cancelled one too: Windows writes into `buf` until then.
        return n.value if k32.GetOverlappedResult(self.h, byref(o), byref(n), True) else 0

    def ask(self, feature, function, *params, wait=0.6):
        head = bytes([0x11, self.index, feature, function << 4 | SOFTWARE])
        if not self.move(k32.WriteFile, (c_ubyte * 20)(*head, *params), 500):
            return None
        end = time.monotonic() + wait
        while (left := end - time.monotonic()) > 0:
            buf = (c_ubyte * 20)()
            if self.move(k32.ReadFile, buf, int(left * 1000) + 1) and bytes(buf[:4]) == head:
                return bytes(buf[4:])
        return None


IDS = re.compile("vid(?:_|&(?:00)?0[12])([0-9a-f]{4})[&_]pid[_&]([0-9a-f]{4})")


def channels():
    """(path, "046D:C543", connection) of what is there from Logitech and takes long messages."""
    guid = (c_ubyte * 16)()
    hid.HidD_GetHidGuid(byref(guid))
    size = c_ulong()
    cfg.CM_Get_Device_Interface_List_SizeW(byref(size), byref(guid), None, 0)
    names = ctypes.create_unicode_buffer(size.value + 1)
    cfg.CM_Get_Device_Interface_ListW(byref(guid), None, names, size, 0)
    for path in ctypes.wstring_at(names, size.value).split("\0"):
        low = path.lower()
        ids = IDS.search(low)
        if not ids or ids[1] != "046d":
            continue
        h = k32.CreateFileW(path, 0, 3, None, 3, 0, None)       # only looked at
        if h == BAD:
            continue
        data, caps = c_void_p(), (c_ushort * 32)()              # usage, page, input, output, ...
        product = ctypes.create_unicode_buffer(127)
        if hid.HidD_GetPreparsedData(h, byref(data)):
            hid.HidP_GetCaps(data, byref(caps))
            hid.HidD_FreePreparsedData(data)
        hid.HidD_GetProductString(h, product, 2 * len(product))
        k32.CloseHandle(h)
        if (caps[1], caps[0]) in ((0xFF00, 2), (0xFF43, 0x202)) and caps[3] == 20:
            # The HID services of Bluetooth LE and of Bluetooth.
            radio = "{00001812-" in low or "{00001124-" in low
            via = "Bluetooth" if radio else "Logitech receiver" if "Receiver" in product.value else "USB cable"
            yield path, ":".join(ids.groups()).upper(), via


RATES = [125, 250, 500, 1000, 2000, 4000, 8000]  # by the mouse's code for them
FORMATS = (2, 3, 4, 7, 8)                       # profiles whose layout is known well enough to write
LEVELS = 5
MICE = (3, 4, 5)                                # the types "mouse", "trackpad" and "trackball"


def crc(b):
    c = 0xFFFF
    for x in b[:-2]:
        c ^= x << 8
        for _ in range(8):
            c = (c << 1 ^ 0x1021 if c & 0x8000 else c << 1) & 0xFFFF
    return c.to_bytes(2, "big")


def with_crc(b):
    return bytes(b[:-2]) + crc(b)


def dpi_list(b):
    """The values the sensor takes; 0xE000 | step stands for a range between its neighbours."""
    out, i = [], 0
    words = [b[k] << 8 | b[k + 1] for k in range(0, len(b) - 1, 2)]
    while i < len(words) and words[i]:
        if words[i] >> 13 == 7 and out and i + 1 < len(words) and words[i] & 0x1FFF:
            out += range(out[-1] + (words[i] & 0x1FFF), words[i + 1] + 1, words[i] & 0x1FFF)
            i += 2
        else:
            out.append(words[i])
            i += 1
    return out, i < len(words)                  # and whether its end was seen


class Mouse:
    """What does not change while the mouse is there, and the ways to read and change the rest."""

    def __init__(self, c, wired=False):
        def sure(*question):
            # One that dozes misses a question. No answer is not a "no": nothing is kept of it then.
            for _ in range(3):
                if r := c.ask(*question):
                    return r
            raise TimeoutError

        def feature(code):
            return sure(0, 0, code >> 8, code & 255)[0]
        self.link = 0 if wired else 1           # the polling rate is kept for each
        # Who it is.
        names, unit = feature(0x0005), feature(0x0003)
        size, name = sure(names, 0)[0] if names else 0, b""
        while len(name) < size:
            name += sure(names, 1, len(name))
        self.name = name[:size].decode("ascii", "ignore").strip("\0 ") or "Logitech mouse"
        if not self.name.lower().startswith("logi"):
            self.name = "Logitech " + self.name
        self.type = sure(names, 2)[0] if names else None
        self.unit = sure(unit, 0)[1:5].hex() if unit else ""
        self.battery, self.rate, self.profiles = feature(0x1004), feature(0x8061), feature(0x8100)
        self.dpi = feature(0x2202)
        self.new_dpi = self.dpi != 0
        self.dpi = self.dpi or feature(0x2201)
        self.values, self.rates, self.format, self.size = [], [], 0, 255
        if self.new_dpi:
            b = b""
            for page in range(32):
                b += sure(self.dpi, 2, 0, 0, page)[3:]
                if dpi_list(b)[1]:
                    break
            self.values = dpi_list(b)[0]
        elif self.dpi:
            self.values = dpi_list(sure(self.dpi, 1, 0)[1:])[0]
        if self.rate:
            # Some firmware keeps the wireless rates behind function 0.
            found = [[hz for n, hz in enumerate(RATES) if (r[0] << 8 | r[1]) >> n & 1] for f in (1, 0)
                     if (r := c.ask(self.rate, f, self.link) or c.ask(self.rate, f, self.link))]
            self.rates = max(found, key=len, default=[])
            if not found:
                raise TimeoutError
        if self.profiles:
            r = sure(self.profiles, 0)
            self.format = r[1]
            size = r[7] << 8 | r[8]
            self.size = size if 16 <= size <= 1024 else 255

    # ---- the profile ----

    def sector(self, c, n, size):
        out = bytearray(size)
        for at in [*range(0, size - 15, 16), *([size - 16] if size % 16 else [])]:
            r = c.ask(self.profiles, 5, n >> 8, n & 255, at >> 8, at & 255)
            if not r:
                return None
            out[at:at + 16] = r[:16]
        return bytes(out)

    def profile(self, c):
        """(sector, bytes) of the profile the mouse runs; none when it is not whole."""
        if self.format not in FORMATS:
            return None
        r = c.ask(self.profiles, 4)
        n = r[0] << 8 | r[1] if r else 0
        if r and not n:                         # none runs: the first one of the directory
            d = self.sector(c, 0, 16) or b""
            for k in range(0, len(d), 4):
                if d[k] == 0xFF:
                    break
                if d[k + 2]:
                    n = d[k] << 8 | d[k + 1]
                    break
        b = self.sector(c, n, self.size) if n else None
        return (n, b) if b and crc(b) == b[-2:] else None

    def layout(self):
        return (2, 5) if self.format >= 6 else (1, 2)

    def levels(self, b):
        at, wide = self.layout()
        all = [b[k] | b[k + 1] << 8 for k in range(at + 2, at + 2 + LEVELS * wide, wide)]
        values = [v for v in all if v not in (0, 0xFFFF)]
        return values, min(0 if b[at] == 0xFF else b[at], max(len(values) - 1, 0))

    def with_levels(self, b, values, start):
        at, wide = self.layout()
        out = bytearray(b)
        out[at] = start
        if out[at + 1] >= len(values):          # the level of the DPI-shift button must be there
            out[at + 1] = start
        lift = out[at + 6] or 2
        for n in range(LEVELS):
            k = at + 2 + n * wide
            v = (values[n] if n < len(values) else 0).to_bytes(2, "little")
            out[k:k + 2] = v
            if wide == 5:
                out[k + 2:k + 4] = v
                out[k + 4] = (out[k + 4] or lift) if n < len(values) else 0
        return with_crc(out)

    def with_rate(self, b, hz):
        out = bytearray(b)
        if self.format >= 6:
            out[1 - self.link] = RATES.index(hz)    # without a wire, on the wire
        else:
            out[0] = 1000 // hz
        return with_crc(out)

    def store(self, c, n, old, new):
        """Writes the profile and lets the mouse load it; the old one again if it did not take it."""
        def write(b):
            ok = c.ask(self.profiles, 6, n >> 8, n & 255, 0, 0, len(b) >> 8, len(b) & 255)
            for k in range(0, len(b), 16):
                ok = ok and c.ask(self.profiles, 7, *b[k:k + 16].ljust(16, b"\xff"))
            return ok and c.ask(self.profiles, 8)
        try:
            c.ask(self.profiles, 1, 2)          # this program is in charge ...
            done = write(new) and self.sector(c, n, len(new)) == new
            if not done:
                write(old)
        finally:
            c.ask(self.profiles, 1, 1)          # ... and the mouse again
            c.ask(self.profiles, 3, n >> 8, n & 255)
        return done

    # ---- what BatteryHub asks for ----

    def change(self, c, what, words):
        found = self.profile(c)
        if not found:
            return
        n, b = found
        if what == "dpi":
            start, values = int(words[0]), [int(v) for v in words[1].split(",")]
            if not 0 <= start < len(values) <= LEVELS or any(not self.values[0] <= v <= self.values[-1] for v in values):
                return
            # Its steps grow with the DPI: the nearest value that it has.
            values = [min(self.values, key=lambda has: abs(has - v)) for v in values]
            if (values, start) != self.levels(b) and not self.store(c, n, b, self.with_levels(b, values, start)):
                return
            c.ask(self.profiles, 12, start)     # the mouse goes to that level now
        elif what == "polling" and int(words[0]) in self.offered():
            self.store(c, n, b, self.with_rate(b, int(words[0])))
            time.sleep(0.3)                     # it says yes before it has it

    def offered(self):
        return self.rates if self.format >= 6 else [hz for hz in self.rates if hz <= 1000]

    def settings(self, c):
        """What can be set on the mouse and what it is set to, for BatteryHub."""
        out = {}
        found = self.profile(c)
        if found and self.values:
            values, start = self.levels(found[1])
            r = c.ask(self.profiles, 11)        # the level it is on
            now = r[0] if r and r[0] < len(values) else start
            step = min((b - a for a, b in zip(self.values, self.values[1:])), default=1)
            out["dpi"] = {"levels": values, "active": now, "range": [min(self.values), max(self.values), step], "most": LEVELS}
        if found and self.offered() and (r := c.ask(self.rate, 2, self.link)) and r[0] < len(RATES):
            out["polling"] = {"choices": self.offered(), "now": RATES[r[0]]}
        return out


seen = {}                                       # what was said last of each mouse, by its key, and its path
mice = {}                                       # those that answer, by path and index


def look(path, ids, via, index, change):
    """The mouse there, as BatteryHub is told of it; none when nothing answers or it is no mouse."""
    c = Channel(path, index)
    try:
        m = mice.pop((path, index), None)       # kept again only when it answers
        if not m:
            # Most places of a receiver are empty: one short question each.
            if not c.ask(0, 1, 0, 0, 0x5A, wait=0.25) and not c.ask(0, 1, 0, 0, 0x5A, wait=0.25):
                return None
            m = Mouse(c, via == "USB cable")
        if m.type not in MICE or not m.battery:
            return None
        level = c.ask(m.battery, 1) or c.ask(m.battery, 1)
        if not level or not 1 <= level[0] <= 100:
            return None
        mice[path, index] = m
        key = "logitech-" + (m.unit if m.unit.strip("0") else f"{ids}-{index}")
        if change and change[0] == key:
            m.change(c, change[1], change[2:])
        d = {"key": key, "name": m.name, "kind": "Mouse", "percent": level[0], "charging": level[2] in (1, 2, 3), "via": via, "vid_pid": ids}
        # What it did not answer this time stays as it was, on the same connection.
        old = seen.get(key, ({}, None))
        if settings := {**(old[0].get("mouse", {}) if old[1] == path else {}), **m.settings(c)}:
            d["mouse"] = settings
        return d
    except TimeoutError:
        return None
    finally:
        c.close()


def read(change=None):
    now, there = {}, set()
    for path, ids, via in channels():
        there.add(path)
        for index in range(1, 7) if via == "Logitech receiver" else [0xFF]:
            if change and (path, index) not in mice:
                continue                        # someone waits for the change: no search now
            try:
                d = look(path, ids, via, index, change)
            except OSError:
                break
            # On its cable a mouse may still be known to its receiver.
            if d and (d["key"] not in now or via == "USB cable"):
                now[d["key"]] = d
                seen[d["key"]] = d, path
    for key, (d, path) in list(seen.items()):
        if key not in now:
            if path in there:                   # it sleeps: the last level, dimmed
                now[key] = dict(d, asleep=True)
            else:
                del seen[key]
    return sorted(now.values(), key=lambda d: d["key"])


asked = queue.Queue()


def listen():
    for line in sys.stdin:
        words = line.split()
        if words[:1] == ["device"] and len(words) > 3:
            asked.put(words[1:])
    os._exit(0)                                 # BatteryHub is gone


if __name__ == "__main__":
    if "--once" in sys.argv:
        print(json.dumps(read()))
        sys.exit()
    threading.Thread(target=listen, daemon=True).start()
    said, change = None, None
    while True:
        try:
            now = read(change)
        except (ValueError, IndexError) as e:   # a line that makes no sense
            print(e, file=sys.stderr, flush=True)
            now = read()
        if now != said:                         # only what changed
            print(json.dumps({"devices": now}), flush=True)
            said = now
        try:
            # Asleep, or away: looked at sooner, so that it is there soon after it wakes.
            change = asked.get(timeout=60 if now and not any(d.get("asleep") for d in now) else 10)
        except queue.Empty:
            change = None
