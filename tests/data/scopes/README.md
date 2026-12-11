# What real oscilloscopes answered

Reports written by [tools/lanscope](../../../tools/lanscope/README.md) on their owners'
networks (2026-12-10), the first source for the drivers of LAN scopes.

**Anonymized**: serial numbers are zeros (the maker's prefix kept), MAC addresses are
zeros, IP addresses are `192.168.0.10` (the instrument) and `192.168.0.1`, user names in
paths are `user`. Do the same to every report added here, before it is committed.

| File | Notes |
|---|---|
| `siglent-sds1104x-e.txt` | from Linux; old command set only |
| `siglent-sds1104x-e-2.txt` | from Windows, older firmware, no LXI page |
| `siglent-sds2504x-plus.txt` | old and new command set |
| `siglent-sds814x-hd.txt` | 12-bit; the report is partial (page and questions only) |
| `rigol-ds1104z.txt` | raw socket on port 5555 |
| `hameg-hmo3054.txt` | Rohde & Schwarz style commands |
| `siglent-sds1104x-e.log` | traffic log of version 0.6.4, firmware 8.1.6.1.35R2, VXI-11, from Linux; CH1 on the probe signal |
| `siglent-sds1204x-e.log` | the same, firmware 8.1.6.1.26, from Windows |
| `rigol-ds1104z.log` | the same, firmware 00.04.04.SP3, from Linux: raw socket, then VXI-11; CH1 on the probe signal through a probe of 10 |

The `.log` files are the program's own traffic logs (`--scpi-log`), the only ones with
waveform samples. What is cut out (long runs of the same poll, more of the same) has a line
saying how much. In both Siglent ones the trigger level went to the top of its range, so
nothing triggered: the waveforms say nothing about the trigger's place. The Rigol's has
forced captures, triggered ones (2 ms and 1 ms/div), a capture whose running state was
never seen, and over VXI-11 the two kinds of stall: `SYST:ERR?` after a trigger level off
the screen, and `:TRIGger:STATus?` after `:TFORce`.
