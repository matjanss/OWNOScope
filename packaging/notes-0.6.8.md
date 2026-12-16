> **🧪 A development release.** New functions for the Siglent SDS1000X-E need polishing, and their usability must improve. **Your saved settings start afresh** (below); apart from that and the new choices of channels and keys below, nothing changes for you with an OWON VDS1022 since 0.6.6.

## ⚠️ Settings and setup files of earlier versions are not read
This version saves settings in a new form and does not read the old one:

- The program starts with its **default settings**: channels, trigger, decoders, colours, language and the other preferences have to be set again.
- **Setup files** saved by 0.6.7 or earlier cannot be loaded. Save them anew with this version.
- Captures, layout files, calibration and firmware are read as before.
- Going back to an earlier version after this one may start it with its default settings too.

## Four channels
- On a scope with four channels, CH3 and CH4 can now be decoded, triggered on by the software triggers, used in math and formulas, XY and the Bode plot, logged, identified and written to `.oszi` files. Where two channels are used, you choose which two. Not tried on a real scope with four channels.
- Hold a channel's number (1 to 4) and press ↑↓ to change its volts/div. A number tapped alone switches the channel as before.

## Spectrogram
- **Window**, **Colours over** and **Height** (3D) are back in the window, above the picture.

## Siglent SDS1000X-E
- **The driver has now been tried on a real SDS1104X-E** (firmware 8.1.6.1.35R2): settings, Auto, Normal and Single, four channels. The SDS1204X-E, SDS1102X-E and SDS1202X-E are still untried.
- **Records of 70K points** instead of 7K; 7K stays as a choice in Settings → Scope connection → Record length. Tried only in short series.
- Fixed: a late empty answer of the scope stopped the driver.
- Without the window: `--capture --source <address>`.

## Under the hood
All network instruments are now reached through one small SCPI client: another computer's OWNO Scope, a Siglent SDG generator, identification and the LAN search. Only the SDS1104X-E's part has been tried on hardware. If one of the others worked in 0.6.7 and does not now, please open an issue with a log (Settings → Scope connection).

Other scopes of other makes (Rigol, Hameg, other Siglents) stay unsupported; [0.6.5](https://github.com/matjanss/OWNOScope/releases/tag/v0.6.5) is the last with their old drivers.

## Installing
Download the package for your system below: macOS (Apple silicon), Linux (x86-64 and ARM), Windows or FreeBSD.
