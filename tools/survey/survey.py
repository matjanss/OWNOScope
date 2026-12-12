#!/usr/bin/env python3
"""Survey of a SCPI oscilloscope over a raw socket (run 80). Standard library only.

Every byte sent and received is logged with its time. One connection, one command in
flight; a command without an answer is never repeated; at the first silence the
script stops. Logs go to tools/survey/logs/ (not committed: address, serial number).

  survey.py HOST[:PORT] ask 'CMD' [...]   send each command (queries wait for an answer)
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
        if not cmd.rstrip().endswith("?"):
            time.sleep(PAUSE)
            return None
        a = self.read(timeout)
        dt = time.time() - t
        self.note("round trip %.3f s" % dt)
        stray = self.listen()
        time.sleep(PAUSE)
        return a, dt, stray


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
    else:
        print(__doc__); sys.exit(2)


if __name__ == "__main__":
    main()
