using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;

namespace EdgeManager
{
    /// <summary>
    /// Ligne de commande (déploiement GPO / Intune / RMM).
    ///   EdgeManager.exe /disable [/strict | /modules:Policies,Block] [/noredirect] [/search:google]
    ///                            [/restorepoint] [/silent]
    ///   EdgeManager.exe /enable [/modules:...] [/silent]
    ///   EdgeManager.exe /status [/json]
    ///   EdgeManager.exe /repair [/silent]
    /// Codes de sortie : 0 succès, 1 échec, 2 partiel, 3 droits insuffisants, 4 syntaxe.
    /// </summary>
    public static class Cli
    {
        static readonly string[] Actions = { "disable", "enable", "status", "repair", "help", "?", "h" };

        public static bool IsCli(string[] args)
        {
            return args.Any(a => Actions.Contains(Normalize(a).Split(':')[0]));
        }

        static string Normalize(string a)
        {
            return (a ?? "").TrimStart('/', '-').ToLowerInvariant();
        }

        public static int Run(string[] args)
        {
            string action = null, modules = null, outFile = null, search = null;
            bool strict = false, noRedirect = false, silent = false, json = false, restorePoint = false;

            foreach (var raw in args)
            {
                var a = Normalize(raw);
                int colon = a.IndexOf(':');
                string key = colon >= 0 ? a.Substring(0, colon) : a;
                // La valeur est relue dans l'argument d'origine pour garder sa casse (chemin de /out:).
                string val = colon >= 0 ? raw.TrimStart('/', '-').Substring(colon + 1) : null;
                switch (key)
                {
                    case "disable":
                    case "enable":
                    case "status":
                    case "repair":
                        action = key;
                        break;
                    case "help":
                    case "?":
                    case "h":
                        action = "help";
                        break;
                    case "strict":
                        strict = true;
                        break;
                    case "recommended":
                        strict = false;
                        break;
                    case "modules":
                        modules = val;
                        break;
                    case "noredirect":
                        noRedirect = true;
                        break;
                    case "search":
                        search = val == null ? null : val.ToLowerInvariant();
                        break;
                    case "restorepoint":
                        restorePoint = true;
                        break;
                    case "silent":
                    case "quiet":
                    case "q":
                        silent = true;
                        break;
                    case "json":
                        json = true;
                        break;
                    case "out":
                        outFile = val;
                        break;
                    case "no-elevate":
                        // Option de l'interface graphique : acceptée ici sans effet.
                        break;
                    default:
                        return Fail(silent, "Argument inconnu : " + raw + "  (EdgeManager.exe /help)", 4);
                }
            }

            // EdgeManager.exe est une application fenêtrée : pour écrire dans l'invite de commandes,
            // il faut se rattacher à la console du processus parent.
            bool attached = outFile == null && Native.AttachConsole(-1);
            TextWriter writer = null;
            try
            {
                if (outFile != null)
                    writer = new StreamWriter(outFile, false, new UTF8Encoding(false)) { AutoFlush = true };
                else if (attached)
                {
                    var stdout = new StreamWriter(Console.OpenStandardOutput(), Console.OutputEncoding)
                    {
                        AutoFlush = true
                    };
                    writer = stdout;
                    writer.WriteLine();
                }
                var output = writer ?? TextWriter.Null;

                if (action == "help" || action == null)
                {
                    PrintHelp(output);
                    return 0;
                }

                if (search != null && !Settings.SearchEngines.Contains(search))
                    return Report(output, silent, "Moteur de recherche inconnu : " + search, 4);

                if (action != "status" && !Elevation.IsAdmin())
                    return RunElevated(args, output, silent);

                var bridge = new EngineBridge();
                if (!silent)
                    bridge.LogReceived += (level, message) => output.WriteLine(FormatLog(level, message));

                var p = new Dictionary<string, object>();
                if (action == "status")
                {
                    if (json) p["Json"] = true;
                    var r = Engine.Run("Status", p, bridge);
                    if (r.Error != null) return Report(output, false, "Erreur : " + r.Error.Message, 1);
                    if (json)
                    {
                        output.WriteLine(r.FirstString());
                        return 0;
                    }
                    PrintStatus(output, StatusModel.From(r.Find("Overall")));
                    return 0;
                }

                // Une liste explicite de modules l'emporte sur le profil (recommandé ou strict).
                if (!string.IsNullOrEmpty(modules))
                    p["Modules"] = modules.Split(new[] { ',', ';' }, StringSplitOptions.RemoveEmptyEntries);
                else if (action == "disable")
                    p["Preset"] = strict ? "Strict" : "Recommended";

                string engineAction = action == "disable" ? "Disable" : action == "enable" ? "Enable" : "Repair";
                if (action == "disable")
                {
                    var settings = Settings.Load();
                    if (!noRedirect) p["RedirectorSource"] = AppInfo.ExePath;
                    p["SearchEngine"] = search ?? settings.SearchEngine;
                    if (restorePoint) p["RestorePoint"] = true;
                }

                var result = ActionResult.From(Engine.Run(engineAction, p, bridge));
                if (!silent)
                {
                    output.WriteLine();
                    output.WriteLine(result.Success ? "Opération terminée avec succès."
                                   : result.ExitCode == 2 ? "Opération terminée avec des erreurs (voir ci-dessus)."
                                   : "L'opération a échoué.");
                    foreach (var l in result.Lines.Where(x => x.Status == "ERROR"))
                        output.WriteLine("  [X] " + l.Title + " : " + l.Message);
                }
                return result.ExitCode;
            }
            finally
            {
                if (writer != null)
                {
                    try
                    {
                        writer.Flush();
                        // On ferme le fichier /out:, jamais la sortie standard de la console.
                        if (outFile != null) writer.Dispose();
                    }
                    catch { }
                }
            }
        }

