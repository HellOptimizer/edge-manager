using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using System.Management.Automation;
using System.Management.Automation.Runspaces;

namespace EdgeManager
{
    /// <summary>Objet transmis au moteur PowerShell (paramètre -Bridge) pour remonter journal et progression.</summary>
    public sealed class EngineBridge
    {
        public event Action<string, string> LogReceived;
        public event Action<int, string> ProgressChanged;

        public void Log(string level, string message)
        {
            var h = LogReceived;
            if (h != null) h(level ?? "INFO", message ?? "");
        }

        public void Progress(int percent, string text)
        {
            var h = ProgressChanged;
            if (h != null) h(Math.Max(0, Math.Min(100, percent)), text ?? "");
        }
    }

    public sealed class EngineResult
    {
        public Collection<PSObject> Output;
        public Exception Error;
        public readonly List<string> Errors = new List<string>();

        /// <summary>Dernier objet renvoyé possédant la propriété indiquée.</summary>
        public PSObject Find(string property)
        {
            if (Output == null) return null;
            for (int i = Output.Count - 1; i >= 0; i--)
            {
                var o = Output[i];
                if (o != null && o.Properties[property] != null) return o;
            }
            return null;
        }

        public string FirstString()
        {
            if (Output == null) return null;
            foreach (var o in Output)
                if (o != null && o.BaseObject is string) return (string)o.BaseObject;
            return null;
        }
    }

    public static class Engine
    {
        static string _script;

        public static string Script
        {
            get { return _script ?? (_script = Res.Text("Engine.ps1")); }
        }

        public static EngineResult Run(string action, IDictionary<string, object> parameters, EngineBridge bridge)
        {
            var result = new EngineResult();
            bridge = bridge ?? new EngineBridge();
            try
            {
                var iss = InitialSessionState.CreateDefault();
                // Le script est embarqué dans l'exécutable : la stratégie d'exécution du poste
                // (souvent Restricted ou AllSigned) ne doit pas l'empêcher de tourner.
                iss.ExecutionPolicy = Microsoft.PowerShell.ExecutionPolicy.Bypass;
                using (var runspace = RunspaceFactory.CreateRunspace(iss))
                {
                    runspace.Open();
                    using (var ps = PowerShell.Create())
                    {
                        ps.Runspace = runspace;
                        ps.AddScript(Script);
                        ps.AddParameter("Action", action);
                        ps.AddParameter("Bridge", bridge);
                        if (parameters != null)
                            foreach (var kv in parameters)
                                if (kv.Value != null) ps.AddParameter(kv.Key, kv.Value);

                        // Les erreurs non bloquantes du script sont relayées au journal en avertissements.
                        // DataAdded est déclenché sur le thread du pipeline, d'où le verrou.
                        var errors = ps.Streams.Error;
                        errors.DataAdded += (s, e) =>
                        {
                            try
                            {
                                string text = errors[e.Index].ToString();
                                lock (result.Errors) result.Errors.Add(text);
                                bridge.Log("WARN", text);
                            }
                            catch { }
                        };
                        result.Output = ps.Invoke();
                    }
                }
            }
            catch (Exception ex)
            {
                result.Error = ex;
            }
            return result;
        }
    }

    /// <summary>Accès simplifié aux objets PowerShell.</summary>
    public static class PSX
    {
        public static object Raw(PSObject o, string name)
        {
            if (o == null) return null;
            var p = o.Properties[name];
            return p == null ? null : p.Value;
        }

        /// <summary>
        /// Comme Raw, mais renvoie la valeur .NET enveloppée par un PSObject ;
        /// les PSCustomObject restent des PSObject pour pouvoir lire leurs propriétés.
        /// </summary>
        public static object Get(PSObject o, string name)
        {
            var v = Raw(o, name);
            var pso = v as PSObject;
            if (pso != null && !(pso.BaseObject is PSCustomObject)) return pso.BaseObject;
            return v;
        }

        public static string Str(PSObject o, string name)
        {
            var v = Get(o, name);
            return v == null ? "" : v.ToString();
        }

        public static bool Bool(PSObject o, string name)
        {
            var v = Get(o, name);
            if (v is bool) return (bool)v;
            bool b;
            return v != null && bool.TryParse(v.ToString(), out b) && b;
        }

        public static int Int(PSObject o, string name)
        {
            var v = Get(o, name);
            if (v == null) return 0;
            try { return Convert.ToInt32(v); } catch { return 0; }
        }

        public static PSObject Obj(PSObject o, string name)
        {
            var v = Raw(o, name);
            if (v == null) return null;
            return v as PSObject ?? new PSObject(v);
        }

