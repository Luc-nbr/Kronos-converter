"""Haalt yt-dlp, ffmpeg en Deno op in ./tools, voor het systeem waarop dit draait."""
import hashlib
import platform
import shutil
import subprocess
import sys
import tempfile
import urllib.request
import zipfile
from pathlib import Path

YT_DLP = "2026.12.12"  # werkt zichzelf daarna bij in de app
WHEELS = {"ffmpeg": "imageio-ffmpeg==0.8.2", "deno": "deno==2.9.10"}

exe = ".exe" if sys.platform == "win32" else ""
asset = {"win32": "yt-dlp.exe", "darwin": "yt-dlp_macos"}.get(sys.platform) or (
    "yt-dlp_linux_aarch64" if platform.machine() == "aarch64" else "yt-dlp_linux")
tools = Path(__file__).parents[1] / "tools"
tools.mkdir(exist_ok=True)


def get(name):
    url = f"https://github.com/yt-dlp/yt-dlp/releases/download/{YT_DLP}/{name}"
    with urllib.request.urlopen(url, timeout=120) as res:
        return res.read()


data = get(asset)
sums = dict(reversed(line.split()) for line in get("SHA2-256SUMS").decode().splitlines())
if hashlib.sha256(data).hexdigest() != sums[asset]:
    sys.exit("Checksum van yt-dlp klopt niet")
(tools / f"yt-dlp{exe}").write_bytes(data)

with tempfile.TemporaryDirectory() as tmp:
    for name, wheel in WHEELS.items():
        out = Path(tmp) / name
        subprocess.run([sys.executable, "-m", "pip", "download", "-q", "--no-deps", "--only-binary=:all:",
                        "-d", str(out), wheel], check=True)
        with zipfile.ZipFile(next(out.glob("*.whl"))) as z:
            member = max((i for i in z.infolist() if Path(i.filename).name.startswith(name)), key=lambda i: i.file_size)
            with z.open(member) as src, (tools / f"{name}{exe}").open("wb") as dst:
                shutil.copyfileobj(src, dst)

for path in tools.iterdir():
    path.chmod(0o755)
    print(f"{path.name}: {path.stat().st_size / 1e6:.0f} MB")
