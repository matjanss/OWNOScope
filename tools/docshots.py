#!/usr/bin/env python3
"""Pictures for the manual (docs/images/), taken on the real scope with the test
signal generator wired up (see docs/advanced/test-generator.md).

    tools/docshots.py                 all pictures
    tools/docshots.py bode uart       only those
    tools/docshots.py --list

Close every other program that uses the scope first. Needs Pillow. Each picture
names the generator commands, the setup (as in a setup file), the views to open and
the part of the 1360 x 820 window to keep. `moves` change the generator while the
picture is being taken (for things that need time: trend, spectrogram).
"""
import json
import math
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
BIN = ROOT / "target/release/ownoscope"
OUT = ROOT / "docs/images"
PARTS = Path(tempfile.gettempdir()) / "ownoscope-docshots"
SCREEN = (60, 53, 1016, 692)  # the plot area
WHOLE = None

# Units: vdiv_idx 0..9 = 5 mV .. 5 V; tdiv in seconds.
PAIR_FILTER = {"settings": {"tdiv": 2e-4, "ch": [{}, {"low_pass": 3000.0}]}}


def ch(**kw):
    return kw


SHOTS = {}


def shot(name, gen=(), setup=None, views="", crop=WHOLE, moves=(), env=None, light=False):
    SHOTS[name] = dict(gen=gen, setup=setup or {}, views=views, crop=crop, moves=moves, env=env or {})


# ---- Overview, channels, acquisition ----
DEMO = {"OWNOSCOPE_NOLIVE": "1"}
shot("overview", env=DEMO)
shot("spectrum", setup={"fft": True}, env=DEMO)
shot("zoom", setup={"zoom": True, "settings": {"tdiv": 2e-3}}, env=DEMO)
shot("icon-rail", crop=(41, 61, 740, 593), env={**DEMO, "OWNOSCOPE_PREFS": "Icon rail"})
shot(
    "decoding",
    ["clear", "i2c 50 w 00 a5 ff", "run period=2ms"],
    # The holdoff keeps the trigger on the first clock edge of a message.
    {
        "decode_on": True,
        "protocol": "I2c",
        "logic_trace": True,
        # The message left of the decoder's window.
        "settings": {"tdiv": 1e-4, "hpos": 0.02, "trigger": {"slope": "Falling", "holdoff": 0.0015}},
    },
    env={"OWNOSCOPE_POPUP": "decode"},
)
shot("filter", ["pair 1k"], PAIR_FILTER, crop=SCREEN)
shot(
    "roll",
    ["square 1 4; square 2 2"],
    {"settings": {"tdiv": 0.5, "trigger": {"mode": "Auto"}}},
    crop=SCREEN,
    env={"OWNOSCOPE_SHOT_FRAMES": "20000"},
)
shot("status-connected", ["pair 1k"], {}, crop=(0, 0, 1360, 45))

# ---- Triggers ----
WIDTHS = ["clear", "pulse 1 10us 40us", "pulse 1 20us 40us", "pulse 1 50us 40us", "pulse 1 10us 40us", "run period=1ms"]
shot("trigger-pulse-all", WIDTHS, {"settings": {"tdiv": 5e-5}}, crop=SCREEN)
shot(
    "trigger-pulse",
    WIDTHS,
    {"settings": {"tdiv": 5e-5, "trigger": {"kind": "Pulse", "width_is": "Longer", "width": 3e-5, "mode": "Normal"}}},
    crop=SCREEN,
)
shot(
    "trigger-alternate",
    ["square 1 1k; square 2 3k"],
    {"settings": {"tdiv": 2e-4, "trigger": {"alternate": True}}},
    crop=SCREEN,
)

