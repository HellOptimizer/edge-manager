using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Documents;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Shapes;
using System.Windows.Threading;

namespace EdgeManager
{
    public sealed class MainController
    {
        public readonly Window Window;
        readonly Settings S;
        readonly bool ReadOnly;
        StatusModel Status;
        bool Busy;
        bool Initializing = true;
        readonly StringBuilder LogText = new StringBuilder();
        readonly Dictionary<string, CheckBox> ModuleChecks = new Dictionary<string, CheckBox>();
        readonly Dictionary<string, ContentControl> CardChips = new Dictionary<string, ContentControl>();
        readonly Dictionary<string, TextBlock> CardDetails = new Dictionary<string, TextBlock>();
        readonly List<Button> ActionButtons = new List<Button>();
        DispatcherTimer ToastTimer;

        // Éléments XAML
        readonly Grid RootGrid, HeroBusy, TitleSpinner, HeroSpinner, AboutGrid;
        readonly RadioButton NavDashboard, NavModules, NavJournal, NavTools, NavAbout, PresetRecommended, PresetStrict;
        readonly FrameworkElement[] Pages;
        readonly RadioButton[] NavItems;
        readonly StackPanel Banners, ModuleSummary, ModuleCards, ToolRows, SearchPanel;
        readonly WrapPanel HeroMeta;
        readonly Ellipse HeroHalo, HeroRing, SideStatusDot;
        readonly TextBlock HeroIcon, HeroTitle, HeroText, HeroBusyText, HeroBusyPct, PresetHint, TitleText, SideStatusText, SideVersion,
                           TileEdgeValue, TileEdgeSub, TileWvValue, TileWvSub, TileBrowserValue, TileBrowserSub, TileProcValue, TileProcSub,
                           ToastIcon, ToastText, AboutVersion, JournalSubtitle;
        readonly ProgressBar TopProgress, HeroProgress;
        readonly Button BtnDisable, BtnEnable, BtnRefresh, BtnApplySel, BtnRestoreSel, BtnMax;
        readonly RichTextBox LogBox;
        readonly Border Toast;
        readonly CheckBox OptRedirect, OptRestorePoint;
        readonly TextBox CliText;
        readonly Dictionary<string, RadioButton> SearchRadios = new Dictionary<string, RadioButton>();

        public MainController(Settings settings, bool readOnly)
        {
            S = settings;
            ReadOnly = readOnly;
            Window = (Window)Res.Xaml("MainWindow.xaml");
            try { Window.Icon = Res.Icon(); } catch { }
            Window.Title = AppInfo.Name + " " + AppInfo.Version;

            // Éléments nommés de MainWindow.xaml (E lève une exception explicite si un nom manque).
            RootGrid = E<Grid>("RootGrid");
            NavDashboard = E<RadioButton>("NavDashboard");
            NavModules = E<RadioButton>("NavModules");
            NavJournal = E<RadioButton>("NavJournal");
            NavTools = E<RadioButton>("NavTools");
            NavAbout = E<RadioButton>("NavAbout");
            NavItems = new[] { NavDashboard, NavModules, NavJournal, NavTools, NavAbout };
            Pages = new FrameworkElement[]
            {
                E<FrameworkElement>("PageDashboard"),
                E<FrameworkElement>("PageModules"),
                E<FrameworkElement>("PageJournal"),
                E<FrameworkElement>("PageTools"),
                E<FrameworkElement>("PageAbout")
            };
            Banners = E<StackPanel>("Banners");
            ModuleSummary = E<StackPanel>("ModuleSummary");
            ModuleCards = E<StackPanel>("ModuleCards");
            ToolRows = E<StackPanel>("ToolRows");
            SearchPanel = E<StackPanel>("SearchPanel");
            HeroMeta = E<WrapPanel>("HeroMeta");
            HeroHalo = E<Ellipse>("HeroHalo");
            HeroRing = E<Ellipse>("HeroRing");
            SideStatusDot = E<Ellipse>("SideStatusDot");
            HeroIcon = E<TextBlock>("HeroIcon");
            HeroTitle = E<TextBlock>("HeroTitle");
            HeroText = E<TextBlock>("HeroText");
            HeroBusy = E<Grid>("HeroBusy");
            HeroBusyText = E<TextBlock>("HeroBusyText");
            HeroBusyPct = E<TextBlock>("HeroBusyPct");
            HeroSpinner = E<Grid>("HeroSpinner");
            TitleSpinner = E<Grid>("TitleSpinner");
            PresetHint = E<TextBlock>("PresetHint");
            TitleText = E<TextBlock>("TitleText");
            SideStatusText = E<TextBlock>("SideStatusText");
            SideVersion = E<TextBlock>("SideVersion");
            TileEdgeValue = E<TextBlock>("TileEdgeValue");
            TileEdgeSub = E<TextBlock>("TileEdgeSub");
            TileWvValue = E<TextBlock>("TileWvValue");
            TileWvSub = E<TextBlock>("TileWvSub");
            TileBrowserValue = E<TextBlock>("TileBrowserValue");
            TileBrowserSub = E<TextBlock>("TileBrowserSub");
            TileProcValue = E<TextBlock>("TileProcValue");
            TileProcSub = E<TextBlock>("TileProcSub");
            ToastIcon = E<TextBlock>("ToastIcon");
            ToastText = E<TextBlock>("ToastText");
            Toast = E<Border>("Toast");
            AboutVersion = E<TextBlock>("AboutVersion");
            AboutGrid = E<Grid>("AboutGrid");
            JournalSubtitle = E<TextBlock>("JournalSubtitle");
            TopProgress = E<ProgressBar>("TopProgress");
            HeroProgress = E<ProgressBar>("HeroProgress");
            BtnDisable = E<Button>("BtnDisable");
            BtnEnable = E<Button>("BtnEnable");
            BtnRefresh = E<Button>("BtnRefresh");
            BtnApplySel = E<Button>("BtnApplySel");
            BtnRestoreSel = E<Button>("BtnRestoreSel");
            BtnMax = E<Button>("BtnMax");
            PresetRecommended = E<RadioButton>("PresetRecommended");
            PresetStrict = E<RadioButton>("PresetStrict");
            LogBox = E<RichTextBox>("LogBox");
            OptRedirect = E<CheckBox>("OptRedirect");
            OptRestorePoint = E<CheckBox>("OptRestorePoint");
            CliText = E<TextBox>("CliText");
            SearchRadios["bing"] = E<RadioButton>("SeBing");
            SearchRadios["google"] = E<RadioButton>("SeGoogle");
            SearchRadios["duckduckgo"] = E<RadioButton>("SeDuck");
            SearchRadios["qwant"] = E<RadioButton>("SeQwant");
            SearchRadios["ecosia"] = E<RadioButton>("SeEcosia");
            SearchRadios["brave"] = E<RadioButton>("SeBrave");

            ActionButtons.AddRange(new[] { BtnDisable, BtnEnable, BtnApplySel, BtnRestoreSel });

            InitLog();
            WireChrome();
            WireNavigation();
            BuildModuleCards();
            BuildToolRows();
            InitOptions();
            InitCli();
            AboutVersion.Text = "Version " + AppInfo.Version + "  ·  " + AppInfo.Company;
            SideVersion.Text = "Version " + AppInfo.Version + "  ·  " + (ReadOnly ? "Lecture seule" : "Administrateur");

            BtnDisable.Click += (s, e) => DoDisable(PresetStrict.IsChecked == true ? ModuleInfo.Ids : ModuleInfo.Recommendeds, true);
            BtnEnable.Click += (s, e) => DoEnable(null);
            BtnRefresh.Click += async (s, e) => await RefreshAsync();
            BtnApplySel.Click += (s, e) => DoDisable(SelectedModules(), false);
            BtnRestoreSel.Click += (s, e) => DoEnable(SelectedModules());
            E<Button>("SelRecommended").Click += (s, e) => SelectModules(ModuleInfo.Recommendeds);
            E<Button>("SelAll").Click += (s, e) => SelectModules(ModuleInfo.Ids);
            E<Button>("SelNone").Click += (s, e) => SelectModules(new string[0]);
            E<Button>("BtnLogCopy").Click += (s, e) =>
            {
                try
                {
                    Clipboard.SetText(LogText.ToString());
                    ShowToast("Success", "Journal copié dans le presse-papiers.");
                }
                catch { }
            };
            E<Button>("BtnLogClear").Click += (s, e) => LogBox.Document.Blocks.Clear();
            E<Button>("BtnLogFolder").Click += (s, e) => OpenFolderOrToast(AppInfo.LogDir);
            E<Button>("BtnCopyCli").Click += (s, e) =>
            {
                try
                {
                    Clipboard.SetText(CliText.Text);
                    ShowToast("Success", "Commandes copiées.");
                }
                catch { }
            };
            E<Hyperlink>("AboutLink").Click += (s, e) => Native.OpenUrl(AppInfo.Website);
            E<Button>("BtnSupport").Click += (s, e) => Native.OpenUrl(Updates.SupportUrl);
            E<Button>("BtnDonate").Click += (s, e) => Native.OpenUrl(Updates.SupportUrl);
            E<Button>("BtnUpdateCheck").Click += async (s, e) => await CheckUpdateAsync();
            E<Button>("BtnUpdateGet").Click += (s, e) => Native.OpenUrl(Updates.DownloadUrl);
            E<Button>("BtnUpdateNotes").Click += (s, e) => { if (!string.IsNullOrEmpty(LastUpdate.ReleaseUrl)) Native.OpenUrl(LastUpdate.ReleaseUrl); };

            PresetRecommended.Checked += (s, e) => OnPresetChanged("Recommended");
            PresetStrict.Checked += (s, e) => OnPresetChanged("Strict");
            (S.Preset == "Strict" ? PresetStrict : PresetRecommended).IsChecked = true;
            OnPresetChanged(S.Preset);

            Window.SourceInitialized += (s, e) => Native.ApplyWindowFrame(Window, Theme.IsDark);
            Window.Loaded += async (s, e) =>
            {
                StartSpinner(TitleSpinner);
                StartSpinner(HeroSpinner);
                Initializing = false;
                await RefreshAsync();
            };
            Window.KeyDown += async (s, e) => { if (e.Key == Key.F5 && !Busy) await RefreshAsync(); };
            Window.Closing += (s, e) =>
            {
                if (Busy) { e.Cancel = true; ShowToast("Warning", "Une opération est en cours : patientez quelques secondes."); }
            };
            ApplyAccessState();
        }

