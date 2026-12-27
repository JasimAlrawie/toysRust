// dotnet run -c Release --project oracle/grid > tests/data/grid.jsonl
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using FancyZonesEditor;
using System.Windows.Controls;

namespace System.Windows.Controls
{
    public enum Orientation { Horizontal, Vertical }
}

namespace ManagedCommon
{
    public static class Logger { public static void LogTrace() { } }
}

namespace FancyZonesEditor.Models
{
    public class GridLayoutModel
    {
        public int Rows { get; set; }
        public int Columns { get; set; }
        public List<int> RowPercents { get; set; }
        public List<int> ColumnPercents { get; set; }
        public int[,] CellChildMap { get; set; }
    }
}

public static class Program
{
    private static object Dump(FancyZonesEditor.Models.GridLayoutModel m, GridData d) => new
    {
        rows = m.RowPercents.ToArray(),
        columns = m.ColumnPercents.ToArray(),
        map = Enumerable.Range(0, m.Rows).Select(r => Enumerable.Range(0, m.Columns).Select(c => m.CellChildMap[r, c]).ToArray()).ToArray(),
        resizers = d.Resizers.Select(z => new object[] { z.Orientation == Orientation.Horizontal, z.NegativeSideIndices, z.PositiveSideIndices }).ToArray(),
    };

    public static void Main()
    {
        var random = new Random(1);
        for (int run = 0; run < 60; run++)
        {
            var m = new FancyZonesEditor.Models.GridLayoutModel { Rows = 1, Columns = 1, RowPercents = new() { 10000 }, ColumnPercents = new() { 10000 }, CellChildMap = new int[1, 1] };
            var d = new GridData(m) { MinZoneWidth = random.Next(100, 900), MinZoneHeight = random.Next(100, 900) };
            var steps = new List<object>();
            for (int step = 0; step < 30; step++)
            {
                object[] op;
                int what = random.Next(10);
                if (what < 5 || d.Zones.Count < 2)
                {
                    int z = random.Next(d.Zones.Count);
                    var zone = d.Zones[z];
                    bool horizontal = random.Next(2) == 0;
                    int low = horizontal ? zone.Top : zone.Left, high = horizontal ? zone.Bottom : zone.Right;
                    int at = random.Next(low, high + 1);
                    // Often on an existing edge, so that resizers span several zones.
                    if (random.Next(2) == 0)
                    {
                        var edges = d.Zones.Select(o => horizontal ? o.Top : o.Left).Where(e => low < e && e < high).ToList();
                        if (edges.Count > 0) at = edges[random.Next(edges.Count)];
                    }

                    op = new object[] { "split", z, at, horizontal };
                    d.Split(z, at, horizontal ? Orientation.Horizontal : Orientation.Vertical);
                }
                else if (what < 8 && d.Resizers.Count > 0)
                {
                    int r = random.Next(d.Resizers.Count), delta = random.Next(-2000, 2001);
                    op = new object[] { "drag", r, delta };
                    d.Drag(r, delta);
                }
                else
                {
                    var indices = new List<int> { random.Next(d.Zones.Count), random.Next(d.Zones.Count) }.Distinct().ToList();
                    op = new object[] { "merge", indices, d.MergeClosureIndices(indices) };
                    d.DoMerge(d.MergeClosureIndices(indices));   // as the editor does: a set that is not closed can crash it
                }

                steps.Add(new { op, grid = Dump(m, d) });
            }

            // Magnetic snapping over the edges that are left.
            var keys = GridData.PrefixSum(m.ColumnPercents).GetRange(1, m.ColumnPercents.Count - 1);
            var snap = new MagneticSnap(keys, 1920);
            var points = Enumerable.Range(0, 40).Select(_ =>
            {
                int low = random.Next(0, 4000), high = random.Next(6000, 10001);
                double pixel = random.Next(-50, 1970);
                int result = snap.PixelToDataWithSnapping(pixel, low, high, out bool snapped);
                return new object[] { pixel, low, high, result, snapped };
            }).ToArray();
            Console.WriteLine(JsonSerializer.Serialize(new { min = new[] { d.MinZoneWidth, d.MinZoneHeight }, steps, keys, points }));
        }
    }
}
