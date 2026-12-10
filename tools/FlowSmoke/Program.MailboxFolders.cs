using System.IO;
using System.Linq;
using System.Text.Json;
using System.Windows;
using System.Windows.Automation.Peers;
using System.Windows.Automation.Provider;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using JournalDesk;
using MailViewer.App;
using MailViewer.Core;

namespace MailViewer.FlowSmoke;

public static partial class Program
{
    private static async Task RunMailboxFolders(string output, string? theme)
    {
        string root = Path.Combine(output, "Imported-mail");
        string branch = Path.Combine(root, "2026", "November");
        Directory.CreateDirectory(branch);
        string outside = Path.Combine(output, "outside.eml");
        WriteSample(outside, "Separate file");
        File.AppendAllLines(outside, Enumerable.Repeat(new string('a', 76), 64));
        WriteSample(Path.Combine(root, "root.eml"), "At the root");
        WriteSample(Path.Combine(branch, "one.eml"), "November first");
        WriteSample(Path.Combine(branch, "two.eml"), "November second");

        var window = new MainWindow([root, outside]) { ShowInTaskbar = false, Width = 1190, Height = 795 };
        window.Show();
        await Idle();
        ClickMenu(window, "KoreanLanguageMenuItem");
        if (theme is not null) ClickMenu(window, theme == "--dark" ? "DarkThemeMenuItem" : "LightThemeMenuItem");
        var grid = Field<DataGrid>(window, "ResultsGrid");
        var tree = Field<TreeView>(window, "PstFolderTree");
        var busy = Field<Button>(window, "CancelWorkButton");
        await WaitFor(() => !busy.IsEnabled && Field<DataGrid>(window, "CandidateGrid").Items.Count == 4, "directory scan");
        Click(window, "AnalyzeButton");
        await WaitFor(() => !busy.IsEnabled && grid.Items.Count == 4 && tree.IsVisible, "indexed folder and separate file");

        var rootNode = FindFolderRow(root);
        var middle = FindFolderRow(Path.Combine(root, "2026"));
        var leaf = FindFolderRow(branch);
        var paneToggle = Field<ToggleButton>(window, "PstFoldersToggle");
        var all = Field<ToggleButton>(window, "AllMailScopeButton");
        Require(rootNode.IsExpanded && !middle.IsExpanded && !leaf.IsVisible,
            "The first load must reveal one folder level.");
        Require(paneToggle.TranslatePoint(new Point(paneToggle.ActualWidth, 0), window).X <= all.TranslatePoint(new Point(), window).X,
            "The pane button must be located to the left of All mail.");
        Capture(window, output, "one-level.png");
        paneToggle.IsChecked = false;
        await Idle();
        Require(paneToggle.IsVisible && !all.IsVisible && !tree.IsVisible && grid.Items.Count == 4,
            "Collapsing the sidebar should retain its button and the current results.");
        paneToggle.IsChecked = true;
        await Idle();
        Require(tree.IsVisible && rootNode.IsExpanded && !middle.IsExpanded && all.IsVisible,
            "Reopening the sidebar changes the initial folder depth.");
        var arrow = (ToggleButton)middle.Template.FindName("FolderArrow", middle);
        var chevron = (ContentControl)arrow.Template.FindName("Chevron", arrow);
        middle.IsExpanded = true;
        await WaitFor(() => chevron.RenderTransform is RotateTransform { Angle: > 89 } && leaf.IsVisible,
            "expanded chevron and child reveal");
        middle.IsExpanded = false;
        await WaitFor(() => chevron.RenderTransform is RotateTransform { Angle: < 1 } && !leaf.IsVisible,
            "collapsed chevron and hidden children");
        Require(MainWindow.GetMailboxCount(rootNode) == "[3]" && MainWindow.GetMailboxCount(middle) == "[2]" &&
            MainWindow.GetMailboxCount(leaf) == "[2]", "The navigator counted a source from outside the selected branch.");
        var label = (TextBlock)middle.Template.FindName("FolderCount", middle);
        Require(label.IsVisible && label.Text == "[2]" &&
            label.TranslatePoint(new Point(0, 0), middle).X > middle.ActualWidth / 2,
            "The bracketed count is not visible on the right of the middle folder.");
        Select(middle);
        await WaitFor(() => middle.IsSelected && grid.Items.Count == 2 && !busy.IsEnabled, "selected middle folder includes descendants");
        Require(grid.Items.Cast<object>().All(item => RecordFromRow(item).SourcePath.StartsWith(branch, StringComparison.OrdinalIgnoreCase)),
            "The middle folder's list contains mail outside its subtree.");
        Capture(window, output, "folder-counts.png");

        var query = Field<TextBox>(window, "SearchQueryBox");
        var clear = Field<Button>(window, "ClearSearchButton");
        Require(!clear.IsVisible, "The clear button is visible with an empty query.");
        query.Text = "November first";
        await WaitFor(() => clear.IsVisible && grid.Items.Count == 1, "live search within the selected folder");
        Require(clear.Focusable && clear.IsTabStop, "The clear button must support keyboard focus.");
        Capture(window, output, "search-clear.png");
        var clearPeer = new ButtonAutomationPeer(clear);
        ((IInvokeProvider)clearPeer.GetPattern(PatternInterface.Invoke)).Invoke();
        await WaitFor(() => query.Text.Length == 0 && !clear.IsVisible && middle.IsSelected &&
            grid.Items.Count == 2 && System.Windows.Input.FocusManager.GetFocusedElement(window) == query,
            "clearing search restores folder results and input focus");


        query.Text = "November second";
        await WaitFor(() => grid.Items.Count == 1, "second live search within the selected folder");
        query.RaiseEvent(new System.Windows.Input.KeyEventArgs(System.Windows.Input.Keyboard.PrimaryDevice,
            PresentationSource.FromVisual(query), 0, System.Windows.Input.Key.Escape)
            { RoutedEvent = System.Windows.Input.Keyboard.KeyDownEvent });
        await WaitFor(() => query.Text.Length == 0 && middle.IsSelected && grid.Items.Count == 2,
            "Escape clears the query without changing folder scope");

        query.Text = "NO_MATCH_IN_THIS_FOLDER";
        var emptyClear = Field<Button>(window, "EmptyResultsClearSearch");
        await WaitFor(() => grid.Items.Count == 0 && emptyClear.IsVisible, "empty results offer to clear the query");
        Capture(window, output, "empty-results-clear-search.png");
        Click(window, "EmptyResultsClearSearch");
        await WaitFor(() => grid.Items.Count == 2 && middle.IsSelected && !emptyClear.IsVisible,
            "clearing from the empty state restores the selected folder");

        var exported = await Export(window, "ExportSearchButton", output, ExportKind.Csv);
        Require(File.ReadAllLines(Path.Combine(exported, "messages.csv")).Length == 3,
            "The saved results include mail outside the folder.");
        await WaitFor(() => middle.IsSelected && grid.Items.Count == 2, "export return restores folder scope");
        var formatHistory = typeof(MainWindow).GetMethod("FormatRecentVerification",
            System.Reflection.BindingFlags.Static | System.Reflection.BindingFlags.NonPublic)!;
        string FormatHistory(params VerificationResult[] results) =>
            (string)formatHistory.Invoke(null, [results])!;
        Require(FormatHistory() == "확인할 최근 내보내기가 없습니다.", "Empty verification history lacks its own message.");
        VerificationResult verified = ExportService.Verify(exported);
        string exportedCsv = Path.Combine(exported, "messages.csv");
        string movedCsv = exportedCsv + ".test-missing";
        File.Move(exportedCsv, movedCsv);
        VerificationResult missing;
        try { missing = ExportService.Verify(exported); }
        finally { File.Move(movedCsv, exportedCsv); }
        Require(verified.Success && !missing.Success &&
            FormatHistory(verified, missing).StartsWith("검증 통과 1건 · 확인 필요 1건", StringComparison.Ordinal),
            "Recent verification did not distinguish a valid export from a missing file.");
        using var exportedManifest = JsonDocument.Parse(File.ReadAllText(Path.Combine(exported, "manifest.json")));
        var manifestRoot = exportedManifest.RootElement;
        Require(manifestRoot.GetProperty("sources").GetArrayLength() == 2 &&
            manifestRoot.GetProperty("search").GetProperty("sourceGroup").GetProperty("sourceIds").GetArrayLength() == 2,
            "The export manifest did not retain the two sources in the selected directory.");

        double gap = -1;
        InFilterDialog(window, dialog =>
        {
            dialog.Height = dialog.MinHeight;
            Field<Expander>(window, "InvestigationFilters").IsExpanded = true;
            var scroll = Field<ScrollViewer>(window, "FilterScroll");
            dialog.UpdateLayout();
            var scrollBar = (ScrollBar)scroll.Template.FindName("PART_VerticalScrollBar", scroll);
            var input = Field<ComboBox>(window, "SearchFieldBox");
            Require(scrollBar.IsVisible && scroll.ScrollableHeight > 0, "The filter fixture did not force a vertical scrollbar.");
            gap = scrollBar.TranslatePoint(new Point(), scroll).X - input.TranslatePoint(new Point(input.ActualWidth, 0), scroll).X;
            Require(gap >= 10, $"Filter control overlaps the scrollbar. Gap: {gap:F2} DIP.");
            scroll.ScrollToVerticalOffset(120);
            dialog.UpdateLayout();
            Capture(dialog, output, "filter-scroll-gap.png");
        }, apply: false);
        Require(middle.IsSelected && grid.Items.Count == 2, "Cancelling filters lost the selected folder.");

        var hover = (Border)middle.Template.FindName("FolderHoverLayer", middle);
        var candidate = (Border)rootNode.Template.FindName("FolderHoverLayer", rootNode);
        Require(!hover.IsVisible && candidate.IsVisible, "The selected folder's highlight is covered by hover.");
        InteractionFeedback.SetHoverVisible(candidate, true);
        await WaitFor(() => candidate.Opacity > 0.99, "hover settled");
        InteractionFeedback.SetHoverVisible(candidate, false);
        await WaitFor(() => candidate.Opacity < 0.01, "hover cleared");
        candidate.ClearValue(InteractionFeedback.HoverVisibleProperty);

        Select(rootNode);
        await WaitFor(() => rootNode.IsSelected && grid.Items.Count == 3 && !busy.IsEnabled, "root folder separate from ungrouped source");
        middle.IsExpanded = true;
        Select(leaf);
        await WaitFor(() => leaf.IsSelected && grid.Items.Count == 2 && !busy.IsEnabled, "leaf folder can be selected");
        all.IsChecked = true;
        all.RaiseEvent(new RoutedEventArgs(ButtonBase.ClickEvent, all));
        await WaitFor(() => all.IsChecked == true && grid.Items.Count == 4 && !busy.IsEnabled,
            "All mail returns from a deep folder without changing its expansion");
        Require(middle.IsExpanded, "Returning to all mail collapsed a branch the user opened.");
        Select(leaf);
        await WaitFor(() => leaf.IsSelected && grid.Items.Count == 2 && !busy.IsEnabled, "restore leaf before append");
        string newPath = Path.Combine(branch, "three.eml");
        WriteSample(newPath, "November third");
        Field<TabControl>(window, "WorkspaceTabs").SelectedItem = Field<TabItem>(window, "SourcesTab");
        var addFolder = typeof(MainWindow).GetMethod("AddFoldersAsync", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic)!;
        await (Task)addFolder.Invoke(window, new object[] { new[] { root } })!;
        Click(window, "AnalyzeButton");
        await WaitFor(() => !busy.IsEnabled && tree.IsVisible && grid.Items.Count == 3 &&
            FindFolderRow(branch).IsSelected, "appended descendant joins the current folder");
        Require(MainWindow.GetMailboxCount(FindFolderRow(branch)) == "[3]" &&
            grid.Items.Cast<object>().Any(item => RecordFromRow(item).SourcePath == newPath),
            "Adding a third descendant did not update the selected scope and count.");
        all.IsChecked = true;
        all.RaiseEvent(new RoutedEventArgs(ButtonBase.ClickEvent, all));
        await WaitFor(() => grid.Items.Count == 5 && !busy.IsEnabled, "all mail after append");
        grid.SelectedItem = grid.Items.Cast<object>().Single(item => RecordFromRow(item).SourcePath == outside);
        var rawTab = Field<TabItem>(window, "RawTab");
        Field<TabControl>(window, "DetailTabs").SelectedItem = rawTab;
        var hex = Field<HexEvidenceView>(window, "RawBytesBox");
        var next = Field<Button>(window, "RawNextButton");
        await WaitFor(() => hex.ByteCount == 4096 && next.IsEnabled, "first page of a two-page message");
        var previous = Field<Button>(window, "RawPreviousButton");
        Require(previous.ToolTip is string previousTip && previousTip.Contains("Ctrl+Page Up", StringComparison.Ordinal) &&
            next.ToolTip is string nextTip && nextTip.Contains("Ctrl+Page Down", StringComparison.Ordinal) &&
            ToolTipService.GetShowsToolTipOnKeyboardFocus(previous) == true &&
            ToolTipService.GetShowsToolTipOnKeyboardFocus(next) == true,
            "The raw-page controls do not expose their shortcuts on keyboard focus.");
        PressRawPageShortcut(Key.PageUp);
        Require(hex.BaseOffset == 0, "The shortcut moved before the first page.");
        PressRawPageShortcut(Key.PageDown);
        await WaitFor(() => hex.BaseOffset == 4096 && !next.IsEnabled, "last page of the source");
        PressRawPageShortcut(Key.PageDown);
        Require(hex.BaseOffset == 4096, "The shortcut moved beyond the last page.");
        PressRawPageShortcut(Key.PageUp);
        await WaitFor(() => hex.BaseOffset == 0 && next.IsEnabled, "return to the first source page");
        Capture(window, output, "source-page-shortcut.png");
        long last = new FileInfo(outside).Length - 1;
        Require(hex.TryGoToOffset(last.ToString(System.Globalization.CultureInfo.InvariantCulture)) &&
            hex.BaseOffset == 4096 && hex.BaseOffset + hex.SelectedOffset == last &&
            hex.SelectedRangeText == $"0x{last:X} + 1 B",
            "Decimal navigation did not select and describe the source's last byte.");
        Require(!hex.TryGoToOffset($"0x{last + 1:X}") && hex.BaseOffset + hex.SelectedOffset == last,
            "An out-of-range offset changed the current byte.");
        Require(hex.TryGoToOffset("0x0") && hex.BaseOffset == 0 && hex.SelectedOffset == 0,
            "Hexadecimal navigation did not return to the first source byte.");

        hex.SelectRange(31, 14);
        string[] hexRows = hex.Text.Split('\n');
        string expectedAscii = hexRows[0].TrimEnd('\r')[^2..] + hexRows[1].TrimEnd('\r')[^16..];
        Require(hex.SelectedAscii == expectedAscii && expectedAscii.Contains("..", StringComparison.Ordinal),
            "ASCII copy differs from the displayed selection spanning the mail header's line ending.");
        hex.SelectByte(0);

        var hexBody = FindVisualDescendant<HexStrip>(hex, "HexByteGrid")
            ?? throw new InvalidOperationException("Missing source byte grid.");
        var jump = hexBody.ContextMenu.Items.OfType<MenuItem>().Single(item => item.InputGestureText == "Ctrl+G");
        var exerciseDialog = window.Dispatcher.InvokeAsync(async () =>
        {
            var dialog = window.OwnedWindows.OfType<Window>().Single(owned => owned.IsVisible);
            try
            {
                var panel = (StackPanel)dialog.Content;
                var input = panel.Children.OfType<TextBox>().Single();
                Require(panel.Children.OfType<TextBlock>().Any(label => label.Text.Contains($"0x0–0x{last:X}", StringComparison.Ordinal)),
                    "The offset dialog showed a page boundary instead of the full source range.");
                var go = panel.Children.OfType<StackPanel>().Single().Children.OfType<Button>().Single(button => button.IsDefault);
                input.Text = "0xFFFFFFFFFFFFFFFF";
                go.RaiseEvent(new RoutedEventArgs(ButtonBase.ClickEvent, go));
                Require(dialog.IsVisible && panel.Children.OfType<TextBlock>().Last().Text.Length > 0,
                    "The offset dialog did not show an error for an invalid offset.");
                await Idle();
                input.Text = $"0x{last - 1:X} + 2 B";
                go.RaiseEvent(new RoutedEventArgs(ButtonBase.ClickEvent, go));
                Require(!dialog.IsVisible, "A valid offset did not close the dialog.");
            }
            finally
            {
                if (dialog.IsVisible)
                    dialog.Close();
            }
        }, System.Windows.Threading.DispatcherPriority.ApplicationIdle);
        jump.RaiseEvent(new RoutedEventArgs(MenuItem.ClickEvent, jump));
        await exerciseDialog.Task.Unwrap();
        Require(hex.BaseOffset + hex.SelectedOffset == last - 1 && hex.SelectionLength == 1,
            "The offset dialog did not move to the start of the pasted range on the next page.");

        File.WriteAllText(Path.Combine(output, "flow-result.json"), JsonSerializer.Serialize(new
        {
            MiddleFolderCount = 2, AppendedFolderCount = 3, FilterGapDip = gap,
            ExportScopeVerified = true, SelectionRestored = true, HoverEndpointVerified = true,
            OneLevel = true, SidebarButtonOnLeft = true, ChevronSettles = true
        }));
        window.Close();

        void PressRawPageShortcut(Key key)
        {
            WithMenuModifier(0xA2, () =>
            {
                var shortcut = new KeyEventArgs(Keyboard.PrimaryDevice, PresentationSource.FromVisual(hex),
                    Environment.TickCount, key) { RoutedEvent = Keyboard.PreviewKeyDownEvent };
                hex.RaiseEvent(shortcut);
                Require(shortcut.Handled, $"Ctrl+{key} was not handled in the raw tab.");
            });
        }

        TreeViewItem FindFolderRow(string path)
        {
            static IEnumerable<TreeViewItem> Walk(ItemsControl node) => node.Items.OfType<TreeViewItem>()
                .SelectMany(item => new[] { item }.Concat(Walk(item)));
            return Walk(tree).Single(item => string.Equals(item.ToolTip as string, path, StringComparison.OrdinalIgnoreCase));
        }

        static void Select(TreeViewItem item)
        {
            var peer = new TreeViewItemAutomationPeer(item);
            ((ISelectionItemProvider)peer.GetPattern(PatternInterface.SelectionItem)!).Select();
        }

        static void WriteSample(string path, string subject) => File.WriteAllText(path,
            $"From: sample@example.test\r\nTo: investigator@example.test\r\nSubject: {subject}\r\n\r\nMail folder verification.\r\n");
    }
}

