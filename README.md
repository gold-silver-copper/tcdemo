# TERMINAL COLLECTIVE

A demoscene-style promo for the Terminal Collective: the terminals, oldest
first, in a computer science lab at night, each lit by its own screen, to a
dark synth score with a chip heart. A Teletype prints the title; the tubes
follow in the order they came; all of them together; the last one switched
off. It runs 2:17, 80 bars at 140 bpm, every cut on a four-bar phrase. Text
on screen is the name (printed, typed, run in BASIC), each machine's year and
name small in the bottom left as it first appears, and the end card with the
collective's YouTube and GitHub.

    cargo run --release                                    # play it (Esc quits)
    cargo run --release -- --shot vt100                    # one shot (--shots lists them)
    cargo run --release -- --wav score.wav                 # the score as a WAV file
    cargo build --release && movies/render-video.sh movies/terminal.film out.mp4   # a 1080p60 video (needs ffmpeg)

Left and right skip shots (the score keeps its own time), F hides the
captions, Escape quits. The raymarch runs at half the window's size; set
`FILM_SCALE=1` for full (0.25 to 1).

Files:

    movies/terminal.film   the running order: shots, bars, captions
    film/                  the demo: the stage (src/stage.rs), the machines, the lab,
                           the scenes, the screens' text and the shaders (src/terminal/),
                           the score (src/chip.rs, src/voices.rs)
    engine/                window (the window and its loop), gpu (wgpu), seed (randomness)
    audio/                 dsp, play (the sound card, WAV), instruments, song, mixer (the sequencer)

Everything is Rust and WGSL, with no asset files: the machines are signed
distance fields, the font is 5 x 9 dots in the source, the music is
synthesised. The engine and audio crates come from gameta, a larger
workspace of games this demo was made in.

## Running order

The shot list and camera moves follow a director's audit of the earlier cut
(every shot framed on its machine from its first frame, moves slow and
landing on the phrase, shot sizes and angles varied, transitions rationed).

| Bars | Shot | Camera | Score | Cut out |
|---|---|---|---|---|
| 8 | **Teletype ASR-33** prints TERMINAL COLLECTIVE as a banner of `#`, a row on the beat | close on the paper, easing back to the machine | the bell's hook, music box, the Teletype's clatter and bell | cut |
| 4 | **Teletype**, whole (1963) | low three-quarter, the shelf over its shoulder | the pulse before the beat, the acid line | cut |
| 8 | **Tektronix 4014** (1974): the first tube comes on; the surface plot drawn line by line | slow push in from its right to its face | the groove, chip arpeggios; a CRT degaussing | cut |
| 8 | **ADM-3A** (1976): `CAT MEMBERS`, the collective's members | its clamshell in profile, then close on its face | second progression, saw pluck, counter-melody | ASCII cells |
| 8 | **IBM 3278** (1977), on a wooden box of books: a grift program that prints the name in letters seven rows tall, run, the screen repainted with it | low sideways track, its keyboard soft in front | breakdown: pads, bell, the drums away, a roll | cut (on the drop) |
| 8 | **VT100** (1978): logged in; then the name typed in big letters | low hero from the left; then a macro on the glass sliding with the cursor | the peak: breakbeats, theme an octave up in thirds | ASCII cells |
| 8 | **PET 2001-N** (1979): BASIC, `10 PRINT "TERMINAL COLLECTIVE ";`, RUN on bar 6 | high over its deck, craning down to the screen | the groove, the theme on a crushed 6-bit pulse | glitch |
| 8 | **VT220** (1983): VT220 OK, then grift at its prompt: the members, `map`, `for-each`, a `vau!` | sharp on the LK201's keys, focus pulling to the amber glass | the theme, the band in full | cut |
| 4 | **Model M** (1985) in macro, keys going down on the sixteenths | skimming the letter keys, lit amber | stuttered snares, key clicks | glitch |
| 12 | **The collective**: every machine in the order met, the Teletype and the Tek at the desk's end | one track past them all, then a pull back | finale with the choir | ASCII cells |
| 4 | **End**: the VT100: the name, youtube.com/@TerminalCollectiveOrg, github.com/terminalcollective, the cursor | square on, close | outro; the tube's power-down | the tube off to a dot |

## The machines

All eight are modelled from the documents and photos in
[`film/src/terminal/REFERENCES.md`](film/src/terminal/REFERENCES.md):
dimensions from the manufacturers' manuals, case shapes and colours from
photos, keyboard layouts key by key, phosphors and boot screens as
documented.

