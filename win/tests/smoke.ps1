# Lái tshot.exe trên Windows thật bằng chuột và phím giả, rồi kiểm tra clipboard và file đã lưu.
# powershell -STA -File smoke.ps1 <đường dẫn tshot.exe> <thư mục lưu ảnh>
param([string]$Exe, [string]$Out)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Native {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, uint data, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll")] public static extern int GetGuiResources(IntPtr process, int kind);
    delegate bool Each(IntPtr window, IntPtr extra);
    [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr extra);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr window, System.Text.StringBuilder name, int size);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, uint message, IntPtr wp, IntPtr lp);
    [DllImport("user32.dll", SetLastError = true)] public static extern bool RegisterHotKey(IntPtr window, int id, uint modifiers, uint key);
    [DllImport("user32.dll")] public static extern bool UnregisterHotKey(IntPtr window, int id);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern uint PrivateExtractIcons(string file, int index, int w, int h, IntPtr[] icons, IntPtr ids, uint count, uint flags);
    static string Name(IntPtr window) { var name = new System.Text.StringBuilder(99); GetClassName(window, name, 99); return name.ToString(); }
    // Các cửa sổ đang hiện của app, và cửa sổ đang active.
    public static string Windows(uint app) {
        string all = "";
        EnumWindows((window, extra) => { uint p; GetWindowThreadProcessId(window, out p); if (p == app && IsWindowVisible(window)) all += Name(window) + " "; return true; }, IntPtr.Zero);
        return all + "| active: " + Name(GetForegroundWindow());
    }
}
'@
[Native]::SetProcessDPIAware() | Out-Null
$script:failed = 0
function Check([bool]$ok, [string]$name) { if ($ok) { "ok    $name" } else { "FAIL  $name [$(if ($app) { [Native]::Windows($app.Id) })]"; $script:failed++ } }
function Wait-UI([int]$ms) { $end = (Get-Date).AddMilliseconds($ms); while ((Get-Date) -lt $end) { [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 15 } }
function Key([byte[]]$keys, [int]$wait = 150) {
    foreach ($k in $keys) { [Native]::keybd_event($k, 0, 0, [UIntPtr]::Zero) }
    [array]::Reverse($keys)
    foreach ($k in $keys) { [Native]::keybd_event($k, 0, 2, [UIntPtr]::Zero) }
    Wait-UI $wait
}
function Point([int]$x, [int]$y) { [Native]::SetCursorPos($x, $y) | Out-Null; Wait-UI 40 }
function Click([int]$x, [int]$y) { Point $x $y; [Native]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Wait-UI 40; [Native]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Wait-UI 150 }
function Drag([int]$x0, [int]$y0, [int]$x1, [int]$y1, [string]$shot) {
    Point $x0 $y0; [Native]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Wait-UI 40
    foreach ($i in 1..5) { Point ($x0 + ($x1 - $x0) * $i / 5) ($y0 + ($y1 - $y0) * $i / 5) }
    if ($shot) { Shoot $shot }
    [Native]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Wait-UI 250
}
function Overlay { [Native]::FindWindow('TShotOverlay', 'TShot') -ne [IntPtr]::Zero }
function Shoot([string]$name) {
    $b = [Windows.Forms.SystemInformation]::VirtualScreen
    $image = New-Object Drawing.Bitmap $b.Width, $b.Height
    [Drawing.Graphics]::FromImage($image).CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
    $image.Save((Join-Path $Out $name))
}
# Ảnh trong clipboard, dạng dễ đọc từng pixel.
function Clip([string]$name) {
    $image = [Windows.Forms.Clipboard]::GetImage()
    if ($null -eq $image) { return $null }
    $image.Save((Join-Path $Out $name)); New-Object Drawing.Bitmap $image
}
function Near($color, [int]$r, [int]$g, [int]$b) { [Math]::Abs($color.R - $r) + [Math]::Abs($color.G - $g) + [Math]::Abs($color.B - $b) -lt 12 }
function Memory { $app.Refresh(); "riêng $([int]($app.PrivateMemorySize64 / 1KB)) KB, working set $([int]($app.WorkingSet64 / 1KB)) KB, GDI $([Native]::GetGuiResources($app.Handle, 0)), handle $($app.HandleCount)" }

trap { Shoot 'error.png'; break }
$PRINT = 0x2C; $ESC = 0x1B; $CTRL = 0x11; $SHIFT = 0x10; $ENTER = 0x0D
New-Item -ItemType Directory -Force $Out | Out-Null
$saved = Join-Path ([IO.Path]::GetTempPath()) "tshot-$PID"
New-Item 'HKCU:\Software\TShot' -Force | Out-Null
Set-ItemProperty 'HKCU:\Software\TShot' folder $saved
Set-ItemProperty 'HKCU:\Software\TShot' update 'http://127.0.0.1:1/' # không tự cập nhật giữa lúc thử

# Nền biết trước màu: trái trắng, phải xanh, bên dưới là sọc để thử làm mờ.
$form = New-Object Windows.Forms.Form -Property @{ FormBorderStyle = 'None'; StartPosition = 'Manual'; Location = '0,0'; Size = '800,600'; TopMost = $true; BackColor = 'White'; ShowInTaskbar = $false }
$form.Controls.Add((New-Object Windows.Forms.Panel -Property @{ BackColor = 'Blue'; Location = '300,0'; Size = '500,600' }))
$form.Show(); Wait-UI 500

# Icon của file .exe, như File Explorer đọc: phải có ở mọi cỡ và có nền đỏ.
foreach ($size in 16, 32, 48, 256) {
    $icons = [IntPtr[]]::new(1); $n = [Native]::PrivateExtractIcons((Resolve-Path $Exe).Path, 0, $size, $size, $icons, [IntPtr]::Zero, 1, 0)
    $red = $false
    if ($n -eq 1 -and $icons[0] -ne [IntPtr]::Zero) {
        $image = [Drawing.Icon]::FromHandle($icons[0]).ToBitmap(); $image.Save((Join-Path $Out "icon-$size.png"))
        $c = $image.GetPixel($size / 2, $size * 0.15); $red = $image.Width -eq $size -and $c.R -gt 200 -and $c.G -lt 120
    }
    Check $red "icon $size px"
}

function Snipping { (Get-ItemProperty 'HKCU:\Control Panel\Keyboard').PrintScreenKeyForSnippingEnabled }
$snipping = Snipping
$app = Start-Process $Exe -PassThru; $null = $app.Handle
Wait-UI 2000
Check (-not $app.HasExited) 'app chạy'
if ($app.HasExited) { "exit code $($app.ExitCode)"; exit 1 }
"      lúc rảnh: $(Memory)"
$second = Start-Process $Exe -PassThru; Wait-UI 1000
Check $second.HasExited 'chỉ chạy một bản'

[Windows.Forms.Clipboard]::Clear()
Key $PRINT 700
Check (Overlay) 'Print Screen mở lớp phủ'
Drag 100 100 499 399 '1-drag.png'
Check (Overlay) 'thả chuột thì vẫn mở để ghi chú'
$image = Clip '2-region.png'
Check ($null -ne $image) 'tự copy khi thả chuột'
if ($image) {
    Check ($image.Width -eq 400 -and $image.Height -eq 300) "ảnh 400 x 300 (được $($image.Width) x $($image.Height))"
    Check ((Near $image.GetPixel(199, 0) 255 255 255) -and (Near $image.GetPixel(200, 299) 0 0 255)) 'đúng vị trí và màu từng pixel'
}
Shoot '3-toolbar.png'

Key 0x41; Drag 130 130 230 200                                  # A: mũi tên
Key 0x52; Drag 320 120 470 180                                  # R: khung
Key 0x42; Drag 270 210 330 270                                  # B: làm mờ, nửa trắng nửa xanh
Key 0x4E; Click 380 250; Click 430 250                          # N: hai số
Key 0x54; Click 130 330                                         # T: chữ hai dòng
Key 0x48; Key 0x49; Key @($SHIFT, $ENTER); Key 0x4F; Key 0x4B
Shoot '4-typing.png'
$image = New-Object Drawing.Bitmap (Join-Path $Out '4-typing.png')
Check ((Near $image.GetPixel(200, 500) 153 153 153) -and (Near $image.GetPixel(520, 480) 0 0 153)) 'ô gõ chữ không hiện ra ngoài'
$image.Dispose()
Key $ENTER
Point 480 429; Wait-UI 200
Shoot '5-annotated.png'

Key @($CTRL, 0x43) 700
Check (-not (Overlay)) 'Ctrl+C đóng lớp phủ'
$image = Clip '6-copied.png'
if ($image) {
    Check (Near $image.GetPixel(120, 92) 255 46 46) 'có mũi tên'
    Check (Near $image.GetPixel(300, 20) 255 46 46) 'có khung chữ nhật'
    Check (Near $image.GetPixel(270, 150) 255 46 46) 'có số'
    $red = 0; foreach ($x in 25..70) { foreach ($y in 210..280) { if (Near $image.GetPixel($x, $y) 255 46 46) { $red++ } } }
    Check ($red -gt 100) "có chữ ($red pixel đỏ)"
}

# Hoàn tác, đổi cỡ, xóa, rồi lưu.
Key $PRINT 700; Drag 100 100 499 399
Key 0x52; Drag 150 150 250 250; Key 0x33; Key @($CTRL, 0x5A); Key @($CTRL, 0x5A); Key @($CTRL, $SHIFT, 0x5A)
Key 0x56; Drag 150 200 160 210                                  # V: kéo khung đi 10 px
Key @($CTRL, 0x53) 3000
Check (-not (Overlay)) 'Ctrl+S đóng lớp phủ'
Shoot '7-saved.png'
$files = @(Get-ChildItem $saved -ErrorAction SilentlyContinue)
Check ($files.Count -eq 1) "lưu đúng một file ($($files | ForEach-Object { "$($_.Name), $($_.Length) byte" }))"
if ($files) {
    Copy-Item $files[0].FullName $Out
    $head = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($files[0].FullName), 0, 12)
    Check ($files[0].Extension -ne '.webp' -or ($head.StartsWith('RIFF') -and $head.EndsWith('WEBP'))) 'file đúng định dạng'
}

