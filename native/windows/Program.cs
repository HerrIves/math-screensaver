using Microsoft.Web.WebView2.WinForms;
using System.Runtime.InteropServices;
using System.Diagnostics;
using System.Text.RegularExpressions;
using System.Text.Json;
using Microsoft.Web.WebView2.Core;

internal sealed class Saver : Form {
    [DllImport("user32.dll")] static extern IntPtr SetParent(IntPtr child, IntPtr parent);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr window, out Rectangle rect);
    [DllImport("user32.dll",EntryPoint="SetWindowLongW")] static extern int SetStyle(IntPtr window, int index, int style);
    readonly WebView2 web = new() { Dock = DockStyle.Fill, DefaultBackgroundColor = Color.Black };
    readonly bool settings;
    readonly Rectangle? fullscreenBounds;
    Saver(bool configure, IntPtr parent) {
        settings = configure;
        Text = "Math Screensaver";
        BackColor = Color.Black;
        if(!configure) FormBorderStyle = FormBorderStyle.None;
        StartPosition = FormStartPosition.Manual;
        if(configure) {
            Bounds=Screen.PrimaryScreen!.Bounds;
            StartPosition=FormStartPosition.CenterScreen;
            Size=new Size(1100,720);
        } else if(parent==IntPtr.Zero) {
            AutoScaleMode=AutoScaleMode.None;
            fullscreenBounds=WindowsDisplays.Largest().Bounds;
            Bounds=fullscreenBounds.Value;
        }
        if(parent != IntPtr.Zero) {
            if(!GetClientRect(parent, out var rect)) throw new ArgumentException("Invalid host");
            SetStyle(Handle,-16,0x40000000 | 0x02000000 | 0x04000000);
            SetParent(Handle,parent);
            Bounds=rect;
        }
        Controls.Add(web);
        Shown += (_,_)=>{ if(fullscreenBounds is { } bounds)Bounds=bounds; };
        Shown += Start;
        KeyPreview = true;
        KeyDown += (_,e)=>{if(e.KeyCode==Keys.Escape) Close();};
    }
    async void Start(object? sender,EventArgs args) {
        try {
            var profile=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"MathSaver","WebView");
            var env=await CoreWebView2Environment.CreateAsync(null,profile);
            if(IsDisposed)return;
            await web.EnsureCoreWebView2Async(env);
            if(IsDisposed)return;
            var browser=web.CoreWebView2;
            browser.Settings.AreDevToolsEnabled=false;
            browser.Settings.AreDefaultContextMenusEnabled=false;
            browser.Settings.AreBrowserAcceleratorKeysEnabled=false;
            browser.Settings.IsZoomControlEnabled=false;
            browser.NewWindowRequested+=(_,e)=>e.Handled=true;
            var uri=new Uri(Path.Combine(AppContext.BaseDirectory,"preview.html"));
            browser.DownloadStarting+=(_,e)=>{
                if(!e.DownloadOperation.Uri.StartsWith("data:application/json;charset=utf-8,",StringComparison.OrdinalIgnoreCase))e.Cancel=true;
            };
            browser.NavigationStarting+=(_,e)=>{if(!e.Uri.Split('#')[0].Equals(uri.AbsoluteUri,StringComparison.OrdinalIgnoreCase))e.Cancel=true;};
            browser.WebMessageReceived+=(_,e)=>{
                if(!e.Source.Split('#')[0].Equals(uri.AbsoluteUri,StringComparison.OrdinalIgnoreCase))return;
                if(e.WebMessageAsJson=="\"exit\"") BeginInvoke(new Action(Close));
                else OpenDonation(e.WebMessageAsJson);
            };
            browser.Navigate(uri.AbsoluteUri+(settings?"#collection":""));
        } catch(Exception error) {
            if(settings)MessageBox.Show(error.Message,Text);
            if(!IsDisposed)Close();
        }
    }
    static void OpenDonation(string message) {
        var path=Path.Combine(AppContext.BaseDirectory,"donation-url.txt");
        if(!File.Exists(path))return;
        try {
            using var request=JsonDocument.Parse(message);
            if(request.RootElement.ValueKind!=JsonValueKind.Object || !request.RootElement.TryGetProperty("action",out var action) || action.ValueKind!=JsonValueKind.String || action.GetString()!="donate" || !request.RootElement.TryGetProperty("url",out var requestedUrl) || requestedUrl.ValueKind!=JsonValueKind.String)return;
            var url=File.ReadAllText(path).Trim();
            if(!url.Equals(requestedUrl.GetString(),StringComparison.Ordinal))return;
            if(!Regex.IsMatch(url,@"\Ahttps://(?:paypal\.me/[A-Za-z0-9_-]+/?|www\.paypal\.com/(?:paypalme/[A-Za-z0-9_-]+/?|qrcodes/p2pqrc/[A-Za-z0-9]+|donate/?\?hosted_button_id=[A-Za-z0-9]+))\z"))return;
            Process.Start(new ProcessStartInfo(url){UseShellExecute=true});
        } catch(JsonException) { return; }
        catch(Exception error) {
            MessageBox.Show("Could not open PayPal: "+error.Message,"Math Screensaver");
        }
    }
    [STAThread] static void Main(string[] args) {
        var mode=string.Join(" ",args).ToLowerInvariant().Replace(':',' ').Trim().Split(' ',StringSplitOptions.RemoveEmptyEntries);
        IntPtr parent=IntPtr.Zero;
        if(mode.Length>0 && mode[0]=="/p"){
            if(mode.Length<2||!long.TryParse(mode[1],out var hwnd)||hwnd==0)return;
            parent=(IntPtr)hwnd;
        }
        bool configure=mode.Length>0&&mode[0]=="/c";
        if(configure||parent!=IntPtr.Zero)ApplicationConfiguration.Initialize();
        else {
            // Fullscreen bounds are physical desktop coordinates, including negative origins.
            Application.SetHighDpiMode(HighDpiMode.PerMonitorV2);
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
        }
        try { Application.Run(new Saver(configure,parent)); }
        catch(ArgumentException){return;}
    }
}
