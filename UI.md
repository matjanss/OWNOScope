# OWNO Scope — UI redesign: things to discuss, design and decide

Steps to carry out are in TODO.md (Run 18). This file holds what has to be talked
over, designed or decided first. Open questions are marked **Q**, each with a
recommendation (**Rec**) so a quick "yes to all" is possible. Decided things move to
"Decisions" at the end, with the date.

Started 2026-12-01.

## 1. What is there now (facts from the code)

- Window = `Panel::top` (wordmark, Run/Single/Force/Auto set, File, Device log, Keys, status),
  `Panel::right` (300 px, resizable), `Panel::bottom` (history bar, measurements, delay),
  central screen. `src/app/mod.rs:1054`.
- The right panel is one long scroll of `CollapsingHeader`s: Serial decode, Channel 1,
  Channel 2, Horizontal, Trigger, Delay measurement, Math & cursors, **Views**,
  Scope connection (`controls.rs`, `decoding.rs`). The Views section is a column of
  checkboxes with their parameters inline: that is the "buttons at the bottom that suck".
- Styling is `Visuals::dark()/light()` with two panel fills (`theme.rs: install_style`).
  Everything else is egui default: square-ish widgets, default sliders/combos/checkboxes.
- One font: IBM Plex Sans Regular (`assets/fonts`). No bold/medium file, so `.strong()`
  is egui's fake emphasis. No icon font; buttons are text ("■ Stop", "▶ Run").
- Settings window: Appearance (3 radios), dark-screen checkbox, Language, keep-awake,
  remote-control rows. 380×520 fixed.
- Palette (`theme.rs`): surround/background are near-black blue (10,13,18), grid blue-grey.
  Logo colours: lime `#9cff57` and orange `#ff8c3a` on `#0a0d12`/`#171c24`/`#202836`.
  Orange is already the trigger colour; CH1 yellow, CH2 cyan (OWON convention).
- Views (spectrogram, eye, jitter, power, search, mask, logger, Bode…) are already
  separate system windows (`tool_window.rs`); only their on/off switches are in the panel.

## 2. Questions that need an answer before mockups

### Layout

**Q1. Where do things live?** Three candidates (mockups will show A–C, decision after):
- **A. Two zones, tabbed inspector.** Screen left/centre; one right "inspector" with
  fixed cards for CH1, CH2, Timebase, Trigger (always visible, compact, no scrolling at
  1080p) and tabs below for Measure / Math / Cursors / Decode. Left: a slim icon rail for
  views and tools.
- **B. Three columns.** Left = channels, centre = screen, right = horizontal + trigger
  (as in your note).
- **C. Hardware-like.** Channels as cards in a strip *under* the screen, timebase/trigger
  in a strip above or right; side panels only for tools. Mirrors the VDS1022's own
  front panel and Rigol/Keysight/Tek screens.

**Rec: A, with the rail on the left.** Reasons: screen height is scarcer than width on
laptops (768 px), so columns beat strips; channel + trigger are the parameters touched
every minute, so they stay on screen and never collapse; three columns steal 500+ px
of screen width for two channels' worth of controls. Channel settings on the *right*
is the convention in Tek/Rigol/Keysight (and your instinct), so the inspector stays
right and the *tools* take the left. Hybrid: nothing stops a later "dock the inspector
left" setting (cheap to add, see prefs).

**Q2. Channel card contents.** Always visible: on/off, V/div (− value +), coupling,
position. Behind a "…" / expand: invert, probe, unit (V/A), low-pass, bandwidth,
offset trim, thresholds. Agree? **Rec: yes**, each card is also the click target that
selects the active channel (accent border), so keyboard shortcuts act on it.

**Q3. Menu bar.** Real application menu bar (File, View, Tools, Help) vs. a slim
toolbar with one "☰"-style menu? egui has no native macOS menu bar. **Rec: slim toolbar,
no text menu bar:** logo mark (no wordmark text) · Run/Stop · Single · Force · Auto set
| centre: status pill (scope name, sample rate, memory, fps; demo badge) | right: Open,
Save/Export, Tools ▾, Settings, Help. Wordmark moves into About and the splash only.
Run/Stop is the one filled, high-contrast button; the rest are quiet.

