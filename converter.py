"""Downloaden (yt-dlp) en omzetten (ffmpeg), los van de webserver."""
import os
import re
import shutil
import subprocess
import sys
import sysconfig
import threading
from collections import deque
from dataclasses import dataclass
from pathlib import Path
from urllib.parse import urlparse

import yt_dlp

H264 = ["-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p"]
# Anders flitst er op Windows bij elke omzetting een zwart venster op.
NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0)
AAC = ["-c:a", "aac", "-b:a", "192k"]
FASTSTART = ["-movflags", "+faststart"]


@dataclass(frozen=True)
class Format:
    kind: str  # "audio" of "video"
    args: tuple  # codecs en muxeropties bij hercoderen
    muxer: str
    copy_video: tuple = ()  # codecs die zonder kwaliteitsverlies mee kunnen
    copy_audio: tuple = ()
    bitrate: bool = False  # luistert naar de gekozen audiokwaliteit
    hint: str = ""


def _audio(muxer, *args, copy=(), bitrate=False, hint=""):
    return Format("audio", args, muxer, copy_audio=copy, bitrate=bitrate, hint=hint)


def _video(muxer, *args, copy_v=(), copy_a=(), hint=""):
    return Format("video", args, muxer, copy_v, copy_a, hint=hint)


MP4_COPY = dict(copy_v=("h264",), copy_a=("aac",))

FORMATS = {
    "mp3": _audio("mp3", "-c:a", "libmp3lame", bitrate=True, hint="Speelt overal"),
    "m4a": _audio("ipod", "-c:a", "aac", *FASTSTART, copy=("aac",), bitrate=True, hint="Apple, iTunes"),
    "aac": _audio("adts", "-c:a", "aac", copy=("aac",), bitrate=True, hint="Losse AAC-stream"),
    "ogg": _audio("ogg", "-c:a", "libvorbis", copy=("vorbis",), bitrate=True, hint="Open formaat"),
    "opus": _audio("opus", "-c:a", "libopus", copy=("opus",), bitrate=True, hint="Klein en helder"),
    "wma": _audio("asf", "-c:a", "wmav2", bitrate=True, hint="Oude Windows-spelers"),
    "mp2": _audio("mp2", "-c:a", "mp2", bitrate=True, hint="Radio en omroep"),
    "ac3": _audio("ac3", "-c:a", "ac3", bitrate=True, hint="Dolby, dvd"),
    "wav": _audio("wav", "-c:a", "pcm_s16le", hint="Ongecomprimeerd"),
    "aiff": _audio("aiff", "-c:a", "pcm_s16be", hint="Ongecomprimeerd, Mac"),
    "flac": _audio("flac", "-c:a", "flac", "-sample_fmt", "s16", hint="Verliesvrij"),
    "alac": _audio("ipod", "-c:a", "alac", "-sample_fmt", "s16p", *FASTSTART, hint="Verliesvrij, Apple (.m4a)"),
    "mp4": _video("mp4", *H264, *AAC, *FASTSTART, **MP4_COPY, hint="Speelt overal"),
    "mkv": _video("matroska", *H264, *AAC, copy_v=("h264", "hevc", "vp8", "vp9", "av1"),
                  copy_a=("aac", "opus", "vorbis", "mp3", "flac", "ac3"), hint="Originele kwaliteit"),
    "webm": _video("webm", "-c:v", "libvpx-vp9", "-crf", "32", "-b:v", "0", "-deadline", "realtime",
                   "-cpu-used", "6", "-row-mt", "1", "-pix_fmt", "yuv420p", "-c:a", "libopus", "-b:a", "160k",
                   copy_v=("vp8", "vp9", "av1"), copy_a=("opus", "vorbis"), hint="Voor websites"),
    "mov": _video("mov", *H264, *AAC, *FASTSTART, **MP4_COPY, hint="QuickTime, Final Cut"),
    "m4v": _video("mp4", *H264, *AAC, *FASTSTART, **MP4_COPY, hint="Apple TV"),
    "avi": _video("avi", "-c:v", "mpeg4", "-q:v", "3", "-pix_fmt", "yuv420p",
                  "-c:a", "libmp3lame", "-b:a", "192k", hint="Oudere spelers"),
    "wmv": _video("asf", "-c:v", "wmv2", "-q:v", "3", "-pix_fmt", "yuv420p",
                  "-c:a", "wmav2", "-b:a", "192k", hint="Windows Media"),
    "flv": _video("flv", *H264, *AAC, **MP4_COPY, hint="Flash"),
    "mpg": _video("mpeg", "-c:v", "mpeg2video", "-q:v", "3", "-pix_fmt", "yuv420p",
                  "-c:a", "mp2", "-b:a", "192k", hint="Dvd-spelers"),
    "ts": _video("mpegts", *H264, *AAC, **MP4_COPY, hint="Televisie, streaming"),
    "3gp": _video("3gp", *H264, *AAC, **MP4_COPY, hint="Oude telefoons"),
    "ogv": _video("ogv", "-c:v", "libtheora", "-q:v", "8", "-pix_fmt", "yuv420p",
                  "-c:a", "libvorbis", "-b:a", "160k", hint="Open formaat"),
    "gif": _video("gif", hint="Zonder geluid"),
}
EXTENSIONS = {"alac": "m4a"}
BITRATES = (128, 192, 256, 320)
HEIGHTS = (360, 480, 720, 1080, 1440, 2160)