# ---- Decoding ----
# The holdoff keeps the trigger on the first character of a message.
UART = {
    "decode_on": True,
    "protocol": "Uart",
    "uart": {"channel": {"One": 0}},
    "settings": {"tdiv": 1e-3, "trigger": {"slope": "Falling", "holdoff": 0.012}},
}
shot(
    "decode-uart",
    ["clear", "uart 1 9600 8N1 48 65 6c 6c 6f 21", "run period=20ms"],
    UART,
    crop=SCREEN,
)
shot(
    "decode-spi",
    ["clear", "spi a5 3c 0f", "run period=5ms"],
    {"decode_on": True, "protocol": "Spi", "settings": {"tdiv": 5e-5}},
    crop=SCREEN,
)
shot(
    "decode-can",
    ["clear", "can 1 123 de ad be ef rate=250k", "run period=5ms"],
    {"decode_on": True, "protocol": "Can", "can": {"rate": 250000}, "settings": {"tdiv": 1e-4}},
    crop=SCREEN,
)
shot(
    "decode-lin",
    ["clear", "lin 1 23 12 00 ff", "run period=10ms"],
    # The holdoff keeps the trigger on the break that starts a message.
    {"decode_on": True, "protocol": "Lin", "settings": {"tdiv": 1e-3, "trigger": {"slope": "Falling", "holdoff": 0.007}}},
    crop=SCREEN,
)
shot(
    "decode-onewire",
    ["clear", "onewire 1 cc 44", "run period=20ms"],
    # The holdoff keeps the trigger on the reset pulse that starts a message.
    {"decode_on": True, "protocol": "OneWire", "settings": {"tdiv": 5e-4, "trigger": {"slope": "Falling", "holdoff": 0.012}}},
    crop=SCREEN,
)

# ---- Spectrum ----
shot("spectrum-settings", ["square 1 1k"], {"fft": True, "fft_span": 5, "settings": {"tdiv": 2e-3}}, crop=(60, 53, 480, 692), env={"OWNOSCOPE_POPUP": "spectrum"})
shot("spectrum-sine", ["sine 1 1000"], {"fft": True, "fft_quality": True, "fft_span": 5, "settings": {"tdiv": 2e-3, "ch": [{"coupling": "AC"}, {}]}})
shot(
    "spectrogram",
    ["sine 1 500"],
    {"settings": {"tdiv": 2e-3}, "spectrogram_span": 3},
    views="spectrogram",
    moves=[(0.3, "sine 1 1000"), (0.8, "sine 1 2000"), (1.3, "sine 1 4000"), (1.8, "sine 1 8000"), (2.3, "sine 1 2000")],
)
shot(
    "spectrogram-3d",
    setup={"spectrogram_3d": True, "spectrogram_span": 3, "spectrogram_view": {"pitch": 38, "height": 0.7}},
    views="spectrogram",
    crop=(61, 121, 819, 719),
    env=DEMO,
)
shot("bode", ["pair 1k"], PAIR_FILTER, views="bode", crop=(35, 53, 667, 614))
shot("eye", ["clear", "uart 1 100000 8N1 55 aa 3c c3 0f f0 96 69 55 aa", "run period=2ms"], {"settings": {"tdiv": 2e-5}}, views="eye")


# ---- More: acquisition ----
PEAK = ["clear", "pulse 1 150ns 1ms", "run period=20ms"]
shot("_peak-sample", PEAK, {"settings": {"tdiv": 5e-3, "trigger": {"mode": "Normal"}}}, crop=(52, 45, 1024, 400))
shot("_peak-peak", PEAK, {"settings": {"tdiv": 5e-3, "acquire": "Peak", "trigger": {"mode": "Normal"}}}, crop=(52, 45, 1024, 400))
LEVEL = ["off"]
shot("_trig-auto", LEVEL, {"settings": {"tdiv": 2e-4, "trigger": {"mode": "Auto", "level": 1.0}}}, crop=(52, 45, 1024, 400))
shot("_trig-normal", LEVEL, {"settings": {"tdiv": 2e-4, "trigger": {"mode": "Normal", "level": 1.0}}}, crop=(52, 45, 1024, 400))
NOISY = ["wave 1 sine 1000 0.4 noise=0.08"]
shot("_hires-sample", NOISY, {"settings": {"tdiv": 5e-4, "trigger": {"level": 0.0}, "ch": [{"volts_per_div": 0.2, "coupling": "AC"}, {}]}}, crop=(52, 45, 1024, 400))
shot("_hires-high", NOISY, {"settings": {"tdiv": 5e-4, "acquire": "HighRes", "trigger": {"level": 0.0}, "ch": [{"volts_per_div": 0.2, "coupling": "AC"}, {}]}}, crop=(52, 45, 1024, 400))
JOINS = {
    "peak-detect": ["_peak-sample", "_peak-peak"],
    "trigger-auto-normal": ["_trig-auto", "_trig-normal"],
    "high-resolution": ["_hires-sample", "_hires-high"],
}

