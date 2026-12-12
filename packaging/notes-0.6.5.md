## ⚠️ Pre-alpha for owners of LAN scopes

0.6.5 is a **development release**, for owners of Siglent, Rigol DS1000Z and Hameg HMO oscilloscopes. Three of you tried 0.6.4, on a Siglent SDS1104X-E, an SDS1204X-E and a Rigol DS1104Z, and sent logs. Thank you: they showed why it stalled. This version is corrected from them, but **has not been tried on a real scope since**. Compare readings with the scope's own screen before you trust them.

**The program overwrites the scope's settings** when it connects. Save your setup on the scope first.

For the VDS1022 nothing should look different from 0.6.4. The inner workings of its settings did change, so if something is off there, please report it.

## What was wrong, and what changed

### Siglent
- The trigger level was ten times too high with a 10X probe factor, so nothing triggered, and the program kept forcing the scope until it stalled. The level is now checked after it is set, and forcing is limited.
- A capture that comes back empty is tried again instead of ending the connection.
- Switching both channels off, which the scopes do not allow, leaves one on.
- The program checks from the first captures which way the trigger position counts.
- HD models: all their bits are read, not 8.
- SDS2000X Plus: firmware 1.3.5R3 or later is needed, and the program says so.
- Also accepted now, by the programming guide only: SDS1000X, X+, X-C, X-U and SDS2000X-E.

### Rigol DS1000Z
- The log shows the readings right: volts, time, trigger level and the trigger's place. Over the raw socket 0.6.4 captured without a fault.
- The stalls came over VXI-11, mostly after a trigger level beyond the screen. The level now stays within what the scope takes. The program also uses the raw socket (port 5555) when the scope offers it, and gets going again by itself after a stall. **If you saved the scope in 0.6.4, choose it anew**: a saved VXI-11 address stays as it is.
- A trigger on a channel that is switched off works.
- A capture is no longer shown twice when the scope missed the command to take a new one.

### Hameg HMO
No Hameg has captured with this program yet, as far as we know. From the manuals:
- It waits until a capture is complete, not merely stopping.
- Averaging, peak detect, segmented memory, zoom and roll mode are switched off, as they change what is sent.
- It finds out from the first capture which way the trigger position and the offset count.

### Four channels
- A scope with four inputs now has four: channel cards, traces, readings, spectrum, auto set, exports and the SCPI commands all go by the scope's own number of channels. The model's number tells (the last digit: SDS1104X-E, DS1104Z, HMO3054 have four). **CH3 and CH4 have not been tried on a real scope**, only on test scopes made for it: tell us what you see.
- Still on CH1 and CH2 only: the decoders, logic and pattern triggers, the math trace, XY, Bode, the logger and the mask test.
- Saved settings, setups and captures of two channels still open. Another OWNO Scope's server now hands out as many channels as its scope has, in a block older versions (0.6.4 and before) cannot read for more than two.

### All of them
- Volts per division and timebases are now your scope's own (a Siglent from 500 µV/div, a Rigol from 1 mV/div and 5 ns/div), no longer the VDS1022's list. These too come from the makers' guides.
- What a scope does not have is grey or not shown: other triggers, peak detect, calibration.
- Changing from one scope to another keeps your settings, at the nearest the new one has.
- **Auto** (auto range) switches itself off on a scope that gives fewer than five captures a second, and says so.

### Known: Windows with Intel graphics
Two users report that the program does not start (an access violation in `igvk64.dll`, Intel's Vulkan driver, versions 31.0.101.2140 and .2141). Starting it with the environment variable `WGPU_BACKEND=dx12` works around it; see [troubleshooting](https://github.com/matjanss/OWNOScope/blob/v0.6.5/docs/troubleshooting.md). Not corrected in this release.

## How you can help
1. On the scope, put CH1's probe on the probe compensation output.
2. In the program: **Settings → Scope connection → Scope only**, then **Search the LAN** or type the scope's address. Set CH1's **Probe** to the same factor as on the scope (on a Hameg: your probe's).
3. When asked whether to log the scope's traffic, choose **Log it**.
4. Let it capture for a minute. Move the trigger level and the trigger position, try Normal and Single, and compare with the scope's screen.
5. Open an issue with the log, your model and firmware, and what you saw. The log holds the serial number and network address: remove them if you would rather not send them.

If you have ten minutes more, the script in [tools/lanscope](https://github.com/matjanss/OWNOScope/tree/v0.6.5/tools/lanscope) with `--signal` (Windows: `-Signal`) asks the scope what we still have to guess. The Windows version has been tried with PowerShell 7 only, not the 5.1 that comes with Windows; if it stops with an error, send that too.

## Installing
Download the package for your system from this page (macOS on Apple silicon, Linux x86-64 and ARM, Windows, FreeBSD). As this is a pre-release, the one-line install script of the latest release does not fetch it.
