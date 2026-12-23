import subprocess
import sys
import threading
import time
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).parents[1]))
import app as web
import converter as c

SMALL = "testsrc=size=321x241:rate=15:duration=1"
TONE = "sine=frequency=440:sample_rate=22050:duration=1"


def make(path, *args):
    subprocess.run([c.find_ffmpeg(), "-v", "error", "-y", *args, str(path)], check=True)
    return path


@pytest.fixture(scope="session")
def clip(tmp_path_factory):
    return make(tmp_path_factory.mktemp("clip") / "clip.mkv", "-f", "lavfi", "-i", SMALL, "-f", "lavfi", "-i", TONE,
                "-c:v", "ffv1", "-c:a", "flac")


@pytest.fixture
def client(tmp_path, monkeypatch):
    monkeypatch.setattr(web, "root", tmp_path)
    web.jobs.clear()
    return web.app.test_client()


def wait(client, job_id):
    for _ in range(300):
        job = next(j for j in client.get("/api/jobs").json if j["id"] == job_id)
        if job["state"] in ("klaar", "mislukt", "geannuleerd"):
            return job
        time.sleep(0.1)
    raise AssertionError("duurt te lang")


@pytest.mark.parametrize("bitrate", [0, 128, 320])
@pytest.mark.parametrize("fmt", c.FORMATS)
def test_every_format(clip, tmp_path, fmt, bitrate):
    if bitrate and not c.FORMATS[fmt].bitrate:
        pytest.skip("geen bitratekeuze")
    out = tmp_path / f"uit.{fmt}"
    c.convert(clip, out, fmt, lambda p: None, threading.Event(), bitrate=bitrate, title="Tést")
    media = c.probe(out)
    assert bool(media.video) == (c.FORMATS[fmt].kind == "video")
    assert bool(media.audio) == (fmt != "gif")


@pytest.mark.parametrize("size,expected", [("1280x720", (640, 360)), ("720x1280", (360, 640))])
def test_scales_short_side(tmp_path, size, expected):
    src = make(tmp_path / "in.mp4", "-f", "lavfi", "-i", f"testsrc=size={size}:duration=0.3", "-pix_fmt", "yuv420p")
    c.convert(src, tmp_path / "uit.mp4", "mp4", lambda p: None, threading.Event(), height=360)
    assert c.probe(tmp_path / "uit.mp4").size == expected


def test_copies_when_codecs_fit():
    media = c.Media(1, "h264", "aac", "yuv420p", (1920, 1080))
    cmd = c.build_command("in", "uit", "mp4", media)
    assert cmd.count("copy") == 2 and "-vf" not in cmd
    assert "libx264" in c.build_command("in", "uit", "mp4", media, height=720)


def test_upload_and_download(client, clip):
    with clip.open("rb") as f:
        res = client.post("/api/jobs", data={"format": "mp3", "file": (f, "Mijn: vidéo.mkv")})
    job = wait(client, res.json["id"])
    assert job["state"] == "klaar", job
    got = client.get(f"/api/jobs/{job['id']}/file")
    assert len(got.data) == job["size"]
    assert "Mijn_%20vid%C3%A9o.mp3" in got.headers["Content-Disposition"]
    assert client.delete(f"/api/jobs/{job['id']}").status_code == 204
    assert client.get("/api/jobs").json == []


def test_errors_are_readable(client, tmp_path):
    silent = make(tmp_path / "stil.mp4", "-f", "lavfi", "-i", SMALL)
    tone = make(tmp_path / "toon.wav", "-f", "lavfi", "-i", TONE)
    junk = tmp_path / "x.txt"
    junk.write_text("geen video")
    for path, fmt, text in ((silent, "mp3", "geen geluid"), (tone, "mp4", "geen beeld"), (junk, "mp4", "kan lezen")):
        with path.open("rb") as f:
            job = wait(client, client.post("/api/jobs", data={"format": fmt, "file": (f, path.name)}).json["id"])
        assert job["state"] == "mislukt" and text in job["error"]


def test_cancel(tmp_path):
    src = make(tmp_path / "in.mkv", "-f", "lavfi", "-i", "testsrc=size=1280x720:duration=20", "-c:v", "mpeg4")
    cancel = threading.Event()
    threading.Timer(0.3, cancel.set).start()
    with pytest.raises(c.Cancelled):
        c.convert(src, tmp_path / "uit.webm", "webm", lambda p: None, cancel)


@pytest.mark.parametrize("url", ["", "file:///etc/passwd", "https://youtube.com.evil.nl/x", "http://127.0.0.1/", "http://[x"])
def test_refuses_other_urls(client, url):
    assert client.post("/api/jobs", data={"format": "mp3", "url": url}).status_code == 400


def test_refuses_other_sites(client):
    assert client.get("/api/jobs", headers={"Host": "evil.nl"}).status_code == 403
    assert client.post("/api/jobs", headers={"Origin": "https://evil.nl"}).status_code == 403
