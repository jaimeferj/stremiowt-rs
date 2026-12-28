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
    }
}
