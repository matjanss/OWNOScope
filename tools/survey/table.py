#!/usr/bin/env python3
"""The command table of the survey (run 80): everything the survey sends, level by level.

`python3 table.py` writes table.tsv (one row per test, with the page of Siglent's
programming guide EN02E, found in the guide's text). survey.py reads ROWS from here.
Nothing is in the table that the guide does not list for the SDS1000X-E. Never in it:
*RST, *CAL?, any CAL/firmware/network/storage/print/save/recall command.

Row: level, kind, command, query, values, chapter, header, risk, note
  kind   read       send `command` (a query), time it
         roundtrip  read `query`, send the answer back as a command, read again: equal?
         change     for each of `values` (joined by |): send `command` with {} filled in, read
                    `query` at once and after 1 s; at the end the first reading is sent back
         silent     a query known to get no answer: sent once, last in level 1
         exp        an experiment of survey.py (named in `command`), described there
  header the guide's heading of the command (for the page number); {src} in a command is the
         present trigger source (read first: a trigger setting of a channel makes it the source)
"""
import os, re, sys

MANUAL = os.environ.get("SURVEY_MANUAL", os.path.expanduser("~/.cache/ownoscope-manuals/siglent-sds1000-2000x-e-EN02E.txt"))
CH = ["C1", "C2", "C3", "C4"]
ROWS = []


def row(level, kind, command, query="", values="", chapter="", header="", risk="", note=""):
    ROWS.append(dict(level=level, kind=kind, command=command, query=query, values=values,
                     chapter=chapter, header=header, risk=risk, note=note))


# ---- level 0: identity and framing -------------------------------------------------------
row(0, "read", "*IDN?", chapter="common", header="*IDN?", risk="read", note="four fields; firmware must be 8.1.6.1.35R2 for the driver")
row(0, "read", "*OPC?", chapter="common", header="*OPC", risk="read", note="the guide: the interface hangs until all pending operations are done")
row(0, "read", "CHDR?", chapter="comm_header", header="| CHDR", risk="read")
row(0, "exp", "framing", chapter="common", header="*IDN?", risk="read",
    note="line ends sent and received, CR LF as well as LF, round trips of 30 queries without a pause")

# ---- level 1: everything that only reads ---------------------------------------------------
for q, h, ch in [("ACQW?", "| ACQW", "acquire"), ("AVGA?", "| AVGA", "acquire"), ("MSIZ?", "| MSIZ", "acquire"),
                 ("SAST?", "| SAST?", "acquire"), ("SARA?", "| SARA?", "acquire"), ("SANU? C1", "| SANU?", "acquire"),
                 ("SANU? C3", "| SANU?", "acquire"), ("XYDS?", "| XYDS", "acquire")]:
    row(1, "read", q, chapter=ch, header=h, risk="read")
for c in CH:
    for f, h in [("ATTN", "| ATTN"), ("CPL", "| CPL"), ("OFST", "| OFST"), ("SKEW", "| SKEW"), ("TRA", "| TRA"),
                 ("UNIT", "| UNIT"), ("VDIV", "| VDIV"), ("INVS", "| INVS")]:
        row(1, "read", "%s:%s?" % (c, f), chapter="channel", header=h, risk="read")
row(1, "read", "BWL?", chapter="channel", header="| BWL", risk="read")
for q, h in [("TDIV?", "| TDIV"), ("TRDL?", "| TRDL"), ("HMAG?", "| HMAG"), ("HPOS?", "| HPOS")]:
    row(1, "read", q, chapter="timebase", header=h, risk="read")
row(1, "read", "TRMD?", chapter="trigger", header="| TRMD", risk="read")
row(1, "read", "TRSE?", chapter="trigger", header="| TRSE", risk="read")
for s in CH + ["EX", "EX5"]:
    for f, h in [("TRCP", "| TRCP"), ("TRLV", "| TRLV"), ("TRSL", "| TRSL")]:
        row(1, "read", "%s:%s?" % (s, f), chapter="trigger", header=h, risk="read",
            note="answers about the present source whatever the prefix (first round)" if f != "TRCP" else "")
for c in CH:
    row(1, "read", "%s:TRLV2?" % c, chapter="trigger", header="| TRLV2", risk="read", note="slope and runt triggers only")
