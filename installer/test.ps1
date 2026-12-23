# Installeert de setup zoals een gebruiker, zet een bestand om en verwijdert alles weer.
$ErrorActionPreference = 'Stop'; $PSNativeCommandUseErrorActionPreference = $true
$app = "$env:LOCALAPPDATA\Programs\Kronos Converter"
$p = Start-Process dist\Kronos-Converter-Setup.exe '/VERYSILENT /SUPPRESSMSGBOXES /LOG=setup.log' -Wait -PassThru
if ($p.ExitCode) { Get-Content setup.log -Tail 40; throw "setup: $($p.ExitCode)" }
$lnk = "$([Environment]::GetFolderPath('Desktop'))\Kronos Converter.lnk"
if (-not (Test-Path $lnk)) { throw 'geen snelkoppeling op het bureaublad' }

# Doe alsof er een oude yt-dlp in zit, zodat ook het bijwerken wordt getest.
& "$app\python\python.exe" -m pip install -q --no-deps yt-dlp==2026.3.17
# Zonder ffmpeg van de testmachine: alleen wat de installer meebracht.
$env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
$run = Start-Process "$app\python\pythonw.exe" "`"$app\launcher.pyw`" --quiet" -PassThru
$base = 'http://127.0.0.1:8765'
try {
  $ok = $false
  foreach ($i in 1..120) { try { Invoke-RestMethod "$base/api/formats" | Out-Null; $ok = $true; break } catch { Start-Sleep 1 } }
  if (-not $ok) { throw 'app start niet' }
  if (-not (Test-Path "$app\updates\yt_dlp")) { throw 'yt-dlp niet bijgewerkt' }

  $ff = (Get-ChildItem "$app\python\Lib\site-packages\imageio_ffmpeg\binaries\ffmpeg*.exe").FullName
  & $ff -v error -y -f lavfi -i testsrc=duration=2 -f lavfi -i sine=duration=2 clip.mkv
  $ids = @{}
  foreach ($f in 'mp3', 'mp4') { $ids[$f] = (Invoke-RestMethod "$base/api/jobs" -Method Post -Form @{ format = $f; file = Get-Item clip.mkv }).id }
  $ids['youtube'] = (Invoke-RestMethod "$base/api/jobs" -Method Post -Form @{ format = 'mp3'; url = 'https://youtu.be/jNQXAC9IVRw' }).id
  foreach ($i in 1..90) {
    $jobs = Invoke-RestMethod "$base/api/jobs"
    if (-not ($jobs | Where-Object state -in 'wacht', 'downloaden', 'omzetten')) { break }
    Start-Sleep 1
  }
  $jobs | Format-Table format, state, size, error -Wrap | Out-String -Width 200 | Write-Host
  foreach ($f in 'mp3', 'mp4') { if (($jobs | Where-Object id -eq $ids[$f]).state -ne 'klaar') { throw "$f mislukt" } }
  # YouTube weigert datacenters soms; dat telt daarom niet als fout van de installer.

  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bmp = New-Object Drawing.Bitmap $s.Width, $s.Height
  try { [Drawing.Graphics]::FromImage($bmp).CopyFromScreen(0, 0, 0, 0, $bmp.Size); $bmp.Save("$PWD\screen.png") } catch { Write-Host "geen schermafdruk: $_" }

  $run.CloseMainWindow() | Out-Null
  if (-not $run.WaitForExit(20000)) { throw 'sluiten van het venster stopt de app niet' }
} finally {
  if (Test-Path "$app\kronos.log") { Get-Content "$app\kronos.log" -Tail 25 }
  if (-not $run.HasExited) { $run.Kill() }
}
Start-Process "$app\unins000.exe" '/VERYSILENT /SUPPRESSMSGBOXES' -Wait
foreach ($i in 1..20) { if (-not (Test-Path $app)) { break }; Start-Sleep 1 }
if ((Test-Path $app) -or (Test-Path $lnk)) { throw 'verwijderen laat bestanden achter' }
Write-Host 'Installer werkt.'