**Q4. Where do the views and tools go?** Today 20-odd checkboxes. Proposal, grouped in
a **Tools** dropdown and the left rail (rail = the 6–8 most used, dropdown = all):
- *Analyse:* FFT, Spectrogram, XY, Zoom, Eye, Jitter, Power, Bode, Trend
- *Decode:* UART, I2C, SPI, CAN, LIN, 1-Wire … (one "Decode" entry; protocol picked inside)
- *Test:* Mask, Search, Logger, Persistence/phosphor, Self-test
- *Record:* history, stream recording, report
(A command palette was proposed and dropped, 2026-12-01: it would only repeat the
rail and the Tools menu.)

**Q5. Measurements bar.** Keep at the bottom (table + delay + histogram) but as a
collapsible strip with user-chosen columns, or move into the inspector's Measure tab?
**Rec: keep a bottom strip** (it is read while looking at the trace); the Measure tab
holds the *choice* of measurements, not the numbers.

### Look and feel

**Q6. Accent colour.** Lime `#9cff57` is the logo, but: (a) on white it fails contrast
(≈1.3:1), (b) it collides with the green Run button and "connected" green, (c) very
bright for large fills. **Rec:** accent = a calmer green derived from the logo
(dark: ~`#7bd94a`, light: ~`#2f8a1f`, both ≥4.5:1 on their surface), used for focus,
selection, active tab, slider fill and toggles only. Run stays *green-ish fill* and Stop
*red*, but are the only filled buttons. The logo's orange stays the trigger colour
(already how it works). Alternative: neutral blue accent and keep green only in the logo.
Need your pick after seeing mockups.

