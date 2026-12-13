using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Principal;
using System.Text;
using System.Threading;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Microsoft.Win32;

namespace EdgeManager
{
    public static class AppInfo
    {
        public const string Name = "Edge Manager";
        public const string Version = "3.1.0";
        public const string Company = "Hell Optimizer";
        public const string Website = "https://helloptimizer.fr/software/edge-manager";

        public static string ExePath
        {
            get { return Assembly.GetExecutingAssembly().Location; }
        }

        /// <summary>C:\ProgramData\EdgeManager : journaux et sauvegardes communs à tous les comptes du poste.</summary>
        public static string DataDir
        {
            get
            {
                return Path.Combine(
                    Environment.GetFolderPath(Environment.SpecialFolder.CommonApplicationData), "EdgeManager");
            }
        }

        public static string LogDir { get { return Path.Combine(DataDir, "Logs"); } }
        public static string BackupDir { get { return Path.Combine(DataDir, "Backup"); } }
    }

    public static class Program
    {
        [STAThread]
        public static int Main(string[] args)
        {
            try
            {
                // Windows nous lance à la place de msedge.exe (débogueur IFEO) : aucune interface principale.
                if (args.Length > 0 && string.Equals(args[0], "--edge-redirect", StringComparison.OrdinalIgnoreCase))
                    return Redirector.Run(Environment.CommandLine);
                if (Cli.IsCli(args))
                    return Cli.Run(args);
                return Gui.Run(args);
            }
            catch (Exception ex)
            {
                try
                {
                    MessageBox.Show("Une erreur inattendue est survenue :\n\n" + ex.Message, AppInfo.Name,
                        MessageBoxButton.OK, MessageBoxImage.Error);
                }
                catch { }
                return 1;
            }
        }
    }

    public static class Gui
    {
        const string MutexName = "Local\\Helloptimizer.EdgeManager.Gui";
        static Mutex _mutex;

        public static int Run(string[] args)
        {
            bool noElevate = args.Any(a => string.Equals(a, "--no-elevate", StringComparison.OrdinalIgnoreCase));
            bool readOnly = false;

            if (InstanceExists())
            {
                Native.ActivateExistingWindow();
                return 0;
            }

            if (!Elevation.IsAdmin())
            {
                if (!noElevate)
                {
                    try
                    {
                        Elevation.StartElevated(Elevation.JoinArgs(args));
                        return 0;
                    }
                    catch (Win32Exception)
                    {
                        // Contrôle de compte d'utilisateur refusé : ouverture en lecture seule
                    }
                }
                readOnly = true;
            }

            bool created;
            _mutex = new Mutex(true, MutexName, out created);
            if (!created)
            {
                Native.ActivateExistingWindow();
                return 0;
            }

            var app = new Application();
            app.ShutdownMode = ShutdownMode.OnMainWindowClose;
            Theme.Init(app);
            var settings = Settings.Load();
            Theme.Apply(settings.Theme);

            var controller = new MainController(settings, readOnly);
            app.DispatcherUnhandledException += (s, e) =>
            {
                e.Handled = true;
                try { Dialogs.Error(controller.Window, "Erreur inattendue", e.Exception.Message); } catch { }
            };
            int code = app.Run(controller.Window);
            GC.KeepAlive(_mutex);
            return code;
        }

        /// <summary>Libère le verrou d'instance unique (avant une relance élevée).</summary>
        public static void ReleaseInstance()
        {
            if (_mutex == null) return;
            try { _mutex.ReleaseMutex(); } catch { }
            _mutex.Dispose();
            _mutex = null;
        }

        public static void ClaimInstance()
        {
            if (_mutex != null) return;
            bool created;
            _mutex = new Mutex(true, MutexName, out created);
        }

        static bool InstanceExists()
        {
            try
            {
                Mutex existing;
                if (Mutex.TryOpenExisting(MutexName, out existing))
                {
                    existing.Dispose();
                    return true;
                }
                return false;
            }
            catch (UnauthorizedAccessException)
            {
                return true; // Créé par une instance élevée
            }
        }
    }

    public static class Elevation
    {
        public static bool IsAdmin()
        {
            using (var id = WindowsIdentity.GetCurrent())
                return new WindowsPrincipal(id).IsInRole(WindowsBuiltInRole.Administrator);
        }

        /// <summary>Relance l'application avec élévation. Lève Win32Exception si l'utilisateur refuse.</summary>
        public static Process StartElevated(string arguments)
        {
            var psi = new ProcessStartInfo(AppInfo.ExePath, arguments);
            psi.UseShellExecute = true;
            psi.Verb = "runas";
            psi.WorkingDirectory = Path.GetDirectoryName(AppInfo.ExePath);
            return Process.Start(psi);
        }

