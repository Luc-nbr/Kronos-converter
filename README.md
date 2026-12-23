# Kronos Converter

Zet YouTube-video's en eigen bestanden om naar andere formaten. Een Windows-app, gemaakt met Tauri 2.

**Video:** MP4, MKV, WebM, MOV, M4V, AVI, WMV, FLV, MPG, TS, 3GP, OGV, GIF
**Audio:** MP3, M4A, AAC, OGG, Opus, WMA, MP2, AC3, WAV, AIFF, FLAC, ALAC

## Installeren

Download `Kronos-Converter-Setup.exe` bij de [nieuwste release](https://github.com/Luc-nbr/Kronos-converter/releases/latest) en open het. Alles zit erin; na de installatie start de app vanzelf en staat er een snelkoppeling op je bureaublad. Versie 1 wordt vervangen.
De installer is niet ondertekend, dus Windows kan waarschuwen: kies **Meer informatie** en dan **Toch uitvoeren**.

GitHub Actions bouwt en test de installer bij elke push. Staat er in `src-tauri/Cargo.toml` een nieuw versienummer, dan komt er ook een release.

## Goed om te weten

- YouTube verandert regelmatig. Werkt downloaden niet meer, sluit de app dan en open hem opnieuw: bij het starten wordt yt-dlp bijgewerkt.
- Een link naar een afspeellijst zet alleen de ene video om.
- Boven 1080p levert YouTube meestal geen H.264. MP4 moet dan opnieuw gecodeerd worden, wat langer duurt; MKV niet.
- WAV en FLAC van YouTube klinken niet beter dan de bron, die al gecomprimeerd is.
- GIF bevat de hele video zonder geluid en wordt snel groot; gebruik het voor korte clips.
- Download alleen video's waarvan je de rechten of toestemming hebt. De voorwaarden van YouTube staan downloaden zonder toestemming niet toe.

## Ontwikkelen

Nodig: Rust, Node, Python (alleen om de hulpprogramma's op te halen) en de [systeemvereisten van Tauri](https://v2.tauri.app/start/prerequisites/).

```bash
npm install && npm run tools
npm run dev
cargo test --manifest-path src-tauri/Cargo.toml
```

`ui/` is de interface, `src-tauri/src/` de Rust-kant: `converter.rs` (yt-dlp en ffmpeg aansturen), `formats.rs` (alle formaten), `jobs.rs` (wachtrij), `tools.rs` (programma's starten en stoppen).
