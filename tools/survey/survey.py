#!/usr/bin/env python3
"""Survey of a SCPI oscilloscope over a raw socket (run 80). Standard library only.

Every byte sent and received is logged with its time. One connection, one command in
flight; a command without an answer is never repeated; at the first silence the
script stops. Logs go to tools/survey/logs/ (not committed: address, serial number).

  survey.py HOST[:PORT] ask 'CMD' [...]   send each command (queries wait for an answer)
  survey.py HOST[:PORT] level N           run the commands of level N from table.tsv (read-only levels)

table.tsv is the command table (page of the manual, risk, the manual's answer). A silence
is logged and marked in state.json; after it the script waits 60 s and asks *IDN? on a
new connection; if that is not answered it stops until the scope is power-cycled.
"""
import socket, sys, time, os, json

LOGDIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), "logs")
PAUSE = 0.2        # between commands
LISTEN = 0.3       # after an answer: stray bytes?
TIMEOUT = 5.0      # a query's answer


class Silence(Exception):
    pass


class Scope:
    def __init__(self, host, port=5025, log=None):
        self.addr = (host, port)
        os.makedirs(LOGDIR, exist_ok=True)
        self.t0 = time.time()
        self.log = open(log or os.path.join(LOGDIR, time.strftime("session-%Y%m%d-%H%M%S.log")), "a")
        self.s = socket.create_connection(self.addr, timeout=10)
        self.s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        self.note("connected")

    def note(self, text):
        self.log.write("%9.3f  # %s\n" % (time.time() - self.t0, text))
        self.log.flush()

    def _log(self, tag, data):
        self.log.write("%9.3f  %s %r\n" % (time.time() - self.t0, tag, data[:400] + (b"..(%d bytes)" % len(data) if len(data) > 400 else b"")))
        self.log.flush()

    def send(self, cmd):
        data = cmd.encode() + b"\n"
        self._log("TX", data)
        self.s.sendall(data)

    def read(self, timeout=TIMEOUT, until_newline=True):
        """Read until a line feed (a block answer is read by `block`). Returns bytes or raises Silence."""
        buf = b""
        end = time.time() + timeout
        while True:
            left = end - time.time()
            if left <= 0:
                if buf:
                    self._log("RX(partial)", buf)
                raise Silence("no answer in %.1f s (got %r)" % (timeout, buf))
            self.s.settimeout(left)
            try:
                chunk = self.s.recv(65536)
            except socket.timeout:
                continue
            if not chunk:
                raise Silence("connection closed")
            buf += chunk
            if until_newline and buf.endswith(b"\n"):
                self._log("RX", buf)
                return buf

    def listen(self, t=LISTEN):
        """Stray bytes after an answer."""
        self.s.settimeout(t)
        try:
            extra = self.s.recv(65536)
        except socket.timeout:
            return b""
        self._log("STRAY", extra)
        return extra

    def ask(self, cmd, timeout=TIMEOUT):
        t = time.time()
        self.send(cmd)
        if "?" not in cmd:
            time.sleep(PAUSE)
            return None
        a = self.read(timeout)
        dt = time.time() - t
        self.note("round trip %.3f s" % dt)
        stray = self.listen()
        time.sleep(PAUSE)
        return a, dt, stray


    def block(self, cmd, timeout=30.0, fast=False):
        """Send a query whose answer is `<head>#<n><length digits><bytes>` and read it whole."""
        t = time.time()
        self.send(cmd)
        buf = b""
        end = time.time() + timeout
        need = None
        while True:
            left = end - time.time()
            if left <= 0:
                self._log("RX(partial)", buf)
                raise Silence("block not complete in %.0f s (got %d bytes)" % (timeout, len(buf)))
            self.s.settimeout(left)
            try:
                chunk = self.s.recv(1 << 20)
            except socket.timeout:
                continue
            if not chunk:
                raise Silence("connection closed")
            buf += chunk
            if need is None:
                i = buf.find(b"#")
                if i >= 0 and len(buf) > i + 1:
                    n = int(buf[i + 1:i + 2])
                    if len(buf) >= i + 2 + n:
                        need = i + 2 + n + int(buf[i + 2:i + 2 + n])
            if need is not None and len(buf) >= need:
                break
        dt = time.time() - t
        extra = self.listen(0.05 if fast else 0.5)
        buf += extra
        name = os.path.join(LOGDIR, time.strftime("wave-%Y%m%d-%H%M%S.bin"))
        if not fast:
            open(name, "wb").write(buf)
        self._log("RX(block)", buf[:60] + b" ... " + buf[-8:])
        self.note("block %d bytes in %.3f s" % (len(buf), dt))
        if not fast:
            time.sleep(PAUSE)
        return buf, dt


