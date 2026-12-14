#!/usr/bin/env python3
"""Survey of a Siglent SDS1104X-E over a raw socket (run 80). Python standard library only.

  survey.py table                              write table.tsv from table.py
  survey.py plan                               list what a run would send, level by level (no connection)
  survey.py HOST[:PORT] ask 'CMD' ['CMD'...]   send each (a query waits for its answer), log it
  survey.py HOST[:PORT] run [--levels 0-6] [--only name,name] [--resume runs/<folder>]
                                               the whole survey, unattended, in one go
  survey.py HOST[:PORT] level7 --probe-on C2   the other channels (the probe moved by the owner)

Rules (user, 2026-12-12 and 13): nothing is sent that the guide (EN02E) does not list for the
SDS1000X-E; no *RST, CAL, firmware, network, storage; never two commands in flight (a setting
has no answer: the next command goes out after a pause, a query after its answer); a command
without an answer is never repeated: at the first silence the survey waits 60 s, asks *IDN? on
a new connection, and goes on only if the scope answers (else it stops: the owner power-cycles).
Every byte sent and received is logged with its time. Everything changed is put back and read
again (the report says what did not go back). One run = one folder in runs/ (not committed:
address, serial number): session.log, results.jsonl, report.md, waves/.
"""
import array, collections, json, os, re, socket, statistics, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import table as T

RUNS = os.path.join(HERE, "runs")
PAUSE = 0.2      # after a setting, before the next command (itself measured: see `framing`)
LISTEN = 0.3     # after an answer: stray bytes?
TIMEOUT = 5.0    # a query's answer
CHS = ["C1", "C2", "C3", "C4"]
FIRMWARE = "8.1.6.1.35R2"
NUM = re.compile(r"[-+]?\d+(?:\.\d+)?(?:[Ee][-+]?\d+)?")


class Silence(Exception):
    pass


class Dead(Exception):
    pass


def fnum(text):
    """The number in an answer: 'C1:VDIV 5.00E-01V' -> 0.5"""
    t = text.strip().split(" ", 1)[-1]
    m = NUM.search(t)
    return float(m.group()) if m else float("nan")


def sci(v, unit="V"):
    return "%.3E%s" % (v, unit)


class Wave:
    def __init__(self, raw, dt):
        self.raw, self.dt = raw, dt
        i = raw.find(b"#9")
        self.head = raw[:i + 11]
        n = int(raw[i + 2:i + 11])
        self.data = raw[i + 11:i + 11 + n]
        self.tail = raw[i + 11 + n:]
        self.n = n
        self.codes = array.array("b", self.data)

    def edges(self, rising=True, mid=None):
        c = self.codes
        if mid is None:
            mid = (max(c) + min(c)) / 2
        out = []
        prev = c[0]
        for k in range(1, len(c)):
            x = c[k]
            if rising and prev < mid <= x or not rising and prev >= mid > x:
                out.append(k)
            prev = x
        return out


