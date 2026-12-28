#!/bin/sh
# Compiles PowerToys' own Cursor Wrap code (from the reference clone) and records its answers:
#   . ./env.sh && sh oracle/wrap/build.sh > tests/data/wrap.jsonl
set -e
root=$(cd "$(dirname "$0")/../.." && pwd)
lib=${POWERTOYS:-$root/PowerToys}/src/modules/MouseUtils/CursorWrap
out=$root/target/oracle-wrap
mkdir -p "$out/a/b/c" "$out/common/logger"
# Copied so that their quoted includes find our pch.h and logger instead of the original ones.
cp "$lib"/MonitorTopology.* "$lib"/CursorWrapCore.* "$root/oracle/wrap/main.cpp" "$root/oracle/wrap/pch.h" "$out/a/b/c/"
echo '#pragma once
struct Logger { template<class... A> static void info(A&&...) {} template<class... A> static void warn(A&&...) {} template<class... A> static void trace(A&&...) {} };' > "$out/common/logger/logger.h"
clang++ -std=c++23 -O1 -w "$out"/a/b/c/*.cpp -static -luser32 -o "$out/wrap.exe" >&2
"$out/wrap.exe"
