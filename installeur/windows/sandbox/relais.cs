// Relais inverse pour le parcours des guides (parcours_guides.ps1) : la Sandbox ne peut pas joindre le serveur publié
// par Docker sur l'hôte (le pare-feu de l'hôte bloque Docker sur les réseaux publics, et on ne touche pas au pare-feu
// de Guillaume). C'est donc l'hôte qui sort vers la Sandbox : un canal de contrôle, puis une connexion de données par
// client. Dans la Sandbox, 127.0.0.1:<local> mène au serveur de l'hôte, octet pour octet (SSH de bout en bout : le
// relais ne voit que du chiffré, et l'empreinte du serveur se vérifie comme d'habitude).
// Compilé par PowerShell 5.1 (Add-Type) des deux côtés.
using System.Net;
using System.Net.Sockets;
using System.Threading.Tasks;

public static class Relais
{
    static async Task Pompe(TcpClient de, TcpClient vers)
    {
        try { await de.GetStream().CopyToAsync(vers.GetStream()); } catch { }
        try { vers.Client.Shutdown(SocketShutdown.Send); } catch { }
    }

    static async Task Paire(TcpClient a, TcpClient b)
    {
        await Task.WhenAll(Pompe(a, b), Pompe(b, a));
        a.Close();
        b.Close();
    }

    /// Dans la Sandbox : attend l'hôte sur <controle>, puis, pour chaque client de 127.0.0.1:<local>, demande une
    /// connexion de données à l'hôte (un octet sur le contrôle) et relie les deux.
    public static void CoteSandbox(int controle, int donnees, int local)
    {
        var lc = new TcpListener(IPAddress.Any, controle); lc.Start();
        var ld = new TcpListener(IPAddress.Any, donnees); ld.Start();
        var ll = new TcpListener(IPAddress.Loopback, local); ll.Start();
        var ctl = lc.AcceptTcpClient();
        var cs = ctl.GetStream();
        while (true)
        {
            var client = ll.AcceptTcpClient();
            cs.WriteByte(1);
            cs.Flush();
            var d = ld.AcceptTcpClient();
            var _ = Paire(client, d);
        }
    }

    /// Sur l'hôte : se connecte au contrôle de la Sandbox ; à chaque octet reçu, ouvre une connexion de données vers
    /// la Sandbox et une vers le serveur (127.0.0.1:<serveur>), et les relie. S'arrête quand la Sandbox s'éteint.
    public static void CoteHote(string sandbox, int controle, int donnees, int serveur)
    {
        var ctl = new TcpClient(sandbox, controle);
        var cs = ctl.GetStream();
        while (cs.ReadByte() == 1)
        {
            var d = new TcpClient(sandbox, donnees);
            var s = new TcpClient("127.0.0.1", serveur);
            var _ = Paire(d, s);
        }
    }
}
