# Writes PowerToys' Quick Accent character tables, in the order its popup shows them:
#   perl oracle/accent/chars.pl PowerToys > src/modules/quick_accent/chars.txt
use strict; use warnings;
binmode STDOUT;
open my $f, '<:raw', "$ARGV[0]/src/modules/poweraccent/PowerAccent.Common/CharacterMappings.cs" or die $!;
my $source = do { local $/; <$f> };
$source =~ s{^\s*//.*\n}{}mg;
my ($order) = $source =~ /DisplayOrder = Array\.AsReadOnly<Language>\(\s*\[(.*?)\]/s or die;
my %position;
my $n = 0;
$position{$_} = $n++ for $order =~ /Language\.(\w+)/g;
my %languages;
while ($source =~ /new\(Language\.(\w+), "[^"]*", LanguageGroup\.(\w+),(.*?)\}\)/sg) {
    my ($id, $group, $body) = ($1, $2, $3);
    my @lines;
    while ($body =~ /\[LetterKey\.(\w+)\] = \[(.*?)\]/sg) {
        my ($key, $list) = ($1, $2);
        my @chars = $list =~ /"((?:\\.|[^"\\])*)"/g;
        for (@chars) {
            s/\\u([0-9A-Fa-f]{4})/my $c = chr hex $1; utf8::encode($c); $c/ge;
            s/\\(["\\])/$1/g;
            die "$id $key: $_" if /\\|\s/;
        }
        push @lines, "$id $key @chars\n";
    }
    $languages{$id} = [$group eq 'Special', $position{$id} // die($id), \@lines];
}
die 'languages' unless keys %languages == keys %position;
print @{ $_->[2] } for sort { $a->[0] <=> $b->[0] || $a->[1] <=> $b->[1] } values %languages;