        /// <summary>
        /// Relance la commande avec élévation. L'instance élevée n'a pas accès à la console d'origine :
        /// elle écrit dans un fichier temporaire (/out:) que l'on recopie ensuite ici.
        /// </summary>
        static int RunElevated(string[] args, TextWriter output, bool silent)
        {
            string temp = Path.Combine(Path.GetTempPath(), "EdgeManager_" + Guid.NewGuid().ToString("N") + ".log");
            var list = args.Where(a => !Normalize(a).StartsWith("out:")).ToList();
            list.Add("/out:" + temp);
            try
            {
                using (var p = Elevation.StartElevated(Elevation.JoinArgs(list)))
                {
                    p.WaitForExit();
                    if (File.Exists(temp)) output.Write(File.ReadAllText(temp, Encoding.UTF8));
                    return p.ExitCode;
                }
            }
            catch (Win32Exception)
            {
                return Report(output, silent, "Droits administrateur requis : élévation refusée.", 3);
            }
            finally
            {
                try { if (File.Exists(temp)) File.Delete(temp); } catch { }
            }
        }

        static string FormatLog(string level, string message)
        {
            switch (level)
            {
                case "OK": return "  [OK] " + message;
                case "WARN": return "  [!]  " + message;
                case "ERROR": return "  [X]  " + message;
                case "STEP": return Environment.NewLine + "== " + message;
                default: return "       " + message;
            }
        }

        static void PrintStatus(TextWriter o, StatusModel s)
        {
            string verdict = s.Overall == "Protected" ? "Microsoft Edge est désactivé"
                           : s.Overall == "Partial" ? "Protection partielle"
                           : s.EdgeInstalled ? "Microsoft Edge est actif (aucune protection)"
                           : "Microsoft Edge n'est pas installé (réinstallation possible)";
            o.WriteLine("Edge Manager " + AppInfo.Version + " - " + s.ComputerName);
            o.WriteLine();
            o.WriteLine("  État                  : " + verdict);
            o.WriteLine("  Microsoft Edge        : "
                + (s.EdgeInstalled ? s.EdgeVersion + " (" + s.EdgeChannels + ")" : "Non installé"));
            o.WriteLine("  WebView2 Runtime      : " + (s.WebView2Installed ? s.WebView2Version : "Absent"));
            o.WriteLine("  Navigateur par défaut : "
                + (string.IsNullOrEmpty(s.DefaultBrowserName) ? "Non défini" : s.DefaultBrowserName));
            o.WriteLine();
            foreach (var m in s.Modules)
            {
                string st = m.State == "Applied" ? "Appliqué"
                          : m.State == "Partial" ? "Partiel"
                          : m.State == "NotApplicable" ? "Sans objet"
                          : "Non appliqué";
                o.WriteLine("  " + (m.Title ?? m.Id).PadRight(26) + st.PadRight(14) + m.Detail);
            }
            if (s.Legacy.Count > 0)
            {
                o.WriteLine();
                o.WriteLine("  Résidus de la version 2.0 (EdgeManager.exe /repair) :");
                foreach (var l in s.Legacy) o.WriteLine("   - " + l.Description);
            }
        }

        static void PrintHelp(TextWriter o)
        {
            o.WriteLine("Edge Manager " + AppInfo.Version
                + " - Gestionnaire avancé de Microsoft Edge (" + AppInfo.Company + ")");
            o.WriteLine();
            o.WriteLine("Utilisation :");
            o.WriteLine("  EdgeManager.exe                      Interface graphique");
            o.WriteLine("  EdgeManager.exe /status [/json]      État détaillé (lecture seule)");
            o.WriteLine("  EdgeManager.exe /disable [options]   Désactive Microsoft Edge");
            o.WriteLine("  EdgeManager.exe /enable [/modules:]  Restaure Microsoft Edge");
            o.WriteLine("  EdgeManager.exe /repair              Nettoie les résidus de la version 2.0");
            o.WriteLine();
            o.WriteLine("Options :");
            o.WriteLine("  /strict                Profil strict (tous les modules)");
            o.WriteLine("  /modules:A,B           Modules : Policies, Block, Shortcuts, Tasks, Services, Hosts");
            o.WriteLine("  /noredirect            Blocage silencieux, sans redirection des liens");
            o.WriteLine("  /search:moteur         bing | google | duckduckgo | qwant | ecosia | brave");
            o.WriteLine("  /restorepoint          Point de restauration système avant modification");
            o.WriteLine("  /silent                Aucune sortie (déploiement)");
            o.WriteLine();
            o.WriteLine("Codes de sortie : 0 succès, 1 échec, 2 partiel, 3 droits insuffisants, 4 syntaxe.");
            o.WriteLine("Astuce : dans cmd.exe, utilisez « start /wait EdgeManager.exe /status » pour attendre la fin.");
        }

        static int Report(TextWriter o, bool silent, string message, int code)
        {
            if (!silent) o.WriteLine(message);
            return code;
        }

        static int Fail(bool silent, string message, int code)
        {
            if (!silent && Native.AttachConsole(-1))
            {
                var w = new StreamWriter(Console.OpenStandardOutput()) { AutoFlush = true };
                w.WriteLine();
                w.WriteLine(message);
            }
            return code;
        }
    }
}
