using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Threading;
using Microsoft.Win32;

namespace EdgeManager
{
    public enum RedirectKind { Silent, OpenUrl, OpenWith, NoticeLaunched, NoticeUnsupported }

    public sealed class RedirectDecision
    {
        public RedirectKind Kind;
        public string Target;

        public RedirectDecision(RedirectKind kind, string target)
        {
            Kind = kind;
            Target = target;
        }

        public override string ToString() { return Kind + (Target != null ? " -> " + Target : ""); }
    }

    /// <summary>
    /// Mode « débogueur IFEO » : Windows lance EdgeManager.exe --edge-redirect "msedge.exe" [arguments]
    /// à la place d'Edge. Les liens sont ouverts dans le navigateur par défaut.
    /// </summary>
    public static class Redirector
    {
        // Variable d'environnement héritée par le navigateur lancé : si Edge nous rappelle malgré tout,
        // on s'arrête au lieu de relancer le lien en boucle.
        const string LoopGuard = "EDGEMANAGER_REDIRECTING";

        // Lancements d'Edge sans fenêtre (ouverture de session, installeur, notifications…) :
        // il n'y a rien à rediriger, on les ignore sans rien afficher.
        static readonly string[] BackgroundFlags =
        {
            "--no-startup-window", "--win-session-start", "--headless", "--type=", "--from-installer",
            "--notification-launch-id", "--uninstall", "--system-level-toast"
        };

        static readonly Dictionary<string, string> SearchTemplates = new Dictionary<string, string>
        {
            { "google", "https://www.google.com/search?q={q}" },
            { "duckduckgo", "https://duckduckgo.com/?q={q}" },
            { "qwant", "https://www.qwant.com/?q={q}" },
            { "ecosia", "https://www.ecosia.org/search?q={q}" },
            { "brave", "https://search.brave.com/search?q={q}" },
        };

        public static int Run(string commandLine)
        {
            var decision = Resolve(commandLine, ReadSearchEngine());
            Trace(commandLine, decision);
            switch (decision.Kind)
            {
                case RedirectKind.Silent:
                    return 0;

                case RedirectKind.OpenUrl:
                    // Si Edge est encore le navigateur par défaut, ouvrir le lien nous relancerait aussitôt.
                    if (Environment.GetEnvironmentVariable(LoopGuard) == "1" || DefaultBrowser.IsEdge())
                        return ShowNotice(NoticeType.EdgeIsDefault, decision.Target);
                    Environment.SetEnvironmentVariable(LoopGuard, "1");
                    try
                    {
                        Process.Start(new ProcessStartInfo(decision.Target) { UseShellExecute = true });
                        return 0;
                    }
                    catch
                    {
                        return ShowNotice(NoticeType.EdgeIsDefault, decision.Target);
                    }

                case RedirectKind.OpenWith:
                    try
                    {
                        // Fichier local : la boîte « Ouvrir avec » de Windows laisse choisir l'application.
                        Process.Start(new ProcessStartInfo("rundll32.exe",
                            "shell32.dll,OpenAs_RunDLL " + decision.Target) { UseShellExecute = false });
                        return 0;
                    }
                    catch { return ShowNotice(NoticeType.Launched, null); }

                case RedirectKind.NoticeUnsupported:
                    return ShowNotice(NoticeType.Unsupported, decision.Target);

                default:
                    return ShowNotice(NoticeType.Launched, null);
            }
        }

        /// <summary>Diagnostic : si EDGEMANAGER_TRACE contient un chemin, chaque décision y est consignée.</summary>
        static void Trace(string commandLine, RedirectDecision decision)
        {
            try
            {
                var path = Environment.GetEnvironmentVariable("EDGEMANAGER_TRACE");
                if (string.IsNullOrEmpty(path)) return;
                File.AppendAllText(path,
                    DateTime.Now.ToString("s") + "\t" + decision + "\t" + commandLine + Environment.NewLine,
                    Encoding.UTF8);
            }
            catch { }
        }

        #region Analyse de la ligne de commande

