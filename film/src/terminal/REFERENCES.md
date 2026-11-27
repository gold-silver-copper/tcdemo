# Classic terminals: modelling reference

Reference data for SDF models of eight machines. Every number has a source URL.

**How the colours were made.** Manufacturers published no colour specs for any of these machines, except IBM's name "Pearl White". Every hex value below is therefore an *estimate*. Each one was sampled (ImageMagick crop average) from the Wikimedia Commons photo cited next to it, then corrected by eye for lighting. Treat them as starting points. Old plastics have yellowed, so a factory-fresh unit was cooler and lighter.

**Other conventions.**
- "Est." means estimated from photos; there is no documented figure.
- W x H x D = width x height x depth, seen from the operator's position.

---

## 1. DEC VT100 (1978): monitor plus detached keyboard

### Dimensions
| Part | W x H x D | Weight | Source |
|---|---|---|---|
| Monitor | 45.72 x 36.83 x 36.20 cm (18 x 14.5 x 14.25 in) | 13.6 kg (30 lb) | VT100 Technical Manual, specs: https://vt100.net/docs/vt100-tm/chapter1.html |
| Keyboard | 45.72 x 8.89 x 20.32 cm (18 x 3.5 x 8 in) | 2.0 kg (4.5 lb) | same |
| Keyboard, measured unit | 46.4 x 8.3 x 21.6 cm (18.25 x 3.25 x 8.5 in) | – | CHM: https://www.computerhistory.org/revolution/input-output/14/349/1849 |
| Monitor and keyboard together | 51.4 cm (20.25 in) total depth, with the keyboard "placed flush to front of terminal under undercut" | – | VT100 User Guide Fig 2-1: https://vt100.net/docs/vt100-ug/chapter2.html |

The total-depth figure is 51.4 cm, against 36.2 cm monitor + 20.3 cm keyboard = 56.5 cm. So the back edge of the keyboard slides about 5 cm under an undercut at the bottom front of the monitor.

### Case shapes
Reference photo: https://commons.wikimedia.org/wiki/File:DEC_VT100_terminal.jpg (CC BY 2.0)
- **Monitor body:** an upright box. Top and sides are flat, the vertical edges are softly rounded (est. radius 2–3 cm), and the top-to-side edges have a small radius.
- **Front face:** vertical, not tilted, and split into two parts:
  - The **left ~70%** is a dark-brown moulded bezel panel. Its top edge wraps back over the top of the case as a dark band about 8–10 cm deep (est.). Its outer corners have large radii.
  - The CRT sits in a **deep tunnel** inside that panel: an inner rounded-rectangle opening with sloped walls. Screen glass is about 4–6 cm behind the bezel face (est.). The glass is a slightly convex 12 in tube, slightly tilted back with the tube's own curvature. The case itself does not tilt.
  - The **right ~30%** of the front is the cream case colour and carries the badge.
- **Below the screen:** a cream horizontal band runs across the full width (est. 8 cm tall). Under it is the **undercut**, a recess that the keyboard's back edge tucks into.
- **Monitor controls:** the power switch and voltage selector are on the rear panel. There are no front controls; brightness is set in SET-UP. Source: https://vt100.net/docs/vt100-ug/chapter1.html
- **Badge:** right cream panel, at about 2/3 of the screen height. It is a black plate about 15 x 2.5 cm (est.). On the left is the DEC "digital" logo: lowercase letters, each in its own box, light letters on dark boxes. On the right is "VT100" in orange-red. Many units also carry a small asset tag above it (photo).
- **Keyboard:** a low wedge.
  - The surround is cream, with a thick rounded front lip and a raised back.
  - The top is one large dark-brown/charcoal plate. The keys sit in it in two islands: main block and keypad.
  - Keys are tall and sculpted (Hi-Tek switches): https://deskthority.net/wiki/DEC_VT100
  - The coiled cable leaves at the rear right and ends in a 1/4 in TRS plug (same source).
- **Vents:** on the rear and underside (not documented; model a slotted rear panel).

### Colours (est.)
Sampled from the photo above and https://commons.wikimedia.org/wiki/File:DEC_VT100_keyboard_top.jpg (public domain, neutral white background).

| Part | Hex |
|---|---|
| Case, monitor and keyboard surround (aged cream) | `#E6DCC0` (sample `#EAE0C2`) |
| Monitor bezel panel and top band (dark brown) | `#443C39` |
| Keyboard top plate | `#2E2D2B` |
| Keycaps: alpha AND modifiers, all the same colour | `#3E3A36`, very dark warm brown-grey |
| Key legends | `#E8E2CC`, cream |
| LED strip window | `#1E1D1C`, legends `#D8D2BE` |
| Badge plate | `#151515`; "VT100" `#D2452A` (est.) |
| Unlit CRT glass | `#3A3D3A` |

Unlike the VT220, the VT100 has **no two-tone keycaps**: every cap is dark, with cream legends (photo).

### Screen
- 12 in (30 cm) diagonal CRT, **P4 (white)** phosphor. Active area 203 x 127 mm (8 x 5 in). Source: https://vt100.net/docs/vt100-tm/chapter1.html
- 80 x 24 or 132 x 14 characters; 132 x 24 with the Advanced Video Option (AVO). 7 x 9 dot matrix with descenders. Sources: tech manual above, https://en.wikipedia.org/wiki/VT100
- No green or amber factory option was found in DEC documents for the VT100. That contrasts with the VT220 (see below).

### Keyboard
- 83 keys: "65-key arrangement … similar to standard typewriter, with 18-key numeric keypad". Coiled cord 1.9 m. Source: https://vt100.net/docs/vt100-tm/chapter1.html
- Layout, read from the keyboard photo above:
  - **Top row:** `SET-UP`, then the LED strip, then four arrow keys `↑ ↓ ← →`.
    - The LED strip is a black window with 7 LEDs: `ON LINE`, `LOCAL`, `KBD LOCKED`, `L1`, `L2`, `L3`, `L4`.
    - Under the window, small labels name the SET-UP functions of the digit keys: `SET/CLEAR TAB`, `CLEAR ALL TABS`, `LINE/LOCAL`, `SETUP A/B`, `TOGGLE 1/0`, `TRANSMIT SPEED`, `RECEIVE SPEED`, `80/132 COLUMNS`, `RESET`.
    - Sources: https://vt100.net/docs/vt100-ug/chapter1.html and the photo.
  - **Row 2:** `ESC 1 … 0 - = `` ` `` BACKSPACE BREAK`
  - **Row 3:** `TAB Q…P [ ] DELETE`, plus the upper part of the inverted-L `RETURN`
  - **Row 4:** `CTRL CAPS-LOCK A…L ; ' RETURN \`. CAPS LOCK latches physically (https://deskthority.net/wiki/DEC_VT100).
  - **Row 5:** `NO SCROLL SHIFT Z…/ SHIFT LINE FEED`
  - **Space bar:** long, offset left.
  - **Keypad:** `PF1 PF2 PF3 PF4` / `7 8 9 -` / `4 5 6 ,` / `1 2 3 ENTER` (tall) / `0` (double width) and `.`
  - The SET-UP key sits at the upper-left of the main array: https://vt100.net/docs/vt100-tm/appendixa.html

