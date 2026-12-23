# Installs tazyy on Windows for the current user. The app downloads its own models on first launch.
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $release = if ($env:TAZYY_RELEASE) { $env:TAZYY_RELEASE } else { 'https://github.com/mcaupybugs/tazyy/releases/latest/download' }
    $file = 'tazyy-windows-x64.zip'
    $target = Join-Path $env:LOCALAPPDATA 'Programs\tazyy'

    Add-Type -Namespace Tazyy -Name Cpu -MemberDefinition '[DllImport("kernel32.dll")] public static extern bool IsProcessorFeaturePresent(uint feature);'
    if (-not [Tazyy.Cpu]::IsProcessorFeaturePresent(40)) { throw 'tazyy needs a processor with AVX2 (most since 2013).' }

    $work = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid())
    New-Item -ItemType Directory $work | Out-Null
    try {
        Write-Host 'Downloading tazyy'
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
        Invoke-WebRequest -UseBasicParsing "$release/$file" -OutFile "$work\$file"
        Invoke-WebRequest -UseBasicParsing "$release/SHA256SUMS" -OutFile "$work\sums"
        $line = Get-Content "$work\sums" | Where-Object { $_ -like "*$file" }
        $actual = (Get-FileHash "$work\$file" -Algorithm SHA256).Hash
        if (-not $line -or $actual -ne ($line -split '\s+')[0]) { throw 'The app was damaged on the way. Run this again.' }
        Expand-Archive "$work\$file" $work

        Get-Process tazyy -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$target\*" } | Stop-Process -Force
        Start-Sleep 1
        if (Test-Path $target) { Remove-Item -Recurse -Force $target }
        New-Item -ItemType Directory -Force (Split-Path $target) | Out-Null
        Move-Item "$work\tazyy" $target

        $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'tazyy.lnk'))
        $shortcut.TargetPath = "$target\tazyy.exe"
        $shortcut.Save()
        if (-not $env:TAZYY_NO_OPEN) { Start-Process "$target\tazyy.exe" }
        Write-Host 'Installed. tazyy opens and walks you through the setup.'
    }
    finally { Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue }
}
