//! Downloaden met yt-dlp en omzetten met ffmpeg.
use crate::formats::{Format, Kind};
use crate::tools::{self, Outcome};
use regex::Regex;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub enum Error {
    Cancelled,
    /// Met een boodschap die de gebruiker mag zien.
    Failed(String),
}

fn failed<T>(text: impl Into<String>) -> Result<T, Error> {
    Err(Error::Failed(text.into()))
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Failed(format!("Er ging iets mis met een bestand of programma: {e}"))
    }
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap()
}

/// Maakt er een volledige link van, of niets als het geen YouTube is.
pub fn youtube_url(text: &str) -> Option<String> {
    let text = text.trim();
    let full = if text.contains("://") { text.to_string() } else { format!("https://{text}") };
    let url = url::Url::parse(&full).ok()?;
    let host = url.host_str()?.to_lowercase();
    let known = ["youtube.com", "youtu.be", "youtube-nocookie.com"];
    let ok = matches!(url.scheme(), "http" | "https")
        && known.iter().any(|k| host == *k || host.ends_with(&format!(".{k}")));
    ok.then(|| url.to_string())
}

fn youtube_error(lines: &[String]) -> String {
    let text = lines.iter().rev().find_map(|l| l.strip_prefix("ERROR: ")).unwrap_or("onbekende fout");
    let all = lines.join("\n").to_lowercase();
    for (needle, message) in [
        ("not a bot", "YouTube vraagt om een robotcontrole. Wacht even of probeer een ander netwerk."),
        ("private video", "Deze video is privé."),
        ("confirm your age", "Deze video heeft een leeftijdsgrens en vereist inloggen."),
        ("video unavailable", "Deze video is niet beschikbaar."),
        ("video is unavailable", "Deze video is niet beschikbaar."),
        ("incomplete youtube id", "Deze link is niet compleet."),
        ("unsupported url", "Dit is geen link naar een video."),
        ("live event will begin", "Deze livestream is nog niet begonnen."),
        ("does not pass filter", "Livestreams kunnen pas na afloop worden omgezet."),
        ("http error 429", "YouTube vindt dat er te veel aanvragen zijn. Probeer het later opnieuw."),
        ("getaddrinfo", "Geen internetverbinding."),
        ("name resolution", "Geen internetverbinding."),
    ] {
        if all.contains(needle) {
            return message.into();
        }
    }
    format!("Downloaden mislukt: {}", text.chars().take(300).collect::<String>())
}

/// YouTube verandert vaak; yt-dlp vervangt zichzelf en controleert daarbij de checksum.
pub fn update_downloader() {
    let start = Instant::now();
    let mut cmd = tools::command("yt-dlp");
    cmd.args(["--ignore-config", "-U"]);
    match tools::run(cmd, &|| start.elapsed() > Duration::from_secs(90), |line| eprintln!("{line}")) {
        Ok(Outcome::Done(true, _)) => {}
        _ => eprintln!("yt-dlp bijwerken is niet gelukt; de huidige versie blijft in gebruik"),
    }
}

#[derive(Deserialize)]
pub struct Download {
    pub filepath: PathBuf,
    pub title: Option<String>,
    pub channel: Option<String>,
}

