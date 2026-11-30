#!/usr/bin/env python3
"""Use OWNO Scope from Python, over its two remote interfaces. Standard library only.

    # SCPI over TCP: start the program first, with the window (File -> Settings ->
    # Remote control) or without it:   ownoscope --scpi          (--demo without a scope)
    python3 remote.py scpi                       # auto set, readings, waveform to CSV
    python3 remote.py scpi --host 192.168.1.20 --port 5025

    # The MCP server, as an AI agent would use it: this starts the program itself.
    python3 remote.py mcp --program ../target/release/ownoscope --demo
"""

import argparse
import csv
import json
import socket
import struct
import subprocess
import sys


class Scope:
    """OWNO Scope's remote control: one line of commands, one line per query."""

    def __init__(self, host="127.0.0.1", port=5025, timeout=60.0):
        self.sock = socket.create_connection((host, port), timeout=timeout)
        self.file = self.sock.makefile("rb")

    def close(self):
        self.file.close()
        self.sock.close()

    def write(self, command):
        """Send a command that has no answer, and fail if the scope refused it."""
        self._send(command)
        self.check(command)

    def query(self, command):
        """Send one query and return its answer."""
        self._send(command)
        answer = self._line()
        if not answer:
            self.check(command)
        return answer

    def check(self, command=""):
        errors = []
        while True:
            self._send(":SYSTem:ERRor?")
            error = self._line()
            if error.startswith("0,"):
                break
            errors.append(error)
        if errors:
            raise RuntimeError(f"{command}: {'; '.join(errors)}")

    def waveform(self, channel):
        """The samples on screen of the held capture: (times, values, unit)."""
        points, dt, t0, unit, _ = self.query(f":WAVeform:PREamble? CH{channel}").split(",")
        self.write(":WAVeform:FORMat REAL")
        self._send(f":WAVeform:DATA? CH{channel}")
        # An IEEE 488.2 block: "#", the number of digits, the length, the bytes.
        if self.file.read(1) != b"#":
            self._line()
            self.check("waveform")
            raise RuntimeError("no data block")
        digits = int(self.file.read(1))
        length = int(self.file.read(digits))
        data = self.file.read(length)
        self.file.read(1)  # the end of the line
        values = struct.unpack(f"<{length // 4}f", data)
        assert len(values) == int(points)
        times = [float(t0) + i * float(dt) for i in range(len(values))]
        return times, values, unit

    def _send(self, line):
        self.sock.sendall((line + "\n").encode())

    def _line(self):
        line = self.file.readline()
        if not line:
            raise RuntimeError("the scope program closed the connection")
        return line.decode().strip()


class Agent:
    """A minimal Model Context Protocol client for `ownoscope --mcp`."""

    def __init__(self, command):
        self.process = subprocess.Popen(
            command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True
        )
        self.id = 0
        self.request(
            "initialize",
            {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "remote.py", "version": "1"},
            },
        )
        self._send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=10)

    def request(self, method, params):
        self.id += 1
        self._send({"jsonrpc": "2.0", "id": self.id, "method": method, "params": params})
        line = self.process.stdout.readline()
        if not line:
            raise RuntimeError("the program ended")
        reply = json.loads(line)
        if "error" in reply:
            raise RuntimeError(reply["error"]["message"])
        return reply["result"]

    def tool(self, name, **arguments):
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        text = result["content"][0]["text"]
        if result["isError"]:
            raise RuntimeError(f"{name}: {text}")
        return text

    def _send(self, message):
        self.process.stdin.write(json.dumps(message) + "\n")
        self.process.stdin.flush()


def with_scpi(args):
    scope = Scope(args.host, args.port)
    print(scope.query("*IDN?"))
    print(scope.query(":AUToset?"))
    # Hold one capture, so that readings and samples belong together.
    scope.query(":CAPTure? 20")
    for channel in (1, 2):
        if scope.query(f":CHANnel{channel}:DISPlay?") != "1":
            continue
        frequency = float(scope.query(f":MEASure:FREQuency? CH{channel}"))
        peak_to_peak = float(scope.query(f":MEASure:VPP? CH{channel}"))
        # 9.9E37 stands for "no such reading".
        text = f"{frequency:.6g} Hz" if frequency < 9e37 else "no frequency"
        print(f"CH{channel}: {text}, {peak_to_peak:.3g} Vpp")
        times, values, unit = scope.waveform(channel)
        name = f"ch{channel}.csv"
        with open(name, "w", newline="") as f:
            out = csv.writer(f)
            out.writerow(["time_s", f"ch{channel}_{unit}"])
            out.writerows(zip(times, values))
        print(f"{len(values)} samples written to {name}")
    scope.check()
    scope.close()


def with_mcp(args):
    command = [args.program, "--mcp"]
    if args.demo:
        command.append("--demo")
    if args.connect:
        command += ["--connect", args.connect]
    agent = Agent(command)
    print("tools:", ", ".join(t["name"] for t in agent.request("tools/list", {})["tools"]))
    agent.tool("scope_control", action="auto_set")
    print("readings:", agent.tool("scope_measure"))
    wave = json.loads(agent.tool("scope_waveform", channel=1, max_points=20))
    print("CH1, reduced:", wave["CH1"]["values"])
    agent.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ways = parser.add_subparsers(dest="way", required=True)
    scpi = ways.add_parser("scpi", help="over TCP to a running program")
    scpi.add_argument("--host", default="127.0.0.1")
    scpi.add_argument("--port", type=int, default=5025)
    scpi.set_defaults(run=with_scpi)
    mcp = ways.add_parser("mcp", help="start the program as an MCP server")
    mcp.add_argument("--program", default="ownoscope")
    mcp.add_argument("--demo", action="store_true")
    mcp.add_argument("--connect", help="host:port of a running program")
    mcp.set_defaults(run=with_mcp)
    args = parser.parse_args()
    try:
        args.run(args)
    except (OSError, RuntimeError) as e:
        sys.exit(f"failed: {e}")


if __name__ == "__main__":
    main()
