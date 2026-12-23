# Installeert de setup zoals een gebruiker, bedient het echte venster en verwijdert alles weer.
$ErrorActionPreference = 'Stop'; $PSNativeCommandUseErrorActionPreference = $true
$app = "$env:LOCALAPPDATA\Programs\Kronos Converter"
$lnk = "$([Environment]::GetFolderPath('Desktop'))\Kronos Converter.lnk"
function Install($setup) {
  $p = Start-Process $setup '/VERYSILENT /SUPPRESSMSGBOXES /LOG=setup.log' -Wait -PassThru
  if ($p.ExitCode) { Get-Content setup.log -Tail 40; throw "setup: $($p.ExitCode)" }
}

$old = Get-ChildItem v1 -Recurse -Filter *.exe -ErrorAction Ignore | Select-Object -First 1
if ($old) {
  Install $old.FullName
  Start-Process "$app\python\pythonw.exe" "`"$app\launcher.pyw`" --quiet"  # draait nog tijdens het overstappen
  Start-Sleep 8
}
Install (Resolve-Path dist\Kronos-Converter-Setup.exe).Path
# En nog eens met een dubbelklik, zonder stille opties: moet zonder klikken eindigen in een draaiende app.
Start-Process explorer.exe "`"$(Resolve-Path dist\Kronos-Converter-Setup.exe)`""
$open = $null
foreach ($i in 1..60) { Start-Sleep 1; $open = Get-Process 'Kronos Converter' -ErrorAction Ignore | Where-Object MainWindowTitle; if ($open) { break } }
if (-not $open) {
  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $bmp = New-Object Drawing.Bitmap $s.Width, $s.Height
  [Drawing.Graphics]::FromImage($bmp).CopyFromScreen(0, 0, 0, 0, $bmp.Size); $bmp.Save("$PWD\mislukt.png")
  Get-Process | Where-Object MainWindowTitle | Format-Table Name, MainWindowTitle
  Get-ChildItem $env:TEMP -Filter 'Setup Log*.txt' | Sort-Object LastWriteTime | Select-Object -Last 2 | ForEach-Object { "--- $($_.Name)"; Get-Content $_ | Select-Object -First 45 }
  throw 'na een dubbelklik op de installer opent de app niet'
}
Write-Host "Dubbelklik: app open na $i s."
Start-Sleep 3
$open.CloseMainWindow() | Out-Null
if (-not $open.WaitForExit(15000)) { throw 'app sluit niet' }
while (Get-Process Kronos-Converter-Setup* -ErrorAction Ignore) { Start-Sleep 1 }
if ($old) { Write-Host 'Over versie 1 heen geïnstalleerd.' }
$extra = Get-ChildItem $app -Name | Where-Object { $_ -notin 'Kronos Converter.exe', 'tools', 'unins000.exe', 'unins000.dat' }
if ($extra) { throw "resten van versie 1: $extra" }
$target = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk).TargetPath
if ($target -ne "$app\Kronos Converter.exe") { throw "snelkoppeling wijst naar $target" }

& "$app\tools\ffmpeg.exe" -v error -y -f lavfi -i testsrc=duration=2 -f lavfi -i sine=duration=2 clip.mkv
# Doe alsof de installer al maanden oud is, zodat ook het bijwerken wordt getest.
Invoke-WebRequest https://github.com/yt-dlp/yt-dlp/releases/download/2026.03.17/yt-dlp.exe -OutFile "$app\tools\yt-dlp.exe"
$before = & "$app\tools\yt-dlp.exe" --version
# Een omgevingsvariabele negeert WebView2 hier; beleid van de testmachine niet.
$policy = 'HKLM:\Software\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments'
New-Item $policy -Force | Out-Null
New-ItemProperty $policy -Name 'Kronos Converter.exe' -Value '--remote-debugging-port=9222' -Force | Out-Null
$run = Start-Process "$app\Kronos Converter.exe" -PassThru -RedirectStandardError app.log
try {
  node installer\test_app.mjs "$PWD\clip.mkv"
  if ($LASTEXITCODE) { throw 'test van het venster mislukt' }
  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bmp = New-Object Drawing.Bitmap $s.Width, $s.Height
  try { [Drawing.Graphics]::FromImage($bmp).CopyFromScreen(0, 0, 0, 0, $bmp.Size); $bmp.Save("$PWD\screen.png") } catch { Write-Host "geen schermafdruk: $_" }

  # Een tweede keer openen mag geen tweede app opleveren.
  $again = Start-Process "$app\Kronos Converter.exe" -PassThru
  if (-not $again.WaitForExit(10000)) { $again.Kill(); throw 'er draaien twee apps' }
  $run.Refresh(); $run.CloseMainWindow() | Out-Null
  if (-not $run.WaitForExit(15000)) { throw 'sluiten van het venster stopt de app niet' }
  Start-Sleep 1
  $left = Get-Process yt-dlp, ffmpeg, deno -ErrorAction Ignore
  if ($left) { throw "blijft draaien na afsluiten: $($left.Name)" }
  if (Get-ChildItem $env:TEMP -Directory -Filter 'kronos-*' | Where-Object LastWriteTime -gt $run.StartTime) { throw 'tijdelijke map blijft staan' }
} finally {
  if (Test-Path app.log) { Get-Content app.log -Tail 25 }
  if (-not $run.HasExited) { $run.Kill() }
}
$after = & "$app\tools\yt-dlp.exe" --version
Write-Host "yt-dlp: $before -> $after"
if ($after -le $before) { throw 'yt-dlp is niet bijgewerkt' }
Start-Process "$app\unins000.exe" '/VERYSILENT /SUPPRESSMSGBOXES' -Wait
foreach ($i in 1..20) { if (-not (Test-Path $app)) { break }; Start-Sleep 1 }
if ((Test-Path $app) -or (Test-Path $lnk)) { throw 'verwijderen laat bestanden achter' }
Write-Host 'Installer werkt.'
