using System;
using System.Collections.Generic;
using System.IO;
using System.Reflection;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using EdgeManager;

/// <summary>
/// Captures réelles de l'interface pour la documentation (rendu hors écran, aucune fenêtre visible).
/// Utilisation : Capture.exe <dossier> [largeur] [hauteur]
/// </summary>
public static class Capture
{
    static string Out;
    static int Width = 1280, Height = 800;

    [STAThread]
    public static int Main(string[] args)
    {
        Out = args.Length > 0 ? args[0] : Path.Combine(Path.GetTempPath(), "em-captures");
        if (args.Length > 2) { Width = int.Parse(args[1]); Height = int.Parse(args[2]); }
        Directory.CreateDirectory(Out);

        var app = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
        Theme.Init(app);
        Theme.Apply("dark");

        var controller = new MainController(new Settings(), false);
        var w = controller.Window;
        w.Width = Width; w.Height = Height;
        w.WindowStartupLocation = WindowStartupLocation.Manual;
        w.Left = -32000; w.Top = -32000;
        w.ShowActivated = false; w.ShowInTaskbar = false;
        w.Show();

        int ticks = 0, code = 0;
        var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(250) };
        timer.Tick += (s, e) =>
        {
            ticks++;
            bool busy = (bool)Field(controller, "Busy");
            if ((busy || Field(controller, "Status") == null) && ticks < 200) return;
            timer.Stop();
            try
            {
                var status = (StatusModel)Field(controller, "Status");
                Console.WriteLine("Verdict : " + status.Overall + " / blocage : " + status.BlockMode);
                Page(controller, 0, "edge-manager-tableau-de-bord");
                Page(controller, 1, "edge-manager-modules");
                Page(controller, 3, "edge-manager-options");
                Dialog("edge-manager-confirmation");
                Notice("edge-manager-redirection");
                Theme.Apply("light");
                Page(controller, 0, "edge-manager-theme-clair");
            }
            catch (Exception ex) { code = 1; Console.WriteLine("ERREUR " + ex); }
            app.Shutdown();
        };
        timer.Start();
        app.Run();
        return code;
    }

    static object Field(object o, string name)
    {
        return o.GetType().GetField(name, BindingFlags.NonPublic | BindingFlags.Instance).GetValue(o);
    }

    static void Page(MainController c, int index, string name)
    {
        typeof(MainController).GetMethod("ShowPage", BindingFlags.NonPublic | BindingFlags.Instance).Invoke(c, new object[] { index });
        var root = (FrameworkElement)c.Window.Content;
        root.UpdateLayout();
        c.Window.Dispatcher.Invoke(() => { }, DispatcherPriority.Render);
        Save(root, name, "Bg");
    }

    static void Dialog(string name)
    {
        var dlg = Dialogs.Build(null, DialogKind.Question, "Désactiver Microsoft Edge ?",
            "Les protections suivantes vont être appliquées. Tout reste réversible à l'aide de « Restaurer Edge ».",
            new List<string> { "Stratégies de groupe", "Blocage de l'exécution (avec redirection des liens)", "Raccourcis",
                               "!Edge est ouvert : il va être fermé (les onglets non enregistrés seront perdus)." },
            new[] { new DialogButton("Annuler", "SecondaryButton", false, true), new DialogButton("Désactiver Edge", "PrimaryButton", true) }, null);
        Show(dlg, name);
    }

    static void Notice(string name)
    {
        Show(Redirector.BuildNotice(Redirector.NoticeType.Launched, null), name);
    }

    static void Show(Window w, string name)
    {
        w.WindowStartupLocation = WindowStartupLocation.Manual;
        w.Left = -32000; w.Top = -32000; w.ShowActivated = false; w.ShowInTaskbar = false;
        w.Show();
        var root = (FrameworkElement)w.Content;
        root.UpdateLayout();
        Save(root, name, "Surface");
        w.Close();
    }

    static void Save(FrameworkElement el, string name, string bgKey)
    {
        int width = (int)Math.Ceiling(el.ActualWidth), height = (int)Math.Ceiling(el.ActualHeight);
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
        string path = Path.Combine(Out, name + ".png");
        using (var fs = File.Create(path)) enc.Save(fs);
        Console.WriteLine("Capture " + name + ".png (" + width + "x" + height + ")");
    }
}