# ---- Display ----
shot(
    "xy",
    ["pair 1k delay=125us"],
    {"xy": True, "xy_phosphor": True, "settings": {"ch": [{"low_pass": 3000.0}, {"low_pass": 3000.0}]}},
    crop=SCREEN,
)
shot(
    "persistence",
    ["square 1 1k; square 2 1.003k"],
    {"persist": {"Seconds": 2.0}, "graded": True, "settings": {"tdiv": 2e-4, "ch": [{}, {"low_pass": 8000.0}]}},
    crop=SCREEN,
)
shot(
    "digital-phosphor",
    ["square 1 1k; square 2 1.003k"],
    {"dpo": True, "dpo_decay": 1.0, "dpo_scheme": "Temperature", "settings": {"tdiv": 2e-4, "ch": [{}, {"low_pass": 8000.0}]}},
    crop=SCREEN,
)
shot("screen-settings", ["pair 1k delay=200us"], {"dpo": True, "settings": {"tdiv": 2e-4}}, crop=(60, 53, 480, 580), env={"OWNOSCOPE_POPUP": "screen"})
shot("split-screen", ["pair 1k duty=30 delay=200us"], {"split": "Stacked", "settings": {"tdiv": 2e-4}}, crop=SCREEN)
shot("theme-light", ["pair 1k delay=200us"], {"appearance": "Light", "dark_screen": False, "settings": {"tdiv": 2e-4}})
shot("language-german", ["pair 1k delay=200us"], {"language": "German", "settings": {"tdiv": 2e-4}}, crop=(0, 0, 1360, 820))

# ---- Measurements ----
METRICS = ["Frequency", "Vpp", "Top", "Base", "PosWidth", "NegWidth", "Rise", "Fall", "Overshoot", "Phase"]
shot(
    "readings",
    ["pair 1k duty=30 delay=100us"],
    {"statistics": True, "metrics": METRICS, "settings": {"tdiv": 2e-4}},
)
shot(
    "cursors",
    ["pair 1k duty=30 delay=100us"],
    {"cursor_mode": "Time", "cursor_t": [0.0, 0.0003], "settings": {"tdiv": 2e-4}},
    crop=SCREEN,
)
shot("math", ["square 1 1k; square 2 1.5k"], {"math": {"Sub": [0, 1]}, "settings": {"tdiv": 5e-4}}, crop=SCREEN)
shot(
    "trend",
    ["square 1 1k"],
    {"trend": {"trace": 0, "metric": "Frequency"}, "settings": {"tdiv": 2e-4}},
    views="trend",
    crop=(33, 53, 608, 471),
    moves=[(0.5, "square 1 1.1k"), (1.0, "square 1 1.2k"), (1.5, "square 1 1.15k"), (2.0, "square 1 1.3k"), (2.5, "square 1 1.25k")],
)
shot("counter", ["square 1 12.5k"], {"settings": {"tdiv": 5e-5}}, views="counter", crop=(515, 75, 890, 378))

# ---- Analysis and spectrum ----
shot("jitter", ["square 1 20k"], {"settings": {"tdiv": 2e-5}}, views="jitter", crop=(592, 68, 1166, 714))
# 250 kHz whose edges swing 80 ns early and late 40 000 times a second.
TONE = ["clear"]
for k in range(500):
    up, down = (t + 80 * math.sin(2 * math.pi * 40e3 * t * 1e-9) for t in (1000 + 4000 * k, 3000 + 4000 * k))
    TONE.append(f"pulse 1 {down - up:.0f}ns 200ns at={up:.0f}ns")
