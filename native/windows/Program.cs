using Microsoft.Web.WebView2.WinForms;
using System.Runtime.InteropServices;
using Microsoft.Web.WebView2.Core;

internal sealed class Saver : Form {
    [DllImport("user32.dll")] static extern IntPtr SetParent(IntPtr child, IntPtr parent);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr window, out Rectangle rect);
    [DllImport("user32.dll",EntryPoint="SetWindowLongW")] static extern int SetStyle(IntPtr window, int index, int style);
    readonly WebView2 web = new() { Dock = DockStyle.Fill, DefaultBackgroundColor = Color.Black };
    readonly bool settings;
    Saver(bool configure, IntPtr parent) {
        settings = configure;
        Text = "Math Screensaver";
        BackColor = Color.Black;
        if(!configure) FormBorderStyle = FormBorderStyle.None;
        StartPosition = FormStartPosition.Manual;
        Bounds = Screen.PrimaryScreen!.Bounds;
        if(configure) { StartPosition = FormStartPosition.CenterScreen; Size = new Size(1100,720); }
        if(parent != IntPtr.Zero) {
            if(!GetClientRect(parent, out var rect)) throw new ArgumentException("Invalid host");
            SetStyle(Handle,-16,0x40000000 | 0x02000000 | 0x04000000);
            SetParent(Handle,parent);
            Bounds=rect;
        }
        Controls.Add(web);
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
            browser.WebMessageReceived+=(_,e)=>{if(e.WebMessageAsJson=="\"exit\"") BeginInvoke(new Action(Close));};
            browser.Navigate(uri.AbsoluteUri+(settings?"#collection":""));
        } catch(Exception error) {
            if(settings)MessageBox.Show(error.Message,Text);
            if(!IsDisposed)Close();
        }
    }
    [STAThread] static void Main(string[] args) {
        ApplicationConfiguration.Initialize();
        var mode=string.Join(" ",args).ToLowerInvariant().Replace(':',' ').Trim().Split(' ',StringSplitOptions.RemoveEmptyEntries);
        IntPtr parent=IntPtr.Zero;
        if(mode.Length>0 && mode[0]=="/p"){
            if(mode.Length<2||!long.TryParse(mode[1],out var hwnd)||hwnd==0)return;
            parent=(IntPtr)hwnd;
        }
        try { Application.Run(new Saver(mode.Length>0 && mode[0]=="/c",parent)); }
        catch(ArgumentException){return;}
    }
}
