#!/bin/sh
# Compiles PowerToys' own measuring code (from the reference clone) and records its answers:
#   . ./env.sh && sh oracle/ruler/build.sh > tests/data/ruler.jsonl
# POWERTOYS can point to the clone when it is not in the repository folder.
set -e
root=$(cd "$(dirname "$0")/../.." && pwd)
core=${POWERTOYS:-$root/PowerToys}/src/modules/MeasureTool/MeasureToolCore
out=$root/target/oracle-ruler
mkdir -p "$out"
# Copied so that their quoted includes find our pch.h instead of the original one.
for f in EdgeDetection.cpp EdgeDetection.h BGRATextureView.h Measurement.cpp Measurement.h MeasurementLogic.h constants.h; do cp "$core/$f" "$out/"; done
clang++ -std=c++23 -O1 -w -msse4.1 -fms-extensions -I "$root/oracle/ruler/shim" -I "$out" \
  "$root/oracle/ruler/main.cpp" "$out"/*.cpp -static -o "$out/ruler.exe" >&2
"$out/ruler.exe"