class ConvertError(Exception):
    """Fout met een boodschap die de gebruiker mag zien."""


class Cancelled(Exception):
    pass


def find_ffmpeg():
    found = shutil.which("ffmpeg")
    if found:
        return found
    import imageio_ffmpeg

    return imageio_ffmpeg.get_ffmpeg_exe()


def find_js_runtimes():
    """YouTube vereist een JS-runtime; pip zet Deno in de venv, die niet op PATH hoeft te staan."""
    exe = Path(sysconfig.get_path("scripts")) / ("deno.exe" if sys.platform == "win32" else "deno")
    return {"deno": {"path": str(exe)} if exe.exists() else {}, "node": {}}


def is_youtube_url(url):
    try:
        parts = urlparse(url)
        host = (parts.hostname or "").lower()
    except ValueError:
        return False
    known = ("youtube.com", "youtu.be", "youtube-nocookie.com")
    return parts.scheme in ("http", "https") and any(host == h or host.endswith("." + h) for h in known)


def _youtube_error(exc):
    text = re.sub(r"\x1b\[[0-9;]*m", "", str(exc)).removeprefix("ERROR: ")
    low = text.lower()
    for needle, message in (
        ("not a bot", "YouTube vraagt om een robotcontrole. Wacht even of probeer een ander netwerk."),
        ("private video", "Deze video is privé."),
        ("confirm your age", "Deze video heeft een leeftijdsgrens en vereist inloggen."),
        ("video unavailable", "Deze video is niet beschikbaar."),
        ("video is unavailable", "Deze video is niet beschikbaar."),
        ("incomplete youtube id", "Deze link is niet compleet."),
        ("unsupported url", "Dit is geen link naar een video."),
        ("live event will begin", "Deze livestream is nog niet begonnen."),
        ("getaddrinfo", "Geen internetverbinding."),
        ("name resolution", "Geen internetverbinding."),
    ):
        if needle in low:
            return message
    return f"Downloaden mislukt: {text[:300]}"