row(1, "read", "TRPA?", chapter="trigger", header="| TRPA", risk="read", note="pattern trigger only")
row(1, "read", "TRWI?", chapter="trigger", header="| TRWI", risk="read", note="relative window trigger only")
row(1, "read", "WFSU?", chapter="waveform", header="| WFSU", risk="read")
row(1, "read", "INR?", chapter="status", header="INR?", risk="read", note="reads and clears the register")
for q, h in [("BUZZ?", "| BUZZ"), ("SCSV?", "| SCSV"), ("EMOD?", "| EMOD"), ("EMOD? AutoSetup", "| EMOD")]:
    row(1, "read", q, chapter="system", header=h, risk="read")
row(1, "read", "CYMT?", chapter="measure", header="CYMT?", risk="read", note="the scope's own frequency counter")
row(1, "read", "CYMT_HW?", chapter="measure", header="CYMT_HW?", risk="read")
for c in CH:
    row(1, "read", "%s:PAVA? ALL" % c, chapter="measure", header="PAVA?", risk="read", note="the scope's own reference for a signal")
# long forms: the guide calls them equal to the short ones
for q, h, ch in [("TIME_DIV?", "| TDIV", "timebase"), ("C1:VOLT_DIV?", "| VDIV", "channel"), ("ACQUIRE_WAY?", "| ACQW", "acquire"),
                 ("TRIG_MODE?", "| TRMD", "trigger"), ("SAMPLE_RATE?", "| SARA?", "acquire"), ("MEMORY_SIZE?", "| MSIZ", "acquire"),
                 ("SAMPLE_STATUS?", "| SAST?", "acquire"), ("C1:ATTENUATION?", "| ATTN", "channel"),
                 ("C1:COUPLING?", "| CPL", "channel"), ("C1:OFFSET?", "| OFST", "channel"), ("C1:TRACE?", "| TRA", "channel"),
                 ("TRIG_SELECT?", "| TRSE", "trigger"), ("WAVEFORM_SETUP?", "| WFSU", "waveform"), ("BUZZER?", "| BUZZ", "system")]:
    row(1, "read", q, chapter=ch, header=h, risk="read", note="long form")
# Left out on purpose (they got no answer, and after SXSA? the scope stopped answering until it was
# power-cycled): SANU? without a channel, SANU? C2, SANU? C4, SXSA? and SXSA, COMM_HEADER?,
# :FORMat:DATA?, :TIMebase:DELay?. Never sent again; the driver must not use them.

# ---- level 2: a waveform, and what it means -----------------------------------------------
row(2, "exp", "scaling", chapter="waveform", header="| WF?", risk="read+set",
    note="C1 waveform against the scope's own PAVA and the formula code*vdiv/25-ofst, at several volts/div and offsets; clipping")

# ---- level 3: each setting read, sent back as it was, read again ---------------------------
for q in ["ACQW?", "AVGA?", "MSIZ?", "XYDS?"]:
    row(3, "roundtrip", q.replace("?", ""), query=q, chapter="acquire", header="| " + q.replace("?", ""), risk="set-same")
for c in CH:
    for f, h in [("ATTN", "| ATTN"), ("CPL", "| CPL"), ("OFST", "| OFST"), ("SKEW", "| SKEW"), ("TRA", "| TRA"),
                 ("UNIT", "| UNIT"), ("VDIV", "| VDIV"), ("INVS", "| INVS")]:
        row(3, "roundtrip", "%s:%s" % (c, f), query="%s:%s?" % (c, f), chapter="channel", header=h, risk="set-same")
row(3, "roundtrip", "BWL", query="BWL?", chapter="channel", header="| BWL", risk="set-same")
for q, h in [("TDIV?", "| TDIV"), ("TRDL?", "| TRDL"), ("HMAG?", "| HMAG"), ("HPOS?", "| HPOS")]:
    row(3, "roundtrip", q.replace("?", ""), query=q, chapter="timebase", header=h, risk="set-same")
