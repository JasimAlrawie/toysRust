# Turns the regular part of PowerToys' KeyboardManagerEngineTest (C++) into tests/data/keyboard_manager.txt:
#   perl oracle/keyboard/tests.pl PowerToys/src/modules/keyboardmanager/KeyboardManagerEngineTest > tests/data/keyboard_manager.txt
# Tests with statements it does not know are named on stderr; they are ported by hand in src/modules/keyboard_manager/tests.rs.
use strict;
my $dir = shift;
my %vk = (LWIN=>0x5B, RWIN=>0x5C, CONTROL=>0x11, LCONTROL=>0xA2, RCONTROL=>0xA3, MENU=>0x12, LMENU=>0xA4, RMENU=>0xA5,
    SHIFT=>0x10, LSHIFT=>0xA0, RSHIFT=>0xA1, CAPITAL=>0x14, BACK=>8, TAB=>9, IME_ON=>0x16, IME_OFF=>0x1A, DISABLED=>0x100, WIN_BOTH=>0x104,
    DOWN=>0x28, UP=>0x26, LEFT=>0x25, RIGHT=>0x27, HOME=>0x24, RETURN=>0x0D, ESCAPE=>0x1B, F10=>0x79, DELETE=>0x2E, NUMLOCK=>0x90);
my %handler = (HandleOSLevelShortcutRemapEvent=>'global', HandleAppSpecificShortcutRemapEvent=>'app', HandleSingleKeyRemapEvent=>'single',
    HandleSingleKeyAloneRemapEvent=>'alone', HandleSingleKeyToTextRemapEvent=>'text');