def load_table():
    rows = []
    for line in open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "table.tsv")):
        if line.startswith("#") or not line.strip():
            continue
        f = line.rstrip("\n").split("\t")
        rows.append(dict(level=int(f[0]), cmd=f[1], page=f[2], chapter=f[3], risk=f[4], expect=f[5], note=f[6] if len(f) > 6 else ""))
    return rows


STATE = os.path.join(LOGDIR, "state.json")


def alive(host, port):
    try:
        sc = Scope(host, port)
        a = sc.ask("*IDN?")
        sc.s.close()
        return bool(a and a[0].startswith(b"Siglent"))
    except Exception:
        return False


def run_level(host, port, level):
    rows = [r for r in load_table() if r["level"] == level]
    state = json.load(open(STATE)) if os.path.exists(STATE) else {}
    sc = Scope(host, port)
    for r in rows:
        cmd = r["cmd"]
        if state.get(cmd) == "silent":
            print("%-20s skipped (silent before)" % cmd); continue
        sc.note("p.%s %s %s" % (r["page"], r["chapter"], r["risk"]))
        try:
            if r["risk"] == "set-change":
                q = cmd.split(" ")[0] + "?"
                a0, _, _ = sc.ask(q)
                sc.ask(cmd)
                a1, d1, _ = sc.ask(q)
                time.sleep(1)
                a2, d2, _ = sc.ask(q)
                sc.ask(a0.decode().strip())
                a3, d3, _ = sc.ask(q)
                print("%-20s was %-28r now %-28r (%.3f s) later %-28r back %s" % (cmd, a0.strip(), a1.strip(), d1, a2.strip(), "SAME" if a3 == a0 else repr(a3)))
                continue
            if r["risk"] == "set-same":
                a1, dt1, _ = sc.ask(cmd)
                setc = a1.decode().strip()
                t = time.time()
                sc.ask(setc)
                a2, dt2, _ = sc.ask(cmd)
                print("%-14s set %-40r %s  (readback %.3f s)" % (cmd, setc, "SAME" if a1 == a2 else "CHANGED -> %r" % a2, dt2))
                continue
            if "WF?" in cmd:
                buf, dt = sc.block(cmd)
                print("%-20s block %d bytes %.2f s head %r" % (cmd, len(buf), dt, buf[:24]))
                continue
            a, dt, stray = sc.ask(cmd)
            print("%-20s %-48r %.3f s%s" % (cmd, a, dt, "  STRAY %r" % stray if stray else ""))
        except Silence as e:
            print("%-20s SILENCE: %s" % (cmd, e))
            state[cmd] = "silent"
            json.dump(state, open(STATE, "w"), indent=1)
            sc.note("silence on %s: %s; waiting 60 s" % (cmd, e))
            try: sc.s.close()
            except Exception: pass
            time.sleep(60)
            if not alive(host, port):
                print("scope does not answer *IDN?: stop; ask the owner to power-cycle"); sys.exit(1)
            sc = Scope(host, port)


def samples(buf):
    i = buf.index(b"#9")
    n = int(buf[i + 2:i + 11])
    return [x - 256 if x > 127 else x for x in buf[i + 11:i + 11 + n]]