### Power-on / idle
- No banner. Source: https://vt100.net/docs/vt100-ug/chapter2.html
- At power on, the self-test runs, and the `ON LINE` or `LOCAL` LED lights. "After approximately one minute the cursor will be visible in the upper-left corner of the screen."
- The minute is mostly CRT warm-up.
- Self-test errors show on L1–L4, or as a single character on screen: https://vt100.net/docs/vt100-tm/chapter2.html
- **Idle screen:** black, with a blinking block or underline cursor at the top-left.

---

## 2. DEC VT220 (Nov 1983) with the LK201 keyboard

### Dimensions
| Part | W x H x D | Weight | Source |
|---|---|---|---|
| Monitor | 33.3 x 28.3 x 38.7 cm (13.1 x 11.1 x 15.3 in) | 11.8 kg (26 lb) | DEC Terminals & Printers Handbook 1983-84: https://vt100.net/docs/tp83/chapter3.html |
| LK201 keyboard | 53.3 x 5.0 x 17.1 cm (21 x 2.0 x 6.8 in) | 2.0 kg (4.5 lb) | same |
| Monitor, CHM measured | 13 x 11 x 14 in (axis order unstated) | – | https://www.computerhistory.org/collections/catalog/102651082 |

### Case shapes
Reference photo: https://commons.wikimedia.org/wiki/File:DEC_VT220_terminal.jpg (CC BY-SA 2.0, Tom Page)
- **Monitor:** a "truncated pyramidal case with the apex at the back, only slightly larger than the CRT". Source: https://en.wikipedia.org/wiki/VT220
  - The front is a near-square, rounded-rectangle cream bezel frame, about 3 cm thick (est.), with generous corner radii.
  - The sides, top and bottom taper straight back to a smaller rear face.
- **Screen:** sits about 2–3 cm behind the bezel face (est.), inside a sloped inner frame.
- **Tilt:** the monitor normally faces up at about 15°. A rear carrying handle and an extendable post tilt it further (Wikipedia, above). DEC lists a "30° adjustable tilt" with a tilt button: https://vt100.net/docs/tp83/chapter3.html
- **Bezel details**, from the photo:
  - Badge: lower-left under the screen. A grey plate, about 12 x 2 cm (est.), with the DEC boxed "digital" logo and "VT220".
  - Small green power LED at the lower right of the bezel.
  - Some units have a smoked-plastic label holder on the top.
- **LK201:** very low profile and much thinner than the VT100 keyboard. Source: https://en.wikipedia.org/wiki/LK201
  - Cream case with a flat top, gently stepped. The keys sit in recessed wells, one per key group.
  - Removable rear feet: https://deskthority.net/wiki/DEC_LK201
  - Coiled cable with a 4-position modular jack.

### Colours (est., from the photo above)
| Part | Hex |
|---|---|
| Case and bezel | `#DDD5C2` (sample `#E0DBCA`) |
| LK201 case | `#E1D6C4` |
| Light keycaps: main block letters/digits, Tab, Ctrl, Lock, Shift, Return, space, numeric-keypad digits | `#D9D6D0` |
| Dark keycaps: top-row F-keys, editing keypad, arrows | `#9C968E`, warm mid-grey (samples `#AEA5A2`–`#B2ABA6`) |
| Legends | `#3A3632`, dark grey |
| Badge plate | `#A7A39C`; logo dark |
| LED indicators | red-orange `#E04A20` (est.) |

The light/dark split follows the Commons layout diagram https://commons.wikimedia.org/wiki/File:Physical_layout_--_LK201.svg, which shades the function row and editing keys darker. The keypad's PF1–PF4 look light in the photo.

### Screen
- 30.5 cm (12 in) diagonal. **White, green, or amber phosphor** (the handbook does not give P-numbers). Source: https://vt100.net/docs/tp83/chapter3.html
- Usual identifications: white = P4, green = P31 or P39, amber = P134. These are the DEC-era conventions and are *not* confirmed in a DEC VT220 document.
- 24 x 80 or 24 x 132, plus a 25th status line.
  - Cells: 7 x 10 dots in 10 x 10 cells (80 col) or 9 x 10 cells (132 col).
  - Resolution: 800 x 240 or 1188 x 240.
  - Source: https://vt100.net/docs/vt220-rm/chapter1.html

