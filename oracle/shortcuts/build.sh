#!/bin/sh
# Rebuilds tests/data/shortcuts.jsonl and shortcuts_index.yml with the original search and index of
# Shortcut Guide. Needs the .NET 10 SDK and PowerToys' sources next to this repository, or in $POWERTOYS.
set -e
cd "$(dirname "$0")"
root=$(cd ../.. && pwd)
# The SDK would otherwise send usage data and add a certificate to the user's store.
export DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1 DOTNET_GENERATE_ASPNET_CERTIFICATE=false
export DOTNET_CLI_WORKLOAD_UPDATE_NOTIFY_DISABLE=1
export POWERTOYS="${POWERTOYS:-$root/PowerToys}"
out="$root/target/oracle-shortcuts"
data="$out/manifests"
rm -rf "$data"
mkdir -p "$data"
cp "$POWERTOYS"/src/modules/ShortcutGuide/ShortcutGuide.Ui/Assets/ShortcutGuide/Manifests/*.yml "$data"
dotnet run --project Oracle.csproj --disable-build-servers --artifacts-path "$out/build" -- "$data" > "$root/tests/data/shortcuts.jsonl"
cp "$data/index.yml" "$root/tests/data/shortcuts_index.yml"
