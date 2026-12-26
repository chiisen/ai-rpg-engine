# 網頁版的本機伺服器：只用 Windows 內建的 PowerShell，不需要安裝 Node 或 Python。
# 用法：雙擊 serve.bat，或在 PowerShell 執行 .\serve.ps1
# 只聽 localhost，關掉這個視窗就停止。

$root = (Resolve-Path $PSScriptRoot).Path
$mime = @{
    '.html' = 'text/html; charset=utf-8'
    '.js'   = 'text/javascript; charset=utf-8'
    '.wasm' = 'application/wasm'
    '.json' = 'application/json; charset=utf-8'
    '.png'  = 'image/png'
    '.ttf'  = 'font/ttf'
}

$listener = $null
$port = 0
foreach ($p in 8080..8099) {
    $l = New-Object System.Net.HttpListener
    $l.Prefixes.Add("http://localhost:$p/")
    try {
        $l.Start()
        $listener = $l
        $port = $p
        break
    } catch {
        $l.Close()
    }
}
if ($null -eq $listener) {
    Write-Host '找不到可用的連接埠（8080～8099 都被占用）。'
    exit 1
}

$url = "http://localhost:$port/"
Write-Host "網頁版已啟動：$url"
Write-Host '瀏覽器會自動打開；關閉這個視窗即停止。'
Start-Process $url

while ($listener.IsListening) {
    try {
        $ctx = $listener.GetContext()
    } catch {
        break
    }
    $res = $ctx.Response
    try {
        $rel = [Uri]::UnescapeDataString($ctx.Request.Url.AbsolutePath).TrimStart('/')
        if ($rel -eq '') { $rel = 'index.html' }
        $full = [System.IO.Path]::GetFullPath((Join-Path $root $rel))
        if ($full.StartsWith($root, [StringComparison]::OrdinalIgnoreCase) -and (Test-Path -LiteralPath $full -PathType Leaf)) {
            $bytes = [System.IO.File]::ReadAllBytes($full)
            $ext = [System.IO.Path]::GetExtension($full).ToLower()
            if ($mime.ContainsKey($ext)) { $res.ContentType = $mime[$ext] } else { $res.ContentType = 'application/octet-stream' }
            $res.Headers.Add('Cache-Control', 'no-cache')
            $res.ContentLength64 = $bytes.Length
            $res.OutputStream.Write($bytes, 0, $bytes.Length)
        } else {
            $res.StatusCode = 404
        }
    } catch {
        $res.StatusCode = 500
    } finally {
        $res.Close()
    }
}
