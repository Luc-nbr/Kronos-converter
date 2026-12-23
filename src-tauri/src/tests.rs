use crate::converter::*;
use crate::formats::{self, Kind, FORMATS};
use crate::jobs::{Queue, Source, State, View};
use crate::tools;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const PICTURE: &str = "-f lavfi -i testsrc=size=321x241:rate=15:duration=1";
const TONE: &str = "-f lavfi -i sine=frequency=440:sample_rate=22050:duration=1";
const GO: &dyn Fn() -> bool = &|| false;

fn make(path: PathBuf, args: &str) -> PathBuf {
    let ok = tools::command("ffmpeg").args(["-v", "error", "-y"]).args(args.split(' ')).arg(&path).status().unwrap();
    assert!(ok.success());
    path
}

fn options(height: u32, bitrate: u32) -> Options<'static> {
    Options { height, bitrate, title: Some("Tést = 'x'"), artist: None }
}

fn wait(queue: &Queue, id: u32) -> View {
    for _ in 0..600 {
        let view = queue.views().into_iter().find(|v| v.id == id).unwrap();
        if matches!(view.state, State::Klaar | State::Mislukt | State::Geannuleerd) {
            return view;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("duurt te lang");
}

#[test]
fn every_format_and_bitrate() {
    let dir = tempfile::tempdir().unwrap();
    let clip = make(dir.path().join("in.mkv"), &format!("{PICTURE} {TONE} -c:v ffv1 -c:a flac"));
    for fmt in FORMATS {
        for bitrate in if fmt.bitrate { vec![0, 128, 320] } else { vec![0] } {
            let out = dir.path().join(format!("{}-{bitrate}.{}", fmt.id, fmt.ext));
            convert(&clip, &out, fmt, &options(1080, bitrate), GO, &|_| {}).unwrap_or_else(|e| panic!("{} {bitrate}: {e:?}", fmt.id));
            let media = probe(&out).unwrap();
            assert_eq!(media.video.is_some(), fmt.kind == Kind::Video, "{}", fmt.id);
            assert_eq!(media.audio.is_some(), fmt.id != "gif", "{}", fmt.id);
        }
    }
}

#[test]
fn scales_the_short_side() {
    let dir = tempfile::tempdir().unwrap();
    for (size, expected) in [("1280x720", (640, 360)), ("720x1280", (360, 640))] {
        let src = make(dir.path().join("in.mp4"), &format!("-f lavfi -i testsrc=size={size}:duration=0.3 -pix_fmt yuv420p"));
        let out = dir.path().join("uit.mp4");
        convert(&src, &out, formats::find("mp4").unwrap(), &options(360, 0), GO, &|_| {}).unwrap();
        assert_eq!(probe(&out).unwrap().size, expected);
    }
}

#[test]
fn copies_when_the_codecs_fit() {
    let media = Media { duration: None, video: Some("h264".into()), audio: Some("aac".into()), pix_fmt: "yuv420p".into(), size: (1920, 1080) };
    let mp4 = formats::find("mp4").unwrap();
    let copies = |height| arguments(mp4, &media, &options(height, 0)).unwrap().iter().filter(|a| *a == "copy").count();
    assert_eq!((copies(1080), copies(720)), (2, 1));
}

#[test]
fn queue_saves_next_to_existing_files_and_keeps_the_source() {
    let dir = tempfile::tempdir().unwrap();
    let source = make(dir.path().join("Mijn vidéo.mp3"), TONE);
    let before = std::fs::read(&source).unwrap();
    let queue = Queue::new(false).unwrap();
    let mp3 = formats::find("mp3").unwrap();
    let ids = [0; 2].map(|_| queue.add(Source::File(source.clone()), mp3, 1080, 192, dir.path().into()));
    let mut names = ids.map(|id| wait(&queue, id).output.unwrap().file_name().unwrap().to_owned());
    names.sort();
    assert_eq!(names, ["Mijn vidéo (2).mp3", "Mijn vidéo (3).mp3"]);
    assert_eq!(std::fs::read(&source).unwrap(), before);
    ids.iter().for_each(|id| queue.remove(*id));
    assert!(queue.views().is_empty());
    assert!(dir.path().join("Mijn vidéo (2).mp3").exists());
    // Geen shutdown(): die stopt ook de programma's van tests die tegelijk draaien.
}

#[test]
fn errors_are_readable() {
    let dir = tempfile::tempdir().unwrap();
    let silent = make(dir.path().join("stil.mp4"), PICTURE);
    let tone = make(dir.path().join("toon.wav"), TONE);
    let junk = dir.path().join("x.txt");
    std::fs::write(&junk, "geen video").unwrap();
    let queue = Queue::new(false).unwrap();
    for (path, format, text) in [(silent, "mp3", "geen geluid"), (tone, "mp4", "geen beeld"), (junk, "mp4", "kan lezen")] {
        let view = wait(&queue, queue.add(Source::File(path), formats::find(format).unwrap(), 1080, 192, dir.path().into()));
        assert!(view.error.as_deref().unwrap_or("").contains(text), "{:?}", view.error);
    }
}

#[test]
fn cancel_stops_quickly() {
    let dir = tempfile::tempdir().unwrap();
    let src = make(dir.path().join("in.mkv"), "-f lavfi -i testsrc=size=1920x1080:duration=20 -c:v mpeg4");
    let queue = Queue::new(false).unwrap();
    let id = queue.add(Source::File(src), formats::find("webm").unwrap(), 1080, 0, dir.path().into());
    while queue.views()[0].state != State::Omzetten {
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(300));
    let start = Instant::now();
    queue.remove(id);
    assert_eq!(wait(&queue, id).state, State::Geannuleerd);
    assert!(start.elapsed() < Duration::from_secs(3));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn file_names_are_safe() {
    let dir = tempfile::tempdir().unwrap();
    for (title, name) in [("a/b: c?", "a_b_ c_.mp3"), ("..", "video.mp3"), ("CON", "_CON.mp3"), ("Klaar. ", "Klaar.mp3")] {
        let from = dir.path().join("bron");
        std::fs::write(&from, "x").unwrap();
        assert_eq!(save(&from, dir.path(), title, "mp3").unwrap(), dir.path().join(name));
    }
}

#[test]
fn only_youtube_links() {
    for bad in ["", "file:///etc/passwd", "https://youtube.com.evil.nl/x", "http://127.0.0.1/", "http://[x", "--exec=x"] {
        assert_eq!(youtube_url(bad), None, "{bad}");
    }
    for good in ["youtu.be/jNQXAC9IVRw", " https://www.youtube.com/watch?v=jNQXAC9IVRw ", "https://music.youtube.com/watch?v=x"] {
        assert!(youtube_url(good).is_some(), "{good}");
    }
}

/// Heeft internet nodig: `cargo test -- --ignored`. YouTube weigert datacenters soms.
#[test]
#[ignore]
fn real_youtube_download() {
    let dir = tempfile::tempdir().unwrap();
    for (format, has_video) in [("mp3", false), ("mp4", true)] {
        let steps = std::cell::Cell::new(0);
        let got = download("https://www.youtube.com/watch?v=jNQXAC9IVRw", formats::find(format).unwrap(), 1080, dir.path(), GO, &|_| steps.set(steps.get() + 1)).unwrap();
        assert_eq!(got.title.as_deref(), Some("Me at the zoo"));
        assert_eq!(got.channel.as_deref(), Some("jawed"));
        assert!(steps.get() > 1);
        assert_eq!(probe(Path::new(&got.filepath)).unwrap().video.is_some(), has_video);
    }
}