class Run:
    def __init__(self, host, port, resume=None):
        os.makedirs(RUNS, exist_ok=True)
        self.dir = os.path.abspath(resume) if resume else os.path.join(RUNS, time.strftime("%Y%m%d-%H%M%S"))
        os.makedirs(os.path.join(self.dir, "waves"), exist_ok=True)
        self.level = 0
        self.resumed = bool(resume)
        # steps finished, and steps that went silent or stalled the scope: a later start (--resume) skips both
        self.done = self._load("done.txt")
        self.stalled = self._load("stalled.txt")
        self.log = open(os.path.join(self.dir, "session.log"), "a")
        self.report = open(os.path.join(self.dir, "report.md"), "a")
        self.results = open(os.path.join(self.dir, "results.jsonl"), "a")
        self.t0 = time.time()
        self.host, self.port = host, port
        self.sock = None
        self.silent = set()
        self.wave_no = 0
        self.src = "C1"
        self.attn = {c: 1.0 for c in CHS}
        self.snap = None
        self.problems = []
        self.connect()

    def _load(self, name):
        p = os.path.join(self.dir, name)
        return set(open(p).read().splitlines()) if os.path.exists(p) else set()

    def _mark(self, name, key):
        with open(os.path.join(self.dir, name), "a") as f:
            f.write(key + "\n")

    def skip(self, name):
        """True if this step was done or went silent in an earlier start of this run (--resume)."""
        key = "L%d %s" % (self.level, name)
        if key in self.stalled:
            self.say("(%s: went silent or stalled the scope in an earlier start: not sent again)" % name)
            return True
        if key in self.done:
            self.say("(%s: done in an earlier start)" % name)
            return True
        return False

    # ---- connection and logging ----
    def connect(self):
        self.sock = socket.create_connection((self.host, self.port), timeout=10)
        self.sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        self.note("connected")

    def note(self, text):
        self.log.write("%9.3f  # %s\n" % (time.time() - self.t0, text))
        self.log.flush()

    def _log(self, tag, data):
        more = b"..(%d bytes)" % len(data) if len(data) > 300 else b""
        self.log.write("%9.3f  %s %r\n" % (time.time() - self.t0, tag, data[:300] + more))
        self.log.flush()

    def say(self, text="", head=0):
        print(("#" * head + " " if head else "") + text, flush=True)
        self.report.write(("#" * head + " " if head else "") + text + "\n")
        self.report.flush()

    def rec(self, **kw):
        kw["t"] = round(time.time() - self.t0, 3)
        self.results.write(json.dumps(kw) + "\n")
        self.results.flush()

    def problem(self, text):
        self.problems.append(text)
        self.say("PROBLEM: " + text)

    # ---- talking ----
    def send_raw(self, data):
        self._log("TX", data)
        self.sock.sendall(data)

    def read_line(self, timeout=TIMEOUT):
        buf = b""
        end = time.time() + timeout
        while True:
            left = end - time.time()
            if left <= 0:
                if buf:
                    self._log("RX(partial)", buf)
                raise Silence("no answer in %.1f s (got %r)" % (timeout, buf))
            self.sock.settimeout(left)
            try:
                chunk = self.sock.recv(65536)
            except socket.timeout:
                continue
            if not chunk:
                raise Silence("connection closed")
            buf += chunk
            if buf.endswith(b"\n"):
                self._log("RX", buf)
                return buf

    def listen(self, t):
        if t <= 0:
            return b""
        self.sock.settimeout(t)
        try:
            extra = self.sock.recv(65536)
        except socket.timeout:
            return b""
        self._log("STRAY", extra)
        self.rec(kind="stray", data=repr(extra))
        return extra

    def ask(self, cmd, pause=PAUSE, listen=LISTEN, timeout=TIMEOUT, term=b"\n"):
        """A query: returns (answer text, seconds). A setting: returns None."""
        self.last_cmd = cmd
        if cmd in self.silent:
            raise Silence("%s went silent earlier in this run: not sent again" % cmd)
        t = time.time()
        self.send_raw(cmd.encode() + term)
        if "?" not in cmd:
            if pause:
                time.sleep(pause)
            return None
        raw = self.read_line(timeout)
        dt = time.time() - t
        self.listen(listen)
        if pause:
            time.sleep(pause)
        return raw.decode(errors="replace").strip(), dt

    def q(self, cmd, **kw):
        return self.ask(cmd, **kw)[0]

    def qt(self, cmd, **kw):
        return self.ask(cmd, **kw)

    def v(self, cmd, **kw):
        return fnum(self.q(cmd, **kw))

    def cmd(self, c, pause=PAUSE):
        if c.startswith("MSIZ "):
            return self.set_msiz(c, pause)
        self.ask(c, pause=pause)

    def set_msiz(self, c, pause=PAUSE):
        """MSIZ sent while the scope is stopped is ignored without any answer ("please exit stop mode" on
        the screen; other owners' reports): go to auto first, then read it back and say if it did not take."""
        mode = self.q("TRMD?")
        if "STOP" in mode.upper():
            self.say("- note: `%s` while stopped (`%s`) would be ignored: `TRMD AUTO` first" % (c, mode))
            self.ask("TRMD AUTO", pause=PAUSE)
        self.ask(c, pause=pause)
        got = self.q("MSIZ?")
        if got.split()[-1:] != c.split()[-1:]:
            self.say("- note: `%s` read back as `%s`" % (c, got))

    def fetch(self, ch="C1", timeout=120.0, save=None, listen=0.05):
        """C<n>:WF? DAT2: `C1:WF DAT2,#9<9 digits><bytes>\\n\\n`."""
        # one waveform per connection: repeated WF? on one socket froze other Siglents (owners' reports)
        try:
            self.sock.close()
        except OSError:
            pass
        time.sleep(0.3)
        self.connect()
        t = time.time()
        self.send_raw(("%s:WF? DAT2" % ch).encode() + b"\n")
        buf, need, end = b"", None, time.time() + timeout
        while True:
            left = end - time.time()
            if left <= 0:
                self._log("RX(partial)", buf[:40])
                raise Silence("waveform incomplete in %.0f s (%d bytes)" % (timeout, len(buf)))
            self.sock.settimeout(left)
            try:
                chunk = self.sock.recv(1 << 20)
            except socket.timeout:
                continue
            if not chunk:
                raise Silence("connection closed")
            buf += chunk
            if need is None:
                i = buf.find(b"#9")
                if i >= 0 and len(buf) >= i + 11:
                    need = i + 11 + int(buf[i + 2:i + 11]) + 2
            if need is not None and len(buf) >= need:
                break
        dt = time.time() - t
        extra = self.listen(listen)
        buf += extra
        self._log("RX(block)", buf[:40] + b" ... " + buf[-6:])
        w = Wave(buf, dt)
        self.rec(kind="wave", ch=ch, bytes=len(buf), points=w.n, dt=round(dt, 3), head=repr(w.head[:24]), tail=repr(w.tail))
        if save:
            self.wave_no += 1
            open(os.path.join(self.dir, "waves", "%03d-%s.bin" % (self.wave_no, save)), "wb").write(buf)
        time.sleep(0.05)
        return w

    # ---- state ----
    def alive(self):
        try:
            s = socket.create_connection((self.host, self.port), timeout=10)
            s.sendall(b"*IDN?\n")
            s.settimeout(5)
            a = s.recv(500)
            s.close()
            return a.startswith(b"Siglent")
        except Exception:
            return False

    def guard(self, name, fn, mark=True):
        """Run a step; on silence note it, wait 60 s, ask *IDN? on a new connection, go on if it answers."""
        key = "L%d %s" % (self.level, name)
        if mark and self.skip(name):
            return None
        try:
            r = fn()
            if mark:
                self._mark("done.txt", key)
            return r
        except Dead:
            if mark:
                self._mark("stalled.txt", key)
            raise
        except Silence as e:
            if mark:
                self._mark("stalled.txt", key)
            self.say("SILENCE in %s: %s (last command `%s`, %s s into the run)" % (name, e, getattr(self, "last_cmd", "?"), int(time.time() - self.t0)))
            self.rec(kind="silence", step=name, why=str(e))
            m = re.search(r"([^ ]+) went silent", str(e))
            self.note("silence in %s: %s; waiting 60 s" % (name, e))
            try:
                self.sock.close()
            except Exception:
                pass
            time.sleep(60)
            if not self.alive():
                self.say("The scope does not answer *IDN? after 60 s: stopping. The owner has to power-cycle it.")
                raise Dead()
            self.connect()
            self.say("(the scope answers *IDN? on a new connection after 60 s; the step is not repeated)")
            return None
        except Exception as e:     # a mistake of the script's own: say so, go on with the next step
            import traceback
            self.say("ERROR in %s (the script's, not the scope's): %s" % (name, traceback.format_exc().strip().replace("\n", " | ")))
            self.rec(kind="error", step=name, why=repr(e))
            self.problems.append("script error in " + name)
            return None

    def source(self):
        t = self.q("TRSE?")
        m = re.search(r"SR,([A-Z0-9]+)", t)
        self.src = m.group(1) if m else "C1"
        for c in CHS:
            self.attn[c] = fnum(self.q("%s:ATTN?" % c)) or 1.0
        return self.src

    def fill(self, s):
        return s.replace("{src}", self.src)

    def tip(self, volts, ch=None):
        """Trigger level at the probe tip: the command takes it at the input (first round)."""
        ch = ch or self.src
        self.cmd("%s:TRLV %s" % (ch, sci(volts / self.attn.get(ch, 1.0))))

    def snapshot(self):
        self.source()
        snap = {}
        for r in T.ROWS:
            if r["kind"] == "roundtrip":
                q = self.fill(r["query"])
                snap[q] = self.q(q)
        return snap

    ORDER = ["ATTN", "UNIT", "CPL", "VDIV", "OFST", "SKEW", "INVS", "BWL", "ACQW", "AVGA", "SXSA", "XYDS", "MSIZ", "TDIV", "TRDL",
             "HMAG", "HPOS", "TRA", "TRSE", "TRCP", "TRSL", "TRLV", "TRMD", "WFSU", "BUZZ", "SCSV"]

    def restore(self, snap, label):
        """Put every setting of the snapshot back (a TRLV answer is at the tip: divide by the probe factor)."""
        def key(q):
            name = q.split(":")[-1].replace("?", "")
            return self.ORDER.index(name) if name in self.ORDER else 99
        now = {}
        for q in snap:
            now[q] = self.q(q, pause=0.05, listen=0)
        bad = []
        for q in sorted(snap, key=key):
            if now[q] == snap[q]:
                continue
            cmd = snap[q]
            if q.endswith("TRLV?"):
                ch = q.split(":")[0]
                cmd = "%s:TRLV %s" % (ch, sci(fnum(snap[q]) / self.attn.get(ch, 1.0)))
            self.cmd(cmd)
            time.sleep(0.3)
            after = self.q(q)
            if after != snap[q]:
                bad.append((q, snap[q], after))
        if bad:
            for q, want, got in bad:
                self.problem("%s: not put back after %s (was %r, now %r)" % (q, label, want, got))
        else:
            self.say("(%s: everything put back and read equal)" % label)
        self.rec(kind="restore", label=label, not_restored=len(bad))
        return bad


# ---- levels from the table ----------------------------------------------------------------
def rows(level, kind=None):
    return [r for r in T.ROWS if r["level"] == level and (kind is None or r["kind"] == kind)]


def level0(S, only):
    S.say("Level 0: identity and framing", 2)
    for r in rows(0, "read"):
        def go(r=r):
            a, dt = S.qt(r["command"])
            S.say("- `%s` -> `%s` (%.3f s)" % (r["command"], a, dt))
            S.rec(kind="read", level=0, cmd=r["command"], answer=a, dt=round(dt, 4))
            if r["command"] == "*IDN?":
                f = a.split(",")
                S.say("  firmware field: %s %s" % (f[-1], "(as expected)" if f[-1] == FIRMWARE else "(NOT %s: stop here, the driver accepts only that firmware)" % FIRMWARE))
        S.guard(r["command"], go)
    run_exp(S, 0, only)


