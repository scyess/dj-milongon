#!/bin/sh
# Regenerates the tiny audio fixtures used by the Rust tests.
# Requires ffmpeg. Each file is 1 second of a sine tone, mono, 8 kHz, so the
# fixtures stay a few KB each. Run from anywhere:
#   sh src-tauri/tests/fixtures/make-fixtures.sh
set -eu
cd "$(dirname "$0")"

# make <output> <ffmpeg codec/format args...>
# Tags use spaces and accents on purpose, like real tango libraries.
make() {
  out=$1
  shift
  ffmpeg -y -loglevel error \
    -f lavfi -i sine=frequency=440:duration=1:sample_rate=8000 -ac 1 \
    -metadata title="Recuerdo" \
    -metadata artist="Osvaldo Pugliese" \
    -metadata album="Ausencia" \
    -metadata date="1944-05-23" \
    -metadata genre="Tango" \
    -metadata grouping="Traditional" \
    -metadata album_artist="Osvaldo Pugliese" \
    -metadata SINGER="Alberto Morán" \
    "$@" "$out"
}

make tagged.mp3 -c:a libmp3lame -b:a 8k -id3v2_version 4
make tagged.flac -c:a flac
# ffmpeg writes standard iTunes atoms (©nam, ©grp, aART...) but drops SINGER: it
# cannot write freeform ----:com.apple.iTunes: atoms. The tests add one to a
# temp copy with lofty. (-movflags use_metadata_tags would keep SINGER, but as
# QuickTime mdta keys, which real tango libraries never use.)
make tagged.m4a -c:a aac -b:a 16k
# Apple Lossless in the same container: iTunes rips are often ALAC.
make alac.m4a -c:a alac
# ffmpeg's built-in Vorbis encoder is experimental and needs stereo.
make tagged.ogg -ac 2 -c:a vorbis -strict experimental
# Raw AAC (ADTS) with an ID3v2 tag in front.
make tagged.aac -c:a aac -b:a 16k -f adts -write_id3v2 1
# A WAV whose only tags are a RIFF INFO list (no ID3v2).
make riff.wav -c:a pcm_s16le -fflags +bitexact

# No tags at all: the title must fall back to the file name.
ffmpeg -y -loglevel error -f lavfi -i sine=frequency=440:duration=1:sample_rate=8000 \
  -ac 1 -map_metadata -1 -fflags +bitexact -c:a pcm_s16le untagged.wav

# Not audio, but has an audio extension: tag reading must fail gracefully.
# A format the app reads audio from but doesn't write tags to.
ffmpeg -y -loglevel error -f lavfi -i sine=frequency=440:duration=0.2:sample_rate=8000 \
  -ac 1 -map_metadata -1 -fflags +bitexact -c:a pcm_s16be untagged.aiff

printf 'this is not audio' > corrupt.mp3
