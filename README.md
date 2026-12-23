# Kronos Converter

Zet YouTube-video's en eigen bestanden om naar andere formaten. De app draait op je eigen computer en opent in je browser.

**Video:** MP4, MKV, WebM, MOV, M4V, AVI, WMV, FLV, MPG, TS, 3GP, OGV, GIF
**Audio:** MP3, M4A, AAC, OGG, Opus, WMA, MP2, AC3, WAV, AIFF, FLAC, ALAC

## Starten

Je hebt [Python](https://www.python.org/downloads/) 3.10 of nieuwer nodig. De rest, ook ffmpeg, wordt automatisch geïnstalleerd.

- **Windows:** dubbelklik op `start.bat`
- **Mac of Linux:** voer `./start.sh` uit

Daarna opent http://127.0.0.1:8765. Is die poort bezet, start dan met `.venv/bin/python app.py --port 9000`.

## Goed om te weten

- YouTube verandert regelmatig. Werkt downloaden niet meer, start dan opnieuw: het startscript haalt de nieuwste yt-dlp op.
- Een link naar een afspeellijst zet alleen de ene video om.
- Boven 1080p levert YouTube meestal geen H.264. MP4 moet dan opnieuw gecodeerd worden, wat langer duurt; MKV niet.
- WAV en FLAC van YouTube klinken niet beter dan de bron, die al gecomprimeerd is.
- GIF bevat de hele video zonder geluid en wordt snel groot; gebruik het voor korte clips.
- Resultaten worden na twee uur opgeruimd, of als je de app afsluit.
- Download alleen video's waarvan je de rechten of toestemming hebt. De voorwaarden van YouTube staan downloaden zonder toestemming niet toe.

## Testen

```bash
.venv/bin/python -m pip install pytest && .venv/bin/python -m pytest
```