def level5(host, port):
    """Acquisition: stop, arm, single, normal, auto; new capture or old; depths and timebases."""
    sc = Scope(host, port)

    def Q(c):
        a, dt, _ = sc.ask(c)
        return a.decode().strip()

    def poll(what, seconds, every=0.02):
        """Poll SAST? and log changes with their time."""
        t0 = time.time(); last = None; out = []
        while time.time() - t0 < seconds:
            a, dt, _ = sc.ask("SAST?")
            a = a.decode().strip()
            if a != last:
                out.append("%.2fs %s" % (time.time() - t0, a)); last = a
            time.sleep(max(0, every - PAUSE) if every > PAUSE else 0)
        print("  poll %s: %s" % (what, "; ".join(out)))

    def wf(c="C1:WF? DAT2"):
        buf, dt = sc.block(c)
        return samples(buf), dt, len(buf)

    start = {c: Q(c) for c in ["ACQW?", "AVGA?", "MSIZ?", "TDIV?", "TRDL?", "TRMD?", "WFSU?", "SARA?"]}
    print("start", start)
    try:
        print("A. status in the running scope")
        for k in range(3):
            print("  SAST?", Q("SAST?"), " INR?", Q("INR?"))
            time.sleep(0.3)
        print("B. new capture or old? INR? clears, wait, INR? again (auto, running)")
        Q("INR?"); time.sleep(0.5); print("  after 0.5 s:", Q("INR?")); print("  at once:", Q("INR?"))
        print("C. two waveforms while running, same?")
        a, d1, n1 = wf(); b, d2, n2 = wf()
        print("  lens", len(a), len(b), "identical", a == b, "differ at", sum(1 for x, y in zip(a, b) if x != y), "points", "%.2f %.2f s" % (d1, d2))
        print("D. STOP")
        sc.ask("STOP"); print("  SAST?", Q("SAST?"), " INR?", Q("INR?"), " TRMD?", Q("TRMD?"))
        a, d1, n1 = wf(); b, d2, n2 = wf(); print("  stopped, two waveforms identical:", a == b)
        print("E. ARM after STOP")
        sc.ask("ARM"); poll("after ARM", 1.0); print("  TRMD?", Q("TRMD?"), " INR?", Q("INR?"))
        print("F. ACQW SAMPLING for the rest, TRMD SINGLE")
        sc.ask("ACQW SAMPLING")
        sc.ask("TRMD SINGLE"); poll("after TRMD SINGLE", 1.5); print("  TRMD?", Q("TRMD?"), " INR?", Q("INR?"))
        a, d1, n1 = wf(); b, d2, n2 = wf(); print("  after single: waveforms identical:", a == b, len(a))
        print("G. TRMD NORM")
        sc.ask("TRMD NORM"); poll("after TRMD NORM", 1.0); print("  TRMD?", Q("TRMD?"))
        a, d1, n1 = wf(); b, d2, n2 = wf(); print("  waveforms identical:", a == b, "(a normal trigger keeps running)")
        print("H. TRMD AUTO")
        sc.ask("TRMD AUTO"); poll("after TRMD AUTO", 1.0); print("  TRMD?", Q("TRMD?"))
        print("I. WFSU: NP 1000 / FP 5000 / SP 10")
        for w in ["WFSU NP,1000", "WFSU FP,5000", "WFSU SP,10", "WFSU SP,1,NP,0,FP,0"]:
            sc.ask(w); r = Q("WFSU?")
            a, d1, n1 = wf(); print("  %-22s -> %-24s %d points, %d bytes, %.2f s" % (w, r, len(a), n1, d1))
        print("J. depths (ACQW SAMPLING, running)")
        for m in ["7K", "70K", "700K", "7M", "14K", "140K", "1.4M", "14M"]:
            sc.ask("MSIZ " + m); time.sleep(0.5)
            r = Q("MSIZ?"); sa = Q("SARA?"); sn = Q("SANU? C1")
            try:
                a, d1, n1 = wf("C1:WF? DAT2"); w = "%d points, %d bytes, %.2f s" % (len(a), n1, d1)
            except Silence as e:
                w = "SILENCE %s" % e; print("  MSIZ %-5s -> %-10s %s %s %s" % (m, r, sa, sn, w)); raise
            print("  MSIZ %-5s -> %-10s %-16s %-18s %s" % (m, r, sa, sn, w))
        sc.ask("MSIZ " + start["MSIZ?"].split()[1])
        print("K. timebases at 700K")
        for t in ["1US", "10US", "100US", "1MS", "10MS", "50MS", "100MS", "500MS", "1S"]:
            sc.ask("TDIV " + t); time.sleep(0.7)
            r = Q("TDIV?"); sa = Q("SARA?"); sn = Q("SANU? C1"); st = Q("SAST?")
            a, d1, n1 = wf(); print("  TDIV %-6s -> %-14s %-16s %-18s %-8s %d points %.2f s" % (t, r, sa, sn, st, len(a), d1))
    finally:
        print("restore")
        for c in [start["TDIV?"], start["MSIZ?"], start["ACQW?"], start["AVGA?"], start["TRDL?"], start["TRMD?"], start["WFSU?"].replace("WFSU?", "WFSU")]:
            try:
                sc.ask(c)
            except Exception as e:
                print("  restore failed", c, e)
        print("  now", {c: Q(c) for c in ["ACQW?", "AVGA?", "MSIZ?", "TDIV?", "TRDL?", "TRMD?", "WFSU?"]})


