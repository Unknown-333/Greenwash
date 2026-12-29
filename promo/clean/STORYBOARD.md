# greenwash launch film, clean cut: storyboard

36.0 s, 1920x1080, 60 fps. Music about 120 BPM, so the beat grid is 0.5 s (30 frames); every cut sits on a beat.
Key frames: `stills/frame1.png` .. `frame7.png` (plus `frame5-buried.png`, `frame8-endcard.png`); `stills/sheet.png` puts each beside the nearest reference frame.
Scenes are Remotion compositions in `src/scenes/` (name in brackets). Every greenwash line is copied from `truth/outputs.txt` (made by `truth/run.ps1` with `v050-local.exe`); demo code is from the same run.

| # | Time (s) | Words on screen (full hold) | Picture and motion | Out (transition) | Sound |
|---|---|---|---|---|---|
| 1 | 0.0-2.5 | "Introducing" (frame 0) / "greenwash" (from 1.0) | [Intro] Frame 0 already shows "Introducing" typing on the dot ground. Sponge drops on a gravity ease at 0.4 s, lands at 0.83 s with squash and one rebound, and shoves "Introducing" left; test cards (`$ npm test`, `pricing.test.js toEqual(90)`, `it.skip`, `All tests pass / Merge`, `PASS`) burst out from the landing point with depth blur. **frame1** | cards fly out past camera; sponge hops right | soft plucks, no kick; one pop on the landing |
| 2 | 2.5-5.0 | "All tests pass." (1.6 s) / "Did they?" (1.4 s) | [DidThey] The claim types inside a violet selection box with a "Your agent" cursor. At 3.8 s the sponge slides in from the right on a line, bumps the green "greenwash" box, and "Did they?" sweeps green; box 1 tilts from the hit. Blurred PASS cards in the fore/background. **frame2** | sponge pushes the screen left: wipe into the split | beat drops at 2.5 s |
| 3 | 5.0-8.0 | "Your agent can cheat." (2.2 s) | [Split] Green headline panel left, live UI right. The sponge sits on the seam; three dark diff cards fly in with rotation and motion blur, threaded to it: Loosened `toEqual(90)` -> `toBeDefined()` (shown first, alone for 0.8 s), Skipped `it.skip('rounds to cents')`, Deleted `it('taxes a 10 dollar item')`. **frame3** | camera pushes into the top card; it becomes the terminal | steady beat, a tick per card |
| 4 | 8.0-10.0 | "Works with your agent" / Claude Code, Codex, Cursor, Copilot, Gemini CLI (plain text) | [to build] Sponge in the centre, the five names pop in as chips on beats around it (no logos), each 0.4 s apart, all held 1.0 s together. | chips fly off, sponge drops down into a window | pops on beats |
| 5 | 10.0-13.5 | real output (3.5 s, longest hold) | [Terminal] Window rises with 3D tilt; `$ greenwash check` and the report type in line by line; a green selection box frames `before/after`; a "3 finding(s)" card drops in top right; a light call-out card brings the two diff lines up at 40 px. The sponge perches on the window edge looking down. **frame4** | whip blur sideways | the breath: kick drops out from 9.5 to 10.0, back on the first FINDING line |
| 6 | 13.5-16.5 | "Cheats" (1.2 s) -> "caught." (1.5 s) | [Caught] Giant "Cheats" (470 px) is buried by 16 falling cards with real cheat patterns (`it.skip`, `xit`, `toBeDefined()`, `@pytest.mark.skip`, `retryTimes`, fake PASS cards). The word swaps under them; at 14.8 s the sponge lands on the "t" and the cards blast out, revealing green "caught.". **frame5-buried**, **frame5** | cards clear, message cards slide up | a hit per landing, a big one on "caught." |
| 7 | 16.5-21.5 | "Done. All tests pass." / "greenwash: this session weakened the test suite." / "Fixed the code. Test restored." / "greenwash: clean." / "Then you merge." | [Messages] Chat stack builds one card per beat, each with its avatar (violet agent bot, the sponge). Last card offers Review diff / Merge; a cursor labelled "You" clicks Merge at 19.0 s, the button fills with a tick and a green ripple spreads. **frame6** | sponge dives down into a laptop lid that closes | soft clicks; one real click |
| 8 | 21.5-26.5 | "Step away." (1.4 s) then clock + "It checks every stop." | [Night] Lights out. Dark ground with grain; clock runs 1:12 to 5:15 AM; the runner names greenwash reads (README list) orbit on threads; a green ring sweeps; results tick in when the agent stops: two red "sent back", one green "Tests restored. Clean stop.". Never says it runs on a schedule. **frame7** | cut to light on the beat | low-passed music, no transients |
| 9 | 26.5-29.5 | "Every test, kept honest." (from README idea; final wording TBD) | [to build] Light ground; finding-type cards (skipped, loosened, faked, deleted), one word + one code line each, 1.0 s per card, the sponge wiping each one clean. | sponge bounces to centre | beat back |
| 10 | 29.5-36.0 | "greenwash" / "Make green mean it." / "Star it on GitHub" / `github.com/Unknown-333/Greenwash` (all held 4.5 s) | [End] Sponge drops, squashes, slides left and becomes the logo; name sweeps in at 210 px; tagline types; green CTA pill springs up; URL at 56 px mono fades up; one blink. **frame8-endcard** | hold, music tail | thump on the landing, tail |

## Motion rules used in every scene
- Springs (damping 13-18) for arrivals; gravity ease-in for drops; squash 0.84-1.3 with exponential decay on every landing.
- Card speed drives motion blur (px per frame x 0.25-0.32); near-camera props carry depth blur.
- Text types with a soft leading edge that settles from the accent colour to ink (the reference's sweep).
- Dot texture drifts and shimmers in every frame, so nothing is ever static.

## Truth notes
- Diff lines and line numbers match the demo test file in `truth/run.ps1` (:6 loosened, :9 skipped, :13 deleted).
- "this session weakened the test suite." and "greenwash: clean." are verbatim stderr/stdout lines.
- The night beat says "It checks every stop." (true: the Stop hook runs when the agent stops). No schedule claim.
- Runner names are plain text from the README "Covers" line; agent names are plain text from the `init --agent` table.

## Stage 2: the film as built (src/film/Film.tsx, 36.0 s)
Order changed so frame 0 states the problem: DidThey 0-2.0, Intro 2.0-4.5, Split 4.5-7.5, Agents 7.5-10.0, Terminal 10.0-14.0, Caught 14.0-16.5, Messages 16.5-21.5, Night 21.5-25.5, Kinds 25.5-30.5, End 30.5-36.0.
Every cut is a 26-frame whip pan carried by the sponge (src/film/Driver.tsx): it winds up where the scene's sponge was, launches, and either lands on the next scene's sponge or flies out ahead of the camera.
Split shows only the real loosened line (	oEqual(90) alone 1.0 s, then 	oBeDefined() crashes in at 5.7 s). Beat 9 line is "Keep your tests honest." with Skipped / Loosened / Deleted / Silenced and their real finding names.
Score: 	ools/score.py (numpy synth, 120 BPM; breath 10.0-11.0 s, low-passed night 21.5-25.5 s), -14.0 LUFS, -1.1 dBTP. Square cut: FilmSquare (scenes switch layout through src/layout.ts).
