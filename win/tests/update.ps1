# Thử tự cập nhật trên Windows thật với một server giả.
# powershell -STA -File update.ps1 <thư mục có old.exe và TShot.exe (bản 9.0.0), ký bằng khóa thử>
param([string]$New)
$ErrorActionPreference = 'Stop'
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Native {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, uint message, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
}
'@
$failed = 0
function Check([bool]$ok, [string]$name) { if ($ok) { "ok    $name" } else { "FAIL  $name"; $script:failed++ } }
function Until([scriptblock]$done, [int]$seconds) { $end = (Get-Date).AddSeconds($seconds); while ((Get-Date) -lt $end) { if (& $done) { return $true }; Start-Sleep -Milliseconds 100 }; $false }
function Key([byte]$key) { [Native]::keybd_event($key, 0, 0, [UIntPtr]::Zero); [Native]::keybd_event($key, 0, 2, [UIntPtr]::Zero); Start-Sleep -Milliseconds 700 }
function Overlay { [Native]::FindWindow('TShotOverlay', 'TShot') -ne [IntPtr]::Zero }
function Hash([string]$file) { try { (Get-FileHash $file).Hash } catch { '' } }
function Running { @(Get-Process TShot -ErrorAction SilentlyContinue) }
function Quit { [Native]::PostMessage([Native]::FindWindow('TShot', 'TShot'), 0x111, [IntPtr]3, [IntPtr]::Zero) | Out-Null; Until { -not (Running) } 8 | Out-Null }
$PRINT = 0x2C; $ESC = 0x1B

$root = Join-Path ([IO.Path]::GetTempPath()) "tshot update $PID" # có dấu cách để thử luôn đường dẫn
$site = Join-Path $root 'site'; $exe = Join-Path $root 'TShot.exe'
New-Item -ItemType Directory -Force $site | Out-Null
$url = 'http://127.0.0.1:8124/'
$job = Start-Job -ArgumentList $url, $site -ScriptBlock {
    param($url, $site)
    $web = New-Object Net.HttpListener; $web.Prefixes.Add($url); $web.Start(); 'ready'
    while ($true) {
        $c = $web.GetContext(); $name = $c.Request.Url.AbsolutePath.Trim('/'); "$($c.Request.HttpMethod) $name"
        $file = Join-Path $site $name
        if ($name -eq 'TShot.exe') { Start-Sleep 3 } # đủ lâu để mở lớp phủ trước khi tải xong
        if (Test-Path $file) { $bytes = [IO.File]::ReadAllBytes($file); $c.Response.OutputStream.Write($bytes, 0, $bytes.Length) } else { $c.Response.StatusCode = 404 }
        $c.Response.Close()
    }
}
Until { Receive-Job $job -Keep } 20 | Out-Null
New-Item 'HKCU:\Software\TShot' -Force | Out-Null
Set-ItemProperty 'HKCU:\Software\TShot' update "$($url)latest"
function Release([string]$version) { [IO.File]::WriteAllText((Join-Path $site 'latest'), "{`"tag_name`":`"$version`",`"assets`":[{`"browser_download_url`":`"$($url)TShot.exe`"}]}") }
$old = Hash (Join-Path $New 'old.exe'); $good = Hash (Join-Path $New 'TShot.exe')
Copy-Item (Join-Path $New 'old.exe') $exe

# Những bản không được cài: chưa có bản mới, file bị sửa, chữ ký của phiên bản khác.
function Refuse([string]$name, [int]$requests) {
    Receive-Job $job | Out-Null
    Start-Process $exe; Start-Sleep 7
    $log = @(Receive-Job $job)
    Check ($log.Count -eq $requests) "${name}: server nhận $($log -join ', ')"
    Check ((Running).Count -eq 1 -and (Hash $exe) -eq $old -and -not (Test-Path "$exe.new") -and -not (Test-Path "$exe.old")) "${name}: vẫn chạy bản cũ"
    Quit
}
Refuse 'chưa có bản mới' 1
$bytes = [IO.File]::ReadAllBytes((Join-Path $New 'TShot.exe')); $bytes[5000] = $bytes[5000] -bxor 1
[IO.File]::WriteAllBytes((Join-Path $site 'TShot.exe'), $bytes)
Release '9.0.0'
Refuse 'file bị sửa' 2
Copy-Item (Join-Path $New 'old.exe') (Join-Path $site 'TShot.exe')
Refuse 'file không có chữ ký' 2
Copy-Item (Join-Path $New 'TShot.exe') $site -Force
Release '9.0.1'
Refuse 'chữ ký của phiên bản khác' 2

# Bản thật: chờ chụp xong mới cài.
Release '9.0.0'
Start-Process $exe
Check (Until { [Native]::FindWindow('TShot', 'TShot') -ne [IntPtr]::Zero } 5) 'mở bản cũ'
$first = (Running)[0].Id
Start-Sleep -Milliseconds 700; Key $PRINT
Check (Overlay) 'mở lớp phủ trước khi tải xong'
Check (Until { Test-Path "$exe.new" } 10) 'tải và kiểm tra xong'
Start-Sleep 4
Check ((Overlay) -and (Hash $exe) -eq $old) 'đang chụp thì chưa cài'
Key $ESC
Check (Until { (Hash $exe) -eq $good } 8) 'chụp xong thì thay file'
Check (Until { (Running).Count -eq 1 -and (Running)[0].Id -ne $first } 8) 'mở lại bản mới'
Check (Until { -not (Test-Path "$exe.old") } 8) 'xóa bản cũ'
Check (-not (Test-Path "$exe.new")) 'không còn file tạm'
Start-Sleep 5
Check ((Running).Count -eq 1 -and (Hash $exe) -eq $good) 'bản mới không tự cài lại'
Key $PRINT; Check (Overlay) 'bản mới nhận Print Screen'; Key $ESC
"      server nhận: $(@(Receive-Job $job) -join ', ')"

# Thư mục không ghi được: giữ bản cũ, không hỏng gì.
Quit
Copy-Item (Join-Path $New 'old.exe') $exe -Force
$acl = Get-Acl $root
icacls $root /deny "$($env:USERNAME):(WD,AD,DC)" | Out-Null
Start-Process $exe; Start-Sleep 7
Check ((Running).Count -eq 1 -and (Hash $exe) -eq $old) 'thư mục không ghi được thì vẫn chạy bản cũ'
Quit
Set-Acl $root $acl

Check (-not (Running)) 'thoát'
Remove-ItemProperty 'HKCU:\Software\TShot' update
Stop-Job $job; Remove-Job $job -Force
Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
if ($failed) { "$failed LỖI"; exit 1 }
'TẤT CẢ ĐẠT'
