#!/bin/sh
# Compiles PowerToys' own zone code (from the reference clone) and records its answers:
#   . ./env.sh && sh oracle/zones/build.sh > tests/data/zones.jsonl
set -e
root=$(cd "$(dirname "$0")/../.." && pwd)
lib=$root/PowerToys/src/modules/fancyzones/FancyZonesLib
out=$root/target/oracle-zones
mkdir -p "$out"
# Copied so that their quoted includes find our pch.h instead of the original one.
for f in Layout LayoutConfigurator Zone util FancyZonesDataTypes; do cp "$lib/$f.cpp" "$out/"; done
clang++ -std=c++23 -O1 -w -fms-extensions -I "$root/oracle/zones/shim" -I "$lib/.." -I "$lib" -I "$root/PowerToys/src" \
  "$root/oracle/zones/main.cpp" "$out"/*.cpp -static -luuid -lole32 -lgdi32 -luser32 -o "$out/zones.exe" >&2
"$out/zones.exe"