def level1(S, only):
    S.say("Level 1: everything that only reads", 2)
    S.say("| command | answer | seconds |\n|---|---|---|")
    for r in rows(1, "read"):
        def go(r=r):
            c = S.fill(r["command"])
            a, dt = S.qt(c)
            S.say("| `%s` | `%s` | %.3f |" % (c, a, dt))
            S.rec(kind="read", level=1, cmd=c, answer=a, dt=round(dt, 4))
        S.guard(r["command"], go)
    S.say("")
    S.say("Queries known to get no answer: none are sent (see table.py).")
    for r in rows(1, "silent"):
        def go(r=r):
            a, dt = S.qt(r["command"])
            S.say("- `%s` ANSWERED `%s` (%.3f s)" % (r["command"], a, dt))
            S.rec(kind="silent-answered", cmd=r["command"], answer=a)
        res = S.guard(r["command"], go)
        S.silent.add(r["command"])


def level3(S, only):
    S.say("Level 3: each setting read, sent back as it was, read again", 2)
    S.snap = S.guard("snapshot level 3", S.snapshot, mark=False) or S.snap
    S.say("| command | read | after sending it back | read again |\n|---|---|---|---|")
    for r in rows(3, "roundtrip"):
        def go(r=r):
            q = S.fill(r["query"])
            a1, d1 = S.qt(q)
            S.cmd(a1)
            a2, d2 = S.qt(q)
            same = a1 == a2
            S.say("| `%s` | `%s` | (sent) | `%s` %s (%.3f s) |" % (q, a1, a2, "same" if same else "**CHANGED**", d2))
            S.rec(kind="roundtrip", cmd=q, first=a1, second=a2, same=same, dt=round(d2, 4))
        S.guard(r["command"], go)
    S.guard("restore level 3", lambda: S.restore(S.snap, "level 3"), mark=False)


def level4(S, only):
    S.say("Level 4: each setting changed alone, read at once, read after 1 s, put back", 2)
    S.snap = S.guard("snapshot level 4", S.snapshot, mark=False) or S.snap
    for r in rows(4, "change"):
        def go(r=r):
            q = S.fill(r["query"])
            base = S.q(q)
            S.say("- `%s` (was `%s`)" % (S.fill(r["command"]), base))
            for val in r["values"].split("|"):
                c = S.fill(r["command"]).replace("{}", val)
                if c.startswith("%s:TRLV" % S.src):   # a level is typed at the tip here, the probe factor taken off
                    c = "%s:TRLV %s" % (S.src, sci(fnum(val) / S.attn.get(S.src, 1.0)))
                S.cmd(c, pause=0)
                a0, d0 = S.qt(q, pause=0, listen=0)
                time.sleep(1.0)
                a1, d1 = S.qt(q)
                S.say("  - `%s` -> at once `%s` (%.3f s), after 1 s `%s`%s" % (c, a0, d0, a1, "" if a0 == a1 else "  **DIFFERENT**"))
                S.rec(kind="change", cmd=c, at_once=a0, dt_at_once=round(d0, 4), after_1s=a1)
            cmd = base
            if q.endswith("TRLV?"):
                cmd = "%s:TRLV %s" % (S.src, sci(fnum(base) / S.attn.get(S.src, 1.0)))
            S.cmd(cmd)
            back = S.q(q)
            S.say("  - put back: `%s` %s" % (back, "equal" if back == base else "**NOT EQUAL** to `%s`" % base))
            S.rec(kind="putback", cmd=q, before=base, after=back)
        S.guard(r["command"], go)
        S.guard("restore after " + S.fill(r["command"]), lambda: S.restore(S.snap, "after " + S.fill(r["command"])), mark=False)


# tests that change much, or fetch many captures: run after everything else, so that a stall loses little
LATE = {"depth", "acq_modes", "capture_rate", "autoset"}


def run_exp(S, level, only, part="all"):
    S.level = level
    for r in rows(level, "exp"):
        if only and r["command"] not in only:
            continue
        if part == "early" and r["command"] in LATE or part == "late" and r["command"] not in LATE:
            continue
        if S.skip(r["command"]):
            continue
        S.say("Experiment `%s`: %s" % (r["command"], r["note"]), 3)
        fn = EXPERIMENTS[r["command"]]
        S.snap = None

        def go(fn=fn):
            S.snap = S.snapshot()      # inside the guard: a silence here is handled like any other
            fn(S)
        S.guard(r["command"], go)
        if S.snap is not None:
            S.guard("restore " + r["command"], lambda: S.restore(S.snap, "experiment " + r["command"]))


# ---- experiments -----------------------------------------------------------------------------
def exp_framing(S):
    t = time.time()
    S.send_raw(b"*IDN?\n")
    raw = S.read_line()
    S.say("- LF in: the answer's last bytes `%r` (%.3f s)" % (raw[-12:], time.time() - t))
    S.listen(0.5)
    t = time.time()
    S.send_raw(b"*IDN?\r\n")
    raw = S.read_line()
    S.say("- CR LF in: the answer's last bytes `%r` (%.3f s)" % (raw[-12:], time.time() - t))
    S.listen(0.5)
    dts = []
    for k in range(30):
        dts.append(S.qt("*IDN?", pause=0, listen=0)[1])
    S.say("- 30 queries one after another, no pause, no listening: all answered; seconds min %.4f median %.4f max %.4f"
          % (min(dts), statistics.median(dts), max(dts)))
    S.rec(kind="framing", round_trips=[round(x, 4) for x in dts])
    S.listen(1.0)


def stats(w, vdiv, ofst):
    c = w.codes
    return (max(c) * vdiv / 25 - ofst, min(c) * vdiv / 25 - ofst, max(c), min(c), sum(1 for x in c if x >= 127 or x <= -127))


def exp_scaling(S, ch="C1"):
    S.src = S.source()
    S.say("The waveform of %s against the scope's own PAVA, at several volts/div and offsets." % ch)
    base_v, base_o = S.q("%s:VDIV?" % ch), S.q("%s:OFST?" % ch)
    S.say("Starting at `%s`, `%s`." % (base_v, base_o))
    w = S.fetch(ch, save="scaling-first")
    S.say("- head `%r`, tail `%r`, %d points (%d bytes, %.3f s); SARA `%s`, SANU `%s`" %
          (w.head, w.tail, w.n, len(w.raw), w.dt, S.q("SARA?"), S.q("SANU? " + ch)))
    S.say("| vdiv | offset | formula max | min | PAVA max | min | codes max | min | clipped samples |\n|---|---|---|---|---|---|---|---|---|")
    for vd, of in [(None, None), (1.0, 0.0), (1.0, 1.0), (1.0, -1.0), (0.5, 0.0), (2.0, 0.0), (2.0, 1.0), (5.0, 0.0), (0.2, 0.0)]:
        if vd is not None:
            S.cmd("%s:VDIV %s" % (ch, sci(vd)))
            S.cmd("%s:OFST %s" % (ch, sci(of)))
            time.sleep(0.7)
        v, o = fnum(S.q("%s:VDIV?" % ch)), fnum(S.q("%s:OFST?" % ch))
        w = S.fetch(ch)
        p = S.q("%s:PAVA? ALL" % ch)
        pm = re.search(r"MAX,([-+0-9.Ee]+)V,MIN,([-+0-9.Ee]+)V", p)
        fmax, fmin, cmax, cmin, clip = stats(w, v, o)
        S.say("| %g | %g | %.3f | %.3f | %s | %s | %d | %d | %d |" % (v, o, fmax, fmin, pm.group(1) if pm else "?", pm.group(2) if pm else "?", cmax, cmin, clip))
        S.rec(kind="scaling", ch=ch, vdiv=v, ofst=o, fmax=fmax, fmin=fmin, pava=p[:200], cmax=cmax, cmin=cmin, clipped=clip)


