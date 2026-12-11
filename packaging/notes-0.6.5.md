## ⚠️ Pre-alpha for owners of LAN scopes

0.6.5 is a **development release**, for owners of Siglent oscilloscopes. Two of you tried 0.6.4 on an SDS1104X-E and an SDS1204X-E and sent logs. Thank you: they showed why it stalled. This version is corrected from them, but **has not been tried on a real scope since**. Compare readings with the scope's own screen before you trust them.

**The program overwrites the scope's settings** when it connects. Save your setup on the scope first.

For the VDS1022 nothing has changed since 0.6.4.

## What was wrong, and what changed
- The trigger level was ten times too high with a 10X probe factor, so nothing triggered, and the program kept forcing the scope until it stalled. The level is now checked after it is set, and forcing is limited.
- A capture that comes back empty is tried again instead of ending the connection.
- Switching both channels off, which the scopes do not allow, leaves one on.
- The program checks from the first captures which way the trigger position counts.
- HD models: all their bits are read, not 8.
- SDS2000X Plus: firmware 1.3.5R3 or later is needed, and the program says so.
- Also accepted now, by the programming guide only: SDS1000X, X+, X-C, X-U and SDS2000X-E.

The Rigol and Hameg drivers share some of these corrections; their own commands are as in 0.6.4.

## How you can help
1. On the scope, put CH1's probe on the probe compensation output.
2. In the program: **Settings → Scope connection → Scope only**, then **Search the LAN** or type the scope's address. Set CH1's **Probe** to the same factor as on the scope.
3. When asked whether to log the scope's traffic, choose **Log it**.
4. Let it capture for a minute. Move the trigger level and the trigger position, try Normal and Single, and compare with the scope's screen.
5. Open an issue with the log, your model and firmware, and what you saw. The log holds the serial number and network address: remove them if you would rather not send them.

If you have ten minutes more, the script in [tools/lanscope](https://github.com/matjanss/OWNOScope/tree/v0.6.5/tools/lanscope) with `--signal` (Windows: `-Signal`) asks the scope what we still have to guess. The Windows version has been tried with PowerShell 7 only, not the 5.1 that comes with Windows; if it stops with an error, send that too.

## Installing
Download the package for your system from this page (macOS on Apple silicon, Linux x86-64 and ARM, Windows, FreeBSD). As this is a pre-release, the one-line install script of the latest release does not fetch it.