        /// <summary>
        /// Décide quoi faire d'une ligne de commande destinée à msedge.exe. Sans effet de bord
        /// (hormis le test d'existence d'un fichier local), ce qui permet de la tester isolément.
        /// </summary>
        public static RedirectDecision Resolve(string commandLine, string searchEngine)
        {
            string rest = commandLine ?? "";
            int marker = rest.IndexOf("--edge-redirect", StringComparison.OrdinalIgnoreCase);
            if (marker >= 0) rest = rest.Substring(marker + "--edge-redirect".Length);
            rest = rest.Trim();

            // Premier jeton = chemin de msedge.exe transmis par Windows (absent si l'on est appelé directement)
            string first, remainder;
            SplitFirst(rest, out first, out remainder);
            if (first != null && first.Trim('"').EndsWith(".exe", StringComparison.OrdinalIgnoreCase))
                rest = remainder.Trim();

            foreach (var flag in BackgroundFlags)
                if (rest.IndexOf(flag, StringComparison.OrdinalIgnoreCase) >= 0)
                    return new RedirectDecision(RedirectKind.Silent, null);

            string target = null;
            int single = rest.IndexOf("--single-argument", StringComparison.OrdinalIgnoreCase);
            if (single >= 0)
            {
                // Tout ce qui suit --single-argument forme un seul argument, espaces compris.
                target = rest.Substring(single + "--single-argument".Length).Trim().Trim('"');
            }
            else
            {
                foreach (var token in SplitArgs(rest))
                {
                    if (token.StartsWith("--app-url=", StringComparison.OrdinalIgnoreCase))
                    {
                        target = token.Substring(10);
                        break;
                    }
                    if (token.StartsWith("--app=", StringComparison.OrdinalIgnoreCase))
                    {
                        target = token.Substring(6);
                        break;
                    }
                    // Autres options de msedge.exe : la cible est le premier argument qui n'en est pas une.
                    if (token.StartsWith("-") || token.StartsWith("/prefetch", StringComparison.OrdinalIgnoreCase))
                        continue;
                    target = token;
                    break;
                }
            }

            if (string.IsNullOrWhiteSpace(target))
            {
                bool pwa = rest.IndexOf("--app-id", StringComparison.OrdinalIgnoreCase) >= 0;
                return new RedirectDecision(pwa ? RedirectKind.NoticeUnsupported : RedirectKind.NoticeLaunched, null);
            }

            // Protocole microsoft-edge: utilisé par la recherche Windows et les widgets, sous deux formes :
            // microsoft-edge:?launchContext1=…&url=<adresse encodée> ou microsoft-edge:<adresse>.
            if (target.StartsWith("microsoft-edge:", StringComparison.OrdinalIgnoreCase))
            {
                string t = target.Substring("microsoft-edge:".Length).TrimStart('/');
                if (t.StartsWith("?") || t.IndexOf("url=", StringComparison.OrdinalIgnoreCase) >= 0)
                    t = QueryValue(t.TrimStart('?'), "url");
                else if (t.StartsWith("http%3A", StringComparison.OrdinalIgnoreCase)
                         || t.StartsWith("https%3A", StringComparison.OrdinalIgnoreCase))
                    t = SafeUnescape(t);
                target = t;
                if (string.IsNullOrWhiteSpace(target)) return new RedirectDecision(RedirectKind.NoticeLaunched, null);
            }

            if (target.StartsWith("file:", StringComparison.OrdinalIgnoreCase))
            {
                try { target = new Uri(target).LocalPath; } catch { }
            }

            if (LooksLikeLocalPath(target))
            {
                try
                {
                    if (File.Exists(target) || Directory.Exists(target))
                        return new RedirectDecision(RedirectKind.OpenWith, target);
                }
                catch { }
                return new RedirectDecision(RedirectKind.NoticeUnsupported, target);
            }

            Uri uri;
            // Domaine nu (www.exemple.fr) : on suppose https.
            if (!target.Contains("://") && !target.Contains(" ") && target.Contains(".") && !target.StartsWith("."))
                target = "https://" + target;
            if (Uri.TryCreate(target, UriKind.Absolute, out uri)
                && (uri.Scheme == Uri.UriSchemeHttp || uri.Scheme == Uri.UriSchemeHttps))
                return new RedirectDecision(RedirectKind.OpenUrl, RewriteSearch(uri, searchEngine));

            return new RedirectDecision(RedirectKind.NoticeUnsupported, target);
        }

