#!/usr/bin/env bash
# Generates the test videos of src/video/tests.rs and their reference frames into tests/videos/.
#
# Each video is 10 s of the ffmpeg test pattern testsrc2 at 30 frames/s with noise that changes in
# every frame, H.264 with AAC sound (a 1 kHz tone with a beep each second). The colour tags are set,
# so that mpv and ffmpeg convert with the same matrix (BT.709, limited range).
#
# The reference of a frame is the frame as ffmpeg decodes it from the same file, converted to RGB at
# 1920x1080 and reduced to 480x270 by averaging blocks of 4x4 pixels. The test reduces each frame it
# receives in the same way and compares the two. A reference file holds the frames one after the other
# as raw RGB bytes, 388,800 bytes per frame.
set -euo pipefail

folder="$(cd "$(dirname "$0")" && pwd)/videos"
mkdir -p "$folder"

make() {
    local name="$1" size="$2" rate="$3"
    local video="$folder/$name.mp4"
    nice -n 19 ffmpeg -hide_banner -loglevel error -y \
        -f lavfi -i "testsrc2=size=$size:rate=30,noise=alls=12:allf=t" \
        -f lavfi -i "sine=frequency=1000:beep_factor=4:sample_rate=48000" \
        -t 10 -map 0:v -map 1:a \
        -c:v libx264 -preset medium -b:v "$rate" -maxrate "$rate" -bufsize "$rate" -pix_fmt yuv420p \
        -colorspace bt709 -color_primaries bt709 -color_trc bt709 -color_range tv \
        -c:a aac -b:a 128k -ac 2 \
        -movflags +faststart "$video"
    nice -n 19 ffmpeg -hide_banner -loglevel error -y -i "$video" -an \
        -vf "scale=1920:1080:flags=bicubic:in_color_matrix=bt709:in_range=tv:out_range=pc,format=bgr0,scale=480:270:flags=area,format=rgb24" \
        -f rawvideo "$folder/$name.rgb"
    local frames
    frames=$(ffprobe -v error -select_streams v:0 -count_frames -show_entries stream=nb_read_frames -of csv=p=0 "$video")
    echo "$name.mp4: $frames frames, $(stat -c %s "$video") bytes"
}

make h264-1080p30 1920x1080 8M
make h264-2160p30 3840x2160 35M

# One second at 1920x1080 followed by one second at 1280x720 in one MPEG-TS stream.
for size in 1920x1080 1280x720; do
    nice -n 19 ffmpeg -hide_banner -loglevel error -f lavfi -i "testsrc2=size=$size:rate=30" -t 1 \
        -c:v libx264 -pix_fmt yuv420p -f mpegts -
done > "$folder/h264-resize.ts"
echo "h264-resize.ts: 1920x1080, then 1280x720"

# Four seconds of the 1080p video with its H.264 decoder configuration (avcC) overwritten: the
# sound plays, but no picture can be decoded.
nice -n 19 ffmpeg -hide_banner -loglevel error -y -i "$folder/h264-1080p30.mp4" -t 4 -c copy "$folder/h264-broken.mp4"
python3 -I - "$folder/h264-broken.mp4" <<'PYTHON'
import sys
path = sys.argv[1]
data = bytearray(open(path, "rb").read())
at = data.find(b"avcC") + 4
data[at:at + 40] = b"\xff" * 40
open(path, "wb").write(data)
PYTHON
echo "h264-broken.mp4: 4 s with an unreadable video track"
