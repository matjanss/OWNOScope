This release has a new driver for the **Siglent SDS1104X-E**, removes the drivers for all other scopes of other makes than OWON, and has corrections and a few additions for everyone.

## ⚠️ Only the VDS1022 and the Siglent SDS1104X-E are supported

**The drivers for all other scopes are removed from the program.** These no longer work in 0.6.6:
- Rigol DS1000Z (DS1054Z, DS1104Z and the like)
- Hameg / Rohde & Schwarz HMO
- every Siglent except the SDS1104X-E: SDS1000X, X+, X-C, X-U, SDS1204X-E and the rest of the SDS1000X-E range, SDS2000X-E, SDS2000X Plus

They were written from the makers' programming guides and stalled on real scopes, so they are gone, not just switched off. Such a scope is still found and named, and the status says that it is not supported. New drivers come one model at a time, each written from what a real scope is seen to do. **If you use one of these scopes, stay with [0.6.5](https://github.com/matjanss/OWNOScope/releases/tag/v0.6.5)**, the last version with their drivers, and do not update.

The VDS1022 and another computer's VDS1022 over the network work as before.

## Siglent SDS1104X-E
The driver is written anew, from a recording of what one of these scopes really answers (firmware 8.1.6.1.35R2; others are accepted too). It is tested against an imitation made from that recording. **It has not yet been tried on a real scope**: compare readings with the scope's own screen before you trust them.

What it does: four channels, edge trigger on any of them, Auto, Normal and Single, 5 ns to 20 s per division, the scope's 20 MHz bandwidth limit, auto set.

Before you start:
- **Save your setup on the scope.** The program sends its own settings when it connects. The probe factors are the exception: those are taken from the scope.
- **Be within reach of the scope.** These scopes can hang when waveforms are read quickly one after another, and then have to be switched off and on. The program therefore waits half a second between waveforms, and says so when the scope stops answering.
- Close other programs that talk to the scope.

To try it:
1. Put CH1's probe on the probe compensation output.
2. In **Settings → Scope connection**, choose **Scope only** and type the address with the port, such as `192.168.1.20:5025`. Only this raw socket works so far, not VXI-11 or USB.
3. When asked whether to log what is said to the scope, choose **Log it**.
4. Compare volts, time, trigger level and trigger position with the scope's screen. Try Normal and Single, then more channels.
5. Open an issue with the log, your firmware and what you saw. The log holds the scope's serial number and network address: remove them first if you would rather not send them.

With several channels on in Auto or Normal, they are read one after another and can come from different triggers. Single reads them all from one capture. More in the [manual](https://github.com/matjanss/OWNOScope/blob/v0.6.6/docs/advanced/network-instruments.md#siglent-sds1104x-e).

## For every scope
- Traces can be drawn as a smooth curve through the samples, and the dots on the samples can be switched on or off.
- The zoom window shows CH3 and CH4.
- Choosing CH3 or CH4 as the trigger's channel no longer ends the program.

## Known: Windows with Intel graphics
On some computers the program does not start (a fault in `igvk64.dll`, Intel's Vulkan driver). Starting it with the environment variable `WGPU_BACKEND=dx12` works around it; see [troubleshooting](https://github.com/matjanss/OWNOScope/blob/v0.6.6/docs/troubleshooting.md).

## Installing
Download the package for your system below: macOS (Apple silicon), Linux (x86-64 and ARM), Windows or FreeBSD.