**Q7. Surfaces.** Replace blue-black with neutral/slightly cool dark grey, in layers
(window 14% → panel 17% → card 20% → raised 24% lightness) and the **screen background
a dark grey (~#14171c), not black**, with a slightly lighter grid. OLED-black option in
prefs? **Rec: layered greys, screen ≈ panel+1 step, no pure black; no OLED option at first.**

**Q8. Shape language.** "Not too square-ish": 6 px radius on buttons/inputs, 10 px on
cards, full pill for toggles/segmented controls, 1 px hairline borders (no heavy
shadows; one soft shadow on popups/windows only). Spacing on a 4 px grid, control
height 28 px (32 px with the "comfortable" density pref). Agree?

**Q9. Icons.** egui has no icon support beyond fonts. Options:
1. A line-icon font (Phosphor "Regular/Light", MIT; Lucide, ISC) loaded as a second
   font and mapped to named constants. Cheapest, scales with the text, tintable.
2. Hand-drawn SVGs rendered through `egui_extras` (heavier, more work, total control).
**Rec: 1, Phosphor (has oscilloscope-ish needs: play, stop, camera, waveform, sliders,
export, gear, magnifier, ruler, grid…), with a few custom glyphs added to the font
for scope-specific ones** (edge-rising, edge-falling, coupling DC/AC/GND, trigger,
FFT) drawn once in a font editor or as painter paths. Every icon-only button gets
a tooltip with name and shortcut. Icons never carry meaning alone for the tools in the
rail (label on hover, label always in the dropdown).

**Q10. Controls.** One consistent set, all drawn from `Visuals` plus a small
`ui_kit.rs` of our own widgets: primary/secondary/ghost buttons, icon button, segmented
control (replaces the radio-ish "DC AC GND" rows), toggle switch (replaces most
checkboxes), slider with value field (type to enter, scroll to nudge, double-click to
reset), dropdown, stepper (− value +), value field with unit parsing ("2.5m"). Is
`egui`'s own `Slider` restyled enough, or custom-painted? **Rec: start restyled egui,
custom only where the look cannot be reached.** Reason: custom widgets lose egui's
accessibility (AccessKit) and keyboard handling, and cost speed.

**Q11. Fonts.** IBM Plex Sans Regular looks thin on macOS (egui's rasteriser has no
macOS font smoothing/stem darkening, and the glyphs are drawn lighter than native).
Options: (a) add Plex Sans Medium as the body weight on macOS only (or everywhere),
plus SemiBold for headings, (b) switch to Inter (with tabular figures, designed for
UI at small sizes), (c) keep Plex and tweak egui's text gamma/colours. Numbers: a mono
or tabular face for all readouts (Plex Mono / Inter tabular) so digits do not jitter.
**Rec: Inter (Regular, Medium, SemiBold) + JetBrains/Plex Mono for readouts**; test
on the three OSs before settling (needs a Mac look from you: screenshots of the same
window at 100 % and 200 %). Costs ~1 MB in the binary.

**Q12. Light theme.** Same structure as dark with its own tuned palette (not an
inversion): off-white surfaces (#f3f4f6 / #fff cards), 1 px #d9dce1 borders, dark
text ≥ 7:1, darker accent (Q6), channel colours darkened to ≥ 4.5:1 (yellow becomes
amber `#b07a00`-ish; today's handled in `LIGHT`, to be re-checked). The screen follows
the theme only if the existing "keep screen dark" is off. **Rec: keep that option, default
it to *on*:** most scope users want the trace area dark even in a light UI.

### Behaviour

**Q13. Speed.** egui redraws what changes; the trace painting is the heavy part. Rules:
no per-frame allocation in the new widgets, cache galleys for static labels, no
animations other than ≤150 ms ease on hover/toggles and none while a capture is
running at full rate, budget: UI chrome ≤1 ms/frame in release. Add a frame-time
readout in the dev build (the `OWNOSCOPE_VIEWS` load measurement exists). OK?

**Q14. Density and size.** Window minimum 1100×680; UI scale pref (80–150 %); density
Compact / Comfortable; inspector width draggable and remembered; inspector can be
hidden (Tab key) for a full-width screen. Anything else? Small-screen (1366×768)
behaviour: cards shrink to a one-line summary instead of scrolling.

**Q15. Accessibility.** Contrast ≥ 4.5:1 text, ≥ 3:1 controls (both themes); never
colour alone (channels also have "1"/"2" badges and trace dash styles as an option);
colour-blind safe trace pair (yellow/cyan is fine; offer a preset swap); visible focus
ring; full keyboard operation (Tab order, arrows adjust values); targets ≥ 28 px; respect
OS "reduce motion"; AccessKit comes with eframe: keep widgets standard so screen
readers keep working. OK as a bar to design against?

**Q16. Language files.** Every new text needs a German and French line
(`assets/lang/`, test in `translations.rs`). Should the redesign be allowed to rename
things (e.g. "Scope connection" → "Device")? **Rec: yes, and translate once, at the
end of the run, not per item.**

**Q17. How to build it without a long broken branch.** **Rec:** do the global style
first (palette, radii, font, icons, controls: one commit that changes the look of
everything and none of the layout), then the layout move behind a setting
(`Layout::Classic / New`) for one release so the old panel can be compared, then
delete the old panel. Screenshots (`--screenshot`) before/after into `shots/`.

## 3. Preferences window

Today: appearance, dark screen, language, keep awake, remote. Proposed structure: left
list of sections, right content, search box on top (also reachable from the command
palette). Items, with priority (P1 do with the redesign, P2 soon, P3 maybe):

**Appearance**
- P1 Theme: Dark / Light / System (exists)
- P1 Keep the scope screen dark in light theme (exists)
- P1 UI scale 80–150 %, with "Auto" from the OS
- P1 Density: Compact / Comfortable
- P1 Accent colour: a few presets (Lime, Blue, Orange, Mono)
- P2 Trace colours per channel (presets incl. colour-blind safe), trace width (1 / 1.5 / 2 px)
- P2 Grid: intensity, style (lines / dots / none), minor ticks, labels in the screen (on/off)
- P2 Screen background: grey / black
- P2 Font: weight (Regular/Medium), readout font (mono/tabular)
- P3 Inspector side: right / left; show icon labels in rail
- P3 Anti-aliasing on traces; point style when zoomed in (dots / lines)

**Language & units**
- P1 Language (exists)
- P2 Number format (decimal point / comma; SI prefixes vs engineering notation)
- P2 Units: seconds vs. frequency in timebase labels; dB reference (dBV, dBu, dBm Z)
- P3 Time/date format in file names, reports

**Acquisition defaults**
- P2 On start: restore last settings / defaults / auto set
- P2 Default probe (×1 / ×10), coupling, trigger mode on a fresh start
- P2 Auto set behaviour (include timebase? keep trigger mode?)
- P2 Default capture mode when opening scope (Auto / Normal)
- P3 Reconnect automatically when the scope returns

**Display behaviour**
- P2 Persistence / phosphor defaults, readout update rate (1–30 Hz) to keep numbers readable
- P2 Cursors: snap to samples/peaks; show delta box
- P2 Measurement set shown by default, statistics window length
- P3 Mouse wheel behaviour (zoom vs. scroll), invert direction, drag-pan inertia

**Files & export**
- P1 Default folder for captures/screenshots/reports (maybe also "ask each time")
- P2 CSV: separator, decimal mark, header line, time unit
- P2 Screenshot: theme (as shown / light for print / dark), include readouts, scale 1×/2×
- P2 Report template: logo, operator name, notes
- P3 File name pattern (`{date}_{time}_{name}`)

**Shortcuts**
- P2 Show all keyboard shortcuts (replaces the "Keys" button), rebindable later (P3)

**Computer & remote** (exists: keep awake, remote server)
- P2 Remote port, "allow other computers" (exists), token; MCP hints
- P2 Check for updates (off by default; asks first, no phoning home otherwise)
- P3 Hardware: USB retry, firmware cache folder/clear, log level/log folder

**About / Help** (not preferences, but also move out of the toolbar)
- P1 About: version, credits, licence, firmware status, "copy diagnostic info"
- P2 Link to the manual (local `docs/`)

Q: any items you *don't* want, or ones I missed (e.g. a "reset all settings" and
"export/import settings" are P2 each)?

## 4. Research to do (online)

Tracked in TODO.md. Plan: look at, and write a one-paragraph takeaway per source in a
"Research notes" section below:
- Interface norms in instrument software: Rigol/Keysight/Siglent/Tek touch UIs,
  PicoScope 7, Saleae Logic 2, Sigrok/PulseView, Digilent WaveForms, Analog Discovery,
  Sigma-Studio-type inspectors (what is always visible, where tools go, how they
  group channel controls).
- Dark-UI practice: layered elevation vs. shadows, saturation of accents on dark,
  Material 3 / Apple HIG / Fluent dark guidance, desaturating colours on dark.
- Contrast: WCAG 2.2 (1.4.3 text 4.5:1, 1.4.11 non-text 3:1, 2.5.8 target size),
  APCA as a second opinion.
- Density and instrument readability: tabular numerals, numeric alignment, units
  styling, minimum text size (≥12 px, readouts 14–16 px).
- Type on macOS vs Windows vs Linux: egui text rendering (gamma, hinting), what
  weights read well, Inter/Plex tabular numerals.
- Icon sets: Phosphor, Lucide, Tabler: licence, coverage, weight options.
- egui specifics: Visuals customisation limits, `egui-phosphor`, theming crates,
  custom widgets, AccessKit.
- The links you gave (Graphic.com dark UI kit; TitanUI kits): extract palette values,
  corner radii, button/slider treatments into a "reference sheet".

## 5. Mockup plan

- 3 styles × (dark + light), same content (live two-channel capture with UART decode and
  measurements), so only the style differs:
  1. **"Graphite"**: neutral greys, lime accent, 6/10 px radii, hairline borders
     (closest to your links).
  2. **"Slate"**: cool blue-grey, blue accent, softer cards with elevation, no borders.
  3. **"Instrument"**: higher contrast, flatter, tighter spacing, small caps section
     labels, orange accent (logo orange) — the "industrial" end.
- Plus layout variants A/B/C from Q1 in the Graphite style only.
- Format: static HTML/SVG in `assets/mockups/`, rendered to PNG, so we can compare
  side by side; real widget details (slider, dropdown, toggle, segmented, stepper,
  tooltip, popup, settings window) on one "component sheet" per style.
- Q: do you want them published as claude.ai artifacts (private link, easy to view
  on any device) or only as files in the repo? **Rec: both, artifact link plus files.**

## 6. Things I want to flag

1. **egui is the limit, not the design.** egui's built-in look can go a long way (colours,
   radii, spacing, strokes), but pixel-exact PSD-like polish (inner shadows, glows, glass)
   is not what it does cheaply. The kits you linked lean on gradients/inner shadows;
   "slick but boring, minimalist" works in our favour: flat fills, hairlines, restrained
   accent. I will mock up what egui can really draw, not Photoshop-only effects.
2. **Fake bold.** `strong()` today is a colour change, not a weight, so headings are
   weak. Bundled Medium/SemiBold weights fix this and the macOS thinness at once.
3. **Contrast of the screen colours.** Channel yellow/cyan on a *lighter* dark-grey
   screen background still has high contrast, but grid and cursors must be re-tuned;
   I will keep the palette in one place (`theme.rs`) so this is one change.
4. **Translations** add work per renamed label; do them in one pass.
5. **Docs & screenshots**: the manual has 40 screenshots (`tools/docshots.py`); a redesign
   makes them stale. Re-take at the end of the run (needs the scope and generator;
   `--screenshot` with the demo signal is enough for most).
6. **Binary size/time**: two more fonts + icon font ≈ +1.5 MB; fine.
7. **macOS look is untested by me.** I can only render here on Linux. Plan: you send a
   macOS screenshot of the new build at 100 %/200 %, before we settle font weight.
8. **A collapsed rail shortens the way to features**:
   good, but check they appear in the manual's page for keyboard use.

## 7. Research notes
Done 2026-12-02. Sources are search summaries plus the local egui source; the linked UI
kit pages hold only preview pictures, which I looked at one by one.

**Instrument software layout.** PicoScope 7 (the closest peer): waveform takes most of
the window; timebase and trigger boxes sit along the *top*; a left panel lists channels
and tools (Measurements, Math, Mask, Serial decode) and opens a sub-panel for each;
less-used advanced features are folded into one place; pinned favourite tools; light and
dark; mouse wheel over a channel's box changes V/div without clicking.
Takeaways: (1) tool list on the left, opening its own panel, matches our rail;
(2) wheel-over-control for V/div, s/div, level is cheap and loved: do it; (3) a
reported annoyance was a section that could not be closed again: every panel must
collapse or hide; (4) hide advanced triggers until asked. Saleae and Sigrok were not
looked at (little text to find); the same split (channel list + analyzer panel) shows up.
Sources: [PicoScope 7 hands-on, element14](https://community.element14.com/challenges-projects/element14-presents/workbenchwednesdays/w/documents/71842/hands-on-with-picoscope-7-pico-technology-s-latest-oscilloscope-software----workbench-wednesdays-86),
[Bald Engineer](https://www.baldengineer.com/hands-on-with-picoscope-7.html),
[Pico scope view](https://www.picotech.com/library/knowledge-bases/oscilloscopes/scope-view).

**Dark UI practice.** Sources agree: dark grey, not pure black (Material baseline
#121212; cards #1E1E1E; modals #2C2C2C); show elevation by *lighter* surfaces rather
than shadows; desaturate accents 10 to 30 % and lift lightness a little because
saturated colours vibrate on dark; semantic tokens (surface-base/raised/overlay) so
components never name raw colours; 1 px hairline of white at about 12 % for borders.
WCAG 2.2: text 4.5:1 (3:1 large), non-text controls 3:1 (SC 1.4.11), and every accent
must be checked on the *lightest* surface it sits on, in both themes.
Takeaways: our layered greys plan is right; accent on dark ≈ #7bd94a-ish is the
"200 tone" approach; build a tiny contrast test into `cargo test` for the palette (text,
accent, channel colours on their surfaces). Sources:
[Material dark theme](https://m2.material.io/design/color/dark-theme.html),
[token sheet](https://superdesign.dev/styles/dark-mode),
[Pegasus](https://www.pegasusdesignsystem.com/blog/dark-mode-design-system).

**Fonts on macOS in egui.** Checked in `egui-0.37.0/src/style.rs`: egui 0.37 has
`FontColorTransferFunction` (a gamma / coverage curve, separate defaults for dark and
light) and `subpixel_binning` in the style, plus per-font `FontTweak`. egui draws
greyscale anti-aliasing only; CoreGraphics on macOS thickens glyphs depending on the
text colour, which egui does not, so text looks thinner than native, worst for dark text
on light. Other egui apps fix it with: (a) a heavier weight (Medium as body), (b) tuning
the transfer function for the light theme, (c) subpixel binning off, (d) hinting off at
high pixel density. Takeaway: Medium body weight plus a tunable "text weight" setting
that adjusts the transfer function (then real preference: Text weight Light / Normal /
Bold); needs a Mac to tune. Sources:
[Markise PR](https://github.com/adjioev/markise/pull/173),
[RustGIS PR](https://github.com/opengeos/RustGIS/pull/598),
[OxideMerge issue](https://github.com/kuopinghsu/OxideMerge/issues/2).

**Icons for egui 0.37.** Upstream `egui-phosphor` has no 0.37 release yet; the fork
`egui-pop-phosphor` (package alias, import stays `egui_phosphor`) exists for 0.37 until
upstream catches up. Regular, Light, Bold, Fill and Thin variants. `egui_phosphor_icons`
targets 0.36. Takeaway: **do not take the dependency**: bundle the Phosphor font file
(MIT) ourselves in `assets/fonts/`, register it as a font family and keep our own
constants file for the 40 or so icons we use; zero crate risk, and our custom glyphs
can be merged into the same file. Source:
[egui-phosphor](https://github.com/amperl/egui-phosphor).

**The kits you linked.** All five are 2013-style skeuomorphic: bevels, textured
backgrounds, brushed-metal knobs, gradients. What carries over once flattened:
- Backgrounds are charcoal with a *slight* cool tint, never black; panels one step
  lighter; wells (slider tracks, inputs, toggle tracks) one step *darker* than the panel.
- Shapes: 6 px-ish rounded rectangles, full pills for toggles and search fields,
  circles for transport buttons, segmented groups (icon-only list/grid/columns switch)
  with 1 px dividers; stepper fields with tiny up/down arrows.
- Icons: thin outline, single colour, active state in the accent (the mobile kit uses
  orange for the active tab; the audio kit uses lime for ON/active/slider fill, which is
  our logo pair).
- Accent used only for state (on, selected, filled part of a slider), everything else
  grey. That is the rule we adopt.
- Dropped: bevels, inner shadows, textures, metal knobs. Egui can approximate a hint of
  depth with a 1 px lighter top edge on raised buttons if wanted (mockup option).
The kit images are not copied into the repo (licences unknown); palette notes only.

**Other decisions the research supports:** target size 28 px (WCAG 2.2 SC 2.5.8 asks 24
minimum); readouts in tabular figures; wheel over a control to change it.

## 8. Decisions
2026-12-01 (first round, with the user):
- Two zones; inspector on the right, slim icon rail with tools on the left.
- **CH1 and CH2 cards side by side** (inspector about 440 px wide), Timebase and Trigger
  cards side by side under them, tabbed panel below: Measure, Cursors & Math, Decode,
  Display, Capture. Analysis windows (FFT, spectrogram, eye, jitter, power, Bode, mask,
  logger) go to the left rail and Tools menu, not to tabs.
- Mockups show layout A' (this) and C' (hardware-like strip of four cards under the
  screen, right panel tabs only, hideable).
- Accent: calmer green from the logo (dark ~#7bd94a, light ~#2f8a1f), used for
  selection/focus only; Run green / Stop red are the only filled buttons (Q6).
- Fonts: Inter (Regular, Medium, SemiBold) plus a mono/tabular face for readouts (Q11).
- Icons: line-icon font (Phosphor) plus custom scope glyphs (Q9).
- Slim toolbar, no text menu bar; wordmark only in About (Q3).
- No command palette.
- Mockups published as artifacts and kept as files in `assets/mockups/`.
- Rest of the recommendations (Q2, Q5, Q7, Q8, Q10, Q12 to Q17) stand unless
  objected to.
- Preferences: to be discussed later; "reset all settings" and export/import
  settings are wanted, more to be collected.

2026-12-02 (second round, after the mockups):
- **Style: Graphite. Layout: A'** (CH1|CH2 and Timebase|Trigger cards in the right
  inspector, tabs below, tools rail on the left, measurements under the screen).
  Layout C' and the Slate and Instrument styles are dropped (mockups stay in
  `assets/mockups/` for reference).
- **Dark is the default theme**; light follows the settings (Dark / Light / System).
- **In the light theme the scope screen stays dark** unless the user changes it in
  Preferences (the existing "keep the scope screen dark" option, default on).
- Known fix to carry over from the mockups: the Trigger card has rows source, edge,
  mode, level (it does not fit in one row at 440 px).


2026-12-02 (night, built without the user): the layout, top bar, rail, inspector with
tabs, Tools menu and Preferences are built as in A'. Differences from the plan: no
`Layout::Classic` switch; Help is a menu (shortcuts, device log, About); About lives in
Preferences; accent presets are Lime, Blue, Orange and Grey; Inter has pictures on the
same private-use characters as Phosphor, so icons are drawn in their own font family.
Open: the inspector is about 550 px wide (content minimum), the Tab key does not hide it,
and "export/import settings" is only the existing setup files.