        /// <summary>
        /// Transpose une recherche Bing (lancée depuis Windows) vers le moteur choisi.
        /// Toute autre adresse, ou le moteur « bing », laisse le lien inchangé.
        /// </summary>
        public static string RewriteSearch(Uri uri, string engine)
        {
            string template;
            if (string.IsNullOrEmpty(engine) || !SearchTemplates.TryGetValue(engine, out template))
                return uri.AbsoluteUri;
            string host = uri.Host.ToLowerInvariant();
            if ((host != "www.bing.com" && host != "bing.com")
                || !uri.AbsolutePath.StartsWith("/search", StringComparison.OrdinalIgnoreCase))
                return uri.AbsoluteUri;
            string q = QueryValue(uri.Query.TrimStart('?'), "q", true);
            if (string.IsNullOrWhiteSpace(q)) return uri.AbsoluteUri;
            return template.Replace("{q}", Uri.EscapeDataString(q));
        }

        static string QueryValue(string query, string key, bool plusIsSpace = false)
        {
            foreach (var part in query.Split('&'))
            {
                int eq = part.IndexOf('=');
                if (eq <= 0) continue;
                if (!string.Equals(part.Substring(0, eq), key, StringComparison.OrdinalIgnoreCase)) continue;
                string v = part.Substring(eq + 1);
                if (plusIsSpace) v = v.Replace('+', ' ');
                return SafeUnescape(v);
            }
            return null;
        }

        static string SafeUnescape(string s)
        {
            try { return Uri.UnescapeDataString(s); } catch { return s; }
        }

        /// <summary>Chemin avec lettre de lecteur (C:\ ou C:/) ou chemin réseau UNC (\\serveur\partage).</summary>
        static bool LooksLikeLocalPath(string s)
        {
            return (s.Length > 2 && char.IsLetter(s[0]) && s[1] == ':' && (s[2] == '\\' || s[2] == '/'))
                || s.StartsWith(@"\\");
        }

        /// <summary>Sépare le premier jeton (éventuellement entre guillemets) du reste de la ligne.</summary>
        static void SplitFirst(string s, out string first, out string remainder)
        {
            first = null;
            remainder = s;
            if (string.IsNullOrEmpty(s)) return;
            int end;
            if (s[0] == '"')
            {
                end = s.IndexOf('"', 1);
                if (end < 0)
                {
                    first = s;
                    remainder = "";
                    return;
                }
                first = s.Substring(0, end + 1);
                remainder = s.Substring(end + 1);
                return;
            }
            end = s.IndexOfAny(new[] { ' ', '\t' });
            if (end < 0)
            {
                first = s;
                remainder = "";
                return;
            }
            first = s.Substring(0, end);
            remainder = s.Substring(end + 1);
        }

        /// <summary>
        /// Découpe les arguments comme le fait Windows : les guillemets regroupent les espaces
        /// et "" produit un argument vide.
        /// </summary>
        static IEnumerable<string> SplitArgs(string s)
        {
            var current = new StringBuilder();
            bool quoted = false, any = false;
            foreach (char c in s)
            {
                if (c == '"')
                {
                    quoted = !quoted;
                    any = true;
                    continue;
                }
                if (!quoted && char.IsWhiteSpace(c))
                {
                    if (any || current.Length > 0)
                    {
                        yield return current.ToString();
                        current.Clear();
                        any = false;
                    }
                    continue;
                }
                current.Append(c);
            }
            if (any || current.Length > 0) yield return current.ToString();
        }

