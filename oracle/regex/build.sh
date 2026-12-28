#!/bin/sh
# Records what libc++'s std::wregex answers to random expressions:
#   . ./env.sh && sh oracle/regex/build.sh > tests/data/regex.tsv
# PowerRename uses MSVC's one, which needs Visual Studio. Both follow ECMAScript; main.cpp repeats
# the replace loop of MSVC, the part where they differ.
set -e
root=$(cd "$(dirname "$0")/../.." && pwd)
out=$root/target/oracle-regex
mkdir -p "$out"
clang++ -std=c++23 -O1 -static "$root/oracle/regex/main.cpp" -o "$out/regex.exe" >&2
"$out/regex.exe"
