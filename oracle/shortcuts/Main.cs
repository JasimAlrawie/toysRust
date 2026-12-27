// Asks the original code: writes the index of a folder of manifests, and prints searches with their answer.
using System.Globalization;
using System.Text;
using System.Text.Json;
using ShortcutGuide.Helpers;
using ShortcutGuide.IndexYmlGenerator;
using ShortcutGuide.Models;

CultureInfo.CurrentCulture = new CultureInfo("en-US");
Console.OutputEncoding = new UTF8Encoding(false);
Console.Out.NewLine = "\n";
string folder = args[0];
ManifestIndexGenerator.CreateIndexYmlFile(folder);

var random = new Random(7);
string[] names = Directory.GetFiles(folder, "*.yml").Order(StringComparer.Ordinal)
    .SelectMany(File.ReadLines).Select(l => l.Trim().TrimStart('-').Trim())
    .Where(l => l.StartsWith("Name:")).Select(l => l[5..].Trim(' ', '"', '\'')).Where(n => n.Length > 0).Distinct().ToArray();
string[] keys = ["A", "k", "7", "37", "40", "112", "13", "Left", "Back", "<Left>", "<Up>", "<ArrowUD>", "<ArrowLR>", "<Arrow>", "<Enter>",
    "<Backspace>", "<LessThan>", "<Escape>", "<TASKBAR1-9>", "<Page Down>", "<Office>", "+", "F5"];
string[] words = ["win", "windows", "ctrl", "control", "shift", "alt", "arrow", "left", "num", "esc", "back", "enter", "page", "off", "f5", "vk", "ventana", "é"];

for (int i = 0; i < 2500; i++)
{
    string name = names[random.Next(names.Length)];
    string? description = random.Next(3) == 0 ? names[random.Next(names.Length)] : null;
    var chords = Enumerable.Range(0, random.Next(3)).Select(_ => new ShortcutDescription(
        random.Next(2) == 0, random.Next(2) == 0, random.Next(2) == 0, random.Next(2) == 0,
        Enumerable.Range(0, random.Next(3)).Select(_ => keys[random.Next(keys.Length)]).ToArray())).ToArray();
    string from = random.Next(4) == 0 ? names[random.Next(names.Length)] : description ?? name;
    string query = random.Next(6) switch
    {
        // Some of the letters, in order.
        0 or 1 or 2 => Some(from, 1 + random.Next(4)),
        3 => from.Substring(random.Next(from.Length)),
        4 => words[random.Next(words.Length)] + (random.Next(2) == 0 ? "" : " " + words[random.Next(words.Length)]),
        _ => words[random.Next(words.Length)] + " " + keys[random.Next(keys.Length)],
    };
    bool found = ShortcutSearchMatcher.Matches(new ShortcutEntry(name, description, false, chords), query);
    var c = chords.Select(d => new object[] { d.Win, d.Ctrl, d.Alt, d.Shift, d.Keys });
    Console.WriteLine(JsonSerializer.Serialize(new object?[] { name, description, c, query, found }));
}

string Some(string text, int rarity)
{
    var kept = new StringBuilder();
    foreach (char c in text)
    {
        if (c == ' ' ? random.Next(2) == 0 : random.Next(4) >= rarity)
        {
            kept.Append(random.Next(2) == 0 ? c : char.ToUpperInvariant(c));
        }
    }

    return kept.ToString();
}

namespace Microsoft.PowerToys.Settings.UI.Library.Utilities
{
    public static class Helper
    {
        public static string GetKeyName(uint key) => $"VK {key}";
    }
}