TONE.append("run period=4ms")
shot("jitter-breakdown", TONE, {"settings": {"tdiv": 2e-5}}, views="breakdown", crop=(592, 68, 1166, 714))
shot("power", ["pair 50 delay=2ms"], {"settings": {"tdiv": 2e-2}}, views="power", crop=(612, 50, 1108, 674), env={"OWNOSCOPE_SHOT_FRAMES": "1800"})
shot(
    "spectrum-peakhold",
    ["sine 1 500"],
    {"fft": True, "fft_mode": "PeakHold", "fft_span": 4, "settings": {"tdiv": 2e-3, "ch": [{"coupling": "AC"}, {}]}},
    moves=[(0.5, "sine 1 1000"), (1.0, "sine 1 2000"), (1.5, "sine 1 4000"), (2.0, "sine 1 8000")],
)
shot("spectrum-zoom", ["sine 1 1000"], {"fft": True, "fft_zoom": True, "fft_span": 6, "settings": {"tdiv": 2e-3, "ch": [{"coupling": "AC"}, {}]}})
shot("decode-list", ["clear", "uart 1 9600 8N1 48 65 6c 6c 6f 21", "run period=20ms"], UART, views="decoded", crop=(30, 53, 1016, 692))
shot("decode-i2c-bus", ["clear", "i2c 50 w 00 a5 ff", "run period=2ms"], {"decode_on": True, "protocol": "I2c", "settings": {"tdiv": 5e-5}}, crop=SCREEN)

# ---- Testing, logging, maintenance ----
shot("search", ["clear", "pulse 1 20us 100us count=3", "pulse 1 5us 100us", "run period=2ms"], {"settings": {"tdiv": 1e-4}}, views="search", crop=(30, 48, 430, 490))
shot("mask", ["square 1 1k"], {"settings": {"tdiv": 2e-4}}, views="mask", crop=(35, 53, 410, 506))
shot("logger", ["square 1 1k"], {"settings": {"tdiv": 2e-4}}, views="logger", crop=(33, 53, 608, 298))
shot(
    "charge",
    ["square 1 2; square 2 1"],
    {"settings": {"tdiv": 0.1, "ch": [{"volts_per_amp": 10.0}, {}]}},
    views="charge,count",
    crop=(33, 53, 560, 620),
)
shot("probe-compensation", ["square 1 1k"], {"settings": {"tdiv": 2e-4, "ch": [{"vdiv_idx": 7}, {}]}}, views="probe", crop=(30, 53, 431, 344))
shot("status-demo", [], {}, crop=(0, 0, 1360, 45), env={"OWNOSCOPE_NOLIVE": "1"})

# ---- Run 101: pictures for what had none ----
UART_LOG = ["clear", "uart 1 9600 8N1 48 65 6c 6c 6f 21", "run period=20ms"]
shot("cards", ["pair 1k delay=200us"], {"settings": {"tdiv": 2e-4}}, crop=(1030, 45, 1360, 780))
shot("settings-appearance", [], {}, crop=(41, 61, 740, 593), env={**DEMO, "OWNOSCOPE_PREFS": "Appearance"})
shot("settings-files", [], {}, crop=(41, 61, 740, 593), env={**DEMO, "OWNOSCOPE_PREFS": "Files"})
shot("settings-connection", [], {}, crop=(41, 61, 740, 593), env={"OWNOSCOPE_PREFS": "Scope connection"})
shot("settings-auto-set", [], {}, crop=(41, 61, 740, 593), env={**DEMO, "OWNOSCOPE_PREFS": "Run and auto set"})
shot("settings-computer", [], {}, crop=(41, 61, 740, 593), env={**DEMO, "OWNOSCOPE_PREFS": "Computer & remote"})
shot("trigger-software", ["pair 1k delay=200us"], {"settings": {"tdiv": 2e-4}}, views="softtrig", crop=(1030, 440, 1360, 820))
shot("decoded-log", UART_LOG, UART, views="declog", crop=(30, 53, 1016, 692))
shot("trigger-hunt", UART_LOG, UART, views="hunt", crop=(30, 53, 1016, 692))
shot("identify", ["pair 1k delay=200us"], {"settings": {"tdiv": 2e-4}}, views="identify", crop=(30, 53, 1016, 692))
shot("timeline-bar", ["square 1 50"], {"settings": {"tdiv": 1e-2}})
shot("scrollback-settings", ["pair 1k"], {"settings": {"tdiv": 2e-4}}, crop=(60, 53, 700, 692), env={"OWNOSCOPE_POPUP": "scrollback"})
shot("bode-settings", ["pair 1k"], PAIR_FILTER, crop=(35, 53, 700, 692), env={"OWNOSCOPE_POPUP": "bode"})
shot("references", ["pair 1k delay=200us"], {"settings": {"tdiv": 2e-4}}, crop=(60, 53, 700, 692), env={"OWNOSCOPE_POPUP": "references"})