### LK201 keyboard
- 105 keys: a 51-key typewriter block, an 18-key auxiliary keypad, and 36 function keys. Source: https://vt100.net/docs/tp83/chapter3.html
- Membrane switches with springs: https://deskthority.net/wiki/DEC_LK201
- Groups, left to right, from the Commons layout SVG above:
  - **Top row of 20 keys, in groups 5 · 5 · 4 · 2 · 4:**
    - F1–F5 are labelled `Hold Screen`, `Print Screen`, `Set-Up`, `Data/Talk` (F4), `Break` (F5).
    - F6–F10 are `F6`…`F10`, later legended Interrupt / Resume / Cancel / Main Screen / Exit on some caps.
    - F11 `(ESC)`, F12 `(BS)`, F13 `(LF)`, F14.
    - `Help` and `Do`; Do is double width.
    - F17–F20.
    - The key names come from the VT220 Owner's Manual contents: https://vt100.net/dec/ek-vt220-ug-003.pdf (chapter 2).
  - **Four LEDs** sit in a row above the Help/Do pair: `Hold Screen`, `Lock`, `Compose`, `Wait` (same manual).
  - **Main block:**
    - Row 1: `` ` `` 1…= `<X]` (Delete)
    - Row 2: `Tab` Q…] plus the tall `Return`
    - Row 3: `Ctrl` `Lock` A…\
    - Row 4: `Shift` `<>` Z…/ `Shift`
    - Row 5: `Compose Character`, then the space bar.
    - There is **no Esc key** (F11 does that job): https://en.wikipedia.org/wiki/LK201
  - **Editing keypad:** 2 x 3 keys, `Find` `Insert Here` `Remove` / `Select` `Prev Screen` `Next Screen`, with an **inverted-T** of arrows below.
  - **Numeric keypad:** `PF1–PF4` / `7 8 9 -` / `4 5 6 ,` / `1 2 3 Enter` (tall) / `0` (wide) and `.`

### Power-on / idle
- Self-test with a bell. The screen then shows **`VT220 OK`** at the top-left, and the cursor sits below it. Source: https://vt100.net/docs/tp83/chapter3.html
- Failures show as an error code on screen, or on the keyboard LEDs.

---

## 3. Lear Siegler ADM-3A (1976)

### Dimensions
| Item | Value | Source |
|---|---|---|
| Spec | **15.6 W x 13.5 H x 19.0 D in (39.6 x 34.3 x 48.3 cm)**, 32 lb (14.5 kg) | ADM-3A Operator's Manual DP-104 (1979), Table 1-1: https://vt100.net/lsi/adm3a-om.pdf (OCR) |
| CHM measured | 15.5 W x 13 H x 19.5 L in (39.4 x 33.0 x 49.5 cm), 32 lb | https://www.computerhistory.org/collections/catalog/X1455.97 |
| Another quoted figure | 13.5 H x 15.5 W x 19 D in, 25 lb | quoted in a search snippet of https://manuals.online/lear-seigler/desktop/adm-3a/user-manual/214aw (403 on fetch). The 25 lb disagrees with the two 32 lb figures. |
| CRT | glass sits about 3/16 in behind the cover; tube mounting holes 11 x 8 in apart | https://retrotechnology.net/restore/adm3a.html |

### Case shapes
Reference photos: https://commons.wikimedia.org/wiki/File:Adm3aimage.jpg (CC BY-SA 3.0) and https://commons.wikimedia.org/wiki/File:Lear_Siegler_ADM-3A-IMG_1508.jpg (CC BY-SA 2.0 fr)

The case has two parts: a **base pan** and a one-piece **cover**. The cover is "hinged at the rear so that it can be swung open" (clamshell). Source: DP-104 §1.4, https://vt100.net/lsi/adm3a-om.pdf. CHM calls the enclosure "heavy … metal": https://www.computerhistory.org/collections/catalog/X1455.97. The cover looks moulded or cast, with a fine stippled paint texture (photo).

**Side profile** (the defining shape):
- The keyboard deck is a low, nearly flat shelf at the front (est. 8–10 cm high at the front edge). It slopes gently up toward the screen.
- Behind the keyboard, the front face sweeps up in a **large concave fillet** (est. radius 10 cm), turning into a nearly vertical screen face that leans back about 10–15° (est.).
- The top front edge has a medium radius. The top runs back nearly flat, then **curves down in a big convex arc** to the low rear. Seen from the side, the rear half is a quarter-round hump.
- The side walls are flat and taper slightly inward toward the back.

**Other features:**
- **Screen opening:** a rounded rectangle with a small chamfer, cut straight into the face, almost flush. The glass is only about 0.5 cm back (retrotechnology, above).
- **Base pan:** a separate tray, about 4–5 cm tall (est.), visible as a coloured band under the cover all round. It is slightly inset.
- **Badge / access plate:** at the front-left of the keyboard deck, left of the keys. It is a rectangular plate, about 6 x 11 cm (est.), reading **`LSI`** (in a diamond/box logo), **`ADM`** in large script, and **`Information Displays`** in small script, in blue on light.
  - The plate hides the 20 configuration toggle switches ("located beneath the nameplate"): DP-104 §1.5.5.
  - Some units carry a black panel there instead (IMG_1508).
- **Brightness knob:** a small black knurled knob just above the right end of the keyboard (photos). DP-104 calls it the CONTRAST control.
- **Rear:** ON/OFF switch, power cord, and `MODEM` and `EXTENSION` DB-25 connectors (DP-104 Fig 2-4; CHM).
- **Vents:** "screened vent holes on top" of the upper section, and filtered vents in the base (CHM).
- **Optional numeric keypad:** a separate small cream box with a blue base, cabled to the side (Adm3aimage.jpg).

### Colours (est.)
- Early units are **blue**, later ones **tan**: https://retrotechnology.net/restore/adm3a.html
- Photographed blue-era unit, from Adm3aimage.jpg:
  - Cover: `#C9D6DA`, pale blue-white (sample `#BAC8CB` in shade)
  - Base pan: `#3F78B0`, medium blue (est. by eye; samples were unreliable)
  - Keycaps: `#24231F`, near-black warm grey, with white legends `#E8E8E0`
  - Space bar: same as the keycaps
  - Badge: `#E6EEF0` ground, `#2F5D8C` ink
- Tan-era cover: `#D8C9A8` (est., no photo sampled).
- CHM's unit has a "green upper section" and a "blue lower section", so colours varied between units.

### Screen
- 12 in diagonal. 80 x 12, with an optional 24 lines; 5 x 7 dot characters 0.18 x 0.075 in (DP-104 Table 1-1). 24 lines was the common configuration (retrotechnology).
- Phosphor: the maintenance manual says **P4 white**: https://ftp.mirrorservice.org/sites/www.bitsavers.org/pdf/learSiegler/ADM_3/DP3050683F_ADM_3A_3A+_Dumb_Terminal_Maintenance_Manual_Jun83.pdf (via search snippet).
  - The typical tube is a Samsung 12ZBY4N, white: https://retrotechnology.net/restore/adm3a.html
  - Wikipedia says "amber, green, or white phosphor": https://en.wikipedia.org/wiki/ADM-3A
  - White is the factory default; treat green and amber as replacement or rare tubes.
- Base ADM-3A shows **upper case only**; lower case was an option (DP-104 §1.5.2).