        T E<T>(string name) where T : class
        {
            var o = Window.FindName(name) as T;
            if (o == null) throw new InvalidOperationException("Élément d'interface introuvable : " + name);
            return o;
        }

        #region Fenêtre et navigation

        void WireChrome()
        {
            E<Button>("BtnMin").Click += (s, e) => Window.WindowState = WindowState.Minimized;
            BtnMax.Click += (s, e) => Window.WindowState = Window.WindowState == WindowState.Maximized ? WindowState.Normal : WindowState.Maximized;
            E<Button>("BtnClose").Click += (s, e) => Window.Close();
            Window.StateChanged += (s, e) =>
            {
                bool max = Window.WindowState == WindowState.Maximized;
                RootGrid.Margin = max ? new Thickness(8) : new Thickness(0);
                BtnMax.Content = max ? "\uE923" : "\uE922";
                BtnMax.ToolTip = max ? "Restaurer" : "Agrandir";
            };
        }

        void WireNavigation()
        {
            for (int i = 0; i < NavItems.Length; i++)
            {
                int index = i;
                NavItems[i].Checked += (s, e) => ShowPage(index);
            }
        }

        void ShowPage(int index)
        {
            for (int i = 0; i < Pages.Length; i++) Pages[i].Visibility = i == index ? Visibility.Visible : Visibility.Collapsed;
            if (NavItems[index].IsChecked != true) NavItems[index].IsChecked = true;
        }

        static void StartSpinner(Grid g)
        {
            var rt = new RotateTransform();
            g.RenderTransform = rt;
            rt.BeginAnimation(RotateTransform.AngleProperty,
                new DoubleAnimation(0, 360, TimeSpan.FromSeconds(0.9)) { RepeatBehavior = RepeatBehavior.Forever });
        }

        void ApplyAccessState()
        {
            bool enabled = !Busy && !ReadOnly;
            foreach (var b in ActionButtons) b.IsEnabled = enabled;
            foreach (var c in ModuleChecks.Values) c.IsEnabled = !Busy;
            PresetRecommended.IsEnabled = PresetStrict.IsEnabled = !Busy;
            BtnRefresh.IsEnabled = !Busy;
            foreach (UIElement row in ToolRows.Children)
            {
                var b = row is FrameworkElement ? ((FrameworkElement)row).Tag as Button : null;
                if (b != null) b.IsEnabled = !Busy && (!ReadOnly || "ro".Equals(b.Tag));
            }
        }

        void SetBusy(bool busy, string text, bool withProgress)
        {
            Busy = busy;
            HeroBusy.Visibility = busy ? Visibility.Visible : Visibility.Collapsed;
            HeroProgress.Visibility = withProgress ? Visibility.Visible : Visibility.Collapsed;
            TitleSpinner.Visibility = busy ? Visibility.Visible : Visibility.Collapsed;
            TopProgress.Visibility = busy && withProgress ? Visibility.Visible : Visibility.Hidden;
            TopProgress.Value = 0;
            HeroProgress.Value = 0;
            HeroBusyText.Text = text ?? "";
            HeroBusyPct.Text = "";
            TitleText.Text = busy ? text : "";
            Window.Cursor = busy ? Cursors.AppStarting : null;
            ApplyAccessState();
        }

        void OnProgress(int percent, string text)
        {
            if (!Busy) return;
            if (!string.IsNullOrEmpty(text)) { HeroBusyText.Text = text; TitleText.Text = text; }
            HeroBusyPct.Text = percent + " %";
            HeroProgress.Value = percent;
            TopProgress.Value = percent;
        }

        #endregion

        #region Moteur

        Task<EngineResult> RunEngineAsync(string action, Dictionary<string, object> parameters)
        {
            var bridge = new EngineBridge();
            var d = Window.Dispatcher;
            bridge.LogReceived += (level, msg) => d.BeginInvoke(new Action(() => AppendLog(level, msg)));
            bridge.ProgressChanged += (pct, txt) => d.BeginInvoke(new Action(() => OnProgress(pct, txt)));
            return Task.Run(() => Engine.Run(action, parameters, bridge));
        }

        async Task RefreshAsync()
        {
            if (Busy) return;
            SetBusy(true, "Analyse du système…", false);
            var r = await RunEngineAsync("Status", null);
            SetBusy(false, null, false);
            if (r.Error != null)
            {
                AppendLog("ERROR", "Analyse impossible : " + r.Error.Message);
                HeroTitle.Text = "Analyse impossible";
                HeroText.Text = r.Error.Message;
                return;
            }
            var o = r.Find("Overall");
            if (o == null) { AppendLog("ERROR", "Le moteur n'a renvoyé aucun état."); return; }
            Status = StatusModel.From(o);
            Render();
        }

