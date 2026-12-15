> **🧪 For testing only.** This release is for owners of the Siglent scopes below who want to help try the new driver. If you use the program with an OWON VDS1022, nothing changes for you since 0.6.6.

## Siglent SDS1000X-E: four models
0.6.6 took only the SDS1104X-E. The driver now also takes its sisters, to which Siglent's programming guide gives the same commands:

| Model | Channels |
| --- | --- |
| SDS1104X-E | 4 |
| SDS1204X-E | 4 |
| SDS1102X-E | 2 |
| SDS1202X-E | 2 |

The number of channels comes from the model's name: a two-channel scope is never asked about C3 and C4.

**None of the four has been tried with this driver yet.** It is written from what one SDS1104X-E answered (firmware 8.1.6.1.35R2) and tested against an imitation of it. For the other three it rests on the guide alone; how deep the memory of the two-channel models is with one or both channels on is a guess. Compare readings with the scope's own screen before you trust them.

All other scopes of other makes stay unsupported, as in 0.6.6: Rigol DS1000Z, Hameg HMO and every other Siglent. Their owners should stay with [0.6.5](https://github.com/matjanss/OWNOScope/releases/tag/v0.6.5).

## Before you try it
- **Save your setup on the scope.** The program sends its own settings when it connects; the probe factors are taken from the scope.
- **Be within reach of the scope.** These scopes can hang when waveforms are read quickly one after another, and then have to be switched off and on. The program waits half a second between waveforms and says when the scope stops answering.
- Close other programs that talk to the scope.

## How to try it
1. Put CH1's probe on the probe compensation output.
2. In **Settings → Scope connection**, choose **Scope only** and type the address with the port, such as `192.168.1.20:5025`. Only this raw socket works so far, not VXI-11 or USB.
3. When asked whether to log what is said to the scope, choose **Log it**.
4. Compare volts, time, trigger level and trigger position with the scope's screen. Try Normal and Single, then more channels.
5. Open an issue with the log, your model and firmware, and what you saw. The log holds the scope's serial number and network address: remove them first if you would rather not send them.

More in the [manual](https://github.com/matjanss/OWNOScope/blob/v0.6.7/docs/advanced/network-instruments.md#siglent-sds1000x-e).

## Installing
Download the package for your system below: macOS (Apple silicon), Linux (x86-64 and ARM), Windows or FreeBSD.