def poll(S, seconds, every=0.05):
    """SAST? polled; returns [(seconds, state)] at each change."""
    t0, last, out = time.time(), None, []
    while time.time() - t0 < seconds:
        s = S.q("SAST?", pause=0, listen=0).split(" ", 1)[-1]
        if s != last:
            out.append((round(time.time() - t0, 3), s))
            last = s
        time.sleep(every)
    return out


def wait_state(S, want, limit, every=0.03):
    t0 = time.time()
    while time.time() - t0 < limit:
        s = S.q("SAST?", pause=0, listen=0).split(" ", 1)[-1]
        if s in want:
            return s, time.time() - t0
        time.sleep(every)
    return None, time.time() - t0


def inr(S):
    return int(fnum(S.q("INR?", pause=0, listen=0)))


def exp_status_machine(S):
    S.cmd("ACQW SAMPLING")
    S.cmd("TRMD AUTO")
    time.sleep(1.0)
    S.say("- running, auto: SAST / INR five times 0.3 s apart: " + "; ".join("%s / %d" % (S.q("SAST?", pause=0.3), inr(S)) for _ in range(5)))
    S.cmd("STOP")
    S.say("- STOP: SAST `%s`, TRMD `%s`, INR %d" % (S.q("SAST?"), S.q("TRMD?"), inr(S)))
    a, b = S.fetch("C1"), S.fetch("C1")
    S.say("- stopped, two waveforms identical: %s" % (a.data == b.data))
    S.cmd("ARM", pause=0)
    S.say("- ARM after STOP, SAST for 1.5 s: %s; TRMD `%s`; INR %d" % (poll(S, 1.5), S.q("TRMD?"), inr(S)))
    S.cmd("TRMD AUTO")
    time.sleep(1)
    inr(S)
    S.cmd("TRMD SINGLE", pause=0)
    st, t = wait_state(S, ["Stop"], 5)
    S.say("- TRMD SINGLE: reached `%s` after %.2f s; TRMD `%s`; INR %d, then %d" % (st, t, S.q("TRMD?"), inr(S), inr(S)))
    a, b = S.fetch("C1"), S.fetch("C1")
    S.say("- after the single, two waveforms identical: %s" % (a.data == b.data))
    S.cmd("TRMD NORM", pause=0)
    S.say("- TRMD NORM, SAST for 1.5 s: %s; TRMD `%s`" % (poll(S, 1.5), S.q("TRMD?")))
    S.cmd("TRMD AUTO", pause=0)
    S.say("- TRMD AUTO, SAST for 1.5 s: %s; TRMD `%s`" % (poll(S, 1.5), S.q("TRMD?")))


def exp_opc(S):
    S.cmd("TRMD AUTO")
    S.say("| after | *OPC? seconds | SAST? seconds |\n|---|---|---|")
    for c in ["STOP", "TRMD AUTO", "TDIV 1MS", "TDIV 500US", "MSIZ 70K", "C3:TRA ON", "C3:TRA OFF", "ACQW AVERAGE,16", "ACQW SAMPLING", "TRMD SINGLE", "TRMD AUTO"]:
        S.cmd(c, pause=0)
        a, d = S.qt("*OPC?", pause=0, listen=0)
        b, e = S.qt("SAST?", pause=0, listen=0)
        S.say("| `%s` | %.3f (`%s`) | %.3f (`%s`) |" % (c, d, a, e, b))
        S.rec(kind="opc", after=c, opc=round(d, 4), sast=round(e, 4))
        time.sleep(0.5)


def exp_new_capture(S):
    S.cmd("ACQW SAMPLING")
    S.cmd("TRMD AUTO")
    S.tip(1.55)
    S.say("Ways to tell a new capture from an old one, tried side by side. INR bit 0 is 'a new signal has been acquired' and "
          "is cleared by reading it (the guide). M1: how often INR bit 0 is found set when polled every 50 ms. M2: back-to-back "
          "fetches, INR read just before and just after each: (bit before, bit after, samples changed from the fetch before) counted.")
    for depth, tb in [("7K", "1MS"), ("7K", "10MS"), ("7K", "100MS"), ("7K", "500MS")]:  # 700K left out after it stalled the scope (2026-12-14); the depth experiment may try it later
        S.cmd("MSIZ " + depth)
        S.cmd("TDIV " + tb)
        time.sleep(2.0)
        S.say("- **%s at %s/div**" % (depth, tb))
        inr(S)
        hits, polls, t0 = [], 0, time.time()
        while time.time() - t0 < 6:
            polls += 1
            if inr(S) & 1:
                hits.append(round(time.time() - t0, 2))
            time.sleep(0.05)
        S.say("  - M1: bit 0 set in %d of %d polls in 6 s; first times %s" % (len(hits), polls, hits[:8]))
        cnt, prev = collections.Counter(), None
        for k in range(12):
            b = inr(S) & 1
            w = S.fetch("C1")
            a = inr(S) & 1
            ch = None if prev is None else (w.data != prev)
            cnt[(b, a, ch)] += 1
            prev = w.data
        S.say("  - M2 (bit before, bit after, changed): %s" % dict(cnt))
        S.rec(kind="new_capture", depth=depth, tb=tb, m1_hits=len(hits), m1_polls=polls, m2={str(k): v for k, v in cnt.items()})
    S.cmd("MSIZ 7K")
    S.cmd("TDIV 1MS")
    time.sleep(1.5)
    S.say("- **M3: the single-shot cycle at 7K, 1 ms/div, five times, 2 s apart** (INR cleared, TRMD SINGLE, wait for Stop, INR, fetch, INR, fetch):")
    prev, t_start = None, time.time()
    for k in range(5):     # was 10 without a pause: the scope stalled on the eighth fetch (2026-12-14)
        time.sleep(2.0)
        t = time.time()
        inr(S)
        S.cmd("TRMD SINGLE", pause=0)
        st, tw = wait_state(S, ["Stop"], 5)
        i1 = inr(S)
        w = S.fetch("C1")
        i2 = inr(S)
        w2 = S.fetch("C1")
        S.say("  - cycle %d: state `%s` after %.2f s, INR %d then %d, two fetches identical %s, changed from the cycle before %s, %.2f s in all"
              % (k, st, tw, i1, i2, w.data == w2.data, None if prev is None else w.data != prev, time.time() - t))
        prev = w.data
    S.say("- **M4: Normal mode with a level the signal never reaches** (does anything say 'no new capture'?)")
    vd = S.v("C1:VDIV?")
    S.cmd("%s:TRLV %s" % (S.src, sci(4.4 * vd)))
    S.say("  - level read back `%s`" % S.q("%s:TRLV?" % S.src))
    inr(S)
    S.cmd("TRMD NORM", pause=0)
    S.say("  - SAST for 2.5 s: %s; INR %d" % (poll(S, 2.5), inr(S)))
    a, b = S.fetch("C1"), S.fetch("C1")
    S.say("  - two fetches identical: %s" % (a.data == b.data))
    S.cmd("TRMD AUTO")