### Keyboard (built into the base PCB)
- **59 keys** = 47 alphanumeric + 7 special-function + 5 terminal-control, "similar to teletypewriter layout" (DP-104 Table 1-1).
- The DP-104 keyboard drawing (Fig 3-1) shows 57 caps, so two keys are not accounted for in the drawing. Model the drawing.
- Rows (DP-104 Fig 3-1; also https://commons.wikimedia.org/wiki/File:KB_Terminal_ADM3A.svg):
  - **Row 1:** `1! 2" 3# 4$ 5% 6& 7' 8( 9) 0 :* -= HOME(~^)` (13 keys)
  - **Row 2:** `ESC Q W E R T Y U I O P LINE-FEED RETURN HERE-IS` (14)
  - **Row 3:** `CTRL A S D F G H J K L ;+ @` `` ` `` `\| RUB BREAK` (15)
    - The arrows **← ↓ ↑ →** are printed on **H J K L**. That is the origin of vi's HJKL.
    - CTRL sits where Caps Lock is today: https://en.wikipedia.org/wiki/ADM-3A
  - **Row 4:** `SHIFT Z X C V B N M ,< .> /? SHIFT REPEAT CLEAR` (14)
  - **Space bar:** long, centred under Z–/.
- `HOME` is on the `~ ^` key at the far right of row 1. CTRL/HOME homes the cursor (DP-104 Table 1-1 and §2.8.1).
- All caps are the same dark colour; the caps are sculpted (each row profile differs): https://retrotechnology.net/restore/adm3a.html

### Power-on / idle
- No banner. Source: DP-104 §2.8.1.
- After about 20 s of warm-up:
  - With the CUR CTL switch on: a **reverse-video block cursor** at the upper-left.
  - With it off: a **double-underline cursor** at the bottom-left, and text scrolls up from the bottom line.

---

## 4. IBM 3278 Display Station (1977) / 3279 colour (1979)

### Dimensions
| Item | Value | Source |
|---|---|---|
| Display, IBM spec | **40.6 W x 48.3 H x 53.3 D cm (16 x 19 x 21 in)** without keyboard, 36.3 kg (80 lb). Keyboard about 6 kg (13 lb), placed 25.4 cm (10 in) in front of the display. | IBM GA27-2851-0 (1977) p.4-12: https://sharktastica.co.uk/resources/docs/pdf/IBM_GA27-2851-0_3270-Desc-Config-Planning_1977_bitsavers.pdf |
| 3278-2, CHM | 16 W x 19 H x 21 L in, 76 lb. Keyboard 18.5 W x 3.5 H x 9.75 D in (47.0 x 8.9 x 24.8 cm), 12 lb. | https://www.computerhistory.org/collections/catalog/102741497 |
| 3278-2A, CHM | 16 x 18.5 x 21.125 in, 40 lb (probably stripped), "CRT with a 13.375 inch display" | https://www.computerhistory.org/collections/catalog/X1640.99CO |
| 3279 | No dimensions found. Photos show a similar footprint and a larger, squarer head. | https://commons.wikimedia.org/wiki/File:IBM_3278_and_3279_terminals.jpg |

### Case shapes
Reference photos: https://commons.wikimedia.org/wiki/File:IBM_3278_terminal.jpg (CC BY 2.0) and the 3278/3279 photo above (CC BY-SA 2.0)
- **Two volumes.** A big **display head** (a long box) sits on a **narrower, lower plinth** that is set back from the head's front. The head overhangs the plinth at the front and, a little, at the sides.
- **Head:**
  - Its front face is near-vertical, with only a slight lean back.
  - The top is flat. The rear part of the head slopes down toward the back.
  - The top and side edges have small radii.
  - The top housing is cast aluminium with an injection-moulded lid: https://deskthority.net/photos-f62/ibm-3278-restoration-t9365.html
- **Front:**
  - A thin cream rim frames a **black, rounded-rectangle bezel panel** with large corner radii.
  - The CRT opening is a rounded rectangle with a dark inner surround. The glass sits about 2–3 cm deep (est.).
  - A small "IBM" wordmark is at the top centre of the black panel.
  - The model label ("3278 2") is at the lower left of the bezel.
- **Controls on the bezel:**
  - Red rocker power switch on the left edge of the screen opening.
  - Indicator lights 1, 2 and 3.
  - Blue toggles and brightness/contrast knobs on the right. The alarm-volume knob is coaxial with contrast.
  - Optional security keylock; Normal/Test switch.
  - Sources: 3278 Operator's Guide GA27-2890-4 pp.2-6–2-9, https://sharktastica.co.uk/resources/docs/pdf/IBM_GA27-2890-4_3278-Operators-Guide_1984_bitsavers.pdf; CHM X1640.99CO ("large red power switch", "two blue toggles").
- **Vents:** the photo shows the plinth sides as plain. Model a louvred rear (not documented).
- **Keyboard:**
  - A separate long, heavy slab (beam-spring), with a cream case, a flat top deck and a thick rounded front lip.
  - On 87-key boards a separate right-hand block holds 12 PF keys.
  - The 1977 side-view drawing shows the keyboard about 5-5/8 in tall at the back (OCR, uncertain; GA27-2851-0 above).
  - Fixed black cable.

### Colours (est.)
| Part | Hex |
|---|---|
| Case | `#D8D0BE` (sample `#BFB3A3` in shade). IBM calls the keyboard cover colour "Pearl White": https://sharktastica.co.uk/kb?id=4941987 |
| Bezel panel | `#232426` |
| Power rocker | `#AF3232` |
| Toggles | `#2F5C9A` |
| Keycaps, alpha (white/cream) | `#ECE6D6` |
| Keycaps, control/function (charcoal) | `#3A3D40`, with light legends |
| Space bar | charcoal |

The alpha/control split is visible in the photo; Text keyboards print extra characters "colored green (on white keys)" (Operator's Guide p.4-19). On the photographed unit, the PF functions are printed on the **front faces** of the top-row caps.

### Screen
- Phosphor: **green** ("a normal character of green on a black background", Operator's Guide). The P-number is not found. P39 is plausible, but unverified.
- The 3279 shows seven colours: neutral/white, red, blue, green, pink, yellow, turquoise: https://en.wikipedia.org/wiki/IBM_3270
- Formats (Operator's Guide p.2-6; Wikipedia):

| Model | Rows x columns |
|---|---|
| 1 | 12 x 80 |
| 2 | 24 x 80 (by far the most common) |
| 3 | 32 x 80 |
| 4 | 43 x 80 |
| 5 | 27 x 132 |

Every model also has a separate **Operator Information Area** row under a horizontal rule.

### Keyboard
- Beam-spring capacitive keyboards in **75-key** and **87-key** sizes (GA27-2851-0 p.2-7; https://deskthority.net/wiki/IBM_Beam_Spring_keyboards):
  - **75-key typewriter:** 49 data keys and 26 control keys. PF1–PF12 are on the front faces of the top-row keys and need ALT.
  - **87-key:** adds a 3 x 4 block of PF13–PF24 at the right.
- Layout, from https://commons.wikimedia.org/wiki/File:Physical_layout_--_IBM_3278.svg:
  - Left block of 2 x 4 control keys, then the main block (rows of 14/14/14/13, plus a bottom row of 4 with the space bar), with a tall Enter-area key on the right.
  - Right block of 2 x 4 control keys, plus the optional 3 x 4 PF block.
- Key names: `SYS REQ`, `CLEAR`, `ERASE INPUT`, `ERASE EOF`, `PA1`, `PA2`, `RESET`, `ENTER`, `DUP`, `FIELD MARK`, `INS`, `DEL`, `ALT`, `TEST`, `DEV CNCL`, `IDENT`, `CURSR SEL`, plus a click key (Operator's Guide ch.3).
- Variants: APL (orange APL legends) and Data-Entry/keypunch layout: https://deskthority.net/wiki/IBM_Beam_Spring_keyboards

### Power-on / status line
Operator's Guide p.2-7:
1. Lights 3 and 1 come on.
2. After a few seconds, light 2 comes on.
3. A short horizontal bar cursor appears under position 1 of line 1.
4. **A horizontal line is drawn across the lower screen.**
5. A **Ready symbol** appears at the lower left.

The OIA has five zones, left to right: Readiness & System Connection | Do Not Enter (input inhibited) | Reminders | Shifts & Modes | Printer.
- An idle connected screen, in the x3270 rendering: `4B` at the far left (4 = attached to a 3274; underlined A/B = online), then a small "my job" block. Source: https://x3270.miraheze.org/wiki/X3270/Operator_Information_Area
- After pressing ENTER, the input-inhibit zone shows `X SYSTEM` or `X` plus a clock glyph.
- The `001/001` cursor counter is an emulator invention. Do not put it on a real 3278.
- The glyph shapes come from an OCR'd scan, so they are approximate.

---

## 5. Tektronix 4014 / 4014-1 (1974), display unit on its pedestal

### Dimensions
| Item | Value | Source |
|---|---|---|
| Whole terminal, Tektronix catalog | **50.8 W x 110.5 H x 82.6 D cm (20 x 43.5 x 32.5 in)**, 67.5 kg (150 lb) | Tektronix 1974 Computer Products Catalog: https://ftp.mirrorservice.org/sites/www.bitsavers.org/pdf/tektronix/catalog/Tektronix_Computer_Products_1974_Catalog.pdf |
| Wikipedia | 20 W x 41.15 H x 32.8 D in (50.8 x 104.5 x 83.3 cm), 80 lb | https://en.wikipedia.org/wiki/Tektronix_4010 |
| Older 4010, for scale | about 18.25 W x 41.5 H x 28.5 D in, 78 lb | https://www.manualslib.com/manual/828101/Tektronix-4010.html?page=36 |

Prefer the catalog for the 4014. Wikipedia's 80 lb looks copied from the 4010.

### Case shapes
Reference photos: https://commons.wikimedia.org/wiki/File:Tektronix_4014.jpg (CC BY-SA 2.5, Jim Rees) and https://ub.fnwi.uva.nl/computermuseum/tek4014.html
- **Display unit, with the keyboard built in:** a long horizontal hood as deep as the whole terminal.
  - Flat top, falling slightly toward the rear. Crisp edges with small radii.
  - The front is a large near-vertical dark bezel with a thick frame around the 19 in tube. The tube face is nearly flat and set about 3–5 cm in (est.).
  - A thin seam line runs along the hood side at about keyboard level.
- **Keyboard:** a wide, shallow shelf projecting from the bottom of the display front, tilted about 10–15° toward the user (est.).
  - Switch panel and green POWER lamp on the shelf.
  - Knurled crosshair thumbwheels, partly exposed, at the far right.
  - Source: user manual 070-1647-00, Fig 2-2, https://w140.com/tekwiki/images/4/4d/070-1647-00.pdf
- **Pedestal:** a plain rectangular cabinet, narrower than the hood and set back under it. It holds the power supply, logic and interfaces (catalog).
  - The display bolts on top with four screws (manual, Appendix A).
  - Power switch at the front-lower-right of the pedestal: "Pull up to turn it on" (manual).
- **Base:** two flat bars running front to back, one per side, on short posts. They stick out in front of and behind the cabinet, like a sled with leveller feet (photos).
- **Logo:** "TEKTRONIX" wordmark. Its exact position on the 4014 is unconfirmed; the 4012 has it at the upper left of the hood.

### Colours (est., Jim Rees photo)
| Part | Hex |
|---|---|
| Hood and pedestal | `#D6D0C2` (samples `#D0C8BB`–`#E3E2D0`) |
| Bezel and keyboard shelf | `#2B2A28` |
| Keycaps | `#C9C4B6` |
| Base bars | `#A8A8A8`, brushed metal |
| Unlit tube | `#14231F` |
| Flood glow, whole screen | `#1E4A3A` |
| Stored traces | `#8CFFB0` |
| Write-beam flash | `#E8FFF0` |

### Screen
- 19 in **direct-view bistable storage tube**. Display area 15 x 11 in (38.1 x 28.0 cm) (catalog; https://w140.com/tekwiki/wiki/4014).
- Green trace on a dark field, with a faint green glow over the whole screen ("flood"): https://en.wikipedia.org/wiki/Tektronix_4010
- Phosphor: Tektronix bistable screens normally use **P1**: https://www.google.ca/patents/DE2703813A1?cl=en. No 4014 document read for this file names it.
- Graphics addressing:
  - Standard: 1024 x 1024 addressable (1024 x 780 viewable).
  - **Enhanced Graphics Module (option 34):** 4096 x 4096 addressable (4096 x 3120 viewable).
  - The **4014-1** adds the hard-copy interface.
  - Source: catalog.
- Alpha sizes (manual Table 3-1):

| Chars/line x lines | Selected by |
|---|---|
| **74 x 35** | power-on default |
| 81 x 38 | ESC 9 |
| 121 x 58 | ESC : |
| 133 x 64 | ESC ; |

Cursor: a pulsating 7 x 9 dot block (catalog).

### Keyboard
- ASCII typewriter keys with CTRL, SHIFT, BREAK and RETURN.
- Panel controls:
  - switches: LOCAL/LINE, ASCII/ALT, TTY LOCK, MARGIN 1/2
  - keys: PAGE (erase), RESET
  - AUTO PRINT and MAKE COPY (4014-1 only)
  - Write-Thru intensity knob
- Source: manual Fig 2-2.
- Key count not found. The 4010 has 52 typewriter keys (Wikipedia, above).

### Power-on / idle (animation notes)
- The green lamp lights. After a few seconds the screen floods bright green. Source: manual, operation step 6.
- PAGE erases the screen with a full-screen bright flash. The flash is described by users, not by the manual.
- After 1–2 minutes idle, the display dims ("Hold") and the cursor disappears. Any key brings it back.
- No text banner.

---

## 6. Commodore PET 2001 (1977): original, chiclet keyboard, built-in datasette

### Dimensions
| Item | Value | Source |
|---|---|---|
| Commodore brochure | **16.5 W x 14 H x 18.5 D in (41.9 x 35.6 x 47.0 cm)**, 44 lb (20 kg) | https://www.commodore.ca/history/company/PET_Brochure/oldest_pet_brochure-old.htm and the 1979 brochure https://www.commodore.ca/wp-content/uploads/2018/11/Commodore-PET-2001-Brochure-1979.pdf |
| CHM, on a wooden base | 17 W x 16 H x 20 D in (43.2 x 40.6 x 50.8 cm) | https://www.computerhistory.org/collections/catalog/X1279.98/ |

Use the brochure figure. The museum figure probably includes the base.

### Case shapes
Reference photos: https://commons.wikimedia.org/wiki/File:PET_2001_Series-IMG_1722.jpg and https://commons.wikimedia.org/wiki/File:Commodore_2001_Series-IMG_0448b.png
- Painted **sheet metal** throughout: https://oldcomputers.net/pet2001.html
- **The stack, bottom to top:**
  1. A black recessed plinth or pan, a few cm tall and inset, so the light case looks as if it floats.
  2. The light upper shell, with a keyboard deck sloping down toward the user (est. 10–15°) and a slightly rounded front lip.
     - The **datasette** is set into the deck at the front left.
     - The **keyboard** is in the centre-right, and the **keypad** to its right. Both sit in black recessed trays.
  3. A near-vertical face behind the deck, carrying a **full-width black badge strip** (est. 4.3 cm tall).
  4. A flat rear shelf with a short recessed neck.
  5. The **monitor hood**, about 60% of the case width (est. 25 cm).
     - It is a trapezoid box: the front face leans back, the sides are flat, and the rear tapers over the CRT neck.
     - Edges are sharp folded sheet metal with small radii.
     - The CRT sits behind a broad dark bezel with a thin rim of case colour (about 1 cm).
- **Lift-up top:** the whole upper shell, with the monitor, keyboard and datasette, hinges at the rear like a car bonnet and is held open by a prop rod: https://commons.wikimedia.org/wiki/File:Commodore_PET_2001_with_lifted_top.jpg
- **Badge strip, white on black, left to right:**
  - the `C=` logo and `commodore`
  - centre: a large bold `PET` with a small `2001 Series` below
  - right: `personal` / `computer`
- **Datasette:** a black door with a window, and 5–6 black piano keys on its front edge with a silver label strip.
- **Trim variants:** black or blue trim. Black-trim units have a sticker label; blue-trim units have a painted metal plaque: https://masswerk.at/nowgobang/2024/guide-to-pets and https://oldcomputers.net/pet2001.html

### Colours (est., photo sampling)
| Part | Hex |
|---|---|
| Case | `#E4E4DA`, off-white with a warm cast (lit `#EDEFE6`, shade `#BFC3C1`) |
| Plinth | `#1B1B20` |
| Bezel | `#2A2A28` |
| Badge strip | `#1E1E1E`, text `#F2F2F2` |
| Blue-trim variant | about `#2F4F7F` (unsampled guess) |
| Key trays | `#2B2B2B` |
| Keycaps, most | `#ECE8DA`, with a small pale blue-grey graphics-legend patch, black legends |
| Keycaps, **red** | `#B03A2E`: both SHIFTs, SPACE, RETURN, CLR/HOME, INST/DEL |
| Keycaps, **cyan-blue** | `#3FA0B8`: OFF/RVS, RUN/STOP, both CRSR keys |

The red/blue key assignment comes from the keyboard photo https://commons.wikimedia.org/wiki/File:Commodore-pet-tastatur.jpg, not from a document.

### Screen
- 9 in built-in CRT, 40 x 25 characters with 8 x 8 cells: https://en.wikipedia.org/wiki/Commodore_PET
- Phosphor: **white** on the original 2001 (the brochure says "black & white"); **green** on the later 2001-N.
  - Both white and green tubes exist on 2001s: https://masswerk.at/pet/v1.html
  - C64-wiki mentions a rare blue: https://c64-wiki.com/wiki/PET_2001
  - "P4" for the white tube is an inference; no source names it.

### Keyboard
- **73 keys**, "calculator style": https://www.commodore.ca/history/company/PET_Brochure/oldest_pet_brochure-old.htm
- Keys are about 1/2 in square, on a **straight grid with no row stagger**: https://www.masswerk.at/nowgobang/2023/pet-keys-2001-edition
- **Main block, 11 x 5 = 53 keys** (brochure drawing https://www.commodore.ca/history/company/PET_Brochure/2001_keyboard.jpg):
  - Row 1: `! " # $ % ' & \ ( ) ←`. There are **no digits in the main block**.
  - Row 2: `Q W E R T Y U I O P ↑`
  - Row 3: `A S D F G H J K L :`, then `RETURN`, which is tall and spans rows 3–4.
  - Row 4: `Z X C V B N M , ; ?`
  - Row 5: `SHIFT OFF/RVS @ [ ] SPACE(2 wide) < > RUN/STOP SHIFT`
- **Keypad, 4 x 5 = 20 keys:**
  - Row 1: `CLR/HOME`, `↑↓ CRSR`, `←→ CRSR`, `INST/DEL`
  - Rows 2–4: `7 8 9 /`, `4 5 6 *`, `1 2 3 +`
  - Row 5: `0 . - =`

### Power-on (BASIC 1.0, 8K machine)
```
*** COMMODORE BASIC ***

 7167 BYTES FREE

READY.
█
```
- Upper case. The leading space before 7167 is the sign position. The cursor is a blinking solid block.
- The blank-line spacing is read from a slanted photo (https://commons.wikimedia.org/wiki/File:Commodore-pet-basic-screenshot.jpg), so medium confidence. The masswerk emulator can confirm it: https://masswerk.at/pet/v1.html
- 4K machines show `3071 BYTES FREE`. BASIC 2 machines show `### COMMODORE BASIC ###`: https://c64-wiki.com/wiki/PET_2001

---

## 7. Teletype Model 33 ASR (1963)

### Dimensions
| Item | Value | Source |
|---|---|---|
| On its stand | **55.9 W x 86.4 H x 47.0 D cm (22 x 34 x 18.5 in)**, excluding the paper holder. 34 kg (75 lb). | https://en.wikipedia.org/wiki/Teletype_Model_33 and https://pdp8online.com/asr33/asr33.shtml |
| ASR set without stand | 22 W x 8-3/8 H x 18-1/2 D in (55.9 x 21.3 x 47.0 cm), 44 lb. The body height excludes the raised printer cover, which adds about 1–1.5 in (inference). | Teletype manual 574-100-101TC §6.04: https://andrewjherbert.github.io/Elliott-900-documentation/TeleType%20Manual/Volume%201-1%20(introduction,%20Description,%20Installation,%20Removal%20of%20Units).pdf |
| Stand | 17-3/4 W x 24-1/2 H in (45.1 x 62.2 cm); only 6-1/2 in (16.5 cm) deep at the top; feet 17-3/4 in long; 12 lb | same manual |
| Stand, CHM | 18 x 24-3/8 x 17-3/4 in, "two brushed stainless steel feet" | https://www.computerhistory.org/collections/catalog/102735303 |

### Case shapes
Reference photos: https://commons.wikimedia.org/wiki/File:Teletype-IMG_7287.jpg and https://commons.wikimedia.org/wiki/File:TTY33ASR.jpg
- **Stand:** a thin, deep-set sheet-metal slab, only 16.5 cm deep, under the rear half of the machine.
  - The bottom corners have arched notches (an inverted U).
  - It stands on **two flat brushed-steel bars** running front to back, which stick out well forward.
  - A translucent **chad box** hangs under the tape-punch end, on the left.
- **Main cover:** one-piece moulded plastic.
  - The front fascia is a long **brushed-aluminium strip**, about 7.5 cm tall, engraved with spaced capitals `T E L E T Y P E`.
  - At the right end of the strip is a round **LOCAL / LINE / OFF knob**, with OFF at the top.
- **Keyboard:** in a recessed well at the left-centre of the deck, sloped about 10°.
- **Printer hood:** behind the keyboard. A box with a rounded front top edge and a dark tinted window over the platen. Paper exits at the top rear.
  - The **Teletype logo** is on the front-left of the hood.
- **Right third:** a flat deck that sweeps down to the right side and back in a **large convex radius**. In side view the rear right of the cover is a quarter-round bulge.
- **ASR tape unit, left end:**
  - **Reader** at the front left, with a START/STOP/FREE lever: https://en.wikipedia.org/wiki/Teletype_Model_33
  - **Punch** behind it, on a raised block with buttons `REL.`, `B.SP.`, `ON`, `OFF`.
  - Tape supply roll at the rear left. 1 in wide tape.
- **Paper:** 8.5 in wide roll, friction feed (manual §3.15).
- **Optional copyholder:** a plate on two posts behind the machine.

### Colours (est., Commons photos; studio lighting)
| Part | Hex |
|---|---|
| Upper cover and hood | `#E9DDB8`, cream-beige |
| Cover in shade | `#C9B992` |
| Stand | `#A39A80`, warmer greige |
| Keycaps | `#7C7E84`, grey cylinders |
| Space bar | pale grey `#C8C6C0` |
| Nameplate | `#B8B4AA`, brushed aluminium |
| Feet | `#C8C8C8` |
| Logo | `#202020` |
| Paper tape | yellow `#E8D27A` or pink `#E8B4B8` |

Colours varied: serial number 600,000 was painted red, white and blue (Wikipedia, above).

### Print format
- 10 characters/s (110 baud), **upper case only**, 72 columns at 10 characters/inch, 6 lines/inch, black ribbon, 64-character typewheel. Sources: manual §3.15–3.16; https://en.wikipedia.org/wiki/Teletype_Model_33

### Keyboard
- 4 rows plus the space bar, with **tall cylindrical keys**; modifiers are wider cylinders: https://kbd.news/Teletype-Model-33-1274.html
- Bit-paired layout: https://en.wikipedia.org/wiki/Bit-paired_keyboard
- Layout from https://commons.wikimedia.org/wiki/File:Mappa_Teletype_ASR-33.jpg, checked against the photos:
  - **Row 1:** `1! 2" 3# 4$ 5% 6& 7' 8( 9) 0 :* -= HERE-IS`. Some units have BACK SP in the last place.
  - **Row 2:** `ESC(ALT MODE) Q W E R T Y U I O P LINE-FEED RETURN`
  - **Row 3:** `CTRL A S D F G H J K L ;+ RUB-OUT`, a gap, then `REPT BREAK`
  - **Row 4:** `SHIFT Z X C V B N M ,< .> /? SHIFT`
- About 53 keys (counted from the layout; not a manufacturer figure). Small control-function legends (X-ON, WRU, BELL, TAPE…) are printed above the letters.

### Idle
- No display. When on, the motor hums with "a slight rattle". The bell rings on BEL, and WRU triggers the answer-back drum (Wikipedia).
- The idle image: paper with the last printed line, the carriage parked at the left margin.

---

## 8. IBM Model M, part 1391401 (101-key Enhanced Keyboard, US)

### Dimensions
- **49.2 W x 21.0 D x 3.0 H cm (19.37 x 8.27 x 1.2 in)** with feet folded; 5.8 cm (2.28 in) at the back with feet out. This is the family figure: https://deskthority.net/wiki/IBM_Enhanced_Keyboard
- Weight about 2.0–2.5 kg (family): https://en.wikipedia.org/wiki/Model_M_keyboard

### Case shapes
Reference photo: https://commons.wikimedia.org/wiki/File:Model_M_1391401_keyboard.jpg (CC0)
- Upper and lower plastic shells over a heavy steel backplate (Wikipedia, above).
- The top is a **flat, slightly inclined bezel**. A wide band above the keys carries the oval **IBM badge** at the **upper left**.
- The keys sit in **one recessed well with stepped inner walls**. The groups are separated by raised dividers: Esc / F1–F4 / F5–F8 / F9–F12 / PrtSc-ScrLk-Pause / LED window, and below them the main block / navigation 2 x 3 with an inverted-T of arrows / keypad.
- The **LED window** is at the top right, above the keypad: a dark-grey label panel reading `Num Lock` `Caps Lock` `Scroll Lock`, with three small LEDs (green in most photos; the colour is not documented).
- The front edge is a plain rounded lip. Single-setting flip-out rear feet: https://sharktastica.co.uk/kb?id=1391401
- Grey coiled, detachable cable with an SDL connector at the keyboard end (same source).

### Colours (est., CC0 photo; IBM name "Pearl White")
| Part | Hex |
|---|---|
| Case | `#D8D1C6` |
| Alpha keys and space | `#E6E2D7` |
| Modifiers: Esc, F-keys, Tab, Caps, Shift, Ctrl, Alt, Enter, Backspace, PrtSc group, Ins/Home/PgUp/Del/End/PgDn, arrows, keypad Num Lock and / * - + Enter | `#A9A49B` |
| Keypad digits | light |
| Legends | `#2B2B2B` |
| LED label panel | `#7D7567` |
| Badge | silver-grey oval with grey lettering until about 1992, blue lettering from about 1993 (https://deskthority.net/wiki/IBM_Enhanced_Keyboard) |

### Layout
- 101 keys, ANSI US: https://sharktastica.co.uk/kb?id=1391401
- Rows:
  - F-row: `Esc`, gap, `F1–F4`, `F5–F8`, `F9–F12`, then `Print Screen` `Scroll Lock` `Pause`
  - 5 main rows
  - Navigation: 2 x 3 block, then an inverted-T of arrows
  - 17-key keypad with tall `+` and `Enter` and a double-width `0`
- PBT keycaps with dye-sublimated legends; two-piece caps over buckling springs (same source).

---

## Free 3D models found

Licences were read from the Sketchfab API (`api.sketchfab.com/v3/models/<uid>`) on 2026-11-19. Licences on other sites were not verified, because those sites block automated fetches.

| Machine | Model | Licence | Notes |
|---|---|---|---|
| ADM-3A | "ADM-3A" by christek13: https://sketchfab.com/3d-models/ae573294ed9c47cba040b6b35bc155df | CC BY, downloadable | 50k faces |
| ADM-3A-like | "Old Terminal" by dylanheyes: https://sketchfab.com/3d-models/54a885e3660f40a9b3bf959373037f14 | CC BY, downloadable | "inspired by" the ADM-3A |
| IBM 3278 | "IBM 3278 terminal" by maxdragon: https://sketchfab.com/3d-models/b0470478089a4462afb4d5c4dd827b22 | CC BY, downloadable | low-poly, 3.4k faces |
| IBM 3277 | same author: https://sketchfab.com/3d-models/68d92f0653be47119142e4b14c2715e0 | CC BY, downloadable | the predecessor |
| PET 2001 | "Commodore PET 2001" by denisstephane: https://sketchfab.com/3d-models/9513e7c2386346daa10eb80aafe335c5 | CC BY, downloadable | 242k faces, detailed |
| PET | SeanNicolas: https://sketchfab.com/3d-models/53ed8fb628ac44589fa49e812ed87695 | CC BY | 294 faces, PS1-style |
| PET | museudocomputador: https://sketchfab.com/3d-models/fb1e5a04ef4644f98219e1d5d52ab073 | CC BY | variant unchecked |
| PET | linus1178: https://sketchfab.com/3d-models/996e37b793244ad3b2744965c56add03 | CC BY | variant unchecked |
| PET mini | Thingiverse 3784817, "Mini Commodore PET (Chiclet keyboard)": https://www.thingiverse.com/thing:3784817 | CC BY-NC per a mirror (unverified) | printable miniature |
| Model M | "IBM Model M Keyboard" by timblewee: https://sketchfab.com/3d-models/63aec0874c184b53becb74b792588e69 | CC BY, downloadable | 65k faces |
| Model M SSK | snacksthecat: https://sketchfab.com/3d-models/37589428db2e4604a3a9919d00148396 | CC BY, downloadable | photogrammetry; the space-saving variant, not the 1391401 |
| VT102-like | "Vintage Terminal" by NoMoreFeelings: https://sketchfab.com/3d-models/847c174b86e24d868d25217ca2297886 | CC BY, downloadable | "inspired by" the VT102, which shares the VT100 case |
| VT100 | mellydeeis (Editorial, not downloadable) and dr.badass2142 (Standard/paid): https://sketchfab.com/3d-models/88cd3fc78d9b4cceb67cfd3f0497fc5a | not free | for visual reference only |
| VT220 | dr.badass2142: https://sketchfab.com/3d-models/830cb4eed93747119ac297168cd774c2 | not downloadable | paid versions on RenderHub/CGTrader |
| Tek 4014, ASR-33 | none found on Sketchfab, Printables, Thingiverse or GrabCAD | – | ASR-33 chad box only: https://www.thingiverse.com/thing:3353088 (licence unverified) |

---

## Least certain items
1. **All colour hex values.** They come from photos of aged units, so lighting and yellowing affect them. The ADM-3A base blue and the PET blue trim are pure guesses by eye.
2. **Depths and angles marked "est."** These include the VT100 screen tunnel depth, the ADM-3A screen-face lean, the Tek 4014 keyboard tilt, and the PET deck slope.
3. **Phosphor P-numbers.**
   - Documented: VT100 = P4 (DEC), ADM-3A = P4 (LSI maintenance manual).
   - Not documented: 3278 green (P39 guessed), VT220 green/amber, Tek 4014 (P1 inferred from Tektronix patents), PET white.
4. **Disputed figures.**
   - Tek 4014: 43.5 in / 150 lb (catalog) vs 41.15 in / 80 lb (Wikipedia).
   - 3278 weight: 80 lb vs 40 lb.
   - ADM-3A key count: 59 in the spec vs 57 caps in the manual drawing.
5. **3278 OIA glyphs,** read from an OCR'd scan, and the exact PET boot-screen blank-line spacing.
6. **Key counts** for the ASR-33 (about 53, counted by hand) and the Tek 4014 (not found).
