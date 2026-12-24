#!/bin/sh
# Speaks the ad and mixes it with a jingle into ../media/ad.ogg. Needs docker and ffmpeg.
set -e
here=$(cd "$(dirname "$0")" && pwd); work=$(mktemp -d)
printf "Твой высокий шанс, на [[bVlS'oj]] хлам! Хлам дро\314\201п! Открой кейс, и получи\314\201, ничего\314\201! Хлам дро\314\201п!" > "$work/text"
docker run --rm -v "$work:/o" alpine:3.25.1 sh -c 'apk add -q espeak-ng && espeak-ng -v ru -x -s 160 -p 62 -a 170 -f /o/text -w /o/voice.wav; chmod 666 /o/voice.wav'
ffmpeg -v error -y -i "$work/voice.wav" \
  -f lavfi -i "aevalsrc='0.20*sgn(sin(2*PI*t*(523*lt(mod(t,0.6),0.15)+659*between(mod(t,0.6),0.15,0.3)+784*between(mod(t,0.6),0.3,0.45)+1047*gte(mod(t,0.6),0.45))))*exp(-6*mod(t,0.15))':s=44100:d=1.2" \
  -f lavfi -i "aevalsrc='0.06*sgn(sin(2*PI*t*(262+130*gte(mod(t,0.5),0.25))))*exp(-9*mod(t,0.25))+0.04*(random(0)-0.5)*exp(-30*mod(t+0.125,0.25))':s=44100:d=12" \
  -filter_complex "[0]aresample=44100,adelay=1000,volume=1.2,apad=pad_dur=0.4[v];[1]aresample=44100[j];[v][j][2]amix=inputs=3:duration=first:normalize=0,alimiter=limit=0.8:level=0[o]" \
  -map "[o]" -ac 1 -c:a libvorbis -q:a 3 -map_metadata -1 "$here/../media/ad.ogg"
rm -r "$work"