        async Task RunAction(string action, Dictionary<string, object> parameters, string busyText, string successText)
        {
            SetBusy(true, busyText, true);
            var r = await RunEngineAsync(action, parameters);
            var result = ActionResult.From(r);
            if (r.Error != null) AppendLog("ERROR", r.Error.Message);
            SetBusy(false, null, false);
            await RefreshAsync();
            if (result.Success) ShowToast("Success", successText);
            else ShowResultDialog(result);
        }

        void ShowResultDialog(ActionResult result)
        {
            var bullets = result.Lines
                .Select(l => (l.Status == "ERROR" ? "!" : "")
                             + (string.IsNullOrEmpty(l.Title) ? l.Module : l.Title) + " : " + l.Message)
                .ToList();
            bool partial = result.ExitCode == 2;
            int choice = Dialogs.Show(Window, partial ? DialogKind.Warning : DialogKind.Danger,
                partial ? "Opération terminée avec des erreurs" : "L'opération a échoué",
                partial ? "Certaines étapes n'ont pas pu être réalisées. Les autres ont été appliquées normalement et restent réversibles."
                        : "Aucune modification n'a pu être appliquée. Consultez le journal pour le détail.",
                bullets,
                new DialogButton("Voir le journal", "SecondaryButton"),
                new DialogButton("Fermer", "PrimaryButton", true, true));
            if (choice == 0) ShowPage(2);
        }

        bool EnsureWritable()
        {
            if (!ReadOnly) return true;
            int c = Dialogs.Show(Window, DialogKind.Warning, "Droits administrateur requis",
                "Edge Manager est ouvert en lecture seule. Relancez-le en tant qu'administrateur pour modifier la configuration.", null,
                new DialogButton("Annuler", "SecondaryButton", false, true),
                new DialogButton("Relancer en administrateur", "PrimaryButton", true));
            if (c == 1) RelaunchElevated();
            return false;
        }

        void RelaunchElevated()
        {
            try
            {
                Gui.ReleaseInstance();
                Elevation.StartElevated("");
                Application.Current.Shutdown();
            }
            catch (Win32Exception)
            {
                Gui.ClaimInstance();
                ShowToast("Warning", "Élévation refusée : Edge Manager reste en lecture seule.");
            }
        }

        #endregion

        #region Actions

        async void DoDisable(string[] modules, bool fromDashboard)
        {
            if (Busy || !EnsureWritable()) return;
            if (modules.Length == 0) { ShowToast("Warning", "Sélectionnez au moins un module."); return; }

            if (Status != null && Status.DefaultIsEdge && modules.Contains("Block"))
            {
                int c = Dialogs.Show(Window, DialogKind.Warning, "Edge est votre navigateur par défaut",
                    "Une fois Edge bloqué, les liens ne pourront plus s'ouvrir automatiquement. Choisissez d'abord un autre navigateur par défaut dans les paramètres Windows.",
                    null,
                    new DialogButton("Annuler", "GhostButton", false, true),
                    new DialogButton("Continuer quand même", "SecondaryButton"),
                    new DialogButton("Choisir un navigateur", "PrimaryButton", true));
                if (c == 2) { Native.OpenUrl("ms-settings:defaultapps"); return; }
                if (c != 1) return;
            }

            var bullets = modules.Select(m => ModuleInfo.Get(m).Title).ToList();
            if (modules.Contains("Block") && S.Redirect) bullets[Array.IndexOf(modules, "Block")] += " (avec redirection des liens)";
            if (Status != null && Status.EdgeProcesses > 0 && modules.Contains("Block"))
                bullets.Add("!Edge est ouvert : il va être fermé (les onglets non enregistrés seront perdus).");
            if (modules.Contains("Tasks") || modules.Contains("Services"))
                bullets.Add("!Les mises à jour automatiques de WebView2 seront suspendues.");
            if (modules.Contains("Hosts"))
                bullets.Add("!Microsoft Defender peut signaler la modification du fichier hosts.");
            if (Status != null && Status.Legacy.Count > 0)
                bullets.Add("Les résidus de la version 2.0 seront nettoyés au passage.");
            if (S.RestorePoint)
                bullets.Add("Un point de restauration système sera créé au préalable.");

            string title = fromDashboard ? "Désactiver Microsoft Edge ?" : "Appliquer les modules sélectionnés ?";
            if (!Dialogs.Confirm(Window, DialogKind.Question, title,
                "Les protections suivantes vont être appliquées. Tout reste réversible à l'aide de « Restaurer Edge ».",
                bullets, fromDashboard ? "Désactiver Edge" : "Appliquer")) return;

            var p = new Dictionary<string, object>();
            p["Modules"] = modules;
            if (S.Redirect) { p["RedirectorSource"] = AppInfo.ExePath; p["SearchEngine"] = S.SearchEngine; }
            if (S.RestorePoint) p["RestorePoint"] = true;
            await RunAction("Disable", p, "Désactivation de Microsoft Edge…",
                fromDashboard ? "Microsoft Edge a été désactivé." : "Modules appliqués avec succès.");
        }

        async void DoEnable(string[] modules)
        {
            if (Busy || !EnsureWritable()) return;
            if (modules != null && modules.Length == 0) { ShowToast("Warning", "Sélectionnez au moins un module."); return; }
            bool full = modules == null;
            var bullets = new List<string>();
            if (full)
            {
                bullets.Add("Toutes les modifications d'Edge Manager sont annulées.");
                bullets.Add("Les valeurs d'origine du registre, des services et des tâches sont rétablies.");
                bullets.Add("Les raccourcis retirés sont remis en place.");
            }
            else bullets.AddRange(modules.Select(m => ModuleInfo.Get(m).Title));
            if (!Dialogs.Confirm(Window, DialogKind.Question, full ? "Restaurer Microsoft Edge ?" : "Restaurer les modules sélectionnés ?",
                full ? "Edge retrouvera exactement l'état dans lequel il se trouvait avant l'intervention d'Edge Manager."
                     : "Les modules suivants vont être retirés et leurs valeurs d'origine rétablies.",
                bullets, "Restaurer")) return;
            var p = new Dictionary<string, object>();
            if (!full) p["Modules"] = modules;
            await RunAction("Enable", p, "Restauration de Microsoft Edge…",
                full ? "Microsoft Edge a été restauré dans son état d'origine." : "Modules restaurés.");
        }

        async void DoRepair()
        {
            if (Busy || !EnsureWritable()) return;
            if (Status != null && Status.Legacy.Count == 0)
            {
                Dialogs.Info(Window, "Aucun résidu détecté", "Ce poste ne contient aucun réglage hérité de la version 2.0.");
                return;
            }
            var bullets = Status == null ? null : Status.Legacy.Select(l => l.Description).ToList();
            if (!Dialogs.Confirm(Window, DialogKind.Question, "Réparer les résidus de la version 2.0 ?",
                "Les réglages incorrects ou inutiles suivants vont être retirés :", bullets, "Réparer")) return;
            await RunAction("Repair", new Dictionary<string, object>(), "Réparation en cours…", "Résidus de la version 2.0 nettoyés.");
        }

        async void DoCleanData()
        {
            if (Busy || !EnsureWritable()) return;
            if (!Dialogs.Confirm(Window, DialogKind.Danger, "Supprimer les données de navigation Edge ?",
                "Cette opération est irréversible. Les éléments suivants de l'utilisateur " + Environment.UserName + " seront définitivement effacés :",
                new List<string>
                {
                    "Favoris et historique",
                    "Mots de passe et données de formulaires enregistrés",
                    "Extensions, cookies et cache",
                    "!Edge sera fermé s'il est ouvert."
                },
                "Supprimer définitivement", true)) return;
            await RunAction("CleanUserData", new Dictionary<string, object>(), "Suppression des données Edge…", "Données de navigation Edge supprimées.");
        }