# Upload tới một server giả: lần đầu nhận, lần sau từ chối.
$url = 'http://127.0.0.1:8123/'
$job = Start-Job -ArgumentList $url, (Join-Path $Out 'uploaded.bin') -ScriptBlock {
    param($url, $file)
    $web = New-Object Net.HttpListener; $web.Prefixes.Add($url); $web.Start(); 'ready'
    foreach ($answer in @(201, "$($url)abc.webp"), @(429, 'Too many uploads. Try again later.')) {
        $c = $web.GetContext(); $to = [IO.File]::Create($file); $c.Request.InputStream.CopyTo($to); $to.Close()
        "$($c.Request.HttpMethod) $($c.Request.ContentType) $((Get-Item $file).Length)"
        $c.Response.StatusCode = $answer[0]; $c.Response.ContentType = 'text/plain'
        $bytes = [Text.Encoding]::ASCII.GetBytes($answer[1]); $c.Response.OutputStream.Write($bytes, 0, $bytes.Length); $c.Response.Close()
    }
}
foreach ($i in 1..100) { if (Receive-Job $job -Keep) { break }; Wait-UI 200 }
Set-ItemProperty 'HKCU:\Software\TShot' server $url
Key $PRINT 700; Drag 100 100 499 399; Key @($CTRL, 0x55) 3000
Check (-not (Overlay)) 'Ctrl+U đóng lớp phủ'
Shoot '8-uploaded.png'
Check ([Windows.Forms.Clipboard]::GetText() -eq "$($url)abc.webp") "copy link ($([Windows.Forms.Clipboard]::GetText()))"
Key $PRINT 700; Drag 100 100 499 399; Key @($CTRL, 0x55) 3000
Shoot '9-refused.png'
Check ([Native]::Windows($app.Id) -like '*#32770*') 'server từ chối thì báo lỗi'
Key $ENTER 400
Check ($null -ne [Windows.Forms.Clipboard]::GetImage()) 'server từ chối thì giữ ảnh trong clipboard'
$got = @(Receive-Job $job); "      server nhận: $($got[1..2] -join ', ')"
Check ($got[1] -match '^POST image/(png|jpg|webp) [1-9]') 'server nhận được ảnh'
Remove-Job $job -Force
Remove-ItemProperty 'HKCU:\Software\TShot' server