def exp_wfsu(S):
    S.cmd("ACQW SAMPLING")
    S.cmd("MSIZ 700K")
    S.cmd("TDIV 500US")
    S.cmd("WFSU SP,0,NP,0,FP,0")
    time.sleep(1.0)
    S.cmd("STOP")
    time.sleep(1.0)
    full = S.fetch("C1", save="wfsu-full")
    again = S.fetch("C1")
    S.say("- stopped, two full fetches identical: %s; %d points, header `%r`" % (full.data == again.data, full.n, full.head))
    S.say("| WFSU | answer | points | bytes | slice full[FP::SP][:NP] equal | slice full[FP:FP+NP] equal |\n|---|---|---|---|---|---|")
    for sp, np_, fp in [(0, 0, 0), (1, 1000, 0), (1, 1000, 5000), (1, 0, 699000), (4, 0, 0), (4, 1000, 200), (10, 1000, 0),
                        (0, 100000, 600000), (1, 10, 699990), (1, 1000, 349500), (2, 5, 3), (1, 1, 0), (1, 1, 699999)]:
        c = "WFSU SP,%d,NP,%d,FP,%d" % (sp, np_, fp)
        S.cmd(c)
        ans = S.q("WFSU?")
        w = S.fetch("C1")
        step = max(sp, 1)
        a = full.data[fp::step]
        a = a[:np_] if np_ else a
        b = full.data[fp:fp + np_] if np_ else full.data[fp:]
        S.say("| `%s` | `%s` | %d | %d | %s | %s |" % (c, ans, w.n, len(w.raw), w.data == a, w.data == b))
        S.rec(kind="wfsu", cmd=c, answer=ans, points=w.n, equal_sparse=w.data == a, equal_plain=w.data == b)
    S.cmd("WFSU SP,0,NP,0,FP,0")


DEPTHS = ["7K", "14K", "70K", "140K", "700K", "1.4M", "7M", "14M"]
# 700K and deeper are experimental (user, 2026-12-14): back-to-back fetches of them stalled the scope; here they are set and
# read back (MSIZ?, SARA?, SANU?) but not fetched
FETCH_DEPTHS = {"7K", "14K", "70K"}


def exp_depth(S):
    S.cmd("ACQW SAMPLING")
    S.cmd("TRMD AUTO")
    S.cmd("TDIV 500US")
    S.say("Which depths are taken, with which channels on. C2 to C4 are switched with TRA and put back.")
    configs = [("C1+C2 as found", {}), ("C1 alone", {"C2": "OFF", "C3": "OFF", "C4": "OFF"}), ("C1+C3", {"C2": "OFF", "C3": "ON", "C4": "OFF"}),
               ("all four", {"C2": "ON", "C3": "ON", "C4": "ON"})]
    for name, tra in configs:
        for c, st in tra.items():
            S.cmd("%s:TRA %s" % (c, st))
        time.sleep(1.5)
        on = [c for c in CHS if S.q("%s:TRA?" % c).endswith("ON")]
        S.say("- **%s** (on: %s)" % (name, " ".join(on)))
        S.say("  | MSIZ sent | MSIZ read | SARA | SANU C1 | points fetched | bytes | seconds |\n  |---|---|---|---|---|---|---|")
        accepted = []
        for m in DEPTHS:
            def go(m=m):
                S.cmd("MSIZ " + m)
                time.sleep(1.5)
                r, sa, sn = S.q("MSIZ?"), S.q("SARA?"), S.q("SANU? C1")
                if m not in FETCH_DEPTHS:
                    S.say("  | %s | `%s` | `%s` | `%s` | not fetched | - | - |" % (m, r, sa, sn))
                    S.rec(kind="depth", config=name, sent=m, read=r, sara=sa, sanu=sn, fetched=False)
                    return
                w = S.fetch("C1", timeout=180)
                S.say("  | %s | `%s` | `%s` | `%s` | %d | %d | %.2f |" % (m, r, sa, sn, w.n, len(w.raw), w.dt))
                S.rec(kind="depth", config=name, sent=m, read=r, sara=sa, sanu=sn, points=w.n, dt=round(w.dt, 3))
                if r.split(" ")[-1] == m and w.n >= 70000:
                    accepted.append(m)
            S.guard("depth " + m, go)
        if accepted and name in ("C1 alone", "C1+C3"):
            m = accepted[-1]
            def pieces(m=m):
                S.cmd("MSIZ " + m)
                time.sleep(1.5)
                S.cmd("STOP")
                time.sleep(1.0)
                S.cmd("WFSU SP,0,NP,0,FP,0")
                full = S.fetch("C1", timeout=180)
                got, fp, step = b"", 0, 25000
                while fp < full.n:
                    S.cmd("WFSU SP,1,NP,%d,FP,%d" % (step, fp))
                    got += S.fetch("C1", timeout=180).data
                    fp += step
                S.say("  - %s fetched whole (%d points) and in pieces of %d: equal %s" % (m, full.n, step, got == full.data))
                S.cmd("WFSU SP,0,NP,0,FP,0")
                S.cmd("TRMD AUTO")
            S.guard("pieces " + m, pieces)
        S.cmd("MSIZ 70K")  # was 700K: 700K is experimental, back-to-back fetches stall the scope (2026-12-14)
        for c in ["C2", "C3", "C4"]:
            pass
        S.restore(S.snap, "depth config " + name)


# "2NS" left out: TDIV 2NS and then a waveform fetch hung the scope twice (2026-12-14), see README "Never sent"
TBS = ["1NS", "5NS", "10NS", "20NS", "50NS", "100NS", "200NS", "500NS", "1US", "2US", "5US", "10US", "20US", "50US", "100US", "200US",
       "500US", "1MS", "2MS", "5MS", "10MS", "20MS", "50MS", "100MS", "200MS", "500MS", "1S", "2S", "5S", "10S", "20S", "50S", "100S"]


NO_FETCH = {"50S", "100S"}


