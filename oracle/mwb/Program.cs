// The other side of the wire, built from PowerToys' own files.
//   dotnet run -p:PowerToys=DIR -- vectors ../../tests/data/mwb.json
//   dotnet run -p:PowerToys=DIR -- serve PORT KEY     (used by tests/mwb.rs)
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using MouseWithoutBorders.Core;

namespace MouseWithoutBorders.Core
{
    internal static class Logger
    {
        internal static void LogDebug(string s) { }
    }

    internal static class Common
    {
        internal static byte[] GetBytes(string s) => Encoding.ASCII.GetBytes(s);

        internal static string GetString(byte[] b) => Encoding.ASCII.GetString(b);
    }
}

namespace MouseWithoutBorders.Class
{
    internal static class PairingKeyCodec
    {
        internal static bool IsEncryptedValue(string v) => v.StartsWith("mwb-dpapi:", StringComparison.OrdinalIgnoreCase);
    }
}

internal sealed class Tee(Stream inner, MemoryStream written) : Stream
{
    public override bool CanRead => true;

    public override bool CanWrite => true;

    public override bool CanSeek => false;

    public override long Length => 0;

    public override long Position { get => 0; set { } }

    public override int Read(byte[] b, int o, int c) => inner.Read(b, o, c);

    public override void Write(byte[] b, int o, int c)
    {
        written.Write(b, o, c);
        inner.Write(b, o, c);
    }

    public override void Flush() => inner.Flush();

    public override long Seek(long o, SeekOrigin s) => 0;

    public override void SetLength(long v) { }
}

internal static class Program
{
    private static uint magic;

    // SocketStuff.WriteMessageFrame, which drags too much in to be compiled here.
    private static byte[] Frame(DATA d)
    {
        byte[] bytes = d.Bytes;
        bytes[3] = (byte)((magic >> 24) & 0xFF);
        bytes[2] = (byte)((magic >> 16) & 0xFF);
        bytes[1] = 0;
        for (int i = 2; i < Package.PACKAGE_SIZE; i++)
        {
            bytes[1] = (byte)(bytes[1] + bytes[i]);
        }

        return bytes;
    }

    private static DATA Read(Stream s)
    {
        byte[] buf = new byte[64];
        s.ReadExactly(buf, 0, 32);
        buf[3] = buf[2] = buf[1] = 0;
        var d = new DATA(buf);
        if (d.IsBigPackage)
        {
            s.ReadExactly(buf, 32, 32);
            d.Bytes = buf;
        }

        return d;
    }

    private static DATA Make(PackageType type, int id, uint src, uint des, Action<DATA> fill = null)
    {
        var d = new DATA { Type = type, Id = id, Src = (ID)src, Des = (ID)des };
        fill?.Invoke(d);
        return d;
    }

    private static void Vectors(string path)
    {
        const string key = "abcdEFGH1234~!@#";
        magic = Encryption.Get24BitHash(key);
        var magics = new Dictionary<string, uint>();
        foreach (string k in new[] { key, "Zk3#Zk3#Zk3#Zk3#", "a key longer than thirty two characters, cut there" })
        {
            magics[k] = Encryption.Get24BitHash(k);
        }

        var packets = new Dictionary<string, DATA>
        {
            ["mouse"] = Make(PackageType.Mouse, 5, 0x01020304, 0x7A000001, d => { d.Md.X = 65535; d.Md.Y = -100007; d.Md.WheelDelta = -120; d.Md.dwFlags = 0x020A; }),
            ["keyboard"] = Make(PackageType.Keyboard, 6, 11, 255, d => { d.DateTime = 0x0102030405060708; d.Kd.wVk = 0x41; d.Kd.dwFlags = 0x81; }),
            ["handshake"] = Make(PackageType.Handshake, 0, 42, 0, d => d.MachineName = "DESKTOP-RUST"),
            ["heartbeat_ex"] = Make(PackageType.Heartbeat_ex, 7, 42, 255, d => d.MachineName = "PC-2"),
            ["next_machine"] = Make(PackageType.NextMachine, 8, 42, 9, d => { d.Md.X = 100; d.Md.Y = 200; d.Md.WheelDelta = 77; }),
            ["matrix"] = Make(PackageType.Matrix | PackageType.MatrixSwapFlag | PackageType.MatrixTwoRowFlag, 9, 3, 255, d => d.MachineName = "THIRD"),
            ["clipboard_ask"] = Make(PackageType.ClipboardAsk, 10, 42, 9, d => { d.PostAction = ClipboardPostAction.Desktop; d.MachineName = "PC-2"; }),
        };

        // A real session of AuthenticatedStream over loopback, keeping what each side wrote.
        var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        var sent = new MemoryStream();
        var answered = new MemoryStream();
        byte[] message = Frame(packets["handshake"]);
        byte[] big = new byte[40000];
        new Random(1).NextBytes(big);
        var server = Task.Run(() =>
        {
            using var socket = listener.AcceptTcpClient();
            using var channel = AuthenticatedStream.Open(new Tee(socket.GetStream(), answered), false, false, key);
            channel.ReadExactly(new byte[message.Length + big.Length]);
            channel.Write(Encoding.ASCII.GetBytes("welcome"));
            channel.CompleteWriting();
        });
        using (var client = new TcpClient())
        {
            client.Connect((IPEndPoint)listener.LocalEndpoint);
            using var channel = AuthenticatedStream.Open(new Tee(client.GetStream(), sent), true, false, key);
            channel.Write(message);
            channel.Write(big);
            channel.CompleteWriting();
            channel.ReadExactly(new byte[7]);
            server.Wait();
        }

        listener.Stop();
        var vectors = new
        {
            key,
            magics,
            packets = packets.ToDictionary(p => p.Key, p => Convert.ToHexString(p.Value.Bytes)),
            frames = packets.ToDictionary(p => p.Key, p => Convert.ToHexString(Frame(p.Value))),
            stream = new { client = Convert.ToHexString(sent.ToArray()), server = Convert.ToHexString(answered.ToArray()), big = Convert.ToHexString(big) },
        };
        File.WriteAllText(path, JsonSerializer.Serialize(vectors, new JsonSerializerOptions { WriteIndented = true }) + "\n");
    }

    private static void Serve(int port, string key)
    {
        magic = Encryption.Get24BitHash(key);
        var listener = new TcpListener(IPAddress.Loopback, port);
        listener.Start();
        Console.WriteLine("ready");
        using var socket = listener.AcceptTcpClient();
        using var channel = AuthenticatedStream.Open(socket.GetStream(), false, false, key);
        DATA hello = Read(channel);
        channel.Write(Frame(Make(PackageType.Handshake, 0, 7777, 0, d => d.MachineName = "CSHARP")));
        DATA mouse = Read(channel);
        Console.WriteLine($"{hello.Type} {(uint)hello.Src} {hello.MachineName} | {mouse.Type} {mouse.Md.X} {mouse.Md.Y} {mouse.Md.dwFlags}");
        channel.Write(Frame(Make(PackageType.Keyboard, 2, 7777, (uint)mouse.Src, d => { d.Kd.wVk = 65; d.Kd.dwFlags = 128; })));
        channel.Flush();
    }

    private static void Main(string[] args)
    {
        if (args[0] == "vectors")
        {
            Vectors(args[1]);
        }
        else
        {
            Serve(int.Parse(args[1]), args[2]);
        }
    }
}
