using System;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;

namespace EdgeManager
{
    public enum DialogKind { Info, Success, Warning, Danger, Question }

    public sealed class DialogButton
    {
        public string Text;
        /// <summary>Style de Theme.xaml : PrimaryButton, SecondaryButton, DangerButton ou GhostButton.</summary>
        public string Style;
        public bool IsDefault;
        public bool IsCancel;

        public DialogButton(string text, string style, bool isDefault = false, bool isCancel = false)
        {
            Text = text;
            Style = style;
            IsDefault = isDefault;
            IsCancel = isCancel;
        }
    }

    public static class Dialogs
    {
        /// <summary>
        /// Affiche une boîte de dialogue au style de l'application et renvoie l'index du bouton choisi
        /// (-1 si elle est fermée sans choix).
        /// </summary>
        public static int Show(Window owner, DialogKind kind, string title, string message, IList<string> bullets,
                               params DialogButton[] buttons)
        {
            int result = -1;
            var w = Build(owner, kind, title, message, bullets, buttons, i => result = i);
            w.ShowDialog();
            return result;
        }

        /// <summary>Construit la boîte de dialogue sans l'afficher (utilisé aussi par le banc de test).</summary>
        public static Window Build(Window owner, DialogKind kind, string title, string message, IList<string> bullets,
                                   DialogButton[] buttons, Action<int> onResult)
        {
            var w = (Window)Res.Xaml("Dialog.xaml");
            w.Title = title;
            try { w.Icon = Res.Icon(); } catch { }
            if (owner != null && owner.IsLoaded)
            {
                w.Owner = owner;
            }
            else
            {
                // Sans fenêtre parente affichée, la boîte doit pouvoir être retrouvée dans la barre des tâches.
                w.WindowStartupLocation = WindowStartupLocation.CenterScreen;
                w.ShowInTaskbar = true;
            }

            var iconBg = (Border)w.FindName("DlgIconBg");
            var icon = (TextBlock)w.FindName("DlgIcon");
            string glyph, color, soft;
            switch (kind)
            {
                case DialogKind.Success:
                    glyph = "";
                    color = "Success";
                    soft = "SuccessSoft";
                    break;
                case DialogKind.Warning:
                    glyph = "";
                    color = "Warning";
                    soft = "WarningSoft";
                    break;
                case DialogKind.Danger:
                    glyph = "";
                    color = "Danger";
                    soft = "DangerSoft";
                    break;
                case DialogKind.Question:
                    glyph = "";
                    color = "Info";
                    soft = "InfoSoft";
                    break;
                default:
                    glyph = "";
                    color = "Info";
                    soft = "InfoSoft";
                    break;
            }
            icon.Text = glyph;
            icon.SetResourceReference(TextBlock.ForegroundProperty, color);
            iconBg.SetResourceReference(Border.BackgroundProperty, soft);
            ((TextBlock)w.FindName("DlgTitle")).Text = title;
            var msg = (TextBlock)w.FindName("DlgMessage");
            msg.Text = message ?? "";
            if (string.IsNullOrEmpty(message)) msg.Visibility = Visibility.Collapsed;

            var extra = (StackPanel)w.FindName("DlgExtra");
            if (bullets != null)
            {
                foreach (var b in bullets)
                {
                    // Convention des appelants : une puce qui commence par « ! » est un avertissement.
                    bool warn = b.StartsWith("!");
                    var line = new Grid { Margin = new Thickness(0, 7, 0, 0) };
                    line.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                    line.ColumnDefinitions.Add(new ColumnDefinition());
                    var dot = new TextBlock
                    {
                        Text = warn ? "" : "",
                        FontSize = 12,
                        Margin = new Thickness(0, 3, 10, 0),
                        VerticalAlignment = VerticalAlignment.Top
                    };
                    dot.SetResourceReference(TextBlock.FontFamilyProperty, "IconFont");
                    dot.SetResourceReference(TextBlock.ForegroundProperty, warn ? "Warning" : "Accent");
                    var text = new TextBlock
                    {
                        Text = warn ? b.Substring(1).Trim() : b,
                        TextWrapping = TextWrapping.Wrap,
                        LineHeight = 19
                    };
                    text.SetResourceReference(TextBlock.ForegroundProperty, warn ? "Text" : "TextDim");
                    Grid.SetColumn(text, 1);
                    line.Children.Add(dot);
                    line.Children.Add(text);
                    extra.Children.Add(line);
                }
            }

            var panel = (StackPanel)w.FindName("DlgButtons");
            for (int i = 0; i < buttons.Length; i++)
            {
                // Copie locale : chaque bouton doit capturer son propre index, pas la variable de boucle.
                int index = i;
                var spec = buttons[i];
                var btn = new Button
                {
                    Content = spec.Text,
                    MinWidth = 96,
                    Margin = new Thickness(8, 0, 0, 0),
                    IsDefault = spec.IsDefault,
                    IsCancel = spec.IsCancel
                };
                btn.SetResourceReference(FrameworkElement.StyleProperty, spec.Style ?? "SecondaryButton");
                btn.Click += (s, e) =>
                {
                    if (onResult != null) onResult(index);
                    w.Close();
                };
                panel.Children.Add(btn);
            }

            // Fenêtre sans barre de titre : on la déplace en la saisissant n'importe où.
            w.MouseLeftButtonDown += (s, e) => { try { w.DragMove(); } catch { } };
            w.SourceInitialized += (s, e) => Native.ApplyWindowFrame(w, Theme.IsDark);
            w.KeyDown += (s, e) => { if (e.Key == Key.Escape) w.Close(); };
            return w;
        }

        public static void Info(Window owner, string title, string message)
        {
            Show(owner, DialogKind.Info, title, message, null, new DialogButton("OK", "PrimaryButton", true, true));
        }

        public static void Error(Window owner, string title, string message)
        {
            Show(owner, DialogKind.Danger, title, message, null,
                new DialogButton("Fermer", "PrimaryButton", true, true));
        }

        /// <summary>Demande une confirmation « Annuler / confirmText » ; renvoie true si l'utilisateur confirme.</summary>
        public static bool Confirm(Window owner, DialogKind kind, string title, string message, IList<string> bullets,
                                   string confirmText, bool danger = false)
        {
            return Show(owner, kind, title, message, bullets,
                new DialogButton("Annuler", "SecondaryButton", false, true),
                new DialogButton(confirmText, danger ? "DangerButton" : "PrimaryButton", true)) == 1;
        }
    }
}