def download(url, fmt, height, workdir, progress, cancel: threading.Event):
    """Haal de video op. Geeft (pad, titel, kanaal)."""
    spec = FORMATS[fmt]
    seen = []

    def hook(d):
        if cancel.is_set():
            raise Cancelled
        name = d.get("filename")
        if name not in seen:
            seen.append(name)
        total = d.get("total_bytes") or d.get("total_bytes_estimate")
        if total:
            # Beeld en geluid komen als twee losse downloads binnen.
            parts = 1 if spec.kind == "audio" or fmt == "gif" else 2
            done = (len(seen) - 1 + d.get("downloaded_bytes", 0) / total) / parts
            progress(min(done, 1.0))

    def no_live(info, *, incomplete):
        if info.get("is_live"):
            raise ConvertError("Livestreams kunnen pas na afloop worden omgezet.")

    sort = [f"res:{height}"]
    if "h264" in spec.copy_video:
        # Een codec die het doelformaat al kent scheelt hercoderen; resolutie gaat voor.
        sort += ["vcodec:h264", "acodec:aac"]
    elif fmt == "webm":
        sort += ["vcodec:vp9", "acodec:opus"]
    selector = "bv*+ba/b"
    if spec.kind == "audio":
        selector = "ba/b"
        sort = ["acodec:" + ("aac" if "aac" in spec.copy_audio else "opus")]
    elif fmt == "gif":
        selector, sort = "bv/b", ["res:480"]

    options = {
        "format": selector,
        "format_sort": sort,
        "merge_output_format": "mkv",
        "outtmpl": str(Path(workdir) / "bron.%(ext)s"),
        "noplaylist": True,
        "playlist_items": "1",
        "quiet": True,
        "no_warnings": True,
        "noprogress": True,
        "ffmpeg_location": find_ffmpeg(),
        "js_runtimes": find_js_runtimes(),
        "progress_hooks": [hook],
        "match_filter": no_live,
    }
    try:
        with yt_dlp.YoutubeDL(options) as ydl:
            info = ydl.extract_info(url, download=True)
    except yt_dlp.utils.DownloadError as exc:
        if cancel.is_set():
            raise Cancelled from None
        raise ConvertError(_youtube_error(exc)) from exc
    if info and "entries" in info:
        info = next(iter(info["entries"]), None)
    if not info or not info.get("requested_downloads"):
        raise ConvertError("Geen video gevonden achter deze link.")
    path = Path(info["requested_downloads"][0]["filepath"])
    return path, info.get("title") or "video", info.get("channel") or info.get("uploader")


@dataclass
class Media:
    duration: float | None = None
    video: str | None = None
    audio: str | None = None
    pix_fmt: str = ""
    size: tuple = (0, 0)


def probe(path):
    # Bewust geen ffprobe: die zit niet in imageio-ffmpeg.
    out = subprocess.run([find_ffmpeg(), "-hide_banner", "-i", str(path)], stdin=subprocess.DEVNULL,
                         capture_output=True, text=True, encoding="utf-8", errors="replace",
                         creationflags=NO_WINDOW).stderr
    media = Media()
    if m := re.search(r"Duration: (\d+):(\d+):([\d.]+)", out):
        media.duration = int(m[1]) * 3600 + int(m[2]) * 60 + float(m[3])
    for line in out.splitlines():
        m = re.match(r"\s*Stream #.*?: (Video|Audio): (\w+)", line)
        if not m:
            continue
        if m[1] == "Audio":
            media.audio = media.audio or m[2]
        elif not media.video and "attached pic" not in line:  # albumhoes is geen beeld
            media.video = m[2]
            if s := re.search(r"\b(\d{2,5})x(\d{2,5})\b", line):
                media.size = (int(s[1]), int(s[2]))
            if p := re.search(r", (yuv\w+|rgb\w*|gbr\w*|gray\w*|nv12)", line):
                media.pix_fmt = p[1]
    return media


def _split_args(args):
    """Verdeel de codecopties in beeld, geluid en overig."""
    video, audio, other = [], [], []
    target = other
    for flag, value in zip(args[::2], args[1::2]):
        if flag == "-c:v":
            target = video
        elif flag == "-c:a":
            target = audio
        elif flag == "-movflags":
            target = other
        target += [flag, value]
    return video, audio, other