        /// <summary>
        /// Met un argument entre guillemets selon les règles de CommandLineToArgvW : les barres obliques
        /// inverses ne sont doublées que lorsqu'elles précèdent un guillemet ou le guillemet fermant.
        /// </summary>
        public static string Quote(string arg)
        {
            if (string.IsNullOrEmpty(arg)) return "\"\"";
            if (arg.IndexOfAny(new[] { ' ', '\t', '"' }) < 0) return arg;
            var sb = new StringBuilder("\"");
            int backslashes = 0;
            foreach (char c in arg)
            {
                if (c == '\\')
                {
                    backslashes++;
                    continue;
                }
                if (c == '"')
                {
                    sb.Append('\\', backslashes * 2 + 1);
                    sb.Append('"');
                    backslashes = 0;
                    continue;
                }
                sb.Append('\\', backslashes);
                backslashes = 0;
                sb.Append(c);
            }
            // Les barres finales précèdent le guillemet fermant : on les double.
            sb.Append('\\', backslashes * 2);
            sb.Append('"');
            return sb.ToString();
        }

        public static string JoinArgs(IEnumerable<string> args)
        {
            return string.Join(" ", args.Select(Quote));
        }
    }

    public static class Res
    {
        public static Stream Open(string name)
        {
            var s = Assembly.GetExecutingAssembly().GetManifestResourceStream("EdgeManager." + name);
            if (s == null) throw new InvalidOperationException("Ressource intégrée manquante : " + name);
            return s;
        }

        public static string Text(string name)
        {
            using (var s = Open(name))
            using (var r = new StreamReader(s, Encoding.UTF8, true))
                return r.ReadToEnd();
        }

        public static object Xaml(string name)
        {
            return XamlReader.Parse(Text(name));
        }

        static ImageSource _icon;
        public static ImageSource Icon()
        {
            if (_icon == null)
            {
                using (var s = Open("Icon.ico"))
                {
                    var decoder = new IconBitmapDecoder(s, BitmapCreateOptions.None, BitmapCacheOption.OnLoad);
                    _icon = decoder.Frames.OrderByDescending(f => f.PixelWidth).First();
                }
            }
            return _icon;
        }
    }

    public sealed class Settings
    {
        const string KeyPath = @"Software\Helloptimizer\EdgeManager";

        public bool Redirect = true;
        public string SearchEngine = "bing";
        public bool RestorePoint = false;
        public string Theme = "system";
        public string Preset = "Recommended";
        public string[] CustomModules = new[] { "Policies", "Block", "Shortcuts" };

        public static readonly string[] SearchEngines = { "bing", "google", "duckduckgo", "qwant", "ecosia", "brave" };

        public static Settings Load()
        {
            var s = new Settings();
            try
            {
                using (var k = Registry.CurrentUser.OpenSubKey(KeyPath))
                {
                    if (k == null) return s;
                    s.Redirect = Convert.ToInt32(k.GetValue("Redirect", 1)) != 0;
                    s.RestorePoint = Convert.ToInt32(k.GetValue("RestorePoint", 0)) != 0;
                    string se = Convert.ToString(k.GetValue("SearchEngine", "bing"));
                    if (SearchEngines.Contains(se)) s.SearchEngine = se;
                    string th = Convert.ToString(k.GetValue("Theme", "system"));
                    if (th == "system" || th == "dark" || th == "light") s.Theme = th;
                    string pr = Convert.ToString(k.GetValue("Preset", "Recommended"));
                    if (pr == "Recommended" || pr == "Strict") s.Preset = pr;
                    string mods = Convert.ToString(k.GetValue("CustomModules", ""));
                    if (!string.IsNullOrEmpty(mods))
                        s.CustomModules = mods.Split(',').Where(m => ModuleInfo.All.Any(x => x.Id == m)).ToArray();
                }
            }
            catch { }
            return s;
        }

        public void Save()
        {
            try
            {
                using (var k = Registry.CurrentUser.CreateSubKey(KeyPath))
                {
                    k.SetValue("Redirect", Redirect ? 1 : 0, RegistryValueKind.DWord);
                    k.SetValue("RestorePoint", RestorePoint ? 1 : 0, RegistryValueKind.DWord);
                    k.SetValue("SearchEngine", SearchEngine);
                    k.SetValue("Theme", Theme);
                    k.SetValue("Preset", Preset);
                    k.SetValue("CustomModules", string.Join(",", CustomModules));
                }
            }
            catch { }
        }

