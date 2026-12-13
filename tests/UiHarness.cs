using System;
using System.Collections.Generic;
using System.IO;
using System.Reflection;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using EdgeManager;

/// <summary>
/// Banc de test : rendu hors écran de chaque page (thèmes sombre et clair), des dialogues,
/// de la notification, et vérification de l'analyse des lignes de commande du redirecteur.
/// </summary>
public static class UiHarness
{
    static string Out;
    static int Failures;

    [STAThread]
    public static int Main(string[] args)
    {
        Out = args.Length > 0 ? args[0] : Path.Combine(Path.GetTempPath(), "em-ui");
        Directory.CreateDirectory(Out);
        RedirectTests();

        var app = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
        Theme.Init(app);
        Theme.Apply("dark");

        var controller = new MainController(new Settings(), false);
        var w = controller.Window;
        w.WindowStartupLocation = WindowStartupLocation.Manual;
        w.Left = -32000; w.Top = -32000;
        w.ShowActivated = false; w.ShowInTaskbar = false;
        w.Show();

        int ticks = 0;
        var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(250) };
        timer.Tick += (s, e) =>
        {
            ticks++;
            bool busy = (bool)Field(controller, "Busy");
            if ((busy || Field(controller, "Status") == null) && ticks < 160) return;
            timer.Stop();
            try
            {
                Console.WriteLine(Field(controller, "Status") == null ? "[FAIL] Aucun état chargé" : "[PASS] État chargé dans l'interface");
                SnapPages(controller, "dark");
                SnapDialogs("dark");
                SnapUndone(controller, "dark");
                Theme.Apply("light");
                SnapPages(controller, "light");
                SnapDialogs("light");
            }
            catch (Exception ex) { Failures++; Console.WriteLine("[FAIL] " + ex); }
            app.Shutdown();
        };
        timer.Start();
        app.Run();
        Console.WriteLine(Failures == 0 ? "UI : tous les tests réussis" : "UI : " + Failures + " échec(s)");
        return Failures;
    }

    static object Field(object o, string name)
    {
        return o.GetType().GetField(name, BindingFlags.NonPublic | BindingFlags.Instance).GetValue(o);
    }

    static void SnapPages(MainController c, string theme)
    {
        var show = typeof(MainController).GetMethod("ShowPage", BindingFlags.NonPublic | BindingFlags.Instance);
        string[] names = { "1-dashboard", "2-modules", "3-journal", "4-tools", "5-about" };
        for (int i = 0; i < names.Length; i++)
        {
            show.Invoke(c, new object[] { i });
            var root = (FrameworkElement)c.Window.Content;
            root.UpdateLayout();
            c.Window.Dispatcher.Invoke(() => { }, DispatcherPriority.Render);
            Save(root, Path.Combine(Out, theme + "-" + names[i] + ".png"), "Bg");
        }
        show.Invoke(c, new object[] { 0 });
    }

    // Simule un module appliqué avec Edge Manager puis défait (mise à jour de Windows) : le tableau de bord doit
    // afficher le bandeau « Réappliquer ». L'état réel est remis en place juste après la capture.
    static void SnapUndone(MainController c, string theme)
    {
        var status = (StatusModel)Field(c, "Status");
        var target = status.Modules[0];
        foreach (var m in status.Modules) if (m.Id == "Tasks") target = m;
        string state = target.State;
        bool added = !status.AppliedModules.Contains(target.Id);
        if (added) status.AppliedModules.Add(target.Id);
        target.State = "Partial";
        var render = typeof(MainController).GetMethod("RenderBanners", BindingFlags.NonPublic | BindingFlags.Instance);
        render.Invoke(c, null);
        var root = (FrameworkElement)c.Window.Content;
        root.UpdateLayout();
        c.Window.Dispatcher.Invoke(() => { }, DispatcherPriority.Render);
        Save(root, Path.Combine(Out, theme + "-8-undone.png"), "Bg");
        target.State = state;
        if (added) status.AppliedModules.Remove(target.Id);
        render.Invoke(c, null);
    }

    static void SnapDialogs(string theme)
    {
        var dlg = Dialogs.Build(null, DialogKind.Question, "Désactiver Microsoft Edge ?",
            "Les protections suivantes vont être appliquées. Tout reste réversible à l'aide de « Restaurer Edge ».",
            new List<string> { "Stratégies de groupe", "Blocage de l'exécution (avec redirection des liens)", "Raccourcis", "!Edge est ouvert : il va être fermé (les onglets non enregistrés seront perdus)." },
            new[] { new DialogButton("Annuler", "SecondaryButton", false, true), new DialogButton("Désactiver Edge", "PrimaryButton", true) }, null);
        Render(dlg, Path.Combine(Out, theme + "-6-dialog.png"));

        var notice = Redirector.BuildNotice(Redirector.NoticeType.EdgeIsDefault, "https://www.example.com/une/page");
        Render(notice, Path.Combine(Out, theme + "-7-notice.png"));
    }

    static void Render(Window w, string path)
    {
        w.WindowStartupLocation = WindowStartupLocation.Manual;
        w.Left = -32000; w.Top = -32000; w.ShowActivated = false; w.ShowInTaskbar = false;
        w.Show();
        var root = (FrameworkElement)w.Content;
        root.UpdateLayout();
        Save(root, path, "Surface");
        w.Close();
    }

    static void Save(FrameworkElement el, string path, string bgKey)
    {
        int width = (int)Math.Ceiling(el.ActualWidth), height = (int)Math.Ceiling(el.ActualHeight);
        if (width == 0 || height == 0) { Failures++; Console.WriteLine("[FAIL] Taille nulle : " + path); return; }
        var dv = new DrawingVisual();
        using (var dc = dv.RenderOpen())
        {
            dc.DrawRectangle(Theme.Brush(bgKey), null, new Rect(0, 0, width, height));
            dc.DrawRectangle(new VisualBrush(el) { Stretch = Stretch.None, AlignmentX = AlignmentX.Left, AlignmentY = AlignmentY.Top }, null, new Rect(0, 0, width, height));
        }
        var bmp = new RenderTargetBitmap(width, height, 96, 96, PixelFormats.Pbgra32);
        bmp.Render(dv);
        var enc = new PngBitmapEncoder();
        enc.Frames.Add(BitmapFrame.Create(bmp));
        using (var fs = File.Create(path)) enc.Save(fs);
        Console.WriteLine("[PASS] Rendu " + Path.GetFileName(path) + " (" + width + "x" + height + ")");
    }

    static void Check(string cmd, string engine, RedirectKind kind, string target)
    {
        var d = Redirector.Resolve(cmd, engine);
        bool ok = d.Kind == kind && (target == null || d.Target == target);
        if (!ok) Failures++;
        Console.WriteLine((ok ? "[PASS] " : "[FAIL] ") + d + (ok ? "" : "   (attendu : " + kind + " -> " + target + ")"));
    }

    static void RedirectTests()
    {
        const string exe = "\"C:\\Program Files\\Edge Manager\\EdgeManager.exe\" --edge-redirect \"C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe\" ";
        // Recherche Windows (lien microsoft-edge: encodé)
        Check(exe + "--single-argument microsoft-edge:?launchContext1=Microsoft.Windows.Search_cw5n1h2txyewy&url=https%3A%2F%2Fwww.bing.com%2Fsearch%3Fq%3Dm%C3%A9t%C3%A9o%2Bparis%26form%3DWNSGPH",
              "bing", RedirectKind.OpenUrl, "https://www.bing.com/search?q=m%C3%A9t%C3%A9o+paris&form=WNSGPH");
        Check(exe + "--single-argument microsoft-edge:?launchContext1=Microsoft.Windows.Search_cw5n1h2txyewy&url=https%3A%2F%2Fwww.bing.com%2Fsearch%3Fq%3Dm%C3%A9t%C3%A9o%2Bparis%26form%3DWNSGPH",
              "google", RedirectKind.OpenUrl, "https://www.google.com/search?q=m%C3%A9t%C3%A9o%20paris");
        Check(exe + "--single-argument microsoft-edge:?url=https%3A%2F%2Fwww.bing.com%2Fsearch%3Fq%3Dtest", "qwant", RedirectKind.OpenUrl, "https://www.qwant.com/?q=test");
        // Lien microsoft-edge: direct
        Check(exe + "--single-argument microsoft-edge:https://support.microsoft.com/fr-fr", null, RedirectKind.OpenUrl, "https://support.microsoft.com/fr-fr");
        Check(exe + "microsoft-edge:https://www.msn.com/fr-fr/meteo", null, RedirectKind.OpenUrl, "https://www.msn.com/fr-fr/meteo");
        // URL classique et arguments de profil
        Check(exe + "--profile-directory=Default https://www.helloptimizer.fr/", null, RedirectKind.OpenUrl, "https://www.helloptimizer.fr/");
        Check(exe + "--app=https://outlook.office.com/mail/", null, RedirectKind.OpenUrl, "https://outlook.office.com/mail/");
        // Lancements en arrière-plan : silencieux
        Check(exe + "--no-startup-window --win-session-start /prefetch:5", null, RedirectKind.Silent, null);
        Check(exe + "--type=renderer", null, RedirectKind.Silent, null);
        // Lancement manuel d'Edge
        Check(exe.TrimEnd(), null, RedirectKind.NoticeLaunched, null);
        Check(exe + "--profile-directory=Default", null, RedirectKind.NoticeLaunched, null);
        // Application web Edge
        Check(exe + "--profile-directory=Default --app-id=abcdefghijklmnop", null, RedirectKind.NoticeUnsupported, null);
        // Fichier local existant
        string tmp = Path.Combine(Path.GetTempPath(), "em test.pdf");
        File.WriteAllText(tmp, "x");
        Check(exe + "--single-argument " + tmp, null, RedirectKind.OpenWith, tmp);
        Check(exe + "\"" + tmp + "\"", null, RedirectKind.OpenWith, tmp);
        Check(exe + "--single-argument file:///" + tmp.Replace('\\', '/').Replace(" ", "%20"), null, RedirectKind.OpenWith, tmp);
        File.Delete(tmp);
        // Domaine nu
        Check(exe + "www.example.org", null, RedirectKind.OpenUrl, "https://www.example.org/");
        // Ligne de commande sans le chemin d'Edge en premier
        Check("EdgeManager.exe --edge-redirect https://example.com/a?b=c", null, RedirectKind.OpenUrl, "https://example.com/a?b=c");
    }
}
