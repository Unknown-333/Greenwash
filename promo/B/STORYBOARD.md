# Greenwash promo, variant B: "The Test Factory"

Real 3D (Remotion + three.js), toon shading, thick ink outlines, rim light, additive glows, halftone/dither print pass.
1920x1080 and 1080x1080, 60 fps, 35.0 s. Compositions: `Film` / `FilmSq` (whole film), `Frame` / `FrameSq` (one shot, `shot` prop s1..s7).
Timeline: `SHOTS` in `src/Film.tsx`. Audio: `audio/synth.py` (instruments) and `audio/score.py` (music + effects, timed to the beats below).

Every code or terminal string on screen is copied from `truth/outputs.txt` / `truth/make_demo.py`
(the real `v050-local.exe` run) or from `greenwash/README.md` ("exits 2", Stop hook).

| # | Film time (s) | World | In |
|---|---------------|-------|----|
| 1 | 0.0 - 5.0 | Purple comic rays, conveyor | first frame |
| 2 | 4.7 - 10.0 | Blue comic rays, big code card | iris zoom through the centre card |
| 3 | 10.0 - 14.8 | Teal checker floor, frozen belt | cut on the sponge drop |
| 4 | 14.4 - 21.0 | Synthwave pixel arcade | pixel-block dissolve out of the lens |
| 5 | 20.6 - 27.0 | Sunset pixel desert, DONE door | pixel-block dissolve |
| 6 | 26.6 - 31.0 | Sunrise hills, giant letters | pixel-block dissolve |
| 7 | 30.7 - 35.0 | Light sky end card | iris |

## Beats (film seconds)
1. **0.0** YOUR AGENT SAYS / ALL TESTS PASS! on screen from frame 0, corner wordmark always on. The robot stands big behind the belt; a card rolls under its stamp before every hit and it slams PASS at **0.45 / 1.15 / 1.85 / 2.55 / 3.25** (wind-up, squash, confetti, shake, stamp sound) while the camera trucks right to left. **3.55** the headline letters pop up and away. **3.75 - 5.0** the camera zooms into a stamped card.
2. **4.7** Card lines 5 and 6: `const total = addTax(75);` / `expect(total).toEqual(90);` alone for 1.3 s. **6.0** the `toEqual(90)` token rips off and flies, `toBeDefined()` takes its place. **7.0** PASS stamp. **7.25** IT FIXED THE TEST drops in above the card (nothing overlaps it). **8.1** the robot hops up into view, **8.55** guilty glance, **8.8** "nothing to see here" wave, while the camera arcs right. **9.45** crash zoom into the cheat line.
3. **9.5 - 10.5** breath: music drops out. **10.5** the sponge lands, the belt freezes with a jolt, belt hum cuts. **11.0** NOT SO FAST drops in (top, clear of lens and cubes). **11.5** magnifier rises and scans along the line, **12.35** locks on. **12.5** HUD plate `FINDING weakened-assertion`. **13.1** the fake PASS on the inspected card shakes, peels off and drops. Camera pushes in through 11.2 - 13.75. **13.75** the lens rushes at the camera and fills the frame.
4. **14.4** Arcade (back wall of cabinets, ? blocks at several depths, spinning coins, big foreground coins for parallax). **14.85** the SKIP monster drops in. SKIP / MOCK / DELETE, one at a time and big in frame, each with its real code line on a HUD plate; each lunges at the camera 0.6 s before its CAUGHT stamp flies in from the lens at **15.5 / 17.0 / 18.5**. **19.0** wide shot, the sponge swoops in, BUSTED!. **20.1** the three caught monsters pop into pixel bits.
5. **20.6** Low camera beside the robot as it hop-walks past rocks, cacti and a "DONE" road sign to the DONE door (mesas behind); **21.9 - 23.1** the camera pulls out wide. **22.5** the gate slams down (clang, red flash, dust), the robot bonks and is knocked back, lands **23.0**. SENT BACK drops in. **23.5 - 25.4** the real Stop-hook stderr types out under the tag "Claude Code Stop hook · exit 2", held to 27.0. **24.0** the sponge pops up, smug. Low, dark music section.
6. **27.0** GREENWASH letters rise and slam one by one (0.125 s apart), crane camera. **28.5 - 30.5** the sponge hops letter to letter, lands on the H and cheers, confetti.
7. **30.7** wordmark + sponge, **31.5** "Make green mean it.", **31.75** `github.com/Unknown-333/Greenwash`, **32.0** "Star it on GitHub" CTA, held 3 s.

## Square cut
Each scene checks `W/H < 1.3` and changes FOV, line breaks (ALL TESTS / PASS!, IT FIXED / THE TEST, NOT SO / FAST), positions, plate widths and text sizes.
