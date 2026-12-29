# What to do next

Open work after v0.5.1, for any contributor or coding agent. All of it is optional. Read [CONTRIBUTING.md](../CONTRIBUTING.md) first.

## Code gaps

| Gap | Today |
|---|---|
| `skipif(win32)` changed to `skipif(True)` | Not flagged |
| Jest `testWithSyncEsm` wrapper | Not read (needs another file) |
| `toBeAssignableWith` changed to `toBeAssignableTo` | Silent |
| A table built in code whose text holds the old value | Cannot be checked |
| A new test that sets its local twice, with the table row kept | Gives a finding and a warning |
| `x === 1` folded into `\|\|` with `toBe(false)` | Read as looser |
| Python `assert (a and b) is True` | Split differently from other forms |
| django commit `616e8c52de` (an honest change) | Still a finding |
| django commit `a272e554b8` | The reason text is imprecise |

For each one: write a failing test, fix it, then compare the results with the v0.5.1 release on real repository history and read every result that changed.

## Promo videos

Finished videos: [promo-videos release](https://github.com/Unknown-333/Greenwash/releases/tag/promo-videos).

| Video | Source |
|---|---|
| Clean | `promo/clean` |
| Flat comic (A) | `promo/A` |
| 3D comic (B) | `promo/B` |

Known small flaws. All are optional.

| Video | Flaw |
|---|---|
| All | The sound has only been measured. Someone should listen to it |
| Clean | The sponge face fills the screen for 0.1 s in zoom transitions |
| Clean | A circle edge shows for 0.25 s; the square terminal is dense |
| A, flat comic | The sponge touches the right edge as the finding appears |
| A, flat comic | The latest square cut was not checked frame by frame |
| B, 3D comic | The new sponge hops at 23 to 27 s have no sound |
| B, 3D comic | Square cut: the robot is cut at the left edge near 21 s |

### Build and check

Each folder is a Remotion project (see its `package.json`; the storyboard is in `STORYBOARD.md`).

1. Keep a copy of the last good render before changing anything.
2. Run `npx tsc --noEmit`, then render one still, before a full render.
3. Render with a concurrency of 5 or less.
4. Sound and final encode:

| Video | Sound | Encode |
|---|---|---|
| Clean | `tools/score.py` | `tools/encode.ps1` |
| A | `scripts/score.py` | `scripts/finish.ps1` |
| B | `audio/score.py` | `tools/deliver.ps1` |

5. Take a frame every 0.5 s and look through them all. Listen to the sound. Target loudness is -14 LUFS.

### Claims in videos and posts

Every claim must be true and match the [README](../README.md):

- Never say greenwash catches every cheat.
- `fake-answer` only warns.
- Java support is a preview.
- greenwash does not run overnight by itself. It checks when the agent stops.
- Show only real tool output. No invented numbers or users.