        #endregion

        #region Rendu

        void Render()
        {
            if (Status == null) return;
            RenderHero();
            RenderBanners();
            RenderTiles();
            RenderModuleSummary();
            RenderModuleCards();
            RenderAbout();
            RenderSidebar();
        }

        string BrowserLabel { get { return string.IsNullOrEmpty(Status.DefaultBrowserName) ? "votre navigateur par défaut" : Status.DefaultBrowserName; } }

        void RenderHero()
        {
            string title, text, color, soft, glyph;
            switch (Status.Overall)
            {
                case "Protected":
                    color = "Success"; soft = "SuccessSoft"; glyph = "\uEA18";
                    title = Status.EdgeInstalled ? "Microsoft Edge est désactivé" : "Microsoft Edge est bloqué";
                    text = Status.EdgeInstalled ? "Edge ne peut plus être lancé ni mis à jour sur ce poste."
                                                : "Edge n'est pas installé : sa réinstallation et toute exécution future sont bloquées.";
                    if (Status.BlockMode == "Redirect") text += " Les liens qui lui étaient destinés s'ouvrent dans " + BrowserLabel + ".";
                    break;
                case "Partial":
                    color = "Warning"; soft = "WarningSoft"; glyph = "\uE7BA";
                    title = "Protection partielle";
                    text = Status.Module("Block").IsApplied
                        ? "Edge est bloqué, mais certaines stratégies ne sont pas en place. Désactivez Edge à nouveau pour compléter la protection."
                        : "Certaines protections sont en place, mais Edge peut encore être lancé. Désactivez Edge pour compléter la protection.";
                    break;
                default:
                    color = "Info"; soft = "InfoSoft";
                    if (Status.EdgeInstalled)
                    {
                        glyph = "\uE774";
                        title = "Microsoft Edge est actif";
                        text = "Aucune protection n'est appliquée. « Désactiver Edge » bloque son exécution et ses mises à jour, de façon entièrement réversible.";
                    }
                    else
                    {
                        glyph = "\uE946";
                        title = "Microsoft Edge n'est pas installé";
                        text = "Windows Update ou Microsoft Edge Update peuvent toutefois le réinstaller. Appliquez la protection pour l'en empêcher.";
                    }
                    break;
            }
            HeroTitle.Text = title;
            HeroText.Text = text;
            HeroIcon.Text = glyph;
            HeroIcon.SetResourceReference(TextBlock.ForegroundProperty, color);
            HeroHalo.SetResourceReference(Shape.FillProperty, soft);
            HeroRing.SetResourceReference(Shape.StrokeProperty, color);

            HeroMeta.Children.Clear();
            if (Status.AppliedModules.Count > 0)
            {
                HeroMeta.Children.Add(MetaChip("\uEA18", "Profil " + ProfileName(Status.AppliedModules)));
                DateTime when;
                if (DateTime.TryParseExact(Status.LastApplied, "yyyy-MM-dd HH:mm:ss", CultureInfo.InvariantCulture, DateTimeStyles.None, out when))
                    HeroMeta.Children.Add(MetaChip("\uE787", "Appliqué le " + when.ToString("dd/MM/yyyy 'à' HH:mm")));
            }
            if (Status.BlockMode == "Redirect") HeroMeta.Children.Add(MetaChip("\uE71B", "Liens redirigés vers " + BrowserLabel));
            else if (Status.BlockMode == "Silent") HeroMeta.Children.Add(MetaChip("\uE8D8", "Blocage silencieux"));
            if (!string.IsNullOrEmpty(Status.OsName)) HeroMeta.Children.Add(MetaChip("\uE7F8", Status.OsName));

            BtnEnable.Visibility = Visibility.Visible;
        }

        static string ProfileName(List<string> modules)
        {
            var set = new HashSet<string>(modules);
            if (set.SetEquals(ModuleInfo.Ids)) return "Strict";
            if (set.SetEquals(ModuleInfo.Recommendeds)) return "Recommandé";
            return "Personnalisé";
        }

        UIElement MetaChip(string glyph, string text)
        {
            var b = new Border { CornerRadius = new CornerRadius(6), Padding = new Thickness(9, 4, 10, 5), Margin = new Thickness(0, 0, 8, 6) };
            b.SetResourceReference(Border.BackgroundProperty, "Surface2");
            b.SetResourceReference(Border.BorderBrushProperty, "Border");
            b.BorderThickness = new Thickness(1);
            var sp = new StackPanel { Orientation = Orientation.Horizontal };
            var ic = new TextBlock { Text = glyph, FontSize = 11, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 7, 0) };
            ic.SetResourceReference(TextBlock.FontFamilyProperty, "IconFont");
            ic.SetResourceReference(TextBlock.ForegroundProperty, "TextDim");
            var t = new TextBlock { Text = text, FontSize = 11.5, VerticalAlignment = VerticalAlignment.Center };
            t.SetResourceReference(TextBlock.ForegroundProperty, "TextDim");
            sp.Children.Add(ic);
            sp.Children.Add(t);
            b.Child = sp;
            return b;
        }

        void RenderBanners()
        {
            Banners.Children.Clear();
            if (ReadOnly)
                AddBanner("Warning", "\uE72E", "Mode lecture seule",
                    "Les droits administrateur sont nécessaires pour modifier la configuration.", "Relancer en administrateur", RelaunchElevated);
            if (Status.Module("Block").State == "Partial" && Status.BlockMode == "Broken")
                AddBanner("Danger", "\uE783", "Le redirecteur d'Edge Manager est introuvable",
                    "Windows ne peut plus traiter les liens destinés à Edge. Réappliquez le blocage pour corriger.", "Réappliquer",
                    () => DoDisable(new[] { "Block" }, false));
            // Modules appliqués avec Edge Manager, puis défaits par autre chose (mise à jour de Windows ou d'Edge, autre logiciel).
            // « NotApplicable » n'en fait pas partie (rien à protéger, par exemple aucun raccourci Edge quand Edge est absent),
            // et le cas du redirecteur introuvable a son propre bandeau juste au-dessus.
            var undone = Status.AppliedModules
                .Where(id => Status.Module(id).State == "Partial" || Status.Module(id).State == "NotApplied")
                .Where(id => !(id == "Block" && Status.BlockMode == "Broken"))
                .ToArray();
            if (undone.Length > 0)
                AddBanner("Warning", "\uE7BA",
                    undone.Length == 1 ? "Un module ne protège plus ce poste" : undone.Length + " modules ne protègent plus ce poste",
                    "Appliqué" + (undone.Length > 1 ? "s" : "") + " avec Edge Manager, " + (undone.Length > 1 ? "ils ne sont" : "il n'est")
                        + " plus en place, souvent après une mise à jour de Windows ou d'Edge\u00a0: "
                        + string.Join(", ", undone.Select(id => Status.Module(id).Title ?? id)) + ".",
                    "Réappliquer", () => DoDisable(undone, false));
            if (Status.Legacy.Count > 0)
                AddBanner("Warning", "\uE90F", Status.Legacy.Count + " résidu(s) de l'ancienne version 2.0 détecté(s)",
                    string.Join(" · ", Status.Legacy.Select(l => l.Description).Take(3)) + (Status.Legacy.Count > 3 ? " …" : ""),
                    "Réparer", DoRepair);
            if (Status.DefaultIsEdge)
                AddBanner("Info", "\uE71B", "Microsoft Edge est votre navigateur par défaut",
                    "Choisissez un autre navigateur avant de désactiver Edge pour que vos liens continuent de s'ouvrir.",
                    "Choisir un navigateur", () => Native.OpenUrl("ms-settings:defaultapps"));
        }

