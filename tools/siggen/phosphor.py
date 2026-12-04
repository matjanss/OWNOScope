#!/usr/bin/env python3
"""A pulse train to look at with the digital phosphor.

Prints the generator commands: mostly 10 us pulses with a little jitter, now and then a
long or a short one, rarely a 1 us glitch; the same on both channels. See README.md.
"""
import random

r = random.Random(7)  # always the same train
cmds = ["clear"]
for i in range(160):
    w = min(max(r.gauss(10, 0.35), 9), 11)
    gap = min(max(r.gauss(20, 1.2), 17), 23)
    if i % 16 == 5:
        w = 14 + r.uniform(-0.2, 0.2)  # a long one
    if i % 23 == 11:
        w = r.uniform(5.5, 7.5)  # a short one
    parts = [(w, gap)]
    if i % 53 == 30:
        parts = [(w, 8), (1.0, gap - 9)]  # a glitch
    for width, g in parts:
        for ch in (1, 2):
            cmds.append(f"pulse {ch} {round(width * 1000)}ns {round(g * 1000)}ns")
cmds.append("run")
print("; ".join(cmds))