my $S = 'KeyboardManagerConstants::KEYBOARDMANAGER_SUPPRESS_FLAG';
for my $file (qw(SingleKeyRemappingTests OSLevelShortcutRemappingTests AppSpecificShortcutRemappingTests)) {
    open my $f, '<', "$dir/$file.cpp" or die $!;
    local $/; my $text = <$f>;
    $text =~ s/\r//g; $text =~ s{//[^\n]*}{}g;
    my @parts = split /TEST_METHOD(?=_INITIALIZE\(| \()/, $text;
    my ($handler, %fixed, $class);
    for my $part (@parts) {
        if ($part =~ /^_INITIALIZE/) { $part =~ /KeyboardEventHandlers::(\w+)/; $handler = $handler{$1} or die $1; next }
        $part =~ /^ \((\w+)\)\s*\{(.*)/s or next;
        my ($name, $body) = ($1, $2);
        $body =~ s/\n        \}\n.*//s;
        my (%sc, %in, %num, @out, $bad);
        my $code = sub { my $c = shift; $c =~ s/^\(DWORD\)|^\(WORD\)|CommonSharedConstants:://g; $c =~ s/^\(DWORD\)//;
            return $num{$c} if exists $num{$c};
            return sprintf '%X', hex $1 if $c =~ /^0x([0-9A-Fa-f]+)$/; return sprintf '%X', ord $1 if $c =~ /^'(.)'$/;
            return sprintf '%X', $vk{$1} if $c =~ /^VK_(\w+)$/ && exists $vk{$1}; $bad .= " code[$c]"; 0 };
        my $target = sub { my $t = shift; exists $sc{$t} ? (@{$sc{$t}} ? join '+', @{$sc{$t}} : 'none') : $code->($t) };
        $_ = $body;
        while (/\S/) {
            s/^\s+//;
            if (s/^Shortcut (\w+);//) { $sc{$1} = [] }
            elsif (s/^WORD (\w+) = ([^;]+);//) { $num{$1} = $code->($2) }
            elsif (s/^(\w+)\.SetKey\(([^;]+)\);//) { push @{$sc{$1}}, $code->($2) }
            elsif (s/^std::vector<INPUT> (\w+)\{(.*?)\};//s) {
                my ($n, $l) = ($1, $2); my @k;
                push @k, $code->($1) . ($2 ? '^' : '') while $l =~ /\.wVk = ([^,\s]+)(, \.dwFlags = KEYEVENTF_KEYUP)? \}/g;
                $bad .= " input[$l]" if $l =~ /ExtraInfo/ or !@k; $in{$n} = "@k" }
            elsif (s/^mockedInputHandler\.SendVirtualInput\((\w+)\);//) { push @out, "keys $in{$1}" }
            elsif (s/^testState\.AddOSLevelShortcut\((\w+), ([^;]+)\);//) { push @out, "global ".$target->($1)." ".$target->($2) }
            elsif (s/^testState\.AddAppSpecificShortcut\(testApp(\d), (\w+), ([^;]+)\);//) { push @out, "app testprocess$1.exe ".$target->($2)." ".$target->($3) }
            elsif (s/^testState\.AddSingleKeyRemap\(([^,]+), ([^;]+)\);//) { push @out, "single ".$code->($1)." ".$target->($2) }
            elsif (s/^testState\.AddSingleKeyAloneRemap\(([^,]+), ([^;]+)\);//) { push @out, "alone ".$code->($1)." ".$target->($2) }
            elsif (s/^testState\.AddSingleKeyToTextRemap\(([^,]+), L"(\w+)"\);//) { push @out, "text ".$code->($1)." $2" }
            elsif (s/^mockedInputHandler\.SetKeyboardState\((\w+), true\);//) { push @out, "hold ".$code->($1) }
            elsif (s/^mockedInputHandler\.SetForegroundProcess\(testApp(\d)\);//) { push @out, "foreground testprocess$1.exe" }
            elsif (s/^KeyboardEventHandlers::PromotePendingAloneKeysToCombination\(mockedInputHandler, testState\);//) { push @out, 'click' }
            elsif (s/^CountImeOnInjections\(\);//) { push @out, 'count key 16' }
            elsif (s/^mockedInputHandler\.SetSendVirtualInputTestHandler\(\[(?:this)?\]\(LowlevelKeyboardEvent\*(?: \w+)?\) \{(.*?)\}\);//s) {
                my $c = $1; $c =~ s/\s+/ /g; $c =~ s/[{}] //g; $c =~ s/^ | $//g; $c =~ s/ return true; else return false;$//; 
                $c =~ s/^Assert::AreNotEqual\([^;]*;//; $c =~ s/^ //;
                if ($c =~ /^if \(data->lParam->dwExtraInfo == \Q$S\E\)$/) { push @out, 'count suppress' }
                elsif ($c =~ /^if \(data->lParam->vkCode == KeyboardManagerConstants::DUMMY_KEY && mockedInputHandler\.GetVirtualKeyState\((\w+)\)\)$/) { push @out, 'count dummywith '.$code->($1) }
                elsif ($c =~ /^return data->lParam->vkCode == (\w+)( \|\| data->lParam->vkCode == (\w+))?;$/) { push @out, 'count key '.$code->($1).($3 ? ' '.$code->($3) : '') }
                elsif ($c =~ /isModifier && keyEvent->wParam == WM_KEYDOWN/) { push @out, 'count modifierdown' }
                elsif ($c eq 'return true;') { push @out, 'count all' }
                else { $bad .= " count[$c]" } }
            elsif (s/^mockedInputHandler\.SetSendVirtualInputShouldFail\(\[\]\(const std::vector<INPUT>& inputs\) \{(.*?)\}\);//s) {
                my $c = $1; push @out, $c =~ /KEYEVENTF_KEYUP/ ? 'fail down' : $c =~ /wVk == (VK_\w+)/ ? 'fail key '.$code->($1) : 'fail all' }
            elsif (s/^mockedInputHandler\.SetSendVirtualInputShouldFail\(nullptr\);//) { push @out, 'fail none' }
            elsif (s/^Assert::AreEqual\((true|false), mockedInputHandler\.GetVirtualKeyState\((\w+)\)\);// ? (($a, $b) = ($1, $2)) : s/^Assert::AreEqual\(mockedInputHandler\.GetVirtualKeyState\((\w+)\), (true|false)\);// && (($b, $a) = ($1, $2))) {
                push @out, ($a eq 'true' ? 'down ' : 'up ').$code->($b) }
            elsif (s/^Assert::AreEqual\((\d+), mockedInputHandler\.GetSendVirtualInputCallCount\(\)\);//) { push @out, "counted $1" }
            elsif (s/^Assert::AreEqual\((true|false), testState\.osLevelShortcutReMap\[(\w+)\]\.(isShortcutInvoked|isOriginalActionKeyPressed)\);//) { push @out, ($3 eq 'isShortcutInvoked' ? 'invoked ' : 'action ').$target->($2)." $1" }
            elsif (s/^Assert::AreEqual\(testApp(\d), testState\.GetActivatedApp\(\)\);//) { push @out, "active testprocess$1.exe" }
            elsif (s/^Assert::AreEqual\(std::wstring\(KeyboardManagerConstants::NoActivatedApp\), testState\.GetActivatedApp\(\)\);//) { push @out, 'active none' }
            elsif (s/^for \(int i = 0; i < (\d+); i\+\+\)\s*\{(.*?)\n            \}//s) { $_ = $2 x $1 . $_ }
            else { /^([^\n]*)/; $bad .= " statement[$1]"; last }
        }
        if ($bad) { print STDERR "$name:$bad\n"; next }
        # Joins consecutive checks
        my @j; for (@out) {
            my ($what, $keys) = split / /, $_, 2; if ($what =~ /^(?:down|up)\z/ && @j && $j[-1] =~ /^$what /) { $j[-1] .= " $keys" } else { push @j, $_ } }
        print "test $handler $name\n", map { "$_\n" } @j;
    }
}