        /// <summary>Le redirecteur (non élevé) lit le moteur de recherche dans HKLM.</summary>
        public static void WriteMachineSearchEngine(string engine)
        {
            try
            {
                using (var b = RegistryKey.OpenBaseKey(RegistryHive.LocalMachine, RegistryView.Registry64))
                using (var k = b.OpenSubKey(@"SOFTWARE\EdgeManager", true))
                {
                    if (k != null) k.SetValue("SearchEngine", engine);
                }
            }
            catch { }
        }
    }

    public static class Theme
    {
        public static bool IsDark { get; private set; }

        // Les deux palettes ont les mêmes clés : ce sont les DynamicResource utilisées par les XAML.
        // Les couleurs « Soft » sont translucides (#AARRGGBB) et servent de fond aux pastilles et bandeaux.
        static readonly Dictionary<string, string> Dark = new Dictionary<string, string>
        {
            // Fonds et surfaces
            { "Bg", "#0F131A" },
            { "Sidebar", "#0B0E14" },
            { "Surface", "#151A23" },
            { "Surface2", "#1C222D" },
            { "Border", "#252C39" },
            { "BorderStrong", "#343D4D" },
            // Texte
            { "Text", "#E8EBF1" },
            { "TextDim", "#9AA3B5" },
            { "TextFaint", "#677287" },
            // Accent et états des contrôles
            { "Accent", "#4C8DFF" },
            { "HoverOverlay", "#10FFFFFF" },
            { "PressOverlay", "#1EFFFFFF" },
            { "NavSelected", "#1A2433" },
            { "SegmentSelected", "#2A3343" },
            { "ToggleOff", "#232A36" },
            { "ScrollThumb", "#3A4456" },
            // Couleurs d'état
            { "Success", "#34D399" },
            { "SuccessSoft", "#1F34D399" },
            { "Warning", "#FBBF24" },
            { "WarningSoft", "#1FFBBF24" },
            { "Danger", "#F87171" },
            { "DangerSoft", "#1FF87171" },
            { "DangerBorder", "#55F87171" },
            { "Info", "#60A5FA" },
            { "InfoSoft", "#1F60A5FA" },
            { "Neutral", "#9AA3B5" },
            { "NeutralSoft", "#189AA3B5" },
            // Journal et notification
            { "CodeBg", "#0C1016" },
            { "ToastBg", "#222A37" }
        };

        static readonly Dictionary<string, string> Light = new Dictionary<string, string>
        {
            // Fonds et surfaces
            { "Bg", "#F4F6FA" },
            { "Sidebar", "#FFFFFF" },
            { "Surface", "#FFFFFF" },
            { "Surface2", "#F2F5F9" },
            { "Border", "#E3E8EF" },
            { "BorderStrong", "#CDD5E0" },
            // Texte
            { "Text", "#111827" },
            { "TextDim", "#596374" },
            { "TextFaint", "#8B95A7" },
            // Accent et états des contrôles
            { "Accent", "#2563EB" },
            { "HoverOverlay", "#0A000000" },
            { "PressOverlay", "#14000000" },
            { "NavSelected", "#EDF3FF" },
            { "SegmentSelected", "#FFFFFF" },
            { "ToggleOff", "#E6EAF0" },
            { "ScrollThumb", "#C7CFDB" },
            // Couleurs d'état
            { "Success", "#059669" },
            { "SuccessSoft", "#1A059669" },
            { "Warning", "#B45309" },
            { "WarningSoft", "#1AD97706" },
            { "Danger", "#DC2626" },
            { "DangerSoft", "#14DC2626" },
            { "DangerBorder", "#40DC2626" },
            { "Info", "#2563EB" },
            { "InfoSoft", "#142563EB" },
            { "Neutral", "#596374" },
            { "NeutralSoft", "#12596374" },
            // Journal et notification
            { "CodeBg", "#F7F9FC" },
            { "ToastBg", "#FFFFFF" }
        };

        public static void Init(Application app)
        {
            var dict = (ResourceDictionary)Res.Xaml("Theme.xaml");
            app.Resources.MergedDictionaries.Add(dict);
        }

        public static bool SystemUsesLightTheme()
        {
            try
            {
                using (var k = Registry.CurrentUser.OpenSubKey(
                    @"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"))
                    return k != null && Convert.ToInt32(k.GetValue("AppsUseLightTheme", 1)) != 0;
            }
            catch { return false; }
        }