        /// <summary>
        /// Énumère une propriété qui peut contenir une liste, un objet seul ou rien :
        /// PowerShell déroule les tableaux d'un seul élément, le code appelant n'a pas à le savoir.
        /// </summary>
        public static IEnumerable<PSObject> Items(PSObject o, string name)
        {
            var v = Raw(o, name);
            var pso = v as PSObject;
            if (pso != null) v = pso.BaseObject;
            if (v == null || v is PSCustomObject)
            {
                if (pso != null && v is PSCustomObject) yield return pso;
                yield break;
            }
            var en = v as IEnumerable;
            if (en != null && !(v is string))
            {
                foreach (var item in en)
                    if (item != null) yield return item as PSObject ?? new PSObject(item);
                yield break;
            }
            yield return new PSObject(v);
        }
    }

    public sealed class ModuleInfo
    {
        public readonly string Id, Title, Icon, Description, Impact;
        public readonly bool Recommended;
        public readonly bool Caution;

        ModuleInfo(string id, string title, string icon, string description, string impact,
                   bool recommended, bool caution)
        {
            Id = id;
            Title = title;
            Icon = icon;
            Description = description;
            Impact = impact;
            Recommended = recommended;
            Caution = caution;
        }

        // Ordre d'affichage des modules. L'identifiant est celui attendu par edge.ps1 (-Modules),
        // l'icône est un caractère de la police IconFont (Segoe Fluent Icons) définie dans Theme.xaml.

        public static readonly ModuleInfo[] All =
        {
            new ModuleInfo("Policies", "Stratégies de groupe", "",
                "Bloque l'installation et les mises à jour d'Edge (Stable, Beta, Dev, Canary), coupe le démarrage anticipé, l'exécution en arrière-plan, la télémétrie et les incitations à devenir navigateur par défaut.",
                "Méthode officielle Microsoft. WebView2 continue de recevoir ses mises à jour de sécurité.", true, false),
            new ModuleInfo("Block", "Blocage de l'exécution", "",
                "Empêche msedge.exe de démarrer, quel que soit le point d'entrée : raccourci, recherche Windows, widgets, liens « microsoft-edge: ».",
                "Avec la redirection intelligente, ces liens s'ouvrent dans votre navigateur par défaut.", true, false),
            new ModuleInfo("Shortcuts", "Raccourcis", "",
                "Retire les raccourcis Microsoft Edge du Bureau et du menu Démarrer. Ils sont sauvegardés et remis en place lors de la restauration.",
                "Aucun effet sur les autres applications.", true, false),
            new ModuleInfo("Tasks", "Tâches planifiées", "",
                "Désactive les tâches planifiées Microsoft Edge Update qui vérifient et réinstallent Edge.",
                "Suspend aussi les mises à jour automatiques de WebView2.", false, true),
            new ModuleInfo("Services", "Services", "",
                "Arrête et désactive les services Microsoft Edge Update et Microsoft Edge Elevation.",
                "Suspend aussi les mises à jour automatiques de WebView2.", false, true),
            new ModuleInfo("Hosts", "Blocage réseau", "",
                "Bloque les serveurs de mise à jour et de services d'Edge dans le fichier hosts (cache DNS vidé automatiquement).",
                "Microsoft Defender peut signaler une modification du fichier hosts.", false, true),
        };

        public static ModuleInfo Get(string id)
        {
            return All.FirstOrDefault(m => m.Id == id);
        }

        public static string[] Recommendeds
        {
            get { return All.Where(m => m.Recommended).Select(m => m.Id).ToArray(); }
        }

        public static string[] Ids
        {
            get { return All.Select(m => m.Id).ToArray(); }
        }
    }

    public sealed class ModuleState
    {
        public string Id, Title, State, Detail;
        public bool IsApplied { get { return State == "Applied"; } }
        public bool IsPartial { get { return State == "Partial"; } }
    }

    public sealed class LegacyItem
    {
        public string Id, Description;
        public bool Ambiguous;
    }

    public sealed class StatusModel
    {
        public string EngineVersion, ComputerName, UserName, OsName, Overall, BlockMode, LastApplied,
                      SearchEngine, LogFile, BackupDir;
        public bool IsAdmin, EdgeInstalled, WebView2Installed, DefaultIsEdge;
        public string EdgeVersion, EdgeChannels, WebView2Version, DefaultBrowserName, DefaultBrowserProgId;
        public int EdgeProcesses;
        public readonly List<ModuleState> Modules = new List<ModuleState>();
        public readonly List<string> AppliedModules = new List<string>();
        public readonly List<LegacyItem> Legacy = new List<LegacyItem>();

