#!/bin/sh
# Compiles PowerToys' own Light Switch scheduler (from the reference clone) and records its answers:
#   . ./env.sh && sh oracle/light_switch/build.sh > tests/data/light_switch.jsonl
set -e
root=$(cd "$(dirname "$0")/../.." && pwd)
powertoys=${POWERTOYS:-$root/PowerToys}
src=$powertoys/src/modules/LightSwitch
out=$root/target/oracle-light-switch
mkdir -p "$out"
# Copied so that their quoted includes find our shims instead of the original headers.
for f in LightSwitchStateManager.cpp LightSwitchStateManager.h LightSwitchSettings.h ThemeScheduler.cpp ThemeScheduler.h LightSwitchUtils.h; do cp "$src/LightSwitchService/$f" "$out/"; done
{ echo '#include "LightSwitchSettings.h"'; sed -n '/^bool HasSameEffectiveLightSwitchSettings/,/^}/p' "$src/LightSwitchService/LightSwitchSettings.cpp"; } > "$out/same.cpp"
shim=$root/oracle/light_switch/shim
clang++ -std=c++23 -O1 -w -fms-extensions -DUNICODE -D_UNICODE -include "$shim/pch.h" -I "$shim" -I "$out" -I "$src/LightSwitchLib" -I "$powertoys/src" \
  "$root/oracle/light_switch/main.cpp" "$out"/*.cpp -static -o "$out/light.exe" >&2
"$out/light.exe"
