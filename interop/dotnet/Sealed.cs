// Before anything of the original runs: never with a network (docs/INTEROP.md).
static class Sealed
{
    [System.Runtime.CompilerServices.ModuleInitializer]
    internal static void Check()
    {
        foreach (var i in System.Net.NetworkInformation.NetworkInterface.GetAllNetworkInterfaces())
            if (i.NetworkInterfaceType != System.Net.NetworkInformation.NetworkInterfaceType.Loopback)
            {
                System.Console.Error.WriteLine("refusing: there is a network. Use the scripts in interop/.");
                System.Environment.Exit(3);
            }
        // systemd-resolved looks up names outside for whoever asks on its file socket, which needs no network.
        if (System.IO.Directory.Exists("/run/systemd/resolve"))
        {
            System.Console.Error.WriteLine("refusing: names can be looked up outside. Use the scripts in interop/.");
            System.Environment.Exit(3);
        }
    }
}
