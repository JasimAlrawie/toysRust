#!/bin/sh
# Compiles PowerToys' own Keyboard Manager engine (from the reference clone) and records what it does with random keys:
#   . ./env.sh && sh oracle/keyboard/build.sh > tests/data/keyboard_random.txt
set -e
root=$(cd "$(dirname "$0")/../.." && pwd)
src=${POWERTOYS:-$root/PowerToys}/src
kbm=$src/modules/keyboardmanager
out=$root/target/oracle-keyboard
mkdir -p "$out/common/interop" "$out/common/utils"
cd "$out"
cp "$kbm"/common/Helpers.cpp "$kbm"/common/Shortcut.cpp "$kbm"/KeyboardManagerEngineLibrary/State.cpp "$kbm"/KeyboardManagerEngineTest/MockedInput.cpp .
# These need WinRT, and the shim has the part that matters.
for f in common/interop/keyboard_layout.h common/utils/process_path.h common/utils/json.h trace.h; do echo > "$f"; done
# The functions that fill the tables, without the JSON.
{ echo '#include <keyboardmanager/common/MappingConfiguration.h>'; echo '#include <keyboardmanager/common/Helpers.h>'
  sed -n '/std::wstring NormalizeApplicationName/,/^    }/p' "$kbm/common/MappingConfiguration.cpp"
  sed -n '/^\/\/ Function to add a new OS level shortcut remapping/,/^bool MappingConfiguration::LoadSingleKeyRemaps/p' "$kbm/common/MappingConfiguration.cpp" | sed '$d'; } > Mapping.cpp
# The handlers, without the program launcher and with our fixes of what crashes or leaves keys pressed (see engine.rs):
perl -0pe '
  sub fix { my ($from, $to) = @_; my $i = index $_, $from; die "not found: $from" if $i < 0; substr($_, $i, length $from) = $to }
  s/\r//g; s/^#include [^\n]*\n//mg; s/^using namespace [^\n]*\n//mg;
  s/    namespace ProgramLauncher\n.*?\n    \}\n//s or die;
  s/    std::wstring URL_encode.*?(?=    void ResetAllOtherStartedChords)//s or die;
  s/    struct handle_data.*?(?=    \/\/ Function to handle an os-level shortcut remap\n)//s or die;
  s/if \(isRunProgram\)\n.*?else if \(remapToShortcut\)/if (remapToShortcut)/s or die;
  # Text and a second modifier: it read the text as a key.
  fix("else if (std::get<DWORD>(it->second.targetShortcut) != CommonSharedConstants::VK_DISABLED)\n                        {\n                            // If it is not", "else if (remapToKey && std::get<DWORD>(it->second.targetShortcut) != CommonSharedConstants::VK_DISABLED)\n                        {\n                            // If it is not");
  # Going from one shortcut to another whose target is not a shortcut nor a key that can be pressed.
  fix("!newRemappingIter->first.HasChord())", "!newRemappingIter->first.HasChord() && (newRemappingIter->second.targetShortcut.index() == 1 || newRemappingIter->second.RemapToKey() && std::get<0>(newRemappingIter->second.targetShortcut) != CommonSharedConstants::VK_DISABLED))");
  # In that case the new one was never marked as pressed if its target was a key, and forgot which modifiers were held.
  fix("Shortcut from = std::get<Shortcut>(it->second.targetShortcut);", "Shortcut from = std::get<Shortcut>(it->second.targetShortcut); newRemapping.isShortcutInvoked = true; newRemapping.modifierKeysInvoked = it->second.modifierKeysInvoked;");
  fix("DWORD to = std::get<0>(newRemapping.targetShortcut);", "DWORD to = Helpers::FilterArtificialKeys(std::get<0>(newRemapping.targetShortcut));");
  # The key held at the end of a chord is the second one.
  s/static_cast<WORD>\(it->first\.GetActionKey\(\)\), 0, /static_cast<WORD>(it->first.HasChord() ? it->first.GetSecondKey() : it->first.GetActionKey()), 0, /g == 2 or die;
  $_ = "#include <keyboardmanager/KeyboardManagerEngineLibrary/KeyboardEventHandlers.h>\n#include <keyboardmanager/common/Helpers.h>\n#include <keyboardmanager/common/InputInterface.h>\n#include <common/interop/shared_constants.h>\n$_";
' "$kbm/KeyboardManagerEngineLibrary/KeyboardEventHandlers.cpp" > Handlers.cpp
clang++ -std=c++23 -O1 -w -fms-extensions -include "$root/oracle/keyboard/shim/pch.h" -I "$root/oracle/keyboard/shim" -I . -I "$src/modules" -I "$src" -I "$kbm/KeyboardManagerEngineTest" -I "$kbm/common" -I "$kbm/KeyboardManagerEngineLibrary" \
  "$root/oracle/keyboard/main.cpp" ./*.cpp -static -luser32 -lshlwapi -o keyboard.exe >&2
./keyboard.exe
