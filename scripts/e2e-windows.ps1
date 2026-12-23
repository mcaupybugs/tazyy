# Checks on Windows that tazyy hears its hotkey, pastes into another app, and launches from the release zip.
$ErrorActionPreference = 'Stop'
cargo test --release --lib -- --ignored hears_the_hotkey --nocapture
if ($LASTEXITCODE) { exit 1 }

$typed = Join-Path $env:RUNNER_TEMP 'typed.txt'
$form = @"
Add-Type -AssemblyName System.Windows.Forms
`$form = New-Object Windows.Forms.Form; `$form.TopMost = `$true
`$box = New-Object Windows.Forms.TextBox; `$box.Width = 200; `$form.Controls.Add(`$box)
`$box.Add_TextChanged({ Set-Content '$typed' `$box.Text })
`$form.Add_Shown({ `$form.Activate(); `$box.Focus() })
[Windows.Forms.Application]::Run(`$form)
"@
$encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($form))
$window = Start-Process powershell -PassThru -ArgumentList '-STA', '-EncodedCommand', $encoded
Start-Sleep 8
cargo test --release --lib -- --ignored pastes_into_the_active_app --nocapture
$failed = $LASTEXITCODE
Stop-Process $window
if ($failed) { exit 1 }
$text = Get-Content $typed
"typed: $text"
if ($text -ne 'tazyy was here') { throw 'the text did not arrive' }

Expand-Archive dist\tazyy-windows-x64.zip $env:RUNNER_TEMP
$env:TAZYY_DATA = Join-Path (Get-Location) 'data'
$env:PATH = ($env:PATH -split ';' | Where-Object { $_ -notlike '*frameworks*' }) -join ';'
$app = Start-Process "$env:RUNNER_TEMP\tazyy\tazyy.exe" -PassThru
Start-Sleep 40
$app.Refresh()
if ($app.HasExited) { throw "tazyy stopped with code $($app.ExitCode)" }
"tazyy is running with $([int]($app.WorkingSet64 / 1MB)) MB in memory"
Stop-Process $app
