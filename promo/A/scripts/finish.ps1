# Mux the normalized mix into the renders and build the deliverables in out\final.
# Usage (from folder A): powershell -File scripts\finish.ps1
$ErrorActionPreference = "Stop"
$ff = "npx"
$mix = "out/audio/mix.wav"
$aud = @("-c:a", "aac", "-b:a", "192k", "-ar", "48000")
$vid = @("-c:v", "libx264", "-profile:v", "high", "-pix_fmt", "yuv420p", "-flags", "+cgop", "-g", "60", "-movflags", "+faststart")

# 16:9 master: copy the video stream, add audio
& $ff remotion ffmpeg -y -hide_banner -loglevel error -i out/draft/master-full.mp4 -i $mix -map 0:v -map 1:a -c:v copy @aud -shortest -movflags +faststart out/final/greenwash-comic.mp4

# X copy: 1280x720 at 6 Mbps
& $ff remotion ffmpeg -y -hide_banner -loglevel error -i out/draft/master-full.mp4 -i $mix -map 0:v -map 1:a -vf "scale=1280:720:flags=lanczos" @vid -b:v 6M -minrate 5M -maxrate 7M -bufsize 12M @aud -shortest out/final/greenwash-comic-x.mp4

# square: copy the video stream, add audio
if (Test-Path out/draft/square-full.mp4) {
  & $ff remotion ffmpeg -y -hide_banner -loglevel error -i out/draft/square-full.mp4 -i $mix -map 0:v -map 1:a -c:v copy @aud -shortest -movflags +faststart out/final/greenwash-comic-square.mp4
}
Get-ChildItem out/final | Select-Object Name, @{n = "MB"; e = { [math]::Round($_.Length / 1MB, 2) } }
