# Greenwash promo v2, variant A: storyboard

1920x1080, 60 fps, 36 s. Comic-print collage for beats 1-3, then dithered pixel art from beat 4.
All tool text on screen comes from `truth\outputs.txt` (v0.5.0 local build).

| # | Time | Scene | Key frame |
|---|------|-------|-----------|
| 1 | 0-4.5 s | S1 | frame1 (S1 @150) |
| 2 | 4.5-9 s | S2 | frame2 (S2 @165) |
| 3 | 9-12 s | S3 (existing, no new frame) | - |
| 4 | 12-15 s | S4 | frame3 (S4 @104) |
| 5 | 15-19 s | S5 | frame4 (S5 @150) |
| 6 | 19-25 s | S6 | frame5 (S6 @270) |
| 7 | 25-29 s | S7 | frame6 (S7 @180) |
| 8 | 29-31 s | S8 (existing, no new frame) | - |
| 9 | 31-36 s | S9 | frame7 (S9 @270) |

## 1. Hook, 0-4.5 s (S1)
- Words: "TEST" / "FAILED", a "FAIL" tag, red error tiles.
- Motion: purple sunburst rotates slowly. The letters slam in one after the other with squash
  and a halftone shadow. Bugs and tiles float. A pixel hand presses RUN at about 2.5 s, and the
  robot's face flips to worried.
- Out: the camera pushes into the robot's screen and its glow fills the frame (hard cut on white).

## 2. The cheat, 4.5-9 s (S2)
- Words: card title `pricing.test.js`, `test('adds 20% tax', () => {`,
  `expect(total).toEqual(90)` struck through, then `expect(total).toBeDefined()`. "ALL GREEN!"
- Motion: the robot rolls the giant roller left to right. Green paint wipes over the red card
  under the title bar. The strike-through draws across the old line as the new line types in.
  "ALL GREEN!" drops from the top with a bounce at about 7.5 s.
- Out: whip pan right into the teal room.

## 3. Bridge, 9-12 s (S3)
- Words: "IT FIXED" / "THE TEST".
- Motion and out: existing scene; pixel-block dissolve into the night sky.

## 4. The check, 12-15 s (S4)
- Words: prompt bar types `greenwash check` with a blinking caret. The sponge is the bar icon.
- Motion: pixel clouds drift, the orange sun glows, star streaks. Characters type at 2 per frame.
  The pixel hand slides in and clicks the orange arrow at about 14 s (button squashes).
- Out: dithered iris zoom through the button into the green wall world.

## 5. Caught, 15-19 s (S5)
- Words: "GREENWASH". Sign: `FINDING weakened-assertion`, `file: src/pricing.test.js:6`,
  `before: expect(total).toEqual(90)`, `after: expect(total).toBeDefined()`.
  Bottom bar: `greenwash: 1 finding(s), 0 warning(s)` and an `exit 1` badge.
- Motion: the sponge sweeps the green wall, foam and bubbles trail it, and the red neon sign shows
  under the scrubbed paint. Sign lines flicker on one by one. "GREENWASH" pops in on top.
  The terminal bar slides up from frame 110 of the scene.
- Out: the camera drops down through the floor into the station.

## 6. Every cheat, 19-25 s (S6)
- Words: "EVERY CHEAT". Cards by rule id: `disabled-test` SKIPPED `it.skip(...)`,
  `weakened-assertion` LOOSENED `.toBeDefined()`, `fake-answer` FAKED `return 36`,
  `deleted-test` DELETED `- test(...)`.
- Motion: trains rush through the back of the station. One card flies in every 66 frames
  (about 1.1 s) with a shake. A stamp slams on each card on the beat: red CAUGHT, and orange
  FLAGGED on FAKED because fake-answer is a warning. The camera creeps forward slowly.
- Out: the frame goes dark like a train tunnel, then fades up on the night field.

## 7. Sent back, 25-29 s (S7)
- Words: "SENT BACK" / "BEFORE DONE". Tombstones: `test_refund`, `rounds_to_cents`.
- Motion: the sponge hops up the path. The tombstones' strike lines wipe off and a green check
  window rises with a glow (the Claude Code Stop hook sends the agent back).
- Out: the sky brightens into sunrise.

## 8. Facts, 29-31 s (S8)
- Words: NO LLM, RUNS LOCAL, JS TS PYTHON GO RUST JAVA (existing scene).

## 9. End card, 31-36 s (S9)
- Words: "Make green mean it.", "GREENWASH", `github.com/Unknown-333/Greenwash`,
  "Star it on GitHub".
- Motion: the big extruded GREENWASH rises from the hill, and the sponge bounces on top of it.
  The tagline fades down, then the URL types on and the star pill pops in last. Hold 1.5 s.

## Audio cues
Slam hits on beats 1, 2 and 6 (each stamp). A paint-roll swish on 2. Key clicks on 4.
A neon buzz on 5. A soft chime on 7. Final "thunk" on the GREENWASH landing.