def level6(host, port):
    """Trigger: delay's sign and level against the edge's place in the samples, holdoff, capture rate."""
    sc = Scope(host, port)

    def Q(c):
        a, dt, _ = sc.ask(c)
        return a.decode().strip()

    def edges(s, rising=True):
        mid = (max(s) + min(s)) / 2
        out = []
        for k in range(1, len(s)):
            if rising and s[k - 1] < mid <= s[k] or (not rising and s[k - 1] >= mid > s[k]):
                out.append(k)
        return out

    start = {c: Q(c) for c in ["ACQW?", "TRDL?", "TRMD?", "TRSE?", "C1:TRLV?", "C1:TRSL?", "MSIZ?", "TDIV?", "C1:ATTN?"]}
    print("start", start)
    try:
        sc.ask("ACQW SAMPLING"); sc.ask("TRMD AUTO"); sc.ask("TRSE EDGE,SR,C1,HT,OFF"); sc.ask("C1:TRSL POS")
        print("A. delay sign: a rising edge of the 1 kHz square (100000 samples a period), centre = sample 350000")
        sc.ask("C1:TRLV 1.50E-01V")
        for d in ["0S", "250US", "-250US", "100US"]:
            sc.ask("TRDL " + d); time.sleep(0.5)
            r = Q("TRDL?")
            res = []
            for k in range(3):
                s, dt, n = (lambda b: (samples(b[0]), b[1], len(b[0])))(sc.block("C1:WF? DAT2"))
                e = edges(s)
                res.append("%d (mod 100000 = %d)" % (e[0], e[0] % 100000) if e else "no edge")
            print("  TRDL %-7s read %-20s first rising edge at sample: %s" % (d, r, "; ".join(res)))
        print("B. level against the edge (TRDL 0, level at the tip in volts, sent /10; signal 0 to 3.1 V)")
        sc.ask("TRDL 0S")
        for v in [0.5, 1.0, 1.5, 2.0, 2.5, 3.0]:
            sc.ask("C1:TRLV %.3EV" % (v / 10)); time.sleep(0.5)
            r = Q("C1:TRLV?"); res = []
            for k in range(3):
                b = sc.block("C1:WF? DAT2"); s = samples(b[0]); e = edges(s)
                res.append(str(e[0] % 100000) if e else "no edge")
            print("  level %.1f V read %-22s edge mod period: %s" % (v, r, ", ".join(res)))
        print("C. hold-off as TRSE HT,TI,HV (manual range 80 ns to 1.5 s)")
        for h in ["1US", "1.5MS", "50MS", "1.5S", "3S"]:
            sc.ask("TRSE EDGE,SR,C1,HT,TI,HV," + h); time.sleep(0.3)
            print("  %-6s -> %s   SAST %s" % (h, Q("TRSE?"), Q("SAST?")))
        sc.ask("TRSE EDGE,SR,C1,HT,OFF"); print("  off ->", Q("TRSE?"))
        print("D. captures a second at 7K and 70K, running (a capture is new if its samples differ)")
        for m in ["7K", "70K"]:
            sc.ask("MSIZ " + m); time.sleep(0.5)
            prev = None; new = 0; n = 0; t0 = time.time()
            while time.time() - t0 < 8:
                b = sc.block("C1:WF? DAT2", fast=True)[0]; n += 1
                if b != prev: new += 1
                prev = b
            el = time.time() - t0
            print("  MSIZ %-4s %d fetches in %.1f s (%.1f/s), %d differ from the one before" % (m, n, el, n / el, new))
    finally:
        print("restore")
        for c in [start["MSIZ?"], start["TDIV?"], start["TRDL?"], "TRSE EDGE,SR,C1,HT,OFF", start["C1:TRSL?"], start["ACQW?"], start["TRMD?"]]:
            try: sc.ask(c)
            except Exception as e: print("  restore failed", c, e)
        a = float(start["C1:TRLV?"].split()[1].rstrip("V")) / float(start["C1:ATTN?"].split()[1])
        sc.ask("C1:TRLV %.3EV" % a)
        print("  now", {c: Q(c) for c in ["ACQW?", "TRDL?", "TRMD?", "TRSE?", "C1:TRLV?", "C1:TRSL?", "MSIZ?", "TDIV?"]})


def main():
    if len(sys.argv) < 3:
        print(__doc__); sys.exit(2)
    host, _, port = sys.argv[1].partition(":")
    sc = Scope(host, int(port or 5025))
    mode = sys.argv[2]
    if mode == "ask":
        for cmd in sys.argv[3:]:
            try:
                r = sc.ask(cmd)
            except Silence as e:
                print("%-24s SILENCE: %s" % (cmd, e)); sc.note("stopped: %s" % e); sys.exit(1)
            if r is None:
                print("%-24s (sent)" % cmd)
            else:
                a, dt, stray = r
                print("%-24s %r  %.3f s%s" % (cmd, a, dt, "  STRAY %r" % stray if stray else ""))
    elif mode == "level6":
        try:
            level6(host, int(port or 5025))
        except Silence as e:
            print("SILENCE:", e); time.sleep(60); print("alive:", alive(host, int(port or 5025)))
    elif mode == "level5":
        try:
            level5(host, int(port or 5025))
        except Silence as e:
            print("SILENCE:", e); time.sleep(60); print("alive:", alive(host, int(port or 5025)))
    elif mode == "level":
        sc.s.close()
        run_level(host, int(port or 5025), int(sys.argv[3]))
    else:
        print(__doc__); sys.exit(2)


if __name__ == "__main__":
    main()