        public static void Apply(string mode)
        {
            bool dark = mode == "dark" || (mode != "light" && !SystemUsesLightTheme());
            IsDark = dark;
            var palette = dark ? Dark : Light;
            var res = Application.Current.Resources;
            foreach (var kv in palette)
            {
                var brush = new SolidColorBrush((Color)ColorConverter.ConvertFromString(kv.Value));
                brush.Freeze();
                res[kv.Key] = brush;
            }
            var gradient = new LinearGradientBrush(
                (Color)ColorConverter.ConvertFromString(dark ? "#3D7BFF" : "#2F6BF0"),
                (Color)ColorConverter.ConvertFromString(dark ? "#2A62E0" : "#1D4FD7"), 90);
            gradient.Freeze();
            res["AccentGradient"] = gradient;
            foreach (Window w in Application.Current.Windows) Native.ApplyWindowFrame(w, dark);
        }

        public static Brush Brush(string key)
        {
            return (Brush)Application.Current.Resources[key];
        }
    }

    public static class Native
    {
        [DllImport("dwmapi.dll")]
        static extern int DwmSetWindowAttribute(IntPtr hwnd, int attr, ref int value, int size);

        [DllImport("kernel32.dll")]
        public static extern bool AttachConsole(int processId);

        [DllImport("user32.dll")]
        static extern bool SetForegroundWindow(IntPtr hWnd);

        [DllImport("user32.dll")]
        static extern bool ShowWindow(IntPtr hWnd, int cmd);

        [DllImport("user32.dll")]
        static extern bool IsIconic(IntPtr hWnd);

        public static void ApplyWindowFrame(Window w, bool dark)
        {
            try
            {
                var hwnd = new WindowInteropHelper(w).Handle;
                if (hwnd == IntPtr.Zero) return;
                int on = dark ? 1 : 0;
                // 20 = DWMWA_USE_IMMERSIVE_DARK_MODE : bordure et ombre de fenêtre accordées au thème.
                DwmSetWindowAttribute(hwnd, 20, ref on, sizeof(int));
                // 33 = DWMWA_WINDOW_CORNER_PREFERENCE, 2 = DWMWCP_ROUND : coins arrondis de Windows 11.
                // Sur une version de Windows qui ne connaît pas ces attributs, l'appel échoue sans conséquence
                // (code de retour volontairement ignoré).
                int round = 2;
                DwmSetWindowAttribute(hwnd, 33, ref round, sizeof(int));
            }
            catch { }
        }

        public static void ActivateExistingWindow()
        {
            try
            {
                var me = Process.GetCurrentProcess();
                foreach (var p in Process.GetProcessesByName(me.ProcessName))
                {
                    if (p.Id == me.Id || p.MainWindowHandle == IntPtr.Zero) continue;
                    // 9 = SW_RESTORE : rouvre la fenêtre si elle est réduite dans la barre des tâches.
                    if (IsIconic(p.MainWindowHandle)) ShowWindow(p.MainWindowHandle, 9);
                    SetForegroundWindow(p.MainWindowHandle);
                    break;
                }
            }
            catch { }
        }

        public static void OpenUrl(string target)
        {
            try { Process.Start(new ProcessStartInfo(target) { UseShellExecute = true }); } catch { }
        }

        public static void OpenFolder(string path)
        {
            try
            {
                if (!Directory.Exists(path)) return;
                Process.Start(new ProcessStartInfo("explorer.exe", Elevation.Quote(path)) { UseShellExecute = true });
            }
            catch { }
        }
    }

    public static class DefaultBrowser
    {
        /// <summary>ProgId du navigateur qui reçoit les liens https, ou null s'il n'est pas défini.</summary>
        public static string ProgId()
        {
            // Les versions récentes de Windows 11 écrivent le choix dans UserChoiceLatest ;
            // UserChoice reste la clé de référence sur les versions précédentes.
            foreach (var sub in new[] { @"https\UserChoiceLatest\ProgId", @"https\UserChoice" })
            {
                try
                {
                    using (var k = Registry.CurrentUser.OpenSubKey(
                        @"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\" + sub))
                    {
                        if (k == null) continue;
                        var v = k.GetValue("ProgId") as string;
                        if (!string.IsNullOrEmpty(v)) return v;
                    }
                }
                catch { }
            }
            return null;
        }

        public static bool IsEdge()
        {
            var p = ProgId();
            // MSEdgeHTM, MSEdgeBHTML… (Edge Chromium, tous canaux) ou identifiant AppX de l'ancien Edge.
            return p != null
                && (p.StartsWith("MSEdge", StringComparison.OrdinalIgnoreCase)
                    || p.StartsWith("AppX90nv6nhay5n6a98fnetv7tpk64pp35es", StringComparison.OrdinalIgnoreCase));
        }
    }
}
