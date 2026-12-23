#!/bin/bash
# A full dictation on Linux: speaks into a virtual microphone, holds right Ctrl,
# and checks that the text arrives in another app's text box. Usage: e2e-linux.sh <tazyy> <data folder>
set -euo pipefail
app="$1"; export TAZYY_DATA="$2"
out="$(mktemp -d)"
trap 'cat "$out/app.log" || true; kill $(jobs -p) 2>/dev/null || true' EXIT

pulseaudio --start --exit-idle-time=-1
pactl load-module module-null-sink sink_name=mic >/dev/null
pactl set-default-sink mic
pactl set-default-source mic.monitor
printf 'pcm.!default pulse\nctl.!default pulse\n' > "$HOME/.asoundrc"
espeak-ng -s 140 -w "$out/clip.wav" "Send the parcel to the office tomorrow morning."

openbox & sleep 1
"$app" > "$out/app.log" 2>&1 &
sleep "${TAZYY_LOAD_SECONDS:-60}"
xdotool search --name '^tazyy$' getwindowname %@ || true

zenity --entry --title=target > "$out/typed" & box=$!
sleep 3
xdotool search --name '^target$' windowactivate --sync || true
echo "in front: $(xdotool getactivewindow getwindowname)"
xdotool keydown Control_R
sleep 1
paplay "$out/clip.wav"
sleep 1
xdotool keyup Control_R
sleep 20
xdotool key Return
wait "$box" || true
echo "typed: $(cat "$out/typed")"
grep -qi 'tomorrow' "$out/typed"
