# STYLE: claude-taskbar
Tokens: `design/tokens.css` (single source). Sprites: `design/sprites/` (made by `design/tools/make_sprites.py`, spec in `states.json`). Mockup: `design/mockup.html` (screenshot `design/mockup.png`). Contrast check: `design/tools/contrast.py`.

## Point of view
**Personality: quiet, native, a little cheeky.** The strip is a Windows system gadget (like the clock) that happens to contain one small creature. All the playfulness lives in the sprite; everything else is plain Windows type and neutrals.

**References and what we take**
- **TrafficMonitor / RunCat365**: no pill, no background, text and motion straight on the taskbar, Segoe UI Variable, colour follows the theme. We take the transparent strip and the rule "motion carries mood, text carries facts".
- **Hopet**: the state vocabulary and priority order, one animation per state, short crossfade-free state swaps. We take the states; not its approve-from-pet.
- **Claude Status Bar**: "needs you outranks everything" and one amber signal. We take the priority rule and the elapsed-time label.
- Win11 system flyouts (Quick Settings, Calendar) for the hover card and popover: solid card, 1px edge, 8 px radius, soft shadow. We match them so it feels native, no frosted glass.

**Not like:** a gamified dashboard; neon or glow; gradients; frosted/blurred panels; a pill or card behind the strip; emoji or icon-per-label; bouncy or scaling hover effects; a purple/blue accent; Anthropic's logo, spark or Clawd (Pip is original: a squat terracotta bean with a cowlick, no claws); toggles and settings for things nobody needs; "Welcome / Seamlessly" copy.

**Signature detail:** Pip. Every state is readable from silhouette and one colour, not from a face (the face is 2 px).

## Measured (dev machine, 2026-12-09, `tools/measure_taskbar.ps1`)
Taskbar 2880x96 physical = **48 logical px at 200% (192 DPI)**. Dark theme. Fill **#232225** (samples #212022-#242326, Mica-like tint varies across the row). Accent D77800. Icon block starts at ~533 logical px, so ~530 px is free on the left here (varies with pinned apps; budget the strip at **<= 440 px**, shrink via "+N" first). **Light theme: not measured** (theme left unchanged); #F3F3F3 is Windows 11's documented light taskbar tint, to be verified on a light-theme machine.

## Type
One family: **Segoe UI Variable** (Small for 11-12 px, Text for 13-14 px), the OS face, so we match the shell. No web font. Sizes: 11 caption (agent name, subtext), 12 strip text and card detail, 13 card body, 14 card title, 20 stats numbers. Weight 600 for numbers and titles, 400 otherwise. **Tabular numerals on every changing number** (`font-variant-numeric: tabular-nums`) so the meter never jitters. Mono (Cascadia Mono, 12 px) only for the tool/file line in the hover card.

## Palette (tokens.css)
| role | dark | light (derived) |
|---|---|---|
| bar | #232225 (measured) | #F3F3F3 |
| text / secondary / tertiary | #F2F2F2 14.1 / #A8A8AE 6.7 / #8E8E96 4.9 | #1B1B1B 15.5 / #5C5C62 6.0 / #6B6B72 4.8 |
| **amber "needs you"** | #FFB224 8.8:1 | chip fill #FFB224 + text #1B1B1B (9.6:1) + 1px #8F5700 edge (5.4:1); amber as text/mark #8F5700 5.4:1 |
| usage 70-90% | amber | #8F5700 |
| usage >90% | #FF7A6B 6.2 | #B3261E 5.9 |
| ok | #6CCB8A 8.0 | #1E7A3C 4.9 |
Bright amber on the light bar is only **2.1:1**, so on light the "needs you" signal is always a self-contained chip (dark text on amber with an edge), never amber text. Amber is used for nothing but "needs you" and the 70-90% meter band. Mascot: body #D8724A, shade #B5532F, highlight #EE9A74, outline #4A2418 (outline keeps the sprite 3:1+ on both bars). Body on dark 4.8:1; on light the outline carries it (body alone 2.9).

## Sizes (logical px; all multiples of 4 except sprite grids)
Strip height 48 (fills the taskbar, 4 px safe margin). Main sprite 24x24 (art ~19 px tall); mini 14x14 (art ~10). Integer scaling only: 1x/2x/3x with nearest-neighbour; at 125%/150% DPI render the PNG at 2x then let the OS downscale is NOT allowed: snap to the next integer and crop padding. Radii: 4 (hover wells, chips) and 8 (cards). Spacing unit 4.