/// YouTube weigert een download soms willekeurig met een 403; een verse aanvraag helpt dan meestal.
pub fn download(url: &str, fmt: &Format, height: u32, dir: &Path, stop: &dyn Fn() -> bool, progress: &dyn Fn(f64)) -> Result<Download, Error> {
    for wait in [1, 3, 6] {
        match download_once(url, fmt, height, dir, stop, progress) {
            Err(Error::Failed(text)) if text.contains("HTTP Error 403") => {}
            other => return other,
        }
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(wait) {
            if stop() {
                return Err(Error::Cancelled);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        progress(0.0);
    }
    download_once(url, fmt, height, dir, stop, progress)
}

fn download_once(url: &str, fmt: &Format, height: u32, dir: &Path, stop: &dyn Fn() -> bool, progress: &dyn Fn(f64)) -> Result<Download, Error> {
    let (selector, sort) = match (fmt.kind, fmt.id) {
        (Kind::Audio, _) if fmt.copy_audio.contains(&"aac") => ("ba/b", "acodec:aac".to_string()),
        (Kind::Audio, _) => ("ba/b", "acodec:opus".to_string()),
        (_, "gif") => ("bv/b", "res:480".to_string()),
        (_, "webm") => ("bv*+ba/b", format!("res:{height},vcodec:vp9,acodec:opus")),
        // Een codec die het doelformaat al kent scheelt hercoderen; resolutie gaat voor.
        _ if fmt.copy_video.contains(&"h264") => ("bv*+ba/b", format!("res:{height},vcodec:h264,acodec:aac")),
        _ => ("bv*+ba/b", format!("res:{height}")),
    };
    // Beeld en geluid komen als twee losse downloads binnen.
    let parts = if selector.contains('+') { 2.0 } else { 1.0 };

    let mut cmd = tools::command("yt-dlp");
    cmd.args(["--ignore-config", "--encoding", "utf-8", "--color", "never", "--no-playlist", "--playlist-items", "1"])
        .args(["-f", selector, "-S", &sort, "--merge-output-format", "mkv", "--match-filters", "!is_live"])
        .args(["--newline", "--progress", "--progress-template"])
        .arg("download:@@%(info.format_id)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s")
        .args(["--no-quiet", "--no-simulate", "--print", "after_move:@#%(.{title,channel,filepath})j"])
        .arg("--ffmpeg-location").arg(tools::tool("ffmpeg"))
        .arg("--js-runtimes").arg(format!("deno:{}", tools::tool("deno").display()))
        .arg("-P").arg(dir)
        .args(["-o", "bron.%(ext)s", "--", url]);

    let mut seen: Vec<String> = vec![];
    let mut found = None;
    let outcome = tools::run(cmd, stop, |line| {
        if let Some(json) = line.strip_prefix("@#") {
            found = serde_json::from_str::<Download>(json).ok();
        } else if let Some(rest) = line.strip_prefix("@@") {
            let p: Vec<&str> = rest.split('|').collect();
            if p.len() != 4 {
                return;
            }
            if !seen.iter().any(|s| s == p[0]) {
                seen.push(p[0].into());
            }
            let number = |s: &str| s.parse::<f64>().ok().filter(|n| *n > 0.0);
            if let (Some(done), Some(total)) = (number(p[1]), number(p[2]).or(number(p[3]))) {
                progress((((seen.len() - 1) as f64 + done / total) / parts).min(1.0));
            }
        }
    })?;
    match (outcome, found) {
        (Outcome::Stopped, _) => Err(Error::Cancelled),
        (Outcome::Done(true, _), Some(result)) => Ok(result),
        (Outcome::Done(_, tail), _) => {
            eprintln!("{}", tail.join("\n"));
            failed(youtube_error(&tail))
        }
    }
}

#[derive(Default, Debug, Clone)]
pub struct Media {
    pub duration: Option<f64>,
    pub video: Option<String>,
    pub audio: Option<String>,
    pub pix_fmt: String,
    pub size: (u32, u32),
}

/// Leest de gegevens uit de uitvoer van ffmpeg zelf; dat scheelt ffprobe in de installer.
pub fn probe(path: &Path) -> Result<Media, Error> {
    let out = tools::command("ffmpeg").args(["-hide_banner", "-i"]).arg(path).output()?;
    let out = String::from_utf8_lossy(&out.stderr);
    let mut media = Media::default();
    if let Some(m) = re(r"Duration: (\d+):(\d+):([\d.]+)").captures(&out) {
        let n = |i: usize| m[i].parse::<f64>().unwrap_or(0.0);
        media.duration = Some(n(1) * 3600.0 + n(2) * 60.0 + n(3)).filter(|d| *d > 0.0);
    }
    let stream = re(r"^\s*Stream #.*?: (Video|Audio): (\w+)");
    let size = re(r"\b(\d{2,5})x(\d{2,5})\b");
    let pixels = re(r", (yuv\w+|rgb\w*|gbr\w*|gray\w*|nv12)");
    for line in out.lines() {
        let Some(m) = stream.captures(line) else { continue };
        if &m[1] == "Audio" {
            media.audio.get_or_insert(m[2].into());
        } else if media.video.is_none() && !line.contains("attached pic") {
            // Een albumhoes telt niet als beeld.
            media.video = Some(m[2].into());
            if let Some(s) = size.captures(line) {
                media.size = (s[1].parse().unwrap_or(0), s[2].parse().unwrap_or(0));
            }
            if let Some(p) = pixels.captures(line) {
                media.pix_fmt = p[1].into();
            }
        }
    }
    Ok(media)
}

pub struct Options<'a> {
    pub height: u32,
    pub bitrate: u32,
    pub title: Option<&'a str>,
    pub artist: Option<&'a str>,
}

/// Alle ffmpeg-opties tussen invoer en uitvoer.
pub fn arguments(fmt: &Format, media: &Media, opt: &Options) -> Result<Vec<String>, Error> {
    let mut args: Vec<String> = vec![];
    let mut add = |text: &str| args.extend(text.split_whitespace().map(String::from));
    let can_copy = |codec: &Option<String>, list: &[&str]| codec.as_deref().is_some_and(|c| list.contains(&c));

    if fmt.kind == Kind::Audio {
        if media.audio.is_none() {
            return failed("Dit bestand heeft geen geluid.");
        }
        add("-map 0:a:0 -vn");
        if opt.bitrate == 0 && can_copy(&media.audio, fmt.copy_audio) {
            add("-c:a copy");
        } else {
            add(fmt.audio);
            if fmt.bitrate {
                let rate = if opt.bitrate == 0 { 320 } else { opt.bitrate };
                add(&format!("-b:a {}k", if matches!(fmt.id, "opus" | "wma") { rate.min(256) } else { rate }));
                if fmt.id != "ac3" {
                    add("-ac 2");
                }
                add("-ar 48000"); // lage bronfrequenties staan hoge bitrates niet toe
            }
        }
    } else {
        if media.video.is_none() {
            return failed("Dit bestand heeft geen beeld; kies een audioformaat.");
        }
        if fmt.id == "gif" {
            add("-filter_complex [0:v:0]fps=12,scale='min(480,iw)':-2:flags=lanczos,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer -an");
        } else {
            add("-map 0:V:0 -map 0:a:0?");
            let too_big = media.size.0.min(media.size.1) > opt.height;
            let plain = media.video.as_deref() != Some("h264")
                || matches!(media.pix_fmt.as_str(), "yuv420p" | "yuvj420p")
                || fmt.id == "mkv";
            if can_copy(&media.video, fmt.copy_video) && plain && !too_big {
                add("-c:v copy");
            } else {
                // De korte zijde telt, zodat staande video's ook kloppen; codecs willen even maten.
                let short = format!("trunc(min({},min(iw,ih))/2)*2", opt.height);
                add(&format!("-vf scale='if(gt(iw,ih),-2,{short})':'if(gt(iw,ih),{short},-2)'"));
                add(fmt.video);
            }
            if can_copy(&media.audio, fmt.copy_audio) {
                add("-c:a copy");
            } else {
                add(fmt.audio);
                add("-ac 2 -ar 48000");
            }
        }
    }
    if fmt.faststart {
        add("-movflags +faststart");
    }
    add("-sn -dn -map_metadata 0");
    for (key, value) in [("title", opt.title), ("artist", opt.artist)] {
        if let Some(value) = value {
            args.extend(["-metadata".into(), format!("{key}={value}")]);
        }
    }
    Ok(args)
}

pub fn convert(src: &Path, dst: &Path, fmt: &Format, opt: &Options, stop: &dyn Fn() -> bool, progress: &dyn Fn(f64)) -> Result<(), Error> {
    let media = probe(src)?;
    if media.video.is_none() && media.audio.is_none() {
        return failed("Dit is geen video- of audiobestand dat ik kan lezen.");
    }
    let mut cmd = tools::command("ffmpeg");
    cmd.args(["-hide_banner", "-y", "-nostdin", "-i"]).arg(src);
    cmd.args(arguments(fmt, &media, opt)?);
    cmd.args(["-progress", "pipe:1", "-nostats", "-f", fmt.muxer]).arg(dst);
    let status = re(r"^\w+=");
    let mut messages: Vec<String> = vec![];
    let outcome = tools::run(cmd, stop, |line| {
        if let Some(time) = line.strip_prefix("out_time_us=") {
            if let (Ok(us), Some(total)) = (time.parse::<f64>(), media.duration) {
                progress((us / 1e6 / total).clamp(0.0, 1.0));
            }
        } else if !status.is_match(line) {
            messages.push(line.into());
        }
    })?;
    match outcome {
        Outcome::Stopped => Err(Error::Cancelled),
        Outcome::Done(true, _) if dst.metadata().is_ok_and(|m| m.len() > 0) => Ok(()),
        _ => {
            eprintln!("{}", messages.join("\n"));
            let last = messages.last().map_or("onbekende fout", String::as_str);
            failed(format!("Omzetten naar {} mislukt: {last}", fmt.id.to_uppercase()))
        }
    }
}

/// Zet het resultaat in de gekozen map zonder ooit een bestaand bestand te overschrijven.
pub fn save(from: &Path, folder: &Path, title: &str, ext: &str) -> Result<PathBuf, Error> {
    let clean: String = title.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
    let clean: String = clean.trim_matches([' ', '.']).chars().take(150).collect();
    let clean = clean.trim_end_matches([' ', '.']);
    let mut name = if clean.is_empty() { "video".to_string() } else { clean.to_string() };
    if re(r"(?i)^(con|prn|aux|nul|com\d|lpt\d)(\.|$)").is_match(&name) {
        name.insert(0, '_'); // gereserveerd in Windows
    }
    for i in 1..1000 {
        let file = if i == 1 { format!("{name}.{ext}") } else { format!("{name} ({i}).{ext}") };
        let to = folder.join(file);
        // Eerst de naam claimen: twee opdrachten kunnen tegelijk klaar zijn.
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&to) {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return failed(format!("Opslaan in {} lukt niet: {e}", folder.display())),
        }
        if std::fs::rename(from, &to).is_err() {
            // Andere schijf: kopiëren.
            if let Err(e) = std::fs::copy(from, &to) {
                let _ = std::fs::remove_file(&to);
                return failed(format!("Opslaan in {} lukt niet: {e}", folder.display()));
            }
        }
        return Ok(to);
    }
    failed("Er staan al te veel bestanden met deze naam in de map.")
}