# Lines the generator has no command for: the bench's patterns (`ownoscope --pattern`), as pulses.
# Lines that rest high (PS/2, Wiegand) are sent upside down and shown turned over (`invert`).
FLIP = {"ch": [{"invert": True}, {"invert": True}]}
shot("decode-ps2", ["@ps2", "run period=4ms"], {"decode_on": True, "protocol": "Ps2", "settings": {"tdiv": 5e-4, "hpos": 0.1, **FLIP}}, crop=SCREEN)
shot("decode-wiegand", ["@wiegand", "run period=100ms"], {"decode_on": True, "protocol": "Wiegand", "settings": {"tdiv": 5e-3, **FLIP}}, crop=SCREEN)
shot("decode-quadrature", ["@quadrature", "run period=10ms"], {"decode_on": True, "protocol": "Quadrature", "settings": {"tdiv": 2e-4, "hpos": 0.02, "trigger": {"slope": "Rising", "mode": "Normal", "holdoff": 0.006}}}, crop=SCREEN)
shot("decode-infrared", ["@infrared", "run period=120ms"], {"decode_on": True, "protocol": "Infrared", "settings": {"tdiv": 1e-2, "hpos": 0.02, "trigger": {"slope": "Rising", "mode": "Normal", "holdoff": 0.1}}}, crop=SCREEN)
shot("decode-magstripe", ["@magstripe", "run period=120ms"], {"decode_on": True, "protocol": "MagStripe", "settings": {"tdiv": 1e-2, "hpos": 0.02, "trigger": {"slope": "Rising", "mode": "Normal", "holdoff": 0.1}}}, crop=SCREEN)
shot("decode-smartcard", ["@smartcard", "run period=100ms"], {"decode_on": True, "protocol": "Smartcard", "settings": {"tdiv": 2e-3}}, crop=SCREEN)
shot("decode-usb", ["@usb", "run period=10ms"], {"decode_on": True, "protocol": "Usb", "usb": {"low_speed": True}, "settings": {"tdiv": 2e-5}}, crop=SCREEN)
shot("decode-kline", ["clear", "uart 1 10400 8N1 c1 33 f1 81 66", "uart 1 10400 8N1 83 f1 11 c1 e9 8f be at=12ms", "run period=60ms"], {"decode_on": True, "protocol": "KLine", "settings": {"tdiv": 3e-3, "hpos": 0.02, "trigger": {"slope": "Falling", "mode": "Normal", "holdoff": 0.05}}}, crop=SCREEN)
MSG = {"decode_on": True, "protocol": "Uart", "settings": {"tdiv": 2e-3}}
shot("decode-modbus", ["clear", "uart 1 9600 8N1 11 03 00 6b 00 03 76 87", "run period=30ms"], {**MSG, "uart": {"channel": {"One": 0}, "read_as": "ModbusRtu"}}, crop=SCREEN)
shot("decode-nmea", ["clear", "uart 1 9600 8N1 24 47 50 5a 44 41 2c 32 30 31 35 33 30 2c 30 34 2c 30 37 2c 32 30 32 36 2a 34 38 0d 0a", "run period=70ms"], {**MSG, "settings": {"tdiv": 4e-3, "hpos": 0.02, "trigger": {"slope": "Falling", "mode": "Normal", "holdoff": 0.06}}, "uart": {"channel": {"One": 0}, "read_as": "Nmea"}}, crop=SCREEN)
shot("decode-midi", ["clear", "uart 1 31250 8N1 90 3c 64 40 64 b0 07 5a", "run period=10ms"], {**MSG, "settings": {"tdiv": 5e-4}, "uart": {"channel": {"One": 0}, "baud": 31250, "read_as": "Midi"}}, crop=SCREEN)

shot("shortcuts", [], {}, views="keys", crop=(52, 55, 530, 670), env=DEMO)