row(3, "roundtrip", "TRMD", query="TRMD?", chapter="trigger", header="| TRMD", risk="set-same")
row(3, "roundtrip", "TRSE", query="TRSE?", chapter="trigger", header="| TRSE", risk="set-same")
for f, h in [("TRCP", "| TRCP"), ("TRSL", "| TRSL"), ("TRLV", "| TRLV")]:   # TRLV last: it changes by the probe factor
    row(3, "roundtrip", "{src}:" + f, query="{src}:%s?" % f, chapter="trigger", header=h, risk="set-same",
        note="TRLV: the answer is at the probe tip, the command at the input (first round)" if f == "TRLV" else "")
row(3, "roundtrip", "WFSU", query="WFSU?", chapter="waveform", header="| WFSU", risk="set-same")
row(3, "roundtrip", "BUZZ", query="BUZZ?", chapter="system", header="| BUZZ", risk="set-same")
row(3, "roundtrip", "SCSV", query="SCSV?", chapter="system", header="| SCSV", risk="set-same")

# ---- level 4: each setting changed alone, read at once and after 1 s, put back --------------
# channel 3 is used for the vertical settings: nothing is connected to it
CHG = [
    ("ACQW {}", "ACQW?", "SAMPLING|PEAK_DETECT|AVERAGE,4|AVERAGE,16|HIGH_RES|SAMPLING", "acquire", "| ACQW"),
    ("AVGA {}", "AVGA?", "4|16|32|64|128|256|512|1024", "acquire", "| AVGA"),
    ("XYDS {}", "XYDS?", "ON|OFF", "acquire", "| XYDS"),
    ("C3:ATTN {}", "C3:ATTN?", "0.1|0.5|1|2|5|10|20|50|100|1000|10000", "channel", "| ATTN"),
    ("C3:CPL {}", "C3:CPL?", "D1M|A1M|GND", "channel", "| CPL"),
    ("C3:OFST {}", "C3:OFST?", "0V|0.5V|-0.5V|0.1234V|-1V|2V|0.05V", "channel", "| OFST"),
    ("C3:SKEW {}", "C3:SKEW?", "0S|1NS|-1NS|10NS|-10NS|50NS|-50NS", "channel", "| SKEW"),
    ("C3:TRA {}", "C3:TRA?", "ON|OFF", "channel", "| TRA"),
    ("C3:UNIT {}", "C3:UNIT?", "A|V", "channel", "| UNIT"),
    ("C3:VDIV {}", "C3:VDIV?", "500UV|2MV|5MV|10MV|20MV|50MV|100MV|200MV|500MV|1V|2V|5V|10V|1.5V|0.97V|0.123V|3.3V", "channel", "| VDIV"),
    ("C3:INVS {}", "C3:INVS?", "ON|OFF", "channel", "| INVS"),
    ("BWL C3,{}", "BWL?", "ON|OFF", "channel", "| BWL"),
    ("TRDL {}", "TRDL?", "0S|1MS|-1MS|10US|-10US|2.5MS|-2.5MS", "timebase", "| TRDL"),
    ("{src}:TRCP {}", "{src}:TRCP?", "AC|DC|HFREJ|LFREJ", "trigger", "| TRCP"),
    ("{src}:TRSL {}", "{src}:TRSL?", "NEG|POS|WINDOW", "trigger", "| TRSL"),
    ("{src}:TRLV {}", "{src}:TRLV?", "0.01V|0.05V|-0.05V|0.1V|0.15V|-0.2V", "trigger", "| TRLV"),
    ("BUZZ {}", "BUZZ?", "OFF|ON", "system", "| BUZZ"),
    ("SCSV {}", "SCSV?", "OFF|1MIN|5MIN|10MIN|30MIN|60MIN", "system", "| SCSV"),
]
for cmd, q, vals, ch, h in CHG:
    row(4, "change", cmd, query=q, values=vals, chapter=ch, header=h, risk="set-change")