# Thanh công cụ: nút Close là nút thứ 12, thanh nằm dưới vùng chọn, lề phải thẳng hàng.
$scale = [Drawing.Graphics]::FromHwnd([IntPtr]::Zero).DpiX / 96
Key $PRINT 700; Drag 100 100 699 399
Click (700 - (515 - 5 - 32 * 11 - 27 - 15) * $scale) (400 + 30 * $scale)
Check (-not (Overlay)) 'bấm nút Close'

Key $PRINT 700; $opened = Overlay; Key $ESC 400
Check ($opened -and -not (Overlay)) 'Esc đóng lớp phủ'
Wait-UI 1000; $before = [Native]::GetGuiResources($app.Handle, 0)
foreach ($i in 1..10) { Key $PRINT 400; Drag 100 100 499 399; Key 0x4E; Click 200 200; Key $ESC 300 }
Wait-UI 1000; $after = [Native]::GetGuiResources($app.Handle, 0)
"      sau 14 lần chụp: $(Memory)"
Check ($after -le $before + 2) "không rò rỉ GDI ($before → $after)"
Check (-not $app.HasExited) 'vẫn chạy'
$form.TopMost = $false
$info = $app.MainModule.FileVersionInfo
Check ($info.ProductName -eq 'TShot' -and $info.ProductVersion -match '^\d+\.\d+\.\d+$' -and $info.LegalCopyright -like '*Tran Ngoc Tuan Anh*') "thông tin phiên bản: $($info.ProductName) $($info.ProductVersion), $($info.LegalCopyright)"
[Native]::PostMessage([Native]::FindWindow('TShot', 'TShot'), 0x111, [IntPtr]4, [IntPtr]::Zero) | Out-Null # About TShot
Wait-UI 700
Check ([Native]::FindWindow('#32770', 'About TShot') -ne [IntPtr]::Zero) 'mở About'
Shoot '10-about.png'
Key 0x09 200; Key 0x09 200; Key 0x20 700 # Tab qua link tới "Show licenses", Space
Shoot '11-licenses.png'
Key 0x1B 400
Check ([Native]::FindWindow('#32770', 'About TShot') -eq [IntPtr]::Zero) 'đóng About'
[Native]::PostMessage([Native]::FindWindow('TShot', 'TShot'), 0x111, [IntPtr]3, [IntPtr]::Zero) | Out-Null # Quit TShot
Check ($app.WaitForExit(5000)) 'thoát từ menu'
Check ((Snipping) -eq $snipping) "trả lại Print Screen cho Windows (trước: '$snipping', sau: '$(Snipping)')"
if (-not $app.HasExited) { $app.Kill() }
$form.Close()
Remove-Item -Recurse -Force $saved -ErrorAction SilentlyContinue
if ($failed) { "$failed LỖI"; exit 1 }
'TẤT CẢ ĐẠT'