def siggen(commands):
    cmd = [BIN, "--siggen", "; ".join(commands)]
    port = os.environ.get("DOCSHOTS_PORT") or next(iter(sorted(Path("/dev").glob("cu.usbserial*"))), None)
    if port:  # found by itself on Linux only
        cmd += ["--port", str(port)]
    for _ in range(3):  # the board sometimes needs a moment after another program let go
        r = subprocess.run(cmd, capture_output=True, text=True)
        if not r.returncode:
            break
        time.sleep(2)
    if r.returncode:
        sys.exit(f"generator: {r.stdout}{r.stderr}")


def take(name):
    s = SHOTS[name]
    env = dict(os.environ, OWNOSCOPE_LIVE="1", **s["env"])
    env.setdefault("OWNOSCOPE_SHOT_FRAMES", "1200")  # the first captures take a while here
    if env.pop("OWNOSCOPE_NOLIVE", None):
        env.pop("OWNOSCOPE_LIVE")
    # Firmware and calibration live here. DOCSHOTS_DATA names a copy with only those, so that
    # the pictures start from a fresh window and leave the real settings alone.
    env["XDG_DATA_HOME"] = os.environ.get("DOCSHOTS_DATA") or str(Path.home() / ".local/share")
    if sys.platform == "darwin":
        # macOS keeps the data under HOME, not XDG_DATA_HOME: work in a copy of it without
        # the window's saved settings, so that the window is 1360 x 820 points.
        home = PARTS / "home"
        data = home / "Library/Application Support/OWNOScope"
        if not data.exists():
            real = Path.home() / "Library/Application Support/OWNOScope"
            shutil.copytree(real, data, ignore=shutil.ignore_patterns("app.ron*"))
        env["HOME"] = str(home)
    if s["views"]:
        env["OWNOSCOPE_VIEWS"] = s["views"]
    gen = []
    for c in s["gen"]:
        if c.startswith("@"):
            r = subprocess.run([BIN, "--pattern", c[1:]], capture_output=True, text=True)
            c = r.stdout.strip() or sys.exit(f"{name}: no pattern {c[1:]}")
        gen.append(c)
    siggen(["off"] + gen)
    for at, cmd in s["moves"]:
        threading.Timer(at, siggen, args=([cmd],)).start()
    with tempfile.TemporaryDirectory() as d:
        setup, raw = Path(d) / "setup.json", Path(d) / "raw.png"
        setup.write_text(json.dumps({"version": 2, **s["setup"]}))
        r = subprocess.run(
            [BIN, "--setup", setup, "--screenshot", raw], env=env, capture_output=True, text=True, timeout=90
        )
        if not raw.exists():
            sys.exit(f"{name}: no picture\n{r.stderr}")
        img = Image.open(raw).convert("RGB")
        if img.size == (2720, 1640):  # a Retina screen draws twice as many pixels
            img = img.resize((1360, 820), Image.LANCZOS)
        if img.size != (1360, 820):
            print(f"{name}: window is {img.size}")
    if s["crop"]:
        img = img.crop(s["crop"])
    folder = PARTS if name.startswith("_") else OUT
    folder.mkdir(parents=True, exist_ok=True)
    img.save(folder / f"{name}.png", optimize=True)
    print(f"{name}: {img.size[0]}x{img.size[1]}")


if __name__ == "__main__":
    args = sys.argv[1:]
    if args == ["--list"]:
        print("\n".join(SHOTS))
        sys.exit()
    names = args or [n for n in SHOTS if not n.startswith("_")] + list(JOINS)
    wanted = [p for n in names for p in JOINS.get(n, [])]
    names = [n for n in names if n not in JOINS]
    for n in names:
        if n not in SHOTS:
            sys.exit(f"no picture called {n}")
    failed = []
    for n in wanted + names:
        try:
            take(n)
        except (SystemExit, subprocess.TimeoutExpired) as e:
            print(f"{n}: FAILED {e}")
            failed.append(n)
    for name, parts in JOINS.items():
        if name in args or not args:
            ims = [Image.open(PARTS / f"{p}.png") for p in parts]
            sheet = Image.new("RGB", (ims[0].width, sum(i.height for i in ims) + 6 * (len(ims) - 1)), "#808080")
            y = 0
            for i in ims:
                sheet.paste(i, (0, y))
                y += i.height + 6
            sheet.save(OUT / f"{name}.png", optimize=True)
            print(f"{name}: {sheet.size[0]}x{sheet.size[1]}")
    siggen(["off"])
    if failed:
        print("failed:", " ".join(failed))
