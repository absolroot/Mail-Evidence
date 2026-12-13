using System.IO;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.Wpf;

namespace MailViewer.App;

internal sealed class OfflineReader : Window
{
    private readonly WebView2 browser = new() { AllowDrop = false };
    private readonly TextBlock status = new() { Margin = new Thickness(16, 11, 16, 11), TextWrapping = TextWrapping.Wrap };

    internal OfflineReader()
    {
        Title = "HTML · Mail Evidence";
        Width = Math.Min(960, SystemParameters.WorkArea.Width);
        Height = Math.Min(790, SystemParameters.WorkArea.Height);
        MinWidth = 360;
        MinHeight = 240;
        WindowStartupLocation = WindowStartupLocation.CenterScreen;
        var panel = new DockPanel();
        DockPanel.SetDock(status, Dock.Top);
        panel.Children.Add(status);
        panel.Children.Add(browser);
        Content = panel;
        PreviewKeyDown += (_, e) => { if (e.Key == Key.Escape) Close(); };
        Closed += (_, _) => browser.Dispose();
        Loaded += OpenAsync;
    }

    private async void OpenAsync(object sender, RoutedEventArgs args)
    {
        Loaded -= OpenAsync;
        bool english = true;
        try
        {
            using var stream = Console.OpenStandardInput();
            using var data = new MemoryStream();
            byte[] buffer = new byte[65536];
            int count;
            while ((count = await stream.ReadAsync(buffer)) > 0)
            {
                if (data.Length + count > ReaderPayload.Limit) throw new InvalidDataException();
                data.Write(buffer, 0, count);
            }
            var content = JsonSerializer.Deserialize<ReaderPayload>(data.GetBuffer().AsSpan(0, (int)data.Length))
                ?? throw new InvalidDataException();
            if (!content.BodyUri.StartsWith(HtmlBodyPreview.Origin + "/", StringComparison.Ordinal))
                throw new InvalidDataException();
            english = content.English;
            Title = $"HTML · {content.Part} · Mail Evidence";
            status.Text = english
                ? $"Offline · Embedded images {content.Images.Count} · Remote images blocked {content.BlockedImages}"
                : $"오프라인 · 내장 이미지 {content.Images.Count}개 · 차단한 외부 이미지 {content.BlockedImages}개";
            var options = new CoreWebView2EnvironmentOptions("--disable-background-networking --dns-prefetch-disable");
            string profilePath = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "Absolroot", "MailEvidence", "BodyPreview");
            var environment = await CoreWebView2Environment.CreateAsync(userDataFolder: profilePath, options: options);
            var controller = environment.CreateCoreWebView2ControllerOptions();
            controller.IsInPrivateModeEnabled = true;
            if (!IsVisible) return;
            await browser.EnsureCoreWebView2Async(environment, controller);

            if (!IsVisible) return;
            var view = browser.CoreWebView2;
            view.Settings.IsScriptEnabled = false;
            view.Settings.IsWebMessageEnabled = false;
            view.Settings.AreHostObjectsAllowed = false;
            view.Settings.AreDefaultScriptDialogsEnabled = false;
            view.Settings.AreDevToolsEnabled = false;
            view.Settings.AreDefaultContextMenusEnabled = false;
            view.Settings.AreBrowserAcceleratorKeysEnabled = false;
            view.Settings.IsGeneralAutofillEnabled = false;
            view.Settings.IsPasswordAutosaveEnabled = false;
            view.NavigationStarting += (_, e) => e.Cancel = !string.Equals(e.Uri, content.BodyUri, StringComparison.Ordinal);
            view.FrameNavigationStarting += (_, e) => e.Cancel = true;
            view.NewWindowRequested += (_, e) => e.Handled = true;
            view.DownloadStarting += (_, e) => { e.Cancel = true; e.Handled = true; };
            view.PermissionRequested += (_, e) => e.State = CoreWebView2PermissionState.Deny;
            view.NavigationCompleted += (_, e) => { if (!e.IsSuccess) Fallback(english); };
            view.ProcessFailed += (_, _) => Fallback(english);
            view.AddWebResourceRequestedFilter("*", CoreWebView2WebResourceContext.All, CoreWebView2WebResourceRequestSourceKinds.All);
            view.WebResourceRequested += (_, e) =>
            {
                const string headers = "Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer";
                string uri = e.Request.Uri;
                if (e.Request.Method == "GET" && uri == content.BodyUri && e.ResourceContext == CoreWebView2WebResourceContext.Document)
                    e.Response = environment.CreateWebResourceResponse(new MemoryStream(content.Html, false), 200, "OK",
                        $"{headers}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Security-Policy: {HtmlBodyPreview.ContentPolicy}");
                else if (e.Request.Method == "GET" && e.ResourceContext == CoreWebView2WebResourceContext.Image &&
                    uri.StartsWith(HtmlBodyPreview.Origin + "/", StringComparison.Ordinal) &&
                    content.Images.TryGetValue(uri, out var image) && image.MediaType is "image/png" or "image/jpeg" or "image/gif" or "image/webp" or "image/bmp")
                    e.Response = environment.CreateWebResourceResponse(new MemoryStream(image.Bytes, false), 200, "OK",
                        $"{headers}\r\nContent-Type: {image.MediaType}");
                else
                    e.Response = environment.CreateWebResourceResponse(null, 403, "Blocked", headers);
            };
            view.Navigate(content.BodyUri);
        }
        catch (Exception ex) when (ex is IOException or JsonException or InvalidDataException or InvalidOperationException
            or COMException or ArgumentException or WebView2RuntimeNotFoundException or UnauthorizedAccessException or NotSupportedException)
        {
            Fallback(english);
        }
    }

    private void Fallback(bool english)
    {
        browser.Visibility = Visibility.Collapsed;
        status.Text = english ? "Unable to open HTML. Check WebView2 or use the text view."
                              : "HTML을 열 수 없습니다. WebView2를 확인하거나 텍스트 보기를 이용하세요.";
    }
}