        void AddBanner(string tone, string glyph, string title, string text, string buttonText, Action action)
        {
            var b = new Border
            {
                CornerRadius = new CornerRadius(10),
                Padding = new Thickness(16, 12, 12, 12),
                Margin = new Thickness(0, 0, 0, 12),
                BorderThickness = new Thickness(1)
            };
            b.SetResourceReference(Border.BackgroundProperty, tone + "Soft");
            b.SetResourceReference(Border.BorderBrushProperty, tone + "Soft");
            var g = new Grid();
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            g.ColumnDefinitions.Add(new ColumnDefinition());
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            var ic = new TextBlock { Text = glyph, FontSize = 17, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 14, 0) };
            ic.SetResourceReference(TextBlock.FontFamilyProperty, "IconFont");
            ic.SetResourceReference(TextBlock.ForegroundProperty, tone);
            var sp = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            sp.Children.Add(new TextBlock { Text = title, FontWeight = FontWeights.SemiBold, TextWrapping = TextWrapping.Wrap });
            var t = new TextBlock { Text = text, FontSize = 12.5, TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 2, 0, 0) };
            t.SetResourceReference(TextBlock.ForegroundProperty, "TextDim");
            sp.Children.Add(t);
            Grid.SetColumn(sp, 1);
            g.Children.Add(ic);
            g.Children.Add(sp);
            if (buttonText != null)
            {
                var btn = new Button { Content = buttonText, Margin = new Thickness(14, 0, 0, 0), Height = 32, VerticalAlignment = VerticalAlignment.Center };
                btn.SetResourceReference(FrameworkElement.StyleProperty, "SecondaryButton");
                btn.Click += (s, e) => action();
                btn.IsEnabled = !Busy;
                Grid.SetColumn(btn, 2);
                g.Children.Add(btn);
            }
            b.Child = g;
            Banners.Children.Add(b);
        }

        void RenderTiles()
        {
            TileEdgeValue.Text = Status.EdgeInstalled ? Status.EdgeVersion : "Non installé";
            TileEdgeSub.Text = Status.EdgeInstalled ? "Canal " + Status.EdgeChannels : "Aucune installation détectée";

            bool updatesSuspended = Status.Module("Tasks").IsApplied || Status.Module("Services").IsApplied;
            TileWvValue.Text = Status.WebView2Installed ? Status.WebView2Version : "Absent";
            TileWvSub.Text = !Status.WebView2Installed ? "Requis par Teams, Outlook, Widgets…"
                           : updatesSuspended ? "Mises à jour suspendues (strict)" : "Mises à jour actives";

            TileBrowserValue.Text = string.IsNullOrEmpty(Status.DefaultBrowserName) ? "Non défini" : Status.DefaultBrowserName;
            TileBrowserSub.Text = Status.DefaultIsEdge ? "À changer avant la désactivation"
                                : Status.BlockMode == "Redirect" ? "Reçoit les liens destinés à Edge" : "Ouvre les liens de Windows";
            TileBrowserValue.SetResourceReference(TextBlock.ForegroundProperty, Status.DefaultIsEdge ? "Warning" : "Text");

            TileProcValue.Text = Status.EdgeProcesses.ToString();
            TileProcSub.Text = Status.EdgeProcesses == 0 ? "Aucun processus actif" : "Edge est en cours d'exécution";
        }

        void RenderModuleSummary()
        {
            ModuleSummary.Children.Clear();
            for (int i = 0; i < ModuleInfo.All.Length; i++)
            {
                var info = ModuleInfo.All[i];
                var state = Status.Module(info.Id);
                if (i > 0)
                {
                    var sep = new Border { Height = 1, Margin = new Thickness(14, 0, 14, 0) };
                    sep.SetResourceReference(Border.BackgroundProperty, "Border");
                    ModuleSummary.Children.Add(sep);
                }
                var g = new Grid { Margin = new Thickness(14, 11, 14, 11) };
                g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                g.ColumnDefinitions.Add(new ColumnDefinition());
                g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                var tile = IconTile(info.Icon, 34, state.State);
                var sp = new StackPanel { Margin = new Thickness(14, 0, 12, 0), VerticalAlignment = VerticalAlignment.Center };
                sp.Children.Add(new TextBlock { Text = info.Title, FontWeight = FontWeights.SemiBold, FontSize = 13.5 });
                var d = new TextBlock
                {
                    Text = state.Detail,
                    FontSize = 12,
                    TextTrimming = TextTrimming.CharacterEllipsis,
                    Margin = new Thickness(0, 2, 0, 0)
                };
                d.SetResourceReference(TextBlock.ForegroundProperty, "TextDim");
                sp.Children.Add(d);
                var chip = Chip(state.State);
                Grid.SetColumn(sp, 1);
                Grid.SetColumn(chip, 2);
                g.Children.Add(tile);
                g.Children.Add(sp);
                g.Children.Add(chip);
                ModuleSummary.Children.Add(g);
            }
        }

        static Border IconTile(string glyph, double size, string state)
        {
            var b = new Border
            {
                Width = size,
                Height = size,
                CornerRadius = new CornerRadius(size * 0.28),
                VerticalAlignment = VerticalAlignment.Center
            };
            string tone = state == "Applied" ? "Success" : state == "Partial" ? "Warning" : "Accent";
            b.SetResourceReference(Border.BackgroundProperty,
                state == "Applied" ? "SuccessSoft" : state == "Partial" ? "WarningSoft" : "InfoSoft");
            var t = new TextBlock
            {
                Text = glyph,
                FontSize = size * 0.46,
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center
            };
            t.SetResourceReference(TextBlock.FontFamilyProperty, "IconFont");
            t.SetResourceReference(TextBlock.ForegroundProperty, tone);
            b.Child = t;
            return b;
        }

        static Border Chip(string state)
        {
            string text, fg, bg;
            switch (state)
            {
                case "Applied": text = "Appliqué"; fg = "Success"; bg = "SuccessSoft"; break;
                case "Partial": text = "Partiel"; fg = "Warning"; bg = "WarningSoft"; break;
                case "NotApplicable": text = "Sans objet"; fg = "TextFaint"; bg = "NeutralSoft"; break;
                default: text = "Non appliqué"; fg = "TextDim"; bg = "NeutralSoft"; break;
            }
            var b = new Border { CornerRadius = new CornerRadius(11), Padding = new Thickness(10, 3, 11, 4), VerticalAlignment = VerticalAlignment.Center };
            b.SetResourceReference(Border.BackgroundProperty, bg);
            var sp = new StackPanel { Orientation = Orientation.Horizontal };
            var dot = new Ellipse { Width = 6, Height = 6, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 1, 7, 0) };
            dot.SetResourceReference(Shape.FillProperty, fg);
            var t = new TextBlock { Text = text, FontSize = 11.5, FontWeight = FontWeights.SemiBold };
            t.SetResourceReference(TextBlock.ForegroundProperty, fg);
            sp.Children.Add(dot);
            sp.Children.Add(t);
            b.Child = sp;
            return b;
        }

        void BuildModuleCards()
        {
            ModuleCards.Children.Clear();
            foreach (var info in ModuleInfo.All)
            {
                var id = info.Id;
                var card = new Border { Margin = new Thickness(0, 0, 0, 10), Padding = new Thickness(20, 18, 20, 18), Cursor = Cursors.Hand };
                card.SetResourceReference(FrameworkElement.StyleProperty, "Card");
                var g = new Grid();
                g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                g.ColumnDefinitions.Add(new ColumnDefinition());
                g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

                var check = new CheckBox
                {
                    VerticalAlignment = VerticalAlignment.Top,
                    Margin = new Thickness(0, 8, 18, 0),
                    IsChecked = S.CustomModules.Contains(id)
                };
                check.SetResourceReference(FrameworkElement.StyleProperty, "Check");
                check.Checked += (s, e) => SaveSelection();
                check.Unchecked += (s, e) => SaveSelection();
                ModuleChecks[id] = check;

                var tile = IconTile(info.Icon, 38, "NotApplied");
                tile.VerticalAlignment = VerticalAlignment.Top;
                Grid.SetColumn(tile, 1);

                var sp = new StackPanel { Margin = new Thickness(16, 0, 16, 0) };
                var head = new StackPanel { Orientation = Orientation.Horizontal };
                head.Children.Add(new TextBlock
                {
                    Text = info.Title,
                    FontSize = 14.5,
                    FontWeight = FontWeights.SemiBold,
                    VerticalAlignment = VerticalAlignment.Center
                });
                if (info.Recommended)
                {
                    var tag = new Border
                    {
                        CornerRadius = new CornerRadius(5),
                        Padding = new Thickness(7, 1, 7, 2),
                        Margin = new Thickness(10, 0, 0, 0),
                        VerticalAlignment = VerticalAlignment.Center
                    };
                    tag.SetResourceReference(Border.BackgroundProperty, "InfoSoft");
                    var tt = new TextBlock { Text = "Recommandé", FontSize = 10.5, FontWeight = FontWeights.SemiBold };
                    tt.SetResourceReference(TextBlock.ForegroundProperty, "Accent");
                    tag.Child = tt;
                    head.Children.Add(tag);
                }
                sp.Children.Add(head);
                var desc = new TextBlock
                {
                    Text = info.Description,
                    TextWrapping = TextWrapping.Wrap,
                    FontSize = 12.5,
                    LineHeight = 19,
                    Margin = new Thickness(0, 5, 0, 0)
                };
                desc.SetResourceReference(TextBlock.ForegroundProperty, "TextDim");
                sp.Children.Add(desc);
                var impact = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 8, 0, 0) };
                var ii = new TextBlock
                {
                    Text = info.Caution ? "\uE7BA" : "\uE946",
                    FontSize = 12,
                    VerticalAlignment = VerticalAlignment.Center,
                    Margin = new Thickness(0, 1, 7, 0)
                };
                ii.SetResourceReference(TextBlock.FontFamilyProperty, "IconFont");
                ii.SetResourceReference(TextBlock.ForegroundProperty, info.Caution ? "Warning" : "Accent");
                var it = new TextBlock { Text = info.Impact, FontSize = 12, TextWrapping = TextWrapping.Wrap };
                it.SetResourceReference(TextBlock.ForegroundProperty, info.Caution ? "Warning" : "TextDim");
                impact.Children.Add(ii);
                impact.Children.Add(it);
                sp.Children.Add(impact);
                Grid.SetColumn(sp, 2);

                var right = new StackPanel
                {
                    VerticalAlignment = VerticalAlignment.Top,
                    HorizontalAlignment = HorizontalAlignment.Right,
                    MinWidth = 130
                };
                var chipHost = new ContentControl
                {
                    HorizontalAlignment = HorizontalAlignment.Right,
                    Content = Chip("NotApplied")
                };
                var detail = new TextBlock
                {
                    FontSize = 11.5,
                    TextAlignment = TextAlignment.Right,
                    Margin = new Thickness(0, 8, 0, 0),
                    TextWrapping = TextWrapping.Wrap,
                    MaxWidth = 190
                };
                detail.SetResourceReference(TextBlock.ForegroundProperty, "TextFaint");
                right.Children.Add(chipHost);
                right.Children.Add(detail);
                Grid.SetColumn(right, 3);
                CardChips[id] = chipHost;
                CardDetails[id] = detail;

                g.Children.Add(check);
                g.Children.Add(tile);
                g.Children.Add(sp);
                g.Children.Add(right);
                card.Child = g;
                card.MouseLeftButtonUp += (s, e) =>
                {
                    if (check.IsEnabled && !check.IsMouseOver) check.IsChecked = check.IsChecked != true;
                };
                ModuleCards.Children.Add(card);
            }
        }

        void RenderModuleCards()
        {
            foreach (var info in ModuleInfo.All)
            {
                var st = Status.Module(info.Id);
                CardChips[info.Id].Content = Chip(st.State);
                CardDetails[info.Id].Text = st.Detail;
            }
        }

        string[] SelectedModules()
        {
            return ModuleInfo.Ids.Where(id => ModuleChecks[id].IsChecked == true).ToArray();
        }

        void SelectModules(string[] ids)
        {
            foreach (var kv in ModuleChecks) kv.Value.IsChecked = ids.Contains(kv.Key);
        }

        void SaveSelection()
        {
            S.CustomModules = SelectedModules();
            if (!Initializing) S.Save();
        }

        void RenderSidebar()
        {
            string tone, text;
            switch (Status.Overall)
            {
                case "Protected": tone = "Success"; text = Status.EdgeInstalled ? "Edge désactivé" : "Edge bloqué"; break;
                case "Partial": tone = "Warning"; text = "Protection partielle"; break;
                default: tone = "Info"; text = Status.EdgeInstalled ? "Edge actif" : "Non protégé"; break;
            }
            SideStatusDot.SetResourceReference(Shape.FillProperty, tone);
            SideStatusText.Text = text;
        }

        UpdateInfo LastUpdate = new UpdateInfo();

        async Task CheckUpdateAsync()
        {
            var title = E<TextBlock>("UpdateTitle");
            var text = E<TextBlock>("UpdateText");
            var check = E<Button>("BtnUpdateCheck");
            var get = E<Button>("BtnUpdateGet");
            var notes = E<Button>("BtnUpdateNotes");
            check.IsEnabled = false;
            title.SetResourceReference(TextBlock.ForegroundProperty, "Text");
            title.Text = "Recherche en cours…";
            text.Text = "Interrogation de GitHub.";
            LastUpdate = await Task.Run(() => Updates.Check(AppInfo.Version));
            check.IsEnabled = true;
            get.Visibility = notes.Visibility = Visibility.Collapsed;
            check.Visibility = Visibility.Visible;
            if (!LastUpdate.Ok)
            {
                title.Text = "Recherche impossible";
                title.SetResourceReference(TextBlock.ForegroundProperty, "Danger");
                text.Text = LastUpdate.Error;
                check.Content = "Réessayer";
            }
            else if (LastUpdate.Newer)
            {
                title.Text = "La version " + LastUpdate.Latest + " est disponible";
                title.SetResourceReference(TextBlock.ForegroundProperty, "Accent");
                text.Text = "Publiée le " + Updates.FrenchDate(LastUpdate.Date) + ". Vous utilisez la version " + AppInfo.Version
                    + ". Téléchargez-la sur helloptimizer.fr.";
                get.Visibility = notes.Visibility = Visibility.Visible;
                check.Visibility = Visibility.Collapsed;
            }
            else
            {
                title.Text = "Vous avez la dernière version";
                text.Text = LastUpdate.Latest == AppInfo.Version && LastUpdate.Date.Length > 0
                    ? "Edge Manager " + AppInfo.Version + ", publiée le " + Updates.FrenchDate(LastUpdate.Date) + "."
                    : "Edge Manager " + AppInfo.Version + ". Dernière version publiée sur GitHub\u00a0: " + LastUpdate.Latest + ".";
                check.Content = "Vérifier à nouveau";
            }
        }

        void RenderAbout()
        {
            AboutGrid.Children.Clear();
            AboutGrid.RowDefinitions.Clear();
            var rows = new List<string[]>
            {
                new[] { "Application", AppInfo.Name + " " + AppInfo.Version },
                new[] { "Moteur", "PowerShell " + (string.IsNullOrEmpty(Status.EngineVersion) ? "?" : Status.EngineVersion) + " (intégré)" },
                new[] { "Ordinateur", Status.ComputerName },
                new[] { "Utilisateur", Status.UserName + (Status.IsAdmin ? "  (administrateur)" : "  (standard)") },
                new[] { "Système", Status.OsName },
                new[] { "Journal", Status.LogFile },
                new[] { "Sauvegardes", Status.BackupDir },
                new[] { "Emplacement", AppInfo.ExePath },
            };
            for (int i = 0; i < rows.Count; i++)
            {
                AboutGrid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
                var k = new TextBlock { Text = rows[i][0], Margin = new Thickness(0, 7, 0, 7) };
                k.SetResourceReference(TextBlock.ForegroundProperty, "TextDim");
                // Zone de texte en lecture seule plutôt qu'un TextBlock : la valeur peut être sélectionnée et copiée.
                var v = new TextBox
                {
                    Text = rows[i][1],
                    IsReadOnly = true,
                    BorderThickness = new Thickness(0),
                    Background = Brushes.Transparent,
                    Margin = new Thickness(0, 7, 0, 7),
                    TextWrapping = TextWrapping.Wrap,
                    Padding = new Thickness(0)
                };
                v.SetResourceReference(Control.ForegroundProperty, "Text");
                v.SetResourceReference(TextBoxBase.SelectionBrushProperty, "Accent");
                Grid.SetRow(k, i);
                Grid.SetRow(v, i);
                Grid.SetColumn(v, 1);
                AboutGrid.Children.Add(k);
                AboutGrid.Children.Add(v);
            }
        }

        #endregion

        #region Outils et options

        void BuildToolRows()
        {
            AddToolRow("\uE90F", "Réparer les résidus de la version 2.0",
                "Retire les réglages incorrects laissés par l'ancien script : stratégie ASR vide, fausse règle AppLocker, service AppIDSvc forcé, stratégies globales de mise à jour…",
                "Réparer", "SecondaryButton", false, DoRepair);
            AddToolRow("\uE74D", "Supprimer les données de navigation Edge",
                "Efface favoris, mots de passe, historique, cookies et extensions Edge de l'utilisateur " + Environment.UserName + ". Opération irréversible.",
                "Supprimer…", "DangerButton", false, DoCleanData);
            AddToolRow("\uE71B", "Navigateur par défaut",
                "Ouvre les paramètres Windows pour choisir le navigateur qui reçoit les liens.",
                "Ouvrir", "SecondaryButton", true, () => Native.OpenUrl("ms-settings:defaultapps"));
            AddToolRow("\uE838", "Dossier des sauvegardes",
                "Copies du fichier hosts et raccourcis Edge retirés, conservés pour la restauration.",
                "Ouvrir", "SecondaryButton", true, () => OpenFolderOrToast(AppInfo.BackupDir));
            AddToolRow("\uE8A5", "Exporter un rapport",
                "Enregistre l'état complet du poste et le journal de la session dans un fichier texte (support, audit, inventaire).",
                "Exporter…", "SecondaryButton", true, ExportReport);
        }

        void AddToolRow(string glyph, string title, string text, string buttonText, string style, bool allowedReadOnly, Action action)
        {
            if (ToolRows.Children.Count > 0)
            {
                var sep = new Border { Height = 1 };
                sep.SetResourceReference(Border.BackgroundProperty, "Border");
                ToolRows.Children.Add(sep);
            }
            var g = new Grid { Margin = new Thickness(0, 14, 0, 14) };
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            g.ColumnDefinitions.Add(new ColumnDefinition());
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            var tile = IconTile(glyph, 36, style == "DangerButton" ? "Danger" : "NotApplied");
            if (style == "DangerButton")
            {
                tile.SetResourceReference(Border.BackgroundProperty, "DangerSoft");
                ((TextBlock)tile.Child).SetResourceReference(TextBlock.ForegroundProperty, "Danger");
            }
            var sp = new StackPanel { Margin = new Thickness(16, 0, 20, 0), VerticalAlignment = VerticalAlignment.Center };
            sp.Children.Add(new TextBlock { Text = title, FontWeight = FontWeights.SemiBold, FontSize = 13.5 });
            var t = new TextBlock { Text = text, FontSize = 12.5, TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 3, 0, 0), LineHeight = 18 };
            t.SetResourceReference(TextBlock.ForegroundProperty, "TextDim");
            sp.Children.Add(t);
            var btn = new Button { Content = buttonText, MinWidth = 110, VerticalAlignment = VerticalAlignment.Center, Tag = allowedReadOnly ? "ro" : null };
            btn.SetResourceReference(FrameworkElement.StyleProperty, style);
            btn.Click += (s, e) => action();
            Grid.SetColumn(sp, 1);
            Grid.SetColumn(btn, 2);
            g.Children.Add(tile);
            g.Children.Add(sp);
            g.Children.Add(btn);
            g.Tag = btn;
            ToolRows.Children.Add(g);
        }

        void InitOptions()
        {
            OptRedirect.IsChecked = S.Redirect;
            OptRestorePoint.IsChecked = S.RestorePoint;
            SearchPanel.IsEnabled = S.Redirect;
            RadioButton se;
            if (SearchRadios.TryGetValue(S.SearchEngine, out se)) se.IsChecked = true;
            E<RadioButton>(S.Theme == "dark" ? "ThemeDark" : S.Theme == "light" ? "ThemeLight" : "ThemeSystem").IsChecked = true;

            OptRedirect.Checked += (s, e) => OnRedirectChanged(true);
            OptRedirect.Unchecked += (s, e) => OnRedirectChanged(false);
            OptRestorePoint.Checked += (s, e) => { S.RestorePoint = true; S.Save(); };
            OptRestorePoint.Unchecked += (s, e) => { S.RestorePoint = false; S.Save(); };
            foreach (var kv in SearchRadios)
            {
                var id = kv.Key;
                kv.Value.Checked += (s, e) => OnSearchEngineChanged(id);
            }
            E<RadioButton>("ThemeSystem").Checked += (s, e) => OnThemeChanged("system");
            E<RadioButton>("ThemeDark").Checked += (s, e) => OnThemeChanged("dark");
            E<RadioButton>("ThemeLight").Checked += (s, e) => OnThemeChanged("light");
        }

        void OnPresetChanged(string preset)
        {
            S.Preset = preset;
            if (!Initializing) S.Save();
            PresetHint.Text = preset == "Strict"
                ? "Tous les modules, y compris services, tâches et hosts. Suspend les mises à jour de WebView2."
                : "Stratégies, blocage et raccourcis. WebView2 continue de se mettre à jour.";
        }

        void OnRedirectChanged(bool on)
        {
            S.Redirect = on;
            S.Save();
            SearchPanel.IsEnabled = on;
            if (Status == null || ReadOnly || Busy || !Status.Module("Block").IsApplied) return;
            bool mismatch = on ? Status.BlockMode != "Redirect" : Status.BlockMode == "Redirect";
            if (!mismatch) return;
            if (Dialogs.Confirm(Window, DialogKind.Question, "Mettre à jour le blocage ?",
                on ? "Le blocage actuel est silencieux. Réappliquer le module pour activer la redirection des liens ?"
                   : "Réappliquer le module pour passer en blocage silencieux (sans redirection des liens) ?",
                null, "Réappliquer"))
            {
                var p = new Dictionary<string, object>();
                p["Modules"] = new[] { "Block" };
                if (on) { p["RedirectorSource"] = AppInfo.ExePath; p["SearchEngine"] = S.SearchEngine; }
                var task = RunAction("Disable", p, "Mise à jour du blocage…", on ? "Redirection des liens activée." : "Blocage silencieux activé.");
            }
        }

        void OnSearchEngineChanged(string id)
        {
            S.SearchEngine = id;
            if (Initializing) return;
            S.Save();
            if (!ReadOnly && Status != null && Status.BlockMode == "Redirect")
            {
                Settings.WriteMachineSearchEngine(id);
                ShowToast("Success", "Moteur de recherche mis à jour pour les recherches Windows.");
            }
        }

        void OnThemeChanged(string mode)
        {
            if (S.Theme == mode) return;
            S.Theme = mode;
            S.Save();
            Theme.Apply(mode);
        }

        void InitCli()
        {
            CliText.Text = string.Join(Environment.NewLine, new[]
            {
                "EdgeManager.exe /disable /silent                    :: profil recommandé",
                "EdgeManager.exe /disable /strict /search:google /silent",
                "EdgeManager.exe /disable /modules:Policies,Block /noredirect",
                "EdgeManager.exe /enable /silent                     :: restauration complète",
                "EdgeManager.exe /status /json /out:C:\\inventaire\\edge.json",
                "powershell -ExecutionPolicy Bypass -File edge.ps1 -Action Disable -Silent"
            });
        }

        void OpenFolderOrToast(string path)
        {
            if (Directory.Exists(path)) Native.OpenFolder(path);
            else ShowToast("Info", "Ce dossier sera créé lors de la première modification.");
        }

        void ExportReport()
        {
            var dlg = new Microsoft.Win32.SaveFileDialog
            {
                FileName = "EdgeManager_Rapport_" + Environment.MachineName + "_" + DateTime.Now.ToString("yyyyMMdd_HHmm") + ".txt",
                Filter = "Fichier texte (*.txt)|*.txt",
                InitialDirectory = Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory)
            };
            if (dlg.ShowDialog(Window) != true) return;
            try
            {
                File.WriteAllText(dlg.FileName, BuildReport(), new UTF8Encoding(true));
                ShowToast("Success", "Rapport enregistré : " + System.IO.Path.GetFileName(dlg.FileName));
            }
            catch (Exception ex)
            {
                Dialogs.Error(Window, "Export impossible", ex.Message);
            }
        }

        string BuildReport()
        {
            var sb = new StringBuilder();
            sb.AppendLine("EDGE MANAGER " + AppInfo.Version + " - RAPPORT DE POSTE");
            sb.AppendLine("Généré le " + DateTime.Now.ToString("dd/MM/yyyy HH:mm:ss"));
            sb.AppendLine(new string('=', 72));
            if (Status != null)
            {
                sb.AppendLine("Ordinateur            : " + Status.ComputerName);
                sb.AppendLine("Utilisateur           : " + Status.UserName);
                sb.AppendLine("Système               : " + Status.OsName);
                sb.AppendLine("Verdict               : " + HeroTitle.Text);
                sb.AppendLine("Microsoft Edge        : " + (Status.EdgeInstalled ? Status.EdgeVersion + " (" + Status.EdgeChannels + ")" : "Non installé"));
                sb.AppendLine("WebView2 Runtime      : " + (Status.WebView2Installed ? Status.WebView2Version : "Absent"));
                sb.AppendLine("Navigateur par défaut : " + Status.DefaultBrowserName + " [" + Status.DefaultBrowserProgId + "]");
                sb.AppendLine("Processus Edge        : " + Status.EdgeProcesses);
                sb.AppendLine("Dernière application  : " + (string.IsNullOrEmpty(Status.LastApplied) ? "-" : Status.LastApplied));
                sb.AppendLine();
                sb.AppendLine("MODULES");
                foreach (var m in Status.Modules) sb.AppendLine("  " + (m.Title ?? m.Id).PadRight(26) + m.State.PadRight(15) + m.Detail);
                if (Status.Legacy.Count > 0)
                {
                    sb.AppendLine();
                    sb.AppendLine("RÉSIDUS DE LA VERSION 2.0");
                    foreach (var l in Status.Legacy) sb.AppendLine("  - " + l.Description);
                }
            }
            sb.AppendLine();
            sb.AppendLine("JOURNAL DE LA SESSION");
            sb.Append(LogText);
            return sb.ToString();
        }

        #endregion

        #region Journal et notifications

        void InitLog()
        {
            var doc = new FlowDocument { PagePadding = new Thickness(0), LineHeight = 20 };
            doc.SetResourceReference(FlowDocument.FontFamilyProperty, "MonoFont");
            doc.SetResourceReference(FlowDocument.ForegroundProperty, "Text");
            doc.FontSize = 12.5;
            LogBox.Document = doc;
            AppendLog("INFO", AppInfo.Name + " " + AppInfo.Version + " - session ouverte par " + Environment.UserDomainName + "\\" + Environment.UserName +
                              (ReadOnly ? " (lecture seule)" : " (administrateur)"));
            JournalSubtitle.Text = "Détail des opérations de cette session. Journal complet : " + System.IO.Path.Combine(AppInfo.LogDir, "EdgeManager.log");
        }

        void AppendLog(string level, string message)
        {
            string time = DateTime.Now.ToString("HH:mm:ss");
            string tag, tone;
            switch (level)
            {
                case "OK": tag = "OK   "; tone = "Success"; break;
                case "WARN": tag = "AVERT"; tone = "Warning"; break;
                case "ERROR": tag = "ERREUR"; tone = "Danger"; break;
                case "STEP": tag = "ÉTAPE"; tone = "Accent"; break;
                default: tag = "INFO "; tone = "TextFaint"; break;
            }
            LogText.AppendLine(time + "  " + tag.PadRight(6) + "  " + message);
            var p = new Paragraph { Margin = new Thickness(0, level == "STEP" ? 8 : 0, 0, 0) };
            var r1 = new Run(time + "  ");
            r1.SetResourceReference(TextElement.ForegroundProperty, "TextFaint");
            var r2 = new Run(tag.PadRight(6) + "  ") { FontWeight = FontWeights.SemiBold };
            r2.SetResourceReference(TextElement.ForegroundProperty, tone);
            var r3 = new Run(message);
            r3.SetResourceReference(TextElement.ForegroundProperty, level == "STEP" ? "Text" : level == "ERROR" ? "Danger" : "TextDim");
            if (level == "STEP") r3.FontWeight = FontWeights.SemiBold;
            p.Inlines.Add(r1);
            p.Inlines.Add(r2);
            p.Inlines.Add(r3);
            LogBox.Document.Blocks.Add(p);
            LogBox.ScrollToEnd();
        }

        void ShowToast(string tone, string text)
        {
            ToastText.Text = text;
            ToastIcon.Text = tone == "Success" ? "\uE73E" : tone == "Warning" ? "\uE7BA" : tone == "Danger" ? "\uE783" : "\uE946";
            ToastIcon.SetResourceReference(TextBlock.ForegroundProperty, tone == "Info" ? "Accent" : tone);
            Toast.Visibility = Visibility.Visible;
            Toast.BeginAnimation(UIElement.OpacityProperty, new DoubleAnimation(0, 1, TimeSpan.FromMilliseconds(180)));
            if (ToastTimer == null)
            {
                ToastTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(4.5) };
                ToastTimer.Tick += (s, e) =>
                {
                    ToastTimer.Stop();
                    var fade = new DoubleAnimation(1, 0, TimeSpan.FromMilliseconds(250));
                    fade.Completed += (s2, e2) => Toast.Visibility = Visibility.Collapsed;
                    Toast.BeginAnimation(UIElement.OpacityProperty, fade);
                };
            }
            ToastTimer.Stop();
            ToastTimer.Start();
        }

        #endregion
    }
}