        public ModuleState Module(string id)
        {
            return Modules.FirstOrDefault(m => m.Id == id)
                ?? new ModuleState { Id = id, State = "NotApplied", Detail = "" };
        }

        public bool Protected { get { return Overall == "Protected"; } }

        public static StatusModel From(PSObject o)
        {
            var s = new StatusModel();
            if (o == null) return s;
            s.EngineVersion = PSX.Str(o, "EngineVersion");
            s.ComputerName = PSX.Str(o, "ComputerName");
            s.UserName = PSX.Str(o, "UserName");
            s.OsName = PSX.Str(o, "OsName");
            s.IsAdmin = PSX.Bool(o, "IsAdmin");
            s.Overall = PSX.Str(o, "Overall");
            s.BlockMode = PSX.Str(o, "BlockMode");
            s.LastApplied = PSX.Str(o, "LastApplied");
            s.SearchEngine = PSX.Str(o, "SearchEngine");
            s.LogFile = PSX.Str(o, "LogFile");
            s.BackupDir = PSX.Str(o, "BackupDir");
            s.EdgeProcesses = PSX.Int(o, "EdgeProcesses");

            var edge = PSX.Obj(o, "Edge");
            s.EdgeInstalled = PSX.Bool(edge, "Installed");
            s.EdgeVersion = PSX.Str(edge, "Version");
            s.EdgeChannels = PSX.Str(edge, "Channels");

            var wv = PSX.Obj(o, "WebView2");
            s.WebView2Installed = PSX.Bool(wv, "Installed");
            s.WebView2Version = PSX.Str(wv, "Version");

            var br = PSX.Obj(o, "DefaultBrowser");
            s.DefaultBrowserName = PSX.Str(br, "Name");
            s.DefaultBrowserProgId = PSX.Str(br, "ProgId");
            s.DefaultIsEdge = PSX.Bool(br, "IsEdge");

            foreach (var m in PSX.Items(o, "Modules"))
                s.Modules.Add(new ModuleState
                {
                    Id = PSX.Str(m, "Id"),
                    Title = PSX.Str(m, "Title"),
                    State = PSX.Str(m, "State"),
                    Detail = PSX.Str(m, "Detail")
                });
            foreach (var m in PSX.Items(o, "AppliedModules"))
            {
                var id = m.BaseObject as string ?? m.ToString();
                if (!string.IsNullOrEmpty(id)) s.AppliedModules.Add(id);
            }
            foreach (var l in PSX.Items(o, "Legacy"))
                s.Legacy.Add(new LegacyItem
                {
                    Id = PSX.Str(l, "Id"),
                    Description = PSX.Str(l, "Description"),
                    Ambiguous = PSX.Bool(l, "Ambiguous")
                });
            return s;
        }
    }

    public sealed class ActionResult
    {
        public string Action;
        public bool Success;
        public int ExitCode = 1;
        public int Errors;
        public readonly List<ActionLine> Lines = new List<ActionLine>();

        public sealed class ActionLine
        {
            public string Module, Title, Status, Message;
        }

        public static ActionResult From(EngineResult r)
        {
            var a = new ActionResult();
            if (r.Error != null)
            {
                a.Success = false;
                // Code 3 (droits insuffisants) si le moteur a refusé de s'exécuter sans élévation.
                a.ExitCode = r.Error.Message.IndexOf("administrateur", StringComparison.OrdinalIgnoreCase) >= 0 ? 3 : 1;
                a.Lines.Add(new ActionLine
                {
                    Module = "Engine",
                    Title = "Moteur",
                    Status = "ERROR",
                    Message = r.Error.Message
                });
                a.Errors = 1;
                return a;
            }
            var o = r.Find("Results");
            if (o == null)
            {
                a.Lines.Add(new ActionLine
                {
                    Module = "Engine",
                    Title = "Moteur",
                    Status = "ERROR",
                    Message = "Aucun résultat renvoyé par le moteur."
                });
                a.Errors = 1;
                return a;
            }
            a.Action = PSX.Str(o, "Action");
            a.Success = PSX.Bool(o, "Success");
            a.ExitCode = PSX.Int(o, "ExitCode");
            a.Errors = PSX.Int(o, "Errors");
            foreach (var l in PSX.Items(o, "Results"))
                a.Lines.Add(new ActionLine
                {
                    Module = PSX.Str(l, "Module"),
                    Title = PSX.Str(l, "Title"),
                    Status = PSX.Str(l, "Status"),
                    Message = PSX.Str(l, "Message")
                });
            return a;
        }
    }
}
