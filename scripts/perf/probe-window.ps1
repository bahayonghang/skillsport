# Called only for a child owned by windows_check.py. No system setting changes.
[CmdletBinding()]
param(
    [int]$ProcessId,
    [string]$OutputFile,
    [ValidateSet('solid','mica','mica_alt','glass','environment','close')][string]$Mode
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
if ($Mode -eq 'close') {
    # Closing the runner's child needs neither the C# compiler nor UI Automation.
    if (!(Get-Process -Id $ProcessId).CloseMainWindow()) { throw 'Could not request close' }
    exit
}
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class WindowProbe {
    [DllImport("user32")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr value);
    [DllImport("user32")] public static extern int GetDpiForWindow(IntPtr h);
    [DllImport("user32")] public static extern int GetDpiForSystem();
    [DllImport("user32")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32", CharSet=CharSet.Unicode)] static extern IntPtr GetProp(IntPtr h,string key);
    public static long? Glass(IntPtr h, string key) {
        long raw = GetProp(h,"SkillPort.Glass."+key).ToInt64();
        return raw == 0 ? (long?)null : raw - 1;
    }
    [DllImport("user32")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32")] public static extern bool BringWindowToTop(IntPtr h);
    [DllImport("user32")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int d, uint flags);
    [DllImport("user32")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
    [DllImport("user32")] public static extern bool GetClientRect(IntPtr h, out System.Drawing.Rectangle rect);
    [DllImport("user32")] public static extern bool ClientToScreen(IntPtr h, ref System.Drawing.Point point);
    [DllImport("user32")] public static extern bool SystemParametersInfo(uint action,uint a,out int result,uint b);
    [DllImport("user32")] public static extern IntPtr GetWindow(IntPtr h, uint cmd);
    [DllImport("user32")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32")] static extern bool GetWindowRect(IntPtr h, out System.Drawing.Rectangle rect);
    [DllImport("user32")] public static extern bool IsIconic(IntPtr h);
    [DllImport("user32")] public static extern uint GetWindowThreadProcessId(IntPtr h,out int id);
    [DllImport("dwmapi")] static extern int DwmGetWindowAttribute(IntPtr h, int key, out int result, int size);
    [DllImport("dwmapi")] static extern int DwmGetWindowAttribute(IntPtr h, int key, out System.Drawing.Rectangle result, int size);
    public static int Read(IntPtr h, int key) {
        int result;
        if (DwmGetWindowAttribute(h,key,out result,4)!=0) throw new Exception("DWM read failed");
        return result;
    }
    public static void Check(IntPtr h, int pid, System.Drawing.Rectangle rect) {
        int id;
        GetWindowThreadProcessId(h,out id);
        if (id != pid || GetForegroundWindow()!=h) throw new Exception("Lost foreground");
        System.Drawing.Rectangle client;
        var origin = new System.Drawing.Point();
        if (IsIconic(h) || !GetClientRect(h,out client) || !ClientToScreen(h,ref origin)
            || origin!=rect.Location || client.Size!=rect.Size) throw new Exception("Client changed");
        for (var p=GetWindow(h,3); p!=IntPtr.Zero; p=GetWindow(p,3)) {
            if (!IsWindowVisible(p) || IsIconic(p)) continue;
            System.Drawing.Rectangle r;
            if (Read(p,14)!=0) continue;
            if (DwmGetWindowAttribute(p,9,out r,16)!=0 && !GetWindowRect(p,out r))
                throw new Exception("Unknown window bounds");
            if (rect.IntersectsWith(System.Drawing.Rectangle.FromLTRB(r.X,r.Y,r.Width,r.Height)))
                throw new Exception("Another window covers the client");
        }
    }
}
'@ -ReferencedAssemblies System.Drawing
[void][WindowProbe]::SetThreadDpiAwarenessContext([IntPtr](-4))
$motion = 0
if (![WindowProbe]::SystemParametersInfo(0x1042,0,[ref]$motion,0)) { throw "Motion flag unavailable" }
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$result = [ordered]@{
    dpi = [WindowProbe]::GetDpiForSystem()
    high_contrast = [System.Windows.Forms.SystemInformation]::HighContrast
    motion = [bool]$motion
    width = $screen.Width
    height = $screen.Height
}
if ($Mode -eq 'environment') {
    $video = @(Get-CimInstance Win32_VideoController)
    $result.gpu = @($video | ForEach-Object { $_.Name })
    $result.hz = @($video | ForEach-Object { $_.CurrentRefreshRate })
    $result.cpu = @(Get-CimInstance Win32_Processor)[0].Name
    $result.ram_gib = [math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB,1)
    $result.disk = @(Get-CimInstance Win32_DiskDrive | ForEach-Object { $_.Model })
    $result.power = [string][System.Windows.Forms.SystemInformation]::PowerStatus.PowerLineStatus
    $result.scheme = (powercfg.exe /getactivescheme) -replace '.*?([0-9a-fA-F-]{36}).*','$1'
    $result | ConvertTo-Json
    exit
}

$proc = Get-Process -Id $ProcessId
$h = $proc.MainWindowHandle
if (!$h -or $h -eq [IntPtr]::Zero) { throw 'No window' }
if ($proc.ProcessName -ne 'skillport') { throw 'Unexpected process' }
if ($Mode -eq 'glass') {
    # No UIA walk, activation, capture, frame request, polling or output file.
    $seq = [WindowProbe]::Glass($h,'sequence')
    if ($null -eq $seq -or $seq % 2) { throw 'No stable manual glass sample' }
    $sample = [ordered]@{ sequence = $seq }
    foreach ($key in 'generation','captures','active_sessions','in_flight','rebuilds','textures',
                     'exclusions','failure','foreground_us','ready_us','excluded_at','captured_at') {
        $sample[$key] = [WindowProbe]::Glass($h,$key)
        if ($null -eq $sample[$key] -and $key -notin 'foreground_us','ready_us','excluded_at','captured_at') {
            throw 'Incomplete glass counters'
        }
    }
    $owner = 0
    [void][WindowProbe]::GetWindowThreadProcessId($h,[ref]$owner)
    if ($owner -ne $ProcessId -or $seq -ne [WindowProbe]::Glass($h,'sequence')) {
        throw 'Glass counters changed while reading'
    }
    $sample | ConvertTo-Json
    exit
}
if ($Mode -eq 'solid') {
    # HWND_BOTTOM, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE
    if (![WindowProbe]::SetWindowPos($h,[IntPtr]1,0,0,0,0,0x13)) { throw 'Window positioning failed' }
} else {
    [void][WindowProbe]::BringWindowToTop($h)
    [void][WindowProbe]::SetForegroundWindow($h)
}
Start-Sleep -Milliseconds 700
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$root = [System.Windows.Automation.AutomationElement]::FromHandle($h)
if ($Mode -ne 'solid' -and [WindowProbe]::GetForegroundWindow() -ne $h) {
    try { $root.SetFocus() } catch { Write-Verbose 'UIA focus unavailable' }
    Start-Sleep -Milliseconds 300
}
$walker = [System.Windows.Automation.TreeWalker]::RawViewWalker
$nodes = [Collections.Generic.List[object]]::new()
function Read-AccessibleNode($Node, [int]$Depth) {
    if ($Depth -gt 40 -or $nodes.Count -ge 2048) { throw 'UIA tree too large' }
    $item = $Node.Current
    if ($item.ProcessId -ne $ProcessId) { return }
    $nodes.Add([ordered]@{ id=$item.AutomationId; name=$item.Name
        role=$item.ControlType.ProgrammaticName.Replace('ControlType.',''); depth=$Depth })
    $child = $walker.GetFirstChild($Node)
    while ($null -ne $child) {
        Read-AccessibleNode $child ($Depth+1)
        $child = $walker.GetNextSibling($child)
    }
}
Read-AccessibleNode $root 0
$result.nodes = $nodes
$result.dpi = [WindowProbe]::GetDpiForWindow($h)
$result.backdrop = [WindowProbe]::Read($h,38)
$result.dark = [WindowProbe]::Read($h,20)
$result.foreground = [WindowProbe]::GetForegroundWindow() -eq $h
$result.transparency = [Windows.UI.ViewManagement.UISettings,Windows.UI.ViewManagement,ContentType=WindowsRuntime]::new().AdvancedEffectsEnabled
$result.unobstructed = $false
if ($Mode -ne 'solid' -and !$result.foreground) {
    $result.pixels = 0
    $result.capture_error = 'Lost foreground'
    $result | ConvertTo-Json -Depth 6
    exit
}
$size = New-Object Drawing.Rectangle
$origin = New-Object Drawing.Point
if (![WindowProbe]::GetClientRect($h,[ref]$size) -or ![WindowProbe]::ClientToScreen($h,[ref]$origin)) {
    throw 'No client rect'
}
$result.client_width = $size.Width
$result.client_height = $size.Height
$bmp = New-Object Drawing.Bitmap($size.Width,$size.Height)
$g = [Drawing.Graphics]::FromImage($bmp)
try {
    if ($Mode -eq 'solid') {
        $dc = $g.GetHdc()
        try {
            if (![WindowProbe]::PrintWindow($h,$dc,3)) { throw 'PrintWindow failed' }
        } finally { $g.ReleaseHdc($dc) }
    } else {
        $rect = New-Object Drawing.Rectangle($origin,$size.Size)
        if (![System.Windows.Forms.Screen]::FromHandle($h).Bounds.Contains($rect)) { throw 'Clipped window' }
        try {
            [WindowProbe]::Check($h,$ProcessId,$rect)
            $g.CopyFromScreen($origin,[Drawing.Point]::Empty,$size.Size)
            [WindowProbe]::Check($h,$ProcessId,$rect)
            $result.unobstructed = $true
        } catch {
            $result.pixels = 0
            $result.capture_error = $_.Exception.GetBaseException().Message
            $result | ConvertTo-Json -Depth 6
            exit
        }
    }
    $colors = [Collections.Generic.HashSet[int]]::new()
    for ($x=0; $x -lt $size.Width; $x+=17) {
        for ($y=0; $y -lt $size.Height; $y+=19) { [void]$colors.Add($bmp.GetPixel($x,$y).ToArgb()) }
    }
    $result.pixels = $colors.Count
    $bmp.Save($OutputFile,[Drawing.Imaging.ImageFormat]::Png)
} finally { $g.Dispose(); $bmp.Dispose() }
$result | ConvertTo-Json -Depth 5 -Compress
