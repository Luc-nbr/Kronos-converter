"""Kronos Converter: lokale webapp. Start met `python app.py`."""
import argparse
import re
import shutil
import tempfile
import threading
import time
import uuid
import webbrowser
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from pathlib import Path

from flask import Flask, jsonify, request, send_file

import converter as c

KEEP_SECONDS = 2 * 3600
ALLOWED_HOSTS = {"127.0.0.1", "localhost"}

app = Flask(__name__)
pool = ThreadPoolExecutor(max_workers=2)
jobs = {}
lock = threading.Lock()
root = Path(tempfile.gettempdir())  # workspace() en de tests zetten hier een eigen map neer


class Job:
    def __init__(self, fmt, height, bitrate):
        self.id = uuid.uuid4().hex
        self.fmt, self.height, self.bitrate = fmt, height, bitrate
        self.url = self.source = self.artist = self.error = self.output = None
        self.title = ""
        self.state, self.progress = "wacht", 0.0
        self.cancel = threading.Event()
        self.finished = None
        self.dir = Path(tempfile.mkdtemp(prefix="job-", dir=root))

    def set_progress(self, value):
        self.progress = value

    def view(self):
        return {"id": self.id, "title": self.title, "format": self.fmt, "state": self.state,
                "progress": round(self.progress, 3), "error": self.error,
                "size": self.output.stat().st_size if self.state == "klaar" else None}


def run(job):
    try:
        if job.cancel.is_set():
            raise c.Cancelled
        if job.url:
            job.state = "downloaden"
            job.source, job.title, job.artist = c.download(
                job.url, job.fmt, job.height, job.dir, job.set_progress, job.cancel)
        job.state, job.progress = "omzetten", 0.0
        out = job.dir / f"resultaat.{c.EXTENSIONS.get(job.fmt, job.fmt)}"
        c.convert(job.source, out, job.fmt, job.set_progress, job.cancel, height=job.height,
                  bitrate=job.bitrate, title=job.title, artist=job.artist)
        job.source.unlink(missing_ok=True)
        job.output, job.progress, job.state = out, 1.0, "klaar"
    except c.Cancelled:
        job.state = "geannuleerd"
    except c.ConvertError as exc:
        job.error, job.state = str(exc), "mislukt"
    except Exception:
        app.logger.exception("Onverwachte fout")
        job.error, job.state = "Onverwachte fout; zie het venster waarin de converter draait.", "mislukt"
    finally:
        job.finished = time.time()
        if job.state != "klaar":
            shutil.rmtree(job.dir, ignore_errors=True)


def forget(job):
    with lock:
        jobs.pop(job.id, None)
    shutil.rmtree(job.dir, ignore_errors=True)


def clean_old():
    with lock:
        old = [j for j in jobs.values() if j.finished and time.time() - j.finished > KEEP_SECONDS]
    for job in old:
        forget(job)


@app.before_request
def only_local():
    # Zonder deze controle kan een willekeurige website opdrachten naar deze server sturen.
    host = request.host.rsplit(":", 1)[0]
    origin = request.headers.get("Origin")
    if host not in ALLOWED_HOSTS or (origin and origin != f"http://{request.host}"):
        return jsonify(error="Niet toegestaan."), 403


@app.get("/")
def index():
    return app.send_static_file("index.html")


@app.get("/api/formats")
def formats():
    return jsonify([{"id": k, "kind": f.kind, "hint": f.hint, "bitrate": f.bitrate} for k, f in c.FORMATS.items()])


@app.post("/api/jobs")
def create():
    clean_old()
    fmt = request.form.get("format", "")
    height = request.form.get("height", 1080, type=int)
    bitrate = request.form.get("bitrate", 192, type=int)
    url = request.form.get("url", "").strip()
    upload = request.files.get("file")
    if fmt not in c.FORMATS or height not in c.HEIGHTS or bitrate not in (0, *c.BITRATES):
        return jsonify(error="Onbekend formaat of onbekende kwaliteit."), 400
    if not upload:
        if url and "://" not in url:
            url = "https://" + url
        if not c.is_youtube_url(url):
            return jsonify(error="Plak een YouTube-link, bijvoorbeeld https://youtu.be/…"), 400
    job = Job(fmt, height, bitrate)
    if upload:
        job.title = Path(upload.filename or "bestand").stem
        job.source = job.dir / "bron"
        upload.save(job.source)
    else:
        job.url = job.title = url
    with lock:
        jobs[job.id] = job
    pool.submit(run, job)
    return jsonify(job.view()), 201


@app.get("/api/jobs")
def overview():
    with lock:
        return jsonify([j.view() for j in jobs.values()])


@app.delete("/api/jobs/<job_id>")
def remove(job_id):
    job = jobs.get(job_id)
    if not job:
        return jsonify(error="Niet gevonden."), 404
    if job.finished:
        forget(job)
    else:
        job.cancel.set()
    return "", 204


@app.get("/api/jobs/<job_id>/file")
def result(job_id):
    job = jobs.get(job_id)
    if not job or job.state != "klaar":
        return jsonify(error="Dit bestand is er niet (meer)."), 404
    name = re.sub(r'[<>:"/\\|?*\x00-\x1f]', "_", job.title).strip(" .")[:150] or "video"
    return send_file(job.output, as_attachment=True, download_name=name + job.output.suffix)


@contextmanager
def workspace():
    """Tijdelijke map voor alle opdrachten; stopt en ruimt alles op bij het afsluiten."""
    global root
    with tempfile.TemporaryDirectory(prefix="kronos-", ignore_cleanup_errors=True) as tmp:
        root = Path(tmp)
        try:
            yield
        finally:
            for job in list(jobs.values()):
                job.cancel.set()
            pool.shutdown(cancel_futures=True)


def main():
    parser = argparse.ArgumentParser(description="Kronos Converter")
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--open", action="store_true", help="open de pagina in de browser")
    args = parser.parse_args()
    address = f"http://127.0.0.1:{args.port}"
    print(f"Kronos Converter draait op {address} (stoppen: Ctrl+C)")
    if args.open:
        threading.Timer(1, webbrowser.open, [address]).start()
    with workspace():
        app.run("127.0.0.1", args.port, threaded=True)


if __name__ == "__main__":
    main()