def build_command(src, dst, fmt, media, height=1080, bitrate=192, title=None, artist=None):
    spec = FORMATS[fmt]
    cmd = [find_ffmpeg(), "-hide_banner", "-y", "-nostdin", "-i", str(src)]
    video, audio, other = _split_args(spec.args)

    if spec.kind == "audio":
        if not media.audio:
            raise ConvertError("Dit bestand heeft geen geluid.")
        cmd += ["-map", "0:a:0", "-vn"]
        if bitrate == 0 and media.audio in spec.copy_audio:
            cmd += ["-c:a", "copy"]
        else:
            cmd += audio
            if spec.bitrate:
                rate = bitrate or 320
                cmd += ["-b:a", f"{min(rate, 256) if fmt in ('opus', 'wma') else rate}k"]
                if fmt != "ac3":
                    cmd += ["-ac", "2"]
                if fmt in ("mp3", "ogg", "wma", "mp2", "ac3", "aac", "m4a"):
                    cmd += ["-ar", "48000"]  # lage bronfrequenties staan hoge bitrates niet toe
    else:
        if not media.video:
            raise ConvertError("Dit bestand heeft geen beeld; kies een audioformaat.")
        if fmt == "gif":
            cmd += ["-filter_complex",
                    "[0:v:0]fps=12,scale='min(480,iw)':-2:flags=lanczos,split[a][b];"
                    "[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer", "-an"]
        else:
            cmd += ["-map", "0:V:0", "-map", "0:a:0?"]
            too_big = min(media.size) > height
            plain = media.video != "h264" or media.pix_fmt in ("yuv420p", "yuvj420p") or fmt == "mkv"
            if media.video in spec.copy_video and plain and not too_big:
                cmd += ["-c:v", "copy"]
            else:
                # De korte zijde telt, zodat staande video's ook kloppen; codecs willen even maten.
                short = f"trunc(min({height},min(iw,ih))/2)*2"
                cmd += ["-vf", f"scale='if(gt(iw,ih),-2,{short})':'if(gt(iw,ih),{short},-2)'", *video]
            if media.audio in spec.copy_audio:
                cmd += ["-c:a", "copy"]
            else:
                cmd += [*audio, "-ac", "2", "-ar", "48000"]
    cmd += [*other, "-sn", "-dn", "-map_metadata", "0"]
    if title:
        cmd += ["-metadata", f"title={title}"]
    if artist:
        cmd += ["-metadata", f"artist={artist}"]
    return cmd + ["-progress", "pipe:1", "-nostats", "-f", spec.muxer, str(dst)]


def convert(src, dst, fmt, progress, cancel: threading.Event, **options):
    media = probe(src)
    if not media.video and not media.audio:
        raise ConvertError("Dit is geen video- of audiobestand dat ik kan lezen.")
    cmd = build_command(src, dst, fmt, media, **options)
    proc = subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                            text=True, encoding="utf-8", errors="replace", creationflags=NO_WINDOW)
    tail = deque(maxlen=30)
    finished = threading.Event()

    def watch():
        while not finished.wait(0.2):
            if cancel.is_set():
                proc.kill()
                return

    threading.Thread(target=watch, daemon=True).start()
    try:
        for line in proc.stdout:
            if m := re.match(r"out_time_us=(\d+)", line):
                if media.duration:
                    progress(min(int(m[1]) / 1e6 / media.duration, 1.0))
            elif not re.match(r"\w+=", line):
                tail.append(line.rstrip())
        code = proc.wait()
    finally:
        finished.set()
    if cancel.is_set():
        raise Cancelled
    if code or not os.path.exists(dst) or not os.path.getsize(dst):
        print("\n".join(tail), file=sys.stderr)
        raise ConvertError(f"Omzetten naar {fmt.upper()} mislukt: {tail[-1] if tail else 'onbekende fout'}")
