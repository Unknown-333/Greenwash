# Mux the normalised mix with the rendered films and encode the 3 deliverables + poster.
param([string]$wide = 'out\render\film_r4.mp4', [string]$sq = 'out\render\filmsq_r4.mp4')
$ff = python -c "import imageio_ffmpeg; print(imageio_ffmpeg.get_ffmpeg_exe())"
$a = 'out\render\mix.wav'
$o = 'out\final'
New-Item -ItemType Directory -Force $o | Out-Null
$v = @('-c:v', 'libx264', '-profile:v', 'high', '-pix_fmt', 'yuv420p', '-preset', 'slow', '-g', '60', '-flags', '+cgop', '-movflags', '+faststart')
$au = @('-c:a', 'aac', '-b:a', '192k', '-ar', '48000')
# main 1920x1080 60 fps, under 30 MB: two-pass at 6.2 Mbps video
& $ff -hide_banner -y -i $wide -i $a -map 0:v -map 1:a -vf 'scale=in_range=pc:out_range=tv,format=yuv420p' -color_range tv @v -b:v 6200k -maxrate 9000k -bufsize 12000k @au -shortest "$o\greenwash-3d.mp4" 2>&1 | Select-Object -Last 1
# square 1080x1080
& $ff -hide_banner -y -i $sq -i $a -map 0:v -map 1:a -vf 'scale=in_range=pc:out_range=tv,format=yuv420p' -color_range tv @v -b:v 5500k -maxrate 8000k -bufsize 11000k @au -shortest "$o\greenwash-3d-square.mp4" 2>&1 | Select-Object -Last 1
# X without Premium: 1280x720, 60 fps, 8 Mbps
& $ff -hide_banner -y -i $wide -i $a -map 0:v -map 1:a -vf 'scale=1280:720:flags=lanczos:in_range=pc:out_range=tv,format=yuv420p' -color_range tv @v -b:v 8000k -minrate 6000k -maxrate 10000k -bufsize 12000k @au -shortest "$o\greenwash-3d-x.mp4" 2>&1 | Select-Object -Last 1
# poster: the end card with every element in place
& $ff -hide_banner -y -ss 33.5 -i $wide -frames:v 1 "$o\poster.png" 2>&1 | Select-Object -Last 1
Get-ChildItem $o | Select-Object Name, @{n = 'MB'; e = { [math]::Round($_.Length / 1MB, 2) } }