# ---- level 5: acquisition ---------------------------------------------------------------
for name, note in [
    ("status_machine", "run, stop, arm, single, normal, auto: the state (SAST, TRMD, INR) polled and timed; the waveform stable when stopped?"),
    ("opc", "how long *OPC? holds the interface after each kind of command"),
    ("new_capture", "how a new capture is told from an old one: INR bit 0, SAST, the samples, the single-shot cycle, at several time bases"),
    ("wfsu", "WFSU's SP, NP and FP against a stopped full record: which points come, and the header. "
             "Also (2026-12-14): with MSIZ left deep, ask again with a bigger NP after the first read, "
             "before the next trigger — does the fuller record come back from the same, not-yet-overwritten "
             "capture, with no new trigger needed?"),
    ("depth", "every depth with C1+C2, with C1 alone, C1+C3, and all four: accepted? sample rate? fetch time? fetched in pieces equal to whole?"),
    ("timebases", "every time base 1 ns to 100 s: sample rate, points, the record's time axis, is the screen roll data?"),
    ("acq_modes", "sampling, peak detect, average (4, 16), high resolution: points, rate, stopped record stable?, clear sweeps"),
]:
    row(5, "exp", name, chapter="acquire/waveform", header="| SAST?", risk="set", note=note)

# ---- level 6: trigger ---------------------------------------------------------------------
for name, note in [
    ("delay_sign", "TRDL against the place of a rising edge, at two time bases: which way and by how much"),
    ("level_vs_edge", "trigger level against the sample of the edge, both slopes"),
    ("holdoff", "edge trigger with hold-off, what is taken and answered"),
    ("trig_types", "every trigger type set and read back; edge, pulse, interval and dropout fired on the 1 kHz square (slope, runt, video only set)"),
    ("trig_sources", "each channel's own level, coupling and slope when the source changes; do trigger settings switch a channel on?"),
    ("set50", "SET50: where the level goes"),
    ("auto_no_trigger", "(2026-12-14, user) Auto mode with a level the signal never reaches: does it free-run after a timeout, what does SAST say, do the captures change; two fetches only"),
    ("capture_rate", "captures a second at 7K, 70K, running and by single-shot cycle. Also (2026-12-14): "
                      "at one deep MSIZ, captures a second fetching only a small NP each time against fetching "
                      "the whole record each time — is the cycle itself faster with a small NP, or only the "
                      "transfer (decides whether a live view can stay at full MSIZ and just ask for less)"),
    ("autoset", "ASET: how long, what it changes (the whole state before and after), then put back"),
]:
    row(6, "exp", name, chapter="trigger", header="| TRSE", risk="set", note=note)

# ---- level 7: the other channels (the owner moves the probe) ----------------------------------
row(7, "exp", "channels", chapter="channel", header="| TRA", risk="set",
    note="with the probe on one channel (survey.py HOST level7 --probe-on C2): scaling, trigger on it, depth with it, its own PAVA")


# ---- page numbers from the guide's text ---------------------------------------------------
def pages():
    try:
        lines = open(MANUAL, encoding="utf-8", errors="replace").read().split("\n")
    except OSError:
        return {}
    foot = re.compile(r"^\s*[Ii]nt\.siglent\.com\s+(\d+)\s*$")
    out = {}
    for i, l in enumerate(lines):
        if not re.match(r"^ {2}(ACQUIRE|AUTOSET|CHANNEL|COMM_HEADER|COMMON \(\*\)|MEASURE|STATUS|SYSTEM|TIMEBASE|TRIGGER|WAVEFORM)\s{3,}\S", l):
            continue
        for j in range(i, min(i + 400, len(lines))):
            m = foot.match(lines[j])
            if m:
                out.setdefault(l.strip(), int(m.group(1)))
                break
    return out


def page_of(header, table):
    if not header:
        return ""
    h = header.lstrip("| ")
    for text, p in table.items():
        if re.search(r"(^|\s|\|)" + re.escape(h) + r"(\s|$)", text):
            return str(p)
    return ""


def write_tsv(path):
    table = pages()
    with open(path, "w") as f:
        f.write("# level\tkind\tcommand\tquery\tvalues\tchapter\tpage\trisk\tnote\n")
        for r in ROWS:
            f.write("\t".join([str(r["level"]), r["kind"], r["command"], r["query"], r["values"], r["chapter"],
                               page_of(r["header"], table), r["risk"], r["note"]]) + "\n")
    return len(ROWS)


if __name__ == "__main__":
    here = os.path.dirname(os.path.abspath(__file__))
    n = write_tsv(os.path.join(here, "table.tsv"))
    print("table.tsv: %d rows" % n)