| Machine | Modelled | Screen |
|---|---|---|
| DEC VT100 (1978) + keyboard | 45.7 x 36.8 x 36.2 cm monitor, the dark bezel panel over its left 70% wrapping over the top, the deep tunnel, the cream right panel with the black "digital VT100" badge, the undercut its keyboard tucks into; the keyboard's dark caps with cream legends, SET-UP, the seven-lamp strip, PF1-PF4 keypad | P4 white, 80 x 24 |
| DEC VT220 (1983) + LK201 | rounded-square bezel on a body tapering to the neck, tilted 15 degrees on its base, badge and power lamp; the LK201's light and grey key groups, editing keypad, Help/Do | P3 amber, 80 x 24 |
| Lear Siegler ADM-3A (1976) | the clamshell: low deck, concave fillet up to the leaning face, quarter-round hump at the back, blue base pan, LSI nameplate, contrast knob; the arrows on H J K L | P4 white |
| IBM 3278 (1977) + beam-spring keyboard | display head (standing here on a low wooden box of books instead of its plinth), black bezel panel in a pearl rim, red rocker, blue toggles; the keyboard's control blocks either side of cream alphas | green, 80 x 24 + status line |
| Tektronix 4014 (1974) | the hood with the 19" storage tube, keyboard shelf, pedestal, sled bars; TEKTRONIX on the hood | P1 green, stored vectors on a faint flood |
| Commodore PET 2001-N (1979) | black plinth, sloping deck with the full-size keyboard across it (dark caps, red and blue specials, keypad; the 2001-N dropped the first PET's chiclets and datasette), the badge strip, the trapezoid hood | white, 40 x 25 |
| Teletype Model 33 ASR (1963) | stand on steel bars, cream cover, brushed T E L E T Y P E nameplate, keyboard well with cylindrical keys, printer hood and window, canary paper, tape punch and roll | prints at 6 lines to the inch |
| IBM Model M (1391401) | pearl case, grey modifiers and pearl alphas in the stepped well, badge, the lamp window | - |

**Free 3D models.** REFERENCES.md lists the freely licensed models found
(CC BY models of the ADM-3A, IBM 3278 and 3277, PET 2001 and Model M on
Sketchfab; none free for the VT100, VT220, Tektronix 4014 or Teletype 33).
None are used: this engine raymarches signed distance fields and has no mesh
path, and building every machine the same way keeps them one look, lit and
shaded alike. Every machine is built from the measured data instead.

**Least certain** (from REFERENCES.md): every colour is sampled from photos
of aged units; some depths and angles are estimated from photos; the VT220
is shown in amber (DEC offered white, green or amber; no P-number is
documented).

## The lab

Every shot is in one room, a computer science lab about 1983, at night
(`lab()` in models.wgsl): a long wooden desk with a three-drawer pedestal
(brass pulls) and tapered legs, an articulated desk lamp whose warm light is
the key, an office chair in rust tweed on a five-star base, a window of
venetian blinds onto the night, a wooden shelf of manual binders (DEC orange,
blues, white, black), a minicomputer's rack in the corner with its front
panel's lamps blinking over magenta and violet switches, two-tone vinyl
tiles, warm grey walls with a skirting board.

## Rendering and effects

- **Raymarched SDF machines**, one shader a scene, every machine to scale.
- **Screens are real terminals**: a terminal emulator on the CPU types each
  screen's script in time with the music (a person types on the sixteenths,
  hosts print at their own rate); the grids, the 5 x 9 font and the keyboards'
  layouts go to the GPU every frame. Just-written letters glow hot.
- **CRTs**: curved glass, barrel-bent raster, scan lines, phosphor dots
  smeared along their lines, a rolling hum bar, faint snow, reflections of the
  room on the glass.
- **Light**: a lamp key with soft shadows, each screen lighting the room
  (shadowed), ambient occlusion, a glossy desk and mirror floor reflecting the
  screens (one bounce).
- **Haze and god rays**: the screen's light scattered in the air (closed-form
  in-scattering over the screen's face), and light rays streaming from it
  (radial blur of the bright pass).
- **Lens**: bloom, depth of field, chromatic fringes, film curve, vignette,
  grain.
- **Transitions** on the beat, a beat long, made by the shots themselves:
  two glitches (lines torn sideways, blocks out of place, RGB split), three
  ASCII-cell dissolves (the picture becomes characters by its light), the
  first tube's power on (from a line) and the last one's off (to a dot).
  Every other cut is plain, on a downbeat.
- **On the machines**: keys pressed to the music, a storage tube's vector plot
  drawn by its beam, a Teletype printing a banner.

## The score

`film/src/chip.rs`: an original score, low and dark dubstep with a chip heart,
140 bpm half time, A minor (Am F Dm E, and F G Em Am for the turn). It is
written note by note for the film's sections (each shot's name gives its part,
each part written for however many bars its shot lasts) and played by
gameta's sequencer (`mixer::Seq`: its room, echo, tape and limiter).

- **The wubs** (the film's own voice): two detuned saws an octave over the
  note through a low-pass that an LFO opens and shuts on the beat's divisions
  (quarters, eighths, triplets, sixteenths, in a rhythm a bar), gently
  driven, over a clean sine sub on the note itself: the chord's root an
  octave and a half under the staff (A1, F1, E1, D1). Nothing under 28 Hz
  (it is only felt as the limiter working), no tape on the mix bus.
- **The band** (gameta's instruments): the drum kit in half time, its
  breakbeat snare doubling the drop's, an 808, dark and choir pads, a glass
  bell and a music box for the hook, a saw pluck.
- **The chip voices**: a pulse-wave lead (its width swept, a glide, vibrato on
  held notes; crushed to 6 bits for the PET) and chip arpeggios, kept low.
- **The machines**: the Teletype's typebox clatter and bell while it prints,
  a CRT degaussing as the Tek comes on, the keys' clicks, the last tube's
  power-down.

## License

Licensed under either of the Apache License, Version 2.0
([LICENSE-APACHE](LICENSE-APACHE)) or the MIT license
([LICENSE-MIT](LICENSE-MIT)), at your option.
