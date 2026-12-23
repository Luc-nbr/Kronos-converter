"""Startpunt van de geïnstalleerde Windows-app: klein venster, geen console.

Werkt eerst yt-dlp bij (YouTube verandert vaak), start dan de server en opent de browser.
"""
import json
import queue
import shutil
import socket
import subprocess
import sys
import threading
import tkinter as tk
import traceback
import urllib.request
import webbrowser
from pathlib import Path

HERE = Path(__file__).resolve().parent
UPDATES = HERE / "updates"
PORT = 8765
NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0)
QUIET = "--quiet" in sys.argv  # voor de automatische test: geen browser openen

# Onder pythonw bestaan stdout en stderr niet.
sys.stdout = sys.stderr = open(HERE / "kronos.log", "w", encoding="utf-8", buffering=1)
sys.path.insert(0, str(HERE))
if UPDATES.exists():
    sys.path.insert(0, str(UPDATES))


def already_running():
    try:
        with urllib.request.urlopen(f"http://127.0.0.1:{PORT}/", timeout=2) as res:
            return b"<title>Kronos Converter" in res.read()
    except OSError:
        return False


def version_tuple(text):
    return tuple(int(p) for p in text.split(".") if p.isdigit())


def update(status):
    """Zet een nieuwere yt-dlp in een eigen map; mislukt dat, dan blijft de oude gewoon staan."""
    from importlib.metadata import version

    with urllib.request.urlopen("https://pypi.org/pypi/yt-dlp/json", timeout=6) as res:
        latest = json.load(res)["info"]["version"]
    if version_tuple(latest) <= version_tuple(version("yt-dlp")):
        return
    status("YouTube-onderdeel bijwerken…")
    new = HERE / "updates-nieuw"
    shutil.rmtree(new, ignore_errors=True)
    python = str(Path(sys.executable).with_name("python.exe" if sys.platform == "win32" else "python3"))
    log = dict(stdin=subprocess.DEVNULL, stdout=sys.stdout, stderr=sys.stdout, creationflags=NO_WINDOW, check=True)
    subprocess.run([python, "-m", "pip", "install", "-q", "--disable-pip-version-check", "--target", str(new),
                    f"yt-dlp[default]=={latest}"], timeout=180, **log)
    subprocess.run([python, "-c", "import sys; sys.path.insert(0, sys.argv[1]); import yt_dlp, yt_dlp_ejs", str(new)],
                   timeout=60, **log)
    shutil.rmtree(UPDATES, ignore_errors=True)
    new.rename(UPDATES)
    if str(UPDATES) not in sys.path:
        sys.path.insert(0, str(UPDATES))


def free_port():
    with socket.socket() as s:
        if s.connect_ex(("127.0.0.1", PORT)):
            return PORT
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def work(events, stop):
    try:
        try:
            update(lambda text: events.put(("status", text)))
        except Exception:
            traceback.print_exc()  # geen internet of mislukte update: door met wat er is
        events.put(("status", "Starten…"))
        from werkzeug.serving import make_server

        import app

        with app.workspace():
            port = free_port()
            server = make_server("127.0.0.1", port, app.app, threaded=True)
            threading.Thread(target=server.serve_forever, daemon=True).start()
            events.put(("ready", f"http://127.0.0.1:{port}"))
            stop.wait()
            server.shutdown()
    except Exception:
        traceback.print_exc()
        events.put(("status", f"Starten is mislukt. Details staan in\n{HERE / 'kronos.log'}"))


def main():
    if already_running():
        webbrowser.open(f"http://127.0.0.1:{PORT}")
        return
    events, stop = queue.Queue(), threading.Event()
    worker = threading.Thread(target=work, args=(events, stop), daemon=True)

    window = tk.Tk()
    window.title("Kronos Converter")
    window.resizable(False, False)
    icon = HERE / "kronos.ico"
    if sys.platform == "win32" and icon.exists():
        window.iconbitmap(str(icon))
    label = tk.Label(window, text="Controleren op updates…", font=("Segoe UI", 11), wraplength=340, justify="left")
    label.pack(padx=28, pady=(24, 16), anchor="w")
    row = tk.Frame(window)
    row.pack(padx=28, pady=(0, 24), anchor="w")
    address = []
    opener = tk.Button(row, text="Openen", width=14, state="disabled", command=lambda: webbrowser.open(address[0]))
    opener.pack(side="left", padx=(0, 8))

    def close():
        window.destroy()
        stop.set()

    tk.Button(row, text="Afsluiten", width=14, command=close).pack(side="left")
    window.protocol("WM_DELETE_WINDOW", close)

    def poll():
        while not events.empty():
            kind, value = events.get()
            if kind == "status":
                label["text"] = value
            else:
                address.append(value)
                label["text"] = "De converter draait en staat open in je browser.\nSluit dit venster om te stoppen."
                opener["state"] = "normal"
                if not QUIET:
                    webbrowser.open(value)
        window.after(150, poll)

    poll()
    worker.start()
    window.mainloop()
    worker.join(timeout=10)


if __name__ == "__main__":
    main()
