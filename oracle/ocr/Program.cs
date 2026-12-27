// Prints random OCR results and the text PowerToys makes of them, one JSON array per line:
//   dotnet run --project oracle/ocr > tests/data/ocr.jsonl
using System.Globalization;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using PowerOCR.Core.Formatting;
using PowerOCR.Core.Models;

using var o = new StreamWriter(Console.OpenStandardOutput(), new UTF8Encoding(false)) { NewLine = "\n" };
var json = new JsonSerializerOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };
var rnd = new Random(1);
string[] tags = ["en-US", "es-ES", "ja", "zh-Hans-CN", "ZH-TW", "ar-SA", "he"];
string[] words = ["Power", "Toys", "a", "7", "2026", "3.14", "%PATH%", ".NET", ",", ".", "...", "…", "%", "!", "?)", "(", ")", "“", "”", "«", "»", "「", "」", "—", "-", "_", "&", "+", "$",
    "你", "好", "日本", "コ", "ー", "ド", "。", "、", "・", "，", "％", "ｱ", "!配置", ".配置", "Cafe\u0301", "\u0301", "ǅ", "ª", "ⓐ", "Ⅷ", "½", "٣", "שלום", "عالم", "한국", "\U00020000", "😀", "", " ", "a  b"];
for (int i = 0; i < 1200; i++)
{
    var tag = tags[rnd.Next(tags.Length)];
    // Half of them look like tables: cells near the points of a grid.
    bool grid = rnd.Next(2) == 0;
    var lines = new List<OcrLineData>();
    for (int n = rnd.Next(0, 9); n > 0; n--)
    {
        double x = grid ? rnd.Next(4) * 80 + rnd.Next(5) : rnd.Next(300), y = grid ? rnd.Next(4) * 21 + rnd.Next(4) : rnd.Next(150);
        var list = new List<OcrWordData>();
        for (int k = rnd.Next(0, 5); k > 0; k--)
        {
            double w = rnd.Next(0, 40) + rnd.Next(4) / 4.0, h = rnd.Next(4, 22);
            list.Add(new(words[rnd.Next(words.Length)], new(x, y + rnd.Next(3), w, h)));
            x += w + rnd.Next(1, 6);
        }
        var bounds = list.Count == 0 ? new OcrRect(0, 0, 0, 0) : list.Select(w => w.Bounds).Aggregate((a, b) => a.Union(b));
        lines.Add(new(string.Join(' ', list.Select(w => w.Text)), bounds, list));
    }
    var doc = new OcrDocument(lines);
    var input = lines.Select(l => new object[] { l.Text, l.Words.Select(w => new object[] { w.Text, w.Bounds.X, w.Bounds.Y, w.Bounds.Width, w.Bounds.Height }) });
    var rtl = CultureInfo.GetCultureInfo(tag).TextInfo.IsRightToLeft;
    o.WriteLine(JsonSerializer.Serialize(new object[] { tag, rtl, input, OcrTextFormatter.FormatDocument(doc, tag), OcrTextFormatter.FormatSingleLine(doc, tag), TableTextFormatter.Format(lines, tag) }, json));
}
