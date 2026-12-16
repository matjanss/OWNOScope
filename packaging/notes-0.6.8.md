> **🧪 A development release.** New functions for the Siglent SDS1000X-E need polishing, and their usability must improve. With an OWON VDS1022 nothing changes for you since 0.6.6.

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