## Strip layout and collapse order (final)
**Window width = min(440, measured free width)**(the window is sized to its content, no dead gaps wider than ~8 px). The free width is measured, not assumed: the centred icon strip grows with open apps, so it can fall to ~360.
Full layout (left-aligned, x=12), widths in logical px:
1. **Usage meter**, 95 px, one click target: row 1 `42%` (15/600) + `5h`; 3 px bar; row 2 `resets 1h 12m` (11). Amber at 70%, red at 90%. Weekly lives in the tooltip and stats popover.
2. 16 px gap.
3. **Agent slots**, 58 px each (10 px between groups): sprite 24 + up to **4 minis** (2x2 grid of 14 px, 12 px pitch) (accessory on both). Optional 10 px short name below, shown only when ALL names fit whole, otherwise none. Order: needs-permission, error, working, thinking, done, asleep, stale; ties by latest event; positions reorder only when a state class changes.
4. **"+N" chip** (32 px) when sessions are folded; amber if a hidden session needs you.
5. A subagent in needs-permission puts a 6 px **amber dot** on its parent sprite.
**Collapse order** (apply in this order, stop as soon as the strip fits; the mockup's 360 px scene shows c1+c2+c3 together, 5 slots + "+1" = ~345 px):
- **c1** short names hidden (slot = sprites only; accessory and hover card identify the session).
- **c2** subagent minis fold into one count badge (`+4`, 16 px) beside the parent.
- **c3** meter drops its `resets` line (95 -> ~52 px; reset time moves to the tooltip).
- **c4** fewer slots: lowest-urgency sessions fold into "+N" (always shown if any are folded).
- Never collapsed: the amber well, the meter percentage, the "+N" chip. Below ~200 px (should not happen) show the meter and one "+N".
Needs-permission: Pip waves with a "!" mark on an amber-tinted slot well (see Session accessory).
Zero sessions: meter plus one sleeping sprite, NO caption under it ; hover `No Claude Code sessions running`; nothing else animates.
Usage unavailable: grey `usage unavailable` over `retrying in 4 min`, where the number is the real backoff to the next poll; if the next try time is unknown, `last updated 12 min ago` instead. Agents unaffected.

## Pip, refined (polish pass)
- **Light from the top-left, one ramp:** `HI #F3A27C` rim (top/left), `BODY #DB7650`, `SHADE #BC5A36` (right edge and bottom row), `DEEP #9A432A` (bottom-right corner and feet only). Usage tint steps use the same 4-tone ramp (3 redder sets in make_sprites.py).
- **Selective outline:** 1 px, lighter `#7A3A20` on the lit (top/left) edges and darker `#3E1D12` below/right, instead of one flat dark brown, so the edge stops looking muddy on orange and red bodies and still holds on both bars.
- **Silhouette:** dome top (two-step rounding), softly cut bottom corners, a curled two-pixel cowlick with a highlight. Same 24 px grid, same anchors (accessories and overlays are unchanged in position).
- **Faces:** eyes are 2x3 with a cream glint (left on x7-8, right on x15-16); states pick the eye shape: open, up (thinking), side glance (searching/running), closed arcs (asleep), arches (done), X (error), wide 3x3 (needs permission). A small mouth row at body-top + 7: flat (typing, running), smirk (thinking), gasp (searching, needs permission), smile (done), frown (error), none (asleep, stale). Pant (usage 97+) draws over the mouth.
- **Motion:** done now squashes on the first frame (11 rows) before stretching up; frame counts and fps are unchanged for every state.
- **Minis:** same ramp and rounded body; no mouth; no sweat.

## Session accessory (replaces captions and the per-project line)
Each session is told apart by an **accessory Pip wears**, not by colour: six overlays that differ by silhouette. A session's subagent minis wear the same accessory (14 px versions).
| # | accessory | silhouette | colours |
|---|---|---|---|
| 0 | cap | flat dome with a brim sticking out left | blue |
| 1 | headphones | arc over the head plus two ear cups | grey |
| 2 | glasses | two square rims across the eyes with a bridge | dark rims, cream glint |
| 3 | bow | butterfly bow on the upper left | pink |
| 4 | beanie | rounded knit hat, pom-pom and ribbed cuff | teal, cream |
| 5 | crown | three-spike crown with a gem | silver, violet gem |
- **Assignment:** hash the project folder to an index into this list (order above); if a live session already wears it, take the next free one, kept for that session's life. 6 sessions never share an accessory; the 7th+ would fold into "+N" anyway.
- **Colour-blind safe:** identity is shape. The colours are secondary and keep to blue, grey, pink, teal, silver, which never collide with amber. No accessory is yellow, orange or gold (amber means needs-you), and none is red. Every overlay carries the sprite's dark outline, so it reads on the dark and the light bar.
- **Amber "!" stays visible:** the "!" badge sits at x 20-21, y 0-5 and the waving arm at x 19-21; no accessory draws at x >= 19 above row 7 (cap brim goes left, glasses and cups stay on the head). Needs-permission is the sprite's "!" and wave, the chime, and a soft amber well behind the slot (`#FFB224` at 16% alpha on dark, `#8F5700` at 12% on light), not a name chip. If short names are shown (10 px, only when ALL fit whole, otherwise hidden), the needs-permission name keeps the amber chip.
- **Layout:** 10 px gap between groups (main sprite + its minis). No running line, no coloured underline.
- **Hover card:** the accessory icon (12x12, `sprites/acc/icon-<name>.png`) replaces the old colour dot before the project name.
- **Files** (all in `sprites/acc/`, generated by `tools/make_sprites.py`, list in `sprites/accessories.json`): `<accessory>-<state>.png` for the 9 states (24x24 frames) and `<accessory>-mini-<state>.png` for the 5 mini states (14x14 frames). Each strip has the same frame count and fps as the base strip of that state, with the head position of each frame already baked in, so there are no offsets to apply: stack the overlay on the base sprite, same box, same `steps()` animation. Contact sheets: `accessories-dark.png`, `accessories-light.png`.
- **Not covered by accessories:** the sweat overlay and fx (z, dots, sparkles) are unchanged and draw above the accessory.

## Context backpack
Pip carries a green pack (`#5E8F6A`, flap `#3F6B4B`, highlight `#8DBF98`) on the left hip, with a **strap over the shoulder** up the left edge of the body. It fills up with that session's context (`contextPct`): **none < 40%; stage 1 small satchel (rounded, flap, one highlight) 40-69%; stage 2 fuller pack (flap with buckle, pocket, 2 px strap with buckle) 70-89%; stage 3 stuffed 90%+: lumpy lid, bulging pocket, a taut strap with a sheen, cream stress ticks ("about to compact")**. It never touches the amber "!" or the waving arm (right), and never sits on the head where the accessories are.
- Files `sprites/ctx/pack<1|2|3>-<state>.png` (24x24) and `pack<n>-mini-<state>.png` (14x14), same frames/fps as the base state, position baked per frame. Layer order, bottom to top: base (or tinted base), pack, accessory, sweat, pant, fx. Minis wear a simple 2-3 px pack (stages capped at 2, with stress ticks only at 3 inside the mini file). Spec in `sprites/context.json`.
- No backpack when `contextPct` is null or unknown: never guess. Contact sheets `context-dark.png`, `context-light.png`.

## Burn flame
A tiny blue flame (8x9, `sprites/flame.png`, three-tone: blue, light blue, white core; 3 frames at 4 fps, a slow flicker) sits at the **bottom-left of the sprite box, 7 px outside it** (in the 10 px group gap), on the one session hogging your limit (`burnHot`). Blue, not orange or amber: it is 100+ dE from the warn amber under normal, protan, deutan and tritan simulation, and the shape (a flame) plus its position carry the meaning. It has a dark outline so it holds on both bars. Subtle on purpose: 8 px, no glow, no pulse. At most one flame at a time. Pause with the rest of the animation. Hover card shows the 8x9 `flame-icon.png` before `Using 61% of your last hour`.

## Pace marker on the meter
A **1 px tick across the 3 px bar at the even-burn point** (elapsed share of the 5 h window: if 1h 12m remain, the tick sits at 76%). It is 7 px tall (2 px above and 2 px below the bar) in `--text-2` (dark #A8A8AE 6.7:1, light #5C5C62 6.0:1), with the 3 px that cross the bar cut out in the bar colour so it shows over both fill and track. Fill past the tick = burning faster than an even pace (the tooltip says `At this pace: limit at 3:40 pm`). The tick never changes colour and never animates; the fill keeps its 70/90 colour rules. Hidden when the reset time is unknown or the meter is `usage unavailable`.

## Usage tint, sweat and pant
Driver: `max(fiveHour, sevenDay)` utilisation. Three steps, not a ramp: **step 1 at `usageWarnPct` (default 80), step 2 at max(warn, 90), step 3 at max(warn, 97)**.
| step | body | cue |
|---|---|---|
| 0 | `#D8724A` | none |
| 1 | `#DD5642` coral-red | colour only |
| 2 | `#D84A42` red | + sweat on the cheeks (3 fps) |
| 3 | `#C8303A` deep red | + faster sweat (same strip at 7 fps) + a panting mouth |
Applies to every Pip and mini, in every state including asleep, done and error; only MAIN Pips sweat (minis redden but never sweat or pant); `stale` stays grey and gets no tint or sweat. The **sweat is the non-colour cue** (step 1 is colour only, but the meter number is already amber at 70% and the tint steps differ in luminance, 0.27 / 0.22 / 0.20 / 0.15). It is distinct from error (X eyes, orange) and never hides the amber "!" (the beads are on the cheeks inside the body, the "!" and arm outside it on the right); a waiting Pip is tinted but keeps its "!" and amber well.
- **Method: generated tinted strips (palette swap of the base only), not a CSS filter or mask.** Files `sprites/tint/tint<1|2|3>-<state>.png` and `tint<n>-mini-<state>.png` replace the base strip; accessories, pack, flame and fx are separate layers and keep their colours (a CSS tint or hue-rotate would also recolour the cap, the pack and the amber "!"). Cost: 39 PNGs of a few hundred bytes each, no runtime filter, no extra compositing, no JS: switching step is changing one `--img` URL. Sweat: `overlay-sweat.png` (main only, 4 frames; there is no mini sweat); pant: `pant/pant-<state>.png`, baked per pose (main only; too small on minis). Contact sheet: `usage-tint-dark.png`, `usage-tint-light.png` (steps 0-3 x states, with cap or crown on).

## Hover card rows (context, burn, cache)
Rows under `started 14:02`, each shown only when its value is known, otherwise **hidden with no gap and no placeholder**:
- `Context 72%  (144k / 200k)` + a 56 px, 3 px mini bar right-aligned (colour: text under 70, amber 70-89, red 90+, the meter's rules). If only the percent is known: `Context 72%`. Hidden when `contextPct` is null.
- `Using 61% of your last hour`, with the flame icon in front when this is the `burnHot` session. Hidden when the share is null or the data is still computing.
- `Cache 94%` (cache-hit share), secondary text. Hidden when null.
Number weight 600, labels `--text-2`, tabular numerals. Adopted sessions usually show none of the three.

## Settings window
Normal 420x520 window, Windows 11 Settings look, following the system theme (tokens `--win`, `--win-title`, `--row`, `--row-edge`, `--field*`, `--accent*`, `--btn*` in tokens.css; accent = the system accent colour, Windows default blue in the mockup, so it never adds a brand hue). Title bar 36 px with a 24 px Pip (thinking frames) and `Settings`. Section headers 14/600; each section is one 4 px-radius row card, 31 px rows, 40x20 toggles. Sections (no hotkey in v1): **Notifications** (Sound / Toast grid: needs permission, task finished, usage warning toast; `Warn at` slider 50-95, 80 default, value right in tabular 600), **Startup** (`Start with Windows`), **Claude Code hooks** (status dot + `Installed` / `Needs repair` / `Not installed`; buttons `Uninstall`, or `Repair` + `Uninstall`, or `Install`; line `Your settings file is backed up before any change.`). No scrolling at the default size; no icons per row; no descriptions except where a label is ambiguous. Mockup: `settings-mockup.html` and `.png` (dark and light, defaults and error states).

## Hover card and stats popover
Both open **above** the taskbar, left-aligned to their anchor, 8 px gap, 150 ms ease-out (opacity + 4 px rise), close 100 ms after pointer leaves. Solid card (tokens), no blur.
- **Hover card** (268 px): title row (folder name 14/600, state + turn time right, 12 secondary; "needs you" in amber 600 when asked); tool line in mono (`Edit src/routes/usage.ts`); `context 61% . started 14:02` (the context row is **optional**: hidden with no gap when unknown, P2; adopted sessions show `started before widget . elapsed unknown`); hairline; one row per subagent (mini sprite, name, state, elapsed); hint `Click to open this terminal` (permission state: `Click to answer in the terminal`).
- **Stats popover** (300 px, click meter): `Today`, date; three big numbers (sessions, tokens, est. cost) at 20/600; a 24-bar messages-by-hour chart in neutral with the peak hour in the text colour (the one custom visual); footer `Busiest hour 3 pm` / `12-day streak`. Cost is labelled "est."; tooltip says API-equivalent, not your bill. Click outside or Esc closes.

## States, frames, fps (9 states + a sweat overlay)
Sprites in `sprites/<state>.png`, horizontal strips, 24x24 frames; machine-readable in `sprites/states.json`.
| state | sprite file | frames @ fps | what you see |
|---|---|---|---|
| 1 working-edit | typing | 4 @ 8 | sits at a keyboard, hands alternate |
| 2 working-search | searching | 4 @ 4 | magnifier bobs, eyes follow |
| 3 working-run | running | 4 @ 8 | jogging, speed lines |
| 4 thinking | thinking | 4 @ 3 | eyes up, hand raised, 1-3 dots |
| 5 needs-permission | needs-permission | 4 @ 5 | wide eyes, waving arm, amber "!" |
| 6 done | done | 4 @ 6 | jumps, arms up, sparkles; held 10 s by the app |
| 7 asleep | asleep | 4 @ 2 | flat, eyes shut, droopy cowlick, rising z |
| 8 stale | stale | 1 @ 1 | grey, still, "?" |
| 9 error | error | 2 @ 2 | X eyes, droop; brief, then asleep |
| overlay (usage >= 85%) | overlay-sweat | 4 @ 3 | a drop falling beside the head, drawn over typing/searching/running/thinking only (never over amber, done or asleep) |
There is no separate `idle` state and sweat is not a state (it is the overlay). **Error look:** no red on the strip (red means usage >90%); X eyes plus a droop, deliberately dull. Priority and timers are defined by the state model (error and done hold 10 s, amber never times out).
Minis (14x14; max 4 per session): asleep 2@2, working 2@4 (typing/searching/running look the same at 14 px), thinking 3@3, needs-permission 2@5, done 2@6. No mini overlay or stale: a stale/error parent shows its own pose, children use the nearest mini.

## Motion rules
- Nothing moves when nothing runs (asleep animates at 2 fps; with zero agents nothing is drawn). Cap everything at 8 fps; animate with sprite steps, no easing, no scaling or glow.
- **Only needs-permission may draw the eye**: fastest-reading wave plus the chip. Done cheers once for 10 s then sleeps. No attention-pulsing on usage.
- State changes swap instantly (no crossfade; at 24 px it just blurs). Cards: 150 ms ease-out. Honour "reduce motion" (Windows animation effects off): freeze on frame 0, still show the amber chip.
- Pause all animation when the taskbar is hidden or the display is off (saves idle CPU).

## Sound and toast copy
Plain, specific, no emoji. **Sounds** is one tray toggle covering both chimes, default ON (permission chime louder than the done chime). Chime and toast are suppressed when the session's window is in front; done only if the turn took >= 10 s).
- Permission chime: two soft rising notes (E5 then B5, 560 ms with ring-out), once per prompt, never repeated.
- Done chime: single falling note (C5 then G4, 440 ms), quieter.
- Permission toast: title `api-server needs you`, body `Claude wants to run: npm test` (or `Edit src/routes/usage.ts`; for input requests `needs your input`). No buttons, no "click to": a toast click cannot focus the window; the sprite click does.
- Done toast: title `api-server finished`, body `Took 6m 12s`.
- Meter tooltip: `5-hour limit: 42% used, resets 14:32` / `Weekly limit: 18% used, resets Sat 09:00`. Unavailable tooltip: `Couldn't reach Anthropic. Last updated 12 min ago.` (reason variants: no token / expired / rate limited / network).
- Stale tooltip: `No signal from this session for 4 min`. Window not found: `Window not found`.
- Tray menu (see mockup): `Sounds` (on/off), `Start with Windows` (on/off), divider, `Uninstall hooks`, `Quit`.

## Build constraints
1. No click-through inside the strip (Tauri's is all-or-nothing): the strip window is sized to its content width. Hover card and stats popover live in a **second, lazily created transparent window above the bar**; if that costs more than ~10 MB RAM the strip window may instead grow the strip window upward while a card is open.
2. DPI: `s = max(1, round(devicePixelRatio))`; sprite CSS size = 24*s/dpr, `image-rendering: pixelated`, crop never resample. At 125% sprites are 24 device px (slightly small), 150% 48. Verify 100/125/150 in the first build task.
3. Theme: Rust reads `SystemUsesLightTheme` and watches it, pushes a `theme` event; frontend sets `data-theme` (tokens.css). Fixed token colours, no tint sampling; an accent-coloured taskbar is untested.
4. Animation pauses (play-state paused, window hidden) when the taskbar is hidden, a fullscreen app is up or the display is off; reduce-motion freezes on frame 0 and keeps the amber chip.
