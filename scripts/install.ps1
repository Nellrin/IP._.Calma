# Installs (or updates) Calma on Windows, for the current user only, with shortcuts on
# the desktop and in the Start menu. In a PowerShell window:
#   irm https://github.com/__REPO__/releases/latest/download/install.ps1 | iex
$ErrorActionPreference = 'Stop'
& {
    $base = 'https://github.com/__REPO__/releases/latest/download'
    $name = 'calma-windows-x64.exe'
    $folder = Join-Path $env:LOCALAPPDATA 'Programs\Calma'
    $exe = Join-Path $folder 'calma.exe'
    $new = "$exe.new"
    New-Item -ItemType Directory -Force $folder | Out-Null

    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $sums = Join-Path $folder 'SHA256SUMS'
    Invoke-WebRequest -UseBasicParsing "$base/$name" -OutFile $new
    Invoke-WebRequest -UseBasicParsing "$base/SHA256SUMS" -OutFile $sums
    $line = Get-Content $sums | Where-Object { $_ -match "[ *]$([regex]::Escape($name))$" }
    if (-not $line -or (Get-FileHash $new -Algorithm SHA256).Hash -ne ($line -split '\s+')[0]) {
        Remove-Item $new, $sums
        throw 'The SHA-256 checksum does not match; nothing was installed.'
    }
    Remove-Item $sums
    Move-Item -Force $new $exe

    $shell = New-Object -ComObject WScript.Shell
    foreach ($place in [Environment]::GetFolderPath('Desktop'), [Environment]::GetFolderPath('Programs')) {
        $shortcut = $shell.CreateShortcut((Join-Path $place 'Calma.lnk'))
        $shortcut.TargetPath = $exe
        $shortcut.Save()
    }
    Write-Host 'Calma has been installed. Open it from the icon on the desktop.'
}
