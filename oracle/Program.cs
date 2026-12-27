// Prints "r g b <TAB> format <TAB> output" for a spread of colors and every format parameter.
// Usage: dotnet run --project oracle [random-color count]. "*" stands for the format on the first line.
using System;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Text;
using ManagedCommon;

string[] names = "Re Gr Bl Al Cy Ma Ye Bk Hu Hn Si Sl Sb Br In Ll Va Wh Bn Lc Ca Cb Lo Oa Ob Oc Oh Xv Yv Zv Dr Dv".Split(' ');
string all = string.Join(" ", names.Select(n => "%" + n)) + " " + string.Join(" ", "bhHxXfFpis".Select(s => "%Re" + s + "|%Bl" + s + "|%Lc" + s));
string[] edge = ["%", "%%", "%R", "%Re", "%ReF%Gr", "%Rex%", "%Zz%Gr", "100%%Re", "a%Re%", "%Na", "", "%ReFF%GrF.", "%ReF", "ñ%Reé€"];
using var o = new StreamWriter(Console.OpenStandardOutput(), new UTF8Encoding(false)) { NewLine = "\n" };
var rnd = new Random(1);
int[] steps = [0, 1, 10, 11, 128, 254, 255];
o.WriteLine(all);
void Row(int r, int g, int b, string f)
{
    try
    {
        var text = ColorFormatHelper.GetStringRepresentation(Color.FromArgb(r, g, b), f);
        o.WriteLine($"{r} {g} {b}\t{(f == all ? "*" : f)}\t{text}");
    }
    catch (ArgumentOutOfRangeException)
    {
        // The original throws when the last parameter expands to nothing; there is no output to match.
        Console.Error.WriteLine($"original throws: {r} {g} {b} '{f}'");
    }
}
foreach (int r in steps) foreach (int g in steps) foreach (int b in steps) Row(r, g, b, all);
for (int i = 0, n = args.Length > 0 ? int.Parse(args[0]) : 600; i < n; i++) Row(rnd.Next(256), rnd.Next(256), rnd.Next(256), all);
foreach (var f in edge) { Row(0, 0, 0, f); Row(12, 200, 255, f); }
foreach (var n in "HEX RGB HSL HSV CMYK HSB HSI HWB NCol CIEXYZ CIELAB Oklab Oklch VEC4 Decimal".Split(' ').Append("HEX Int")) Row(18, 52, 86, ColorFormatHelper.GetDefaultFormat(n));
