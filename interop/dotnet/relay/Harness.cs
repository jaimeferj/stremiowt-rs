namespace StremioWT
{
    // Program.cs names these two; the relay never gets there.
    static class Invite { internal static object Parse(string text) => null; }
    static class TestMode { internal static bool Active => true; }

    // relay.dll [port] [lan]: says "port N", then answers each line of stdin with one line:
    //   host ID      whose messages count as the host's   → ok
    //   admin on|off host controls                        → ok
    //   answers PORT what Relay.Answers says of that port → True or False
    // crates/wt-relay/examples/relay.rs does the same with the Rust relay.
    static partial class Program
    {
        static async Task<int> Main(string[] args)
        {
            Config["telemetry"] = false;
            if (NetworkInterface.GetAllNetworkInterfaces().Any(i => i.Name != "lo"))
            {
                Console.Error.WriteLine("There is a network here. Run this through interop/relay.sh.");
                return 2;
            }
            var relay = new Relay();
            Console.WriteLine("port " + relay.Start(args.Length > 0 ? int.Parse(args[0]) : 0, lan: args.Contains("lan")));
            for (string line; (line = Console.ReadLine()) != null;)
            {
                var (command, value) = (line.Split(' ')[0], line.Substring(line.IndexOf(' ') + 1));
                switch (command)
                {
                    case "host": relay.HostId = value; Console.WriteLine("ok"); break;
                    case "admin": relay.AdminOn = value == "on"; Console.WriteLine("ok"); break;
                    case "answers": Console.WriteLine(await Relay.Answers(int.Parse(value))); break;
                    default: Console.WriteLine("unknown command"); break;
                }
            }
            return 0;
        }
    }
}
