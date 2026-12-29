# Promo videos

Source of the three launch videos, built with [Remotion](https://www.remotion.dev/). The finished files are on the [promo-videos release](https://github.com/Unknown-333/Greenwash/releases/tag/promo-videos). Nothing here is part of the greenwash tool.

| Folder | Look | Sound | Final encode |
|---|---|---|---|
| `clean` | Product launch | `tools/score.py` | `tools/encode.ps1` |
| `A` | Flat comic and pixel art | `scripts/score.py` | `scripts/finish.ps1` |
| `B` | 3D comic | `audio/score.py` | `tools/deliver.ps1` |

In a folder, run `npm ci`, then `npx remotion studio` to preview. Rendering needs Node.js and Python with NumPy and `imageio-ffmpeg`. The sound files are not stored: run the sound script first.

Open fixes are listed in [docs/NEXT.md](../docs/NEXT.md). The fonts are open fonts; their licences are next to them.