def exp_timebases(S):
    S.cmd("ACQW SAMPLING")
    S.cmd("MSIZ 7K")   # was 700K: two stalls of the scope came on waveform fetches at 700K (2026-12-14)
    S.cmd("TRMD AUTO")
    S.tip(1.55)
    S.say("Each time base at 7K: what the scope says, what the record holds. 'rate from edges' is the 1 kHz square's period in samples x 1000. "
          "'changed' is the share of samples that differ between two fetches 1 s apart, in the first and in the last tenth of the record (a rolling record changes at the end).")
    S.say("| TDIV sent | read | SARA | SANU | SAST | points | seconds | rate from edges | changed first / last tenth |\n|---|---|---|---|---|---|---|---|---|")
    for tb in TBS:
        def go(tb=tb):
            S.cmd("TDIV " + tb)
            time.sleep(1.5 if tb.endswith("S") and not tb.endswith("MS") and not tb.endswith("US") and not tb.endswith("NS") else 1.2)
            r, sa, sn, st = S.q("TDIV?"), S.q("SARA?"), S.q("SANU? C1"), S.q("SAST?")
            if tb in NO_FETCH:     # a fetch at 50 s/div hung the scope (2026-12-14): read what it says, fetch nothing
                S.say("| %s | `%s` | `%s` | `%s` | `%s` | not fetched | - | - | - |" % (tb, r, sa, sn, st))
                S.rec(kind="timebase", sent=tb, read=r, sara=sa, sanu=sn, sast=st, fetched=False)
                return
            w = S.fetch("C1")
            e = w.edges()
            rate = "-"
            if len(e) >= 3:
                rate = "%.4g" % (statistics.median([b - a for a, b in zip(e, e[1:])]) * 1000)
            time.sleep(1.0)
            w2 = S.fetch("C1")
            n = max(1, w.n // 10)
            f = sum(1 for a, b in zip(w.data[:n], w2.data[:n]) if a != b) / n
            l = sum(1 for a, b in zip(w.data[-n:], w2.data[-n:]) if a != b) / n
            S.say("| %s | `%s` | `%s` | `%s` | `%s` | %d | %.2f | %s | %.2f / %.2f |" % (tb, r, sa, sn, st, w.n, w.dt, rate, f, l))
            S.rec(kind="timebase", sent=tb, read=r, sara=sa, sanu=sn, sast=st, points=w.n, dt=round(w.dt, 3), edge_rate=rate, changed_first=f, changed_last=l)
        S.guard("tdiv " + tb, go)


def exp_acq_modes(S):
    S.cmd("TRMD AUTO")
    S.cmd("TDIV 500US")
    S.cmd("MSIZ 70K")  # was 700K: 700K is experimental, back-to-back fetches stall the scope (2026-12-14)
    S.say("| ACQW sent | read | SARA | SANU | points | two fetches running identical | after STOP identical | seconds |\n|---|---|---|---|---|---|---|---|")
    for m in ["SAMPLING", "PEAK_DETECT"]:   # the scope's own averaging and HIGH_RES left out (user, 2026-12-14): the app does them in software, and ACQW AVERAGE,4 closed the connection
        def go(m=m):
            S.cmd("TRMD AUTO")
            S.cmd("ACQW " + m)
            time.sleep(1.5)
            r, sa, sn = S.q("ACQW?"), S.q("SARA?"), S.q("SANU? C1")
            a, b = S.fetch("C1"), S.fetch("C1")
            S.cmd("STOP")
            time.sleep(0.5)
            c, d = S.fetch("C1"), S.fetch("C1")
            S.say("| %s | `%s` | `%s` | `%s` | %d | %s | %s | %.2f |" % (m, r, sa, sn, a.n, a.data == b.data, c.data == d.data, a.dt))
            S.rec(kind="acq_mode", sent=m, read=r, sara=sa, sanu=sn, points=a.n, running_same=a.data == b.data, stopped_same=c.data == d.data)
        S.guard("acqw " + m, go)
    S.cmd("TRMD AUTO")
    S.cmd("ACQW SAMPLING")


def circ(x, p):
    return ((x + p / 2) % p) - p / 2


def edge_at(S, ch="C1", rising=True):
    w = S.fetch(ch)
    e = w.edges(rising)
    return w, (e[0] if e else None)


def exp_delay_sign(S, ch="C1"):
    S.cmd("ACQW SAMPLING")
    S.cmd("MSIZ 70K")  # was 700K: 700K is experimental, back-to-back fetches stall the scope (2026-12-14)
    S.cmd("TRMD AUTO")
    S.cmd("TRSE EDGE,SR,%s,HT,OFF" % ch)
    S.src = ch
    S.cmd("%s:TRSL POS" % ch)
    S.tip(1.55, ch)
    for tb in ["500US", "200US"]:
        S.cmd("TDIV " + tb)
        time.sleep(1.5)
        rate = fnum(S.q("SARA?"))
        period = rate / 1000.0
        S.say("- **%s/div**, %s samples a second, the 1 kHz square is %.0f samples a period" % (tb, S.q("SARA?"), period))
        data = []
        for d in ["0S", "50US", "-50US", "100US", "-100US", "200US", "-200US", "300US", "-300US", "400US", "-400US"]:
            S.cmd("TRDL " + d)
            time.sleep(0.6)
            read = S.q("TRDL?")
            es = []
            for k in range(2):
                w, e = edge_at(S, ch)
                es.append(e)
            data.append((fnum(read), es, w.n))
            S.say("  - TRDL `%s` read `%s`: first rising edge at sample %s of %d (from the centre %s)" % (d, read, es, w.n, [None if e is None else e - w.n // 2 for e in es]))
            S.rec(kind="delay", ch=ch, tb=tb, sent=d, read=read, edges=es, n=w.n)
        c0 = data[0][1][0]
        for sgn in (+1, -1):
            worst = 0
            for dv, es, n in data:
                for e in es:
                    if e is not None and c0 is not None:
                        worst = max(worst, abs(circ(e - (c0 + sgn * dv * rate), period)))
            S.say("  - hypothesis 'edge = edge at TRDL 0 %s TRDL x rate': largest miss %.1f samples" % ("+" if sgn > 0 else "-", worst))
    S.cmd("TRDL 0S")


def exp_level_vs_edge(S, ch="C1"):
    S.cmd("ACQW SAMPLING")
    S.cmd("MSIZ 70K")  # was 700K: 700K is experimental, back-to-back fetches stall the scope (2026-12-14)
    S.cmd("TRMD AUTO")
    S.cmd("TDIV 500US")
    S.cmd("TRDL 0S")
    S.cmd("TRSE EDGE,SR,%s,HT,OFF" % ch)
    S.src = ch
    time.sleep(1.0)
    period = fnum(S.q("SARA?")) / 1000.0
    for slope in ["POS", "NEG"]:
        S.cmd("%s:TRSL %s" % (ch, slope))
        S.say("- slope %s: signal edge nearest the centre, samples from the centre (3 captures each)" % slope)
        for v in [0.3, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0]:
            S.tip(v, ch)
            time.sleep(0.6)
            out = []
            for k in range(3):
                time.sleep(0.5)
                w = S.fetch(ch)
                e = w.edges(slope == "POS")
                out.append(None if not e else round(circ(e[0] - w.n / 2, period)))
            S.say("  - level %.1f V (read `%s`): %s" % (v, S.q("%s:TRLV?" % ch), out))
            S.rec(kind="level_vs_edge", ch=ch, slope=slope, tip=v, edges=out)
    S.cmd("%s:TRSL POS" % ch)


def exp_holdoff(S):
    S.cmd("TRMD AUTO")
    for h in ["80NS", "1US", "1.5MS", "50MS", "1.5S"]:
        S.cmd("TRSE EDGE,SR,%s,HT,TI,HV,%s" % (S.src, h))
        a = S.q("TRSE?")
        s1 = S.q("SAST?")
        time.sleep(0.5)
        S.say("- hold-off %s -> `%s`; SAST at once `%s`, 0.5 s later `%s`" % (h, a, s1, S.q("SAST?")))
        S.rec(kind="holdoff", sent=h, read=a)
    S.cmd("TRSE EDGE,SR,%s,HT,OFF" % S.src)


def fired(S, limit=2.5):
    S.cmd("TRMD AUTO")
    time.sleep(0.3)
    inr(S)
    S.cmd("TRMD SINGLE", pause=0)
    st, t = wait_state(S, ["Stop"], limit, every=0.05)
    last = S.q("SAST?")
    S.cmd("TRMD AUTO")
    return st is not None, t, last


def exp_trig_types(S):
    c = S.src
    S.cmd("ACQW SAMPLING")
    S.cmd("TDIV 500US")
    S.cmd("%s:TRSL POS" % c)
    S.tip(1.55, c)
    S.say("The 1 kHz square (0 to 3.1 V, about 500 us high, 500 us low, 1 ms between rising edges). 'fires' = Single reached Stop within 2.5 s. "
          "'expected' is a guess from the guide: the survey records what happens, it does not assume.")
    S.say("| type | command | read back | fires | seconds | SAST after | expected |\n|---|---|---|---|---|---|---|")
    T6 = [
        ("edge", "TRSE EDGE,SR,%s,HT,OFF", True), ("edge, hold-off 1.5 ms", "TRSE EDGE,SR,%s,HT,TI,HV,1.5MS", True),
        ("pulse larger 400 us", "TRSE GLIT,SR,%s,HT,PL,HV,400US", True), ("pulse larger 600 us", "TRSE GLIT,SR,%s,HT,PL,HV,600US", False),
        ("pulse smaller 600 us", "TRSE GLIT,SR,%s,HT,PS,HV,600US", True), ("pulse smaller 400 us", "TRSE GLIT,SR,%s,HT,PS,HV,400US", False),
        ("pulse in 400-600 us", "TRSE GLIT,SR,%s,HT,P2,HV,400US,HV2,600US", True), ("pulse in 100-300 us", "TRSE GLIT,SR,%s,HT,P2,HV,100US,HV2,300US", False),
        ("pulse out of 100-300 us", "TRSE GLIT,SR,%s,HT,P1,HV,100US,HV2,300US", True), ("pulse out of 400-600 us", "TRSE GLIT,SR,%s,HT,P1,HV,400US,HV2,600US", False),
        ("interval larger 900 us", "TRSE INTV,SR,%s,HT,IL,HV,900US", True), ("interval larger 1.1 ms", "TRSE INTV,SR,%s,HT,IL,HV,1.1MS", False),
        ("interval smaller 1.1 ms", "TRSE INTV,SR,%s,HT,IS,HV,1.1MS", True), ("interval smaller 900 us", "TRSE INTV,SR,%s,HT,IS,HV,900US", False),
        ("interval in 900-1100 us", "TRSE INTV,SR,%s,HT,I2,HV,900US,HV2,1.1MS", True), ("interval out of 900-1100 us", "TRSE INTV,SR,%s,HT,I1,HV,900US,HV2,1.1MS", False),
        ("dropout 1.5 ms", "TRSE DROP,SR,%s,HT,TI,HV,1.5MS", None), ("dropout 400 us", "TRSE DROP,SR,%s,HT,TI,HV,400US", None),
        ("dropout 4 ms", "TRSE DROP,SR,%s,HT,TI,HV,4MS", None),
        ("slope larger 10 us (set only)", "TRSE SLEW,SR,%s,HT,IL,HV,10US", "set"), ("runt larger 100 us (set only)", "TRSE RUNT,SR,%s,HT,PL,HV,100US", "set"),
        ("video NTSC (set only)", "TRSE TV,SR,%s,STAN,NTSC,SYNC,ANY", "set"),
    ]
    for label, tmpl, exp in T6:
        def go(label=label, tmpl=tmpl, exp=exp):
            if label.startswith("slope") or label.startswith("runt"):
                S.cmd("%s:TRLV2 %s" % (c, sci(0.5 / S.attn[c])))
            cmd = tmpl % c
            S.cmd(cmd)
            read = S.q("TRSE?")
            if exp == "set":
                S.say("| %s | `%s` | `%s` | not tried | | | |" % (label, cmd, read))
                S.rec(kind="trig_type", label=label, cmd=cmd, read=read)
                return
            f, t, last = fired(S)
            S.say("| %s | `%s` | `%s` | %s | %.2f | `%s` | %s |" % (label, cmd, read, f, t, last, {True: "yes", False: "no", None: "?"}[exp]))
            S.rec(kind="trig_type", label=label, cmd=cmd, read=read, fires=f, seconds=round(t, 3), expected=exp)
        S.guard(label, go)
        S.cmd("TRMD AUTO")
    S.cmd("TRSE EDGE,SR,%s,HT,OFF" % c)


def exp_trig_sources(S):
    S.say("Each channel's own trigger level, coupling and slope: read with the source moved to it, set, and read again when the source moves back.")
    start = {}
    S.say("| channel | TRSE after selecting it | level | coupling | slope | TRA of C1 C2 C3 C4 |\n|---|---|---|---|---|---|")
    for k in CHS:
        S.cmd("TRSE EDGE,SR,%s,HT,OFF" % k)
        S.src = k
        start[k] = (S.q("%s:TRLV?" % k), S.q("%s:TRCP?" % k), S.q("%s:TRSL?" % k))
        S.say("| %s | `%s` | `%s` | `%s` | `%s` | %s |" % (k, S.q("TRSE?"), start[k][0], start[k][1], start[k][2], " ".join(S.q("%s:TRA?" % x).split(" ")[-1] for x in CHS)))
    want = {}
    for i, k in enumerate(CHS):
        S.cmd("%s:TRLV %s" % (k, sci((0.1 * (i + 1)) / S.attn[k])))
        S.cmd("%s:TRCP %s" % (k, ["AC", "DC", "HFREJ", "LFREJ"][i]))
        S.cmd("%s:TRSL %s" % (k, ["POS", "NEG", "POS", "NEG"][i]))
        want[k] = (0.1 * (i + 1), ["AC", "DC", "HFREJ", "LFREJ"][i], ["POS", "NEG", "POS", "NEG"][i])
    S.say("- set a different level, coupling and slope on each channel (each setting made its channel the source), then read each back with the source moved there:")
    for k in CHS:
        S.cmd("TRSE EDGE,SR,%s,HT,OFF" % k)
        S.src = k
        got = (S.q("%s:TRLV?" % k), S.q("%s:TRCP?" % k), S.q("%s:TRSL?" % k))
        S.say("  - %s: wanted level %.2f V at the tip, %s, %s -> `%s` `%s` `%s`" % ((k,) + want[k] + got))
        S.rec(kind="trig_source", ch=k, want=want[k], got=got)
    for k in CHS:   # the first readings put back
        S.cmd("TRSE EDGE,SR,%s,HT,OFF" % k)
        S.src = k
        S.cmd("%s:TRLV %s" % (k, sci(fnum(start[k][0]) / S.attn[k])))
        S.cmd(start[k][1])
        S.cmd(start[k][2])
    S.cmd(S.snap["TRSE?"])
    S.src = S.snap["TRSE?"].split("SR,")[1].split(",")[0]


def exp_set50(S):
    S.cmd("TRMD AUTO")
    for v in [0.3, 1.0, 2.5]:
        S.tip(v)
        a = S.q("%s:TRLV?" % S.src)
        S.cmd("SET50")
        time.sleep(0.5)
        S.say("- level %.1f V (`%s`) then SET50 -> `%s`" % (v, a, S.q("%s:TRLV?" % S.src)))
        S.rec(kind="set50", before=a, after=S.q("%s:TRLV?" % S.src))


def exp_auto_no_trigger(S):
    """Auto with a level the signal never reaches: a few queries and two fetches, no series."""
    S.cmd("ACQW SAMPLING")
    S.cmd("MSIZ 7K")
    S.cmd("TDIV 1MS")
    S.cmd("TRSE EDGE,SR,C1,HT,OFF")
    S.src = "C1"
    S.tip(1.55)
    vd = S.v("C1:VDIV?")
    S.cmd("TRMD AUTO")
    time.sleep(1.0)
    S.say("Auto mode, signal reaches 3.1 V, trigger level set to 4.4 divisions at the tip (never reached).")
    S.cmd("%s:TRLV %s" % (S.src, sci(4.4 * vd)))
    S.say("- level read back `%s`; TRMD `%s`" % (S.q("%s:TRLV?" % S.src), S.q("TRMD?")))
    inr(S)
    S.say("- SAST for 6 s: %s; INR %d" % (poll(S, 6.0, every=0.1), inr(S)))
    a = S.fetch("C1")
    time.sleep(1.0)
    b = S.fetch("C1")
    S.say("- two fetches 1 s apart identical: %s (%d points)" % (a.data == b.data, a.n))
    S.say("- the trace's span in codes: min %d, max %d" % (min(a.data), max(a.data)))
    S.rec(kind="auto_no_trigger", same=str(a.data == b.data), lo=min(a.data), hi=max(a.data))
    S.cmd("TRMD AUTO")


def exp_capture_rate(S):
    S.cmd("ACQW SAMPLING")
    S.cmd("TDIV 1MS")
    S.cmd("TRMD AUTO")
    S.tip(1.55)
    S.say("| depth | running: fetches a second | of which differ from the one before | single-shot cycles a second | SAST? polls a second |\n|---|---|---|---|---|")
    for m in ["7K", "70K"]:
        def go(m=m):
            S.cmd("MSIZ " + m)
            time.sleep(1.5)
            n = ch = 0
            prev, t0 = None, time.time()
            while time.time() - t0 < 8:
                w = S.fetch("C1", listen=0)
                n += 1
                ch += prev is not None and w.data != prev
                prev = w.data
            el = time.time() - t0
            cyc, t1 = 0, time.time()
            while time.time() - t1 < 8:
                S.cmd("TRMD SINGLE", pause=0)
                st, _ = wait_state(S, ["Stop"], 3, every=0.01)
                S.fetch("C1", listen=0)
                cyc += 1
            el2 = time.time() - t1
            S.cmd("TRMD AUTO")
            np_, t2 = 0, time.time()
            while time.time() - t2 < 3:
                S.q("SAST?", pause=0, listen=0)
                np_ += 1
            S.say("| %s | %.1f | %d of %d | %.1f | %.0f |" % (m, n / el, ch, n - 1, cyc / el2, np_ / 3))
            S.rec(kind="rate", depth=m, running=round(n / el, 2), differ=int(ch), cycles=round(cyc / el2, 2), polls=round(np_ / 3, 1))
        S.guard("rate " + m, go)
    S.cmd("TRMD AUTO")


def exp_autoset(S):
    S.cmd("TRMD AUTO")
    before = dict(S.snap)
    t = time.time()
    S.cmd("ASET", pause=0)
    a, d = S.qt("*OPC?", pause=0, listen=0, timeout=60)
    S.say("- ASET sent; *OPC? answered `%s` after %.2f s" % (a, d))
    same, last = 0, None
    t0 = time.time()
    while time.time() - t0 < 40 and same < 4:
        cur = (S.q("TDIV?"), S.q("C1:VDIV?"), S.q("TRSE?"))
        same = same + 1 if cur == last else 0
        last = cur
        time.sleep(0.5)
    S.say("- settled (4 equal readings) after %.1f s from ASET" % (time.time() - t))
    after = S.snapshot()
    for q in before:
        if before[q] != after.get(q):
            S.say("  - changed: `%s` `%s` -> `%s`" % (q, before[q], after.get(q)))
    S.rec(kind="autoset", seconds=round(time.time() - t, 1), changed=[q for q in before if before[q] != after.get(q)])


def exp_channels(S, ch="C2"):
    S.say("Channel %s with the probe on its calibration terminal." % ch)
    S.cmd("%s:TRA ON" % ch)
    time.sleep(1.0)
    exp_scaling(S, ch)
    exp_delay_sign(S, ch)
    exp_level_vs_edge(S, ch)
    S.say("- %s: Single reaches Stop on its own edge: %s" % (ch, fired(S)))
    for m in ["7K", "70K"]:
        S.cmd("MSIZ " + m)
        time.sleep(1.0)
        w = S.fetch(ch)
        S.say("- %s at %s: %d points in %.2f s" % (ch, m, w.n, w.dt))


EXPERIMENTS = {n[4:]: f for n, f in list(globals().items()) if n.startswith("exp_")}


def run_exp_levels(S, levels, only):
    for lv in levels:
        S.level = lv
        if lv == 0:
            level0(S, only)
        elif lv == 1:
            level1(S, only)
        elif lv == 2:
            S.say("Level 2: a waveform and what it means", 2)
            run_exp(S, 2, only)
        elif lv == 3:
            level3(S, only)
        elif lv == 4:
            level4(S, only)
        elif lv in (5, 6):
            S.say("Level %d" % lv, 2)
            run_exp(S, lv, only, "early")
    for lv in (5, 6):
        if lv in levels:
            S.say("Level %d, the tests that change much or fetch many captures (last)" % lv, 2)
            run_exp(S, lv, only, "late")


def plan():
    for r in T.ROWS:
        extra = ""
        if r["kind"] == "change":
            extra = "  values: " + r["values"]
        if r["kind"] == "roundtrip":
            extra = "  (read %s, send the answer back, read again)" % r["query"]
        print("L%d %-9s %s%s" % (r["level"], r["kind"], r["command"], extra))
        if r["kind"] == "exp":
            print("           " + r["note"])


def main():
    a = sys.argv[1:]
    if not a or a[0] in ("-h", "--help"):
        print(__doc__)
        return
    if a[0] == "table":
        print("table.tsv: %d rows" % T.write_tsv(os.path.join(HERE, "table.tsv")))
        return
    if a[0] == "plan":
        plan()
        return
    host, _, port = a[0].partition(":")
    port = int(port or 5025)
    mode = a[1] if len(a) > 1 else ""
    if mode == "ask":
        S = Run(host, port)
        for c in a[2:]:
            try:
                r = S.ask(c)
                print("%-24s %s" % (c, "(sent)" if r is None else "%r  %.3f s" % (r[0], r[1])))
            except Silence as e:
                print("%-24s SILENCE: %s" % (c, e))
                break
        return
    opts = dict(zip(a[2::2], a[3::2]))
    S = Run(host, port, opts.get("--resume"))
    t0 = time.time()
    try:
        if mode == "run":
            lo, _, hi = opts.get("--levels", "0-6").partition("-")
            levels = list(range(int(lo), int(hi or lo) + 1))
            only = set(opts["--only"].split(",")) if "--only" in opts else set()
            S.say("Survey run %s%s, levels %s" % (os.path.basename(S.dir), " (started again, --resume)" if S.resumed else "", levels), 1)
            for _try in range(3):      # a lost answer at the start must not end the run
                S.snap = S.guard("start snapshot", S.snapshot, mark=False)
                if S.snap:
                    break
            if not S.snap:
                raise Dead()
            S.say("Start state: " + "; ".join("%s" % v for v in S.snap.values()))
            run_exp_levels(S, levels, only)
        elif mode == "level7":
            ch = opts.get("--probe-on", "C2")
            S.say("Level 7: channel %s" % ch, 1)
            S.snap = S.snapshot()
            S.guard("channels", lambda: exp_channels(S, ch))
            S.guard("restore", lambda: S.restore(S.snap, "level 7"))
        else:
            print(__doc__)
            return
    except Dead:
        pass
    try:
        final = S.snapshot()
    except Exception:
        final = None
    S.say("")
    S.say("Done in %.0f s. Problems: %d" % (time.time() - t0, len(S.problems)))
    for p in S.problems:
        S.say("- " + p)
    if final is not None and S.snap:
        S.say("End state equals the start state: %s" % (final == S.snap))


if __name__ == "__main__":
    main()