        static string ReadSearchEngine()
        {
            try
            {
                using (var b = RegistryKey.OpenBaseKey(RegistryHive.LocalMachine, RegistryView.Registry64))
                using (var k = b.OpenSubKey(@"SOFTWARE\EdgeManager"))
                    return k == null ? null : k.GetValue("SearchEngine") as string;
            }
            catch { return null; }
        }

        #endregion

        #region Notification

        public enum NoticeType { Launched, EdgeIsDefault, Unsupported }

        static int ShowNotice(NoticeType type, string url)
        {
            var app = new Application { ShutdownMode = ShutdownMode.OnMainWindowClose };
            Theme.Init(app);
            Theme.Apply(Settings.Load().Theme);
            var w = BuildNotice(type, url);
            var timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(15) };
            // Fermeture automatique, reportée tant que la souris survole la notification.
            timer.Tick += (s, e) =>
            {
                if (!w.IsMouseOver)
                {
                    timer.Stop();
                    w.Close();
                }
            };
            timer.Start();
            app.Run(w);
            return 0;
        }

        /// <summary>Construit la notification sans l'afficher.</summary>
        public static Window BuildNotice(NoticeType type, string url)
        {
            var w = (Window)Res.Xaml("Notice.xaml");
            try { w.Icon = Res.Icon(); } catch { }
            var title = (TextBlock)w.FindName("NoticeTitle");
            var text = (TextBlock)w.FindName("NoticeText");
            var urlText = (TextBlock)w.FindName("NoticeUrl");
            var buttons = (StackPanel)w.FindName("NoticeButtons");
            ((Button)w.FindName("NoticeClose")).Click += (s, e) => w.Close();

            Func<string, string, Action, Button> add = (label, style, action) =>
            {
                var b = new Button { Content = label, Margin = new Thickness(8, 0, 0, 0), Height = 32 };
                b.SetResourceReference(FrameworkElement.StyleProperty, style);
                b.Click += (s, e) => { if (action != null) action(); w.Close(); };
                buttons.Children.Add(b);
                return b;
            };

            switch (type)
            {
                case NoticeType.EdgeIsDefault:
                    title.Text = "Ce lien devait s'ouvrir dans Edge";
                    text.Text = "Microsoft Edge est désactivé sur ce poste et il est encore défini comme navigateur par défaut. Choisissez un autre navigateur par défaut pour que ces liens s'ouvrent automatiquement.";
                    if (!string.IsNullOrEmpty(url))
                    {
                        urlText.Text = url;
                        urlText.Visibility = Visibility.Visible;
                        add("Copier le lien", "SecondaryButton", () => { try { Clipboard.SetText(url); } catch { } });
                    }
                    add("Choisir un navigateur", "PrimaryButton", () => Native.OpenUrl("ms-settings:defaultapps"));
                    break;
                case NoticeType.Unsupported:
                    title.Text = "Microsoft Edge est désactivé";
                    text.Text = "Ce contenu nécessitait Microsoft Edge, qui a été désactivé sur ce poste par Edge Manager.";
                    if (!string.IsNullOrEmpty(url))
                    {
                        urlText.Text = url;
                        urlText.Visibility = Visibility.Visible;
                    }
                    add("OK", "PrimaryButton", null);
                    break;
                default:
                    title.Text = "Microsoft Edge est désactivé";
                    text.Text = "Edge a été désactivé sur ce poste par Edge Manager. Utilisez votre navigateur habituel : les liens destinés à Edge y sont automatiquement redirigés.";
                    add("OK", "PrimaryButton", null);
                    break;
            }

            w.Loaded += (s, e) =>
            {
                var area = SystemParameters.WorkArea;
                w.Left = area.Right - w.ActualWidth - 16;
                w.Top = area.Bottom - w.ActualHeight - 16;
            };
            w.SourceInitialized += (s, e) => Native.ApplyWindowFrame(w, Theme.IsDark);
            w.MouseLeftButtonDown += (s, e) => { try { w.DragMove(); } catch { } };
            return w;
        }

        #endregion
    }
}
