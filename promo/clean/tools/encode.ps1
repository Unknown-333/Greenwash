# Final encodes: H.264 High, yuv420p (limited range, BT.709), closed 1 s GOP, AAC-LC 192 kb/s from the mastered score.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$ff = Join-Path $root 'node_modules\@remotion\compositor-win32-x64-msvc\ffmpeg.exe'
$wav = Join-Path $root 'public\score.wav'
$fin = Join-Path $root 'out\final'
New-Item -ItemType Directory -Force $fin | Out-Null
$cv = 'scale=in_range=pc:out_range=tv:in_color_matrix=bt601:out_color_matrix=bt709'
$common = @('-c:v', 'libx264', '-profile:v', 'high', '-preset', 'slow', '-pix_fmt', 'yuv420p', '-color_range', 'tv',
  '-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709', '-g', '60', '-keyint_min', '60',
  '-sc_threshold', '0', '-flags', '+cgop', '-c:a', 'aac', '-profile:a', 'aac_low', '-b:a', '192k', '-ar', '48000', '-movflags', '+faststart')
function Enc($src, $vf, $rate, $out) {
  & $ff -hide_banner -loglevel error -y -i (Join-Path $root $src) -i $wav -map 0:v -map 1:a -vf $vf @rate @common (Join-Path $fin $out)
  if ($LASTEXITCODE -ne 0) { throw "ffmpeg failed for $out" }
}
Enc 'out\master.mp4' $cv @('-crf', '19') 'greenwash-launch.mp4'
Enc 'out\master.mp4' "$cv,scale=1280:720:flags=lanczos" @('-b:v', '8M', '-maxrate', '10M', '-bufsize', '16M') 'greenwash-launch-x.mp4'
Enc 'out\square_master.mp4' $cv @('-crf', '19') 'greenwash-launch-square.mp4'
Get-ChildItem $fin -Filter *.mp4 | Select-Object Name, Length
