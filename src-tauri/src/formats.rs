//! Alle doelformaten en hun ffmpeg-instellingen.
use serde::Serialize;

#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Video,
    Audio,
}

#[derive(Serialize)]
pub struct Format {
    pub id: &'static str,
    pub kind: Kind,
    pub hint: &'static str,
    /// Luistert naar de gekozen geluidskwaliteit.
    pub bitrate: bool,
    #[serde(skip)]
    pub ext: &'static str,
    #[serde(skip)]
    pub muxer: &'static str,
    #[serde(skip)]
    pub video: &'static str,
    #[serde(skip)]
    pub audio: &'static str,
    /// Codecs die zonder kwaliteitsverlies mee kunnen.
    #[serde(skip)]
    pub copy_video: &'static [&'static str],
    #[serde(skip)]
    pub copy_audio: &'static [&'static str],
    #[serde(skip)]
    pub faststart: bool,
}

const H264: &str = "-c:v libx264 -preset veryfast -crf 20 -pix_fmt yuv420p";
const AAC: &str = "-c:a aac -b:a 192k";

const fn audio(id: &'static str, muxer: &'static str, audio: &'static str, bitrate: bool, hint: &'static str) -> Format {
    Format { id, kind: Kind::Audio, hint, bitrate, ext: id, muxer, video: "", audio, copy_video: &[], copy_audio: &[], faststart: false }
}

const fn video(id: &'static str, muxer: &'static str, video: &'static str, audio: &'static str, hint: &'static str) -> Format {
    Format { id, kind: Kind::Video, hint, bitrate: false, ext: id, muxer, video, audio, copy_video: &[], copy_audio: &[], faststart: false }
}

const fn h264(id: &'static str, muxer: &'static str, faststart: bool, hint: &'static str) -> Format {
    Format { copy_video: &["h264"], copy_audio: &["aac"], faststart, ..video(id, muxer, H264, AAC, hint) }
}

pub static FORMATS: &[Format] = &[
    h264("mp4", "mp4", true, "Speelt overal"),
    Format {
        copy_video: &["h264", "hevc", "vp8", "vp9", "av1"],
        copy_audio: &["aac", "opus", "vorbis", "mp3", "flac", "ac3"],
        ..video("mkv", "matroska", H264, AAC, "Originele kwaliteit")
    },
    Format {
        copy_video: &["vp8", "vp9", "av1"],
        copy_audio: &["opus", "vorbis"],
        ..video("webm", "webm",
            "-c:v libvpx-vp9 -crf 32 -b:v 0 -deadline realtime -cpu-used 6 -row-mt 1 -pix_fmt yuv420p",
            "-c:a libopus -b:a 160k", "Voor websites")
    },
    h264("mov", "mov", true, "QuickTime, Final Cut"),
    h264("m4v", "mp4", true, "Apple TV"),
    video("avi", "avi", "-c:v mpeg4 -q:v 3 -pix_fmt yuv420p", "-c:a libmp3lame -b:a 192k", "Oudere spelers"),
    video("wmv", "asf", "-c:v wmv2 -q:v 3 -pix_fmt yuv420p", "-c:a wmav2 -b:a 192k", "Windows Media"),
    h264("flv", "flv", false, "Flash"),
    video("mpg", "mpeg", "-c:v mpeg2video -q:v 3 -pix_fmt yuv420p", "-c:a mp2 -b:a 192k", "Dvd-spelers"),
    h264("ts", "mpegts", false, "Televisie, streaming"),
    h264("3gp", "3gp", false, "Oude telefoons"),
    video("ogv", "ogv", "-c:v libtheora -q:v 8 -pix_fmt yuv420p", "-c:a libvorbis -b:a 160k", "Open formaat"),
    video("gif", "gif", "", "", "Zonder geluid"),
    audio("mp3", "mp3", "-c:a libmp3lame", true, "Speelt overal"),
    Format { copy_audio: &["aac"], faststart: true, ..audio("m4a", "ipod", "-c:a aac", true, "Apple, iTunes") },
    Format { copy_audio: &["aac"], ..audio("aac", "adts", "-c:a aac", true, "Losse AAC-stream") },
    Format { copy_audio: &["vorbis"], ..audio("ogg", "ogg", "-c:a libvorbis", true, "Open formaat") },
    Format { copy_audio: &["opus"], ..audio("opus", "opus", "-c:a libopus", true, "Klein en helder") },
    audio("wma", "asf", "-c:a wmav2", true, "Oude Windows-spelers"),
    audio("mp2", "mp2", "-c:a mp2", true, "Radio en omroep"),
    audio("ac3", "ac3", "-c:a ac3", true, "Dolby, dvd"),
    audio("wav", "wav", "-c:a pcm_s16le", false, "Ongecomprimeerd"),
    audio("aiff", "aiff", "-c:a pcm_s16be", false, "Ongecomprimeerd, Mac"),
    audio("flac", "flac", "-c:a flac -sample_fmt s16", false, "Verliesvrij"),
    Format { ext: "m4a", faststart: true, ..audio("alac", "ipod", "-c:a alac -sample_fmt s16p", false, "Verliesvrij, Apple (.m4a)") },
];

pub const BITRATES: &[u32] = &[0, 128, 192, 256, 320];
pub const HEIGHTS: &[u32] = &[360, 480, 720, 1080, 1440, 2160];

pub fn find(id: &str) -> Option<&'static Format> {
    FORMATS.iter().find(|f| f.id == id)
}
