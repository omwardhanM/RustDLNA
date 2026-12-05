use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Video,
    Audio,
    Image,
}

impl MediaKind {
    pub fn upnp_class(self) -> &'static str {
        match self {
            MediaKind::Video => "object.item.videoItem",
            MediaKind::Audio => "object.item.audioItem.musicTrack",
            MediaKind::Image => "object.item.imageItem.photo",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaTypeInfo {
    pub kind: MediaKind,
    pub mime: &'static str,
    pub dlna_profile: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubtitleTypeInfo {
    pub ext: &'static str,
    pub mime: &'static str,
}

pub fn classify_media(path: &Path) -> Option<MediaTypeInfo> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let info = match ext.as_str() {
        // Video formats
        "mp4" | "m4v" => MediaTypeInfo {
            kind: MediaKind::Video,
            mime: "video/mp4",
            dlna_profile: Some("AVC_MP4_BL_CIF15_AAC_520"),
        },
        "mkv" => MediaTypeInfo {
            kind: MediaKind::Video,
            mime: "video/x-matroska",
            dlna_profile: None,
        },
        "avi" => MediaTypeInfo {
            kind: MediaKind::Video,
            mime: "video/x-msvideo",
            dlna_profile: None,
        },
        "mov" => MediaTypeInfo {
            kind: MediaKind::Video,
            mime: "video/quicktime",
            dlna_profile: None,
        },
        "webm" => MediaTypeInfo {
            kind: MediaKind::Video,
            mime: "video/webm",
            dlna_profile: None,
        },
        "ts" | "m2ts" | "mts" => MediaTypeInfo {
            kind: MediaKind::Video,
            mime: "video/mp2t",
            dlna_profile: Some("MPEG_TS_HD_NA"),
        },
        "mpg" | "mpeg" => MediaTypeInfo {
            kind: MediaKind::Video,
            mime: "video/mpeg",
            dlna_profile: Some("MPEG_PS_PAL"),
        },
        "wmv" => MediaTypeInfo {
            kind: MediaKind::Video,
            mime: "video/x-ms-wmv",
            dlna_profile: Some("WMVMED_BASE"),
        },
        "flv" => MediaTypeInfo {
            kind: MediaKind::Video,
            mime: "video/x-flv",
            dlna_profile: None,
        },
        "3gp" => MediaTypeInfo {
            kind: MediaKind::Video,
            mime: "video/3gpp",
            dlna_profile: None,
        },
        "ogv" => MediaTypeInfo {
            kind: MediaKind::Video,
            mime: "video/ogg",
            dlna_profile: None,
        },

        // Audio formats
        "mp3" => MediaTypeInfo {
            kind: MediaKind::Audio,
            mime: "audio/mpeg",
            dlna_profile: Some("MP3"),
        },
        "flac" => MediaTypeInfo {
            kind: MediaKind::Audio,
            mime: "audio/flac",
            dlna_profile: None,
        },
        "wav" => MediaTypeInfo {
            kind: MediaKind::Audio,
            mime: "audio/wav",
            dlna_profile: Some("LPCM"),
        },
        "m4a" | "aac" => MediaTypeInfo {
            kind: MediaKind::Audio,
            mime: "audio/mp4",
            dlna_profile: Some("AAC_ISO_320"),
        },
        "ogg" | "oga" => MediaTypeInfo {
            kind: MediaKind::Audio,
            mime: "audio/ogg",
            dlna_profile: None,
        },
        "opus" => MediaTypeInfo {
            kind: MediaKind::Audio,
            mime: "audio/opus",
            dlna_profile: None,
        },
        "wma" => MediaTypeInfo {
            kind: MediaKind::Audio,
            mime: "audio/x-ms-wma",
            dlna_profile: Some("WMABASE"),
        },

        // Image formats
        "jpg" | "jpeg" => MediaTypeInfo {
            kind: MediaKind::Image,
            mime: "image/jpeg",
            dlna_profile: Some("JPEG_LRG"),
        },
        "png" => MediaTypeInfo {
            kind: MediaKind::Image,
            mime: "image/png",
            dlna_profile: Some("PNG_LRG"),
        },
        "webp" => MediaTypeInfo {
            kind: MediaKind::Image,
            mime: "image/webp",
            dlna_profile: None,
        },
        "gif" => MediaTypeInfo {
            kind: MediaKind::Image,
            mime: "image/gif",
            dlna_profile: Some("GIF_LRG"),
        },
        "bmp" => MediaTypeInfo {
            kind: MediaKind::Image,
            mime: "image/bmp",
            dlna_profile: None,
        },

        _ => return None,
    };
    Some(info)
}

pub fn classify_subtitle(path: &Path) -> Option<SubtitleTypeInfo> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "srt" => Some(SubtitleTypeInfo {
            ext: "srt",
            mime: "text/srt",
        }),
        "vtt" => Some(SubtitleTypeInfo {
            ext: "vtt",
            mime: "text/vtt",
        }),
        "ass" => Some(SubtitleTypeInfo {
            ext: "ass",
            mime: "text/x-ssa",
        }),
        "ssa" => Some(SubtitleTypeInfo {
            ext: "ssa",
            mime: "text/x-ssa",
        }),
        "sub" => Some(SubtitleTypeInfo {
            ext: "sub",
            mime: "text/plain",
        }),
        _ => None,
    }
}

pub const PICKER_MEDIA_EXTENSIONS: &[&str] = &[
    "mp4", "m4v", "mkv", "avi", "mov", "webm", "ts", "m2ts", "mts", "mpg", "mpeg", "wmv", "flv",
    "3gp", "ogv", "mp3", "flac", "wav", "m4a", "aac", "ogg", "oga", "opus", "wma", "jpg", "jpeg",
    "png", "webp", "gif", "bmp",
];

pub fn source_protocol_info_csv() -> &'static str {
    concat!(
        "http-get:*:video/mp4:*,",
        "http-get:*:video/x-matroska:*,",
        "http-get:*:video/x-msvideo:*,",
        "http-get:*:video/quicktime:*,",
        "http-get:*:video/webm:*,",
        "http-get:*:video/mp2t:*,",
        "http-get:*:video/mpeg:*,",
        "http-get:*:video/x-ms-wmv:*,",
        "http-get:*:video/x-flv:*,",
        "http-get:*:video/3gpp:*,",
        "http-get:*:video/ogg:*,",
        "http-get:*:audio/mpeg:*,",
        "http-get:*:audio/flac:*,",
        "http-get:*:audio/wav:*,",
        "http-get:*:audio/mp4:*,",
        "http-get:*:audio/ogg:*,",
        "http-get:*:audio/opus:*,",
        "http-get:*:audio/x-ms-wma:*,",
        "http-get:*:image/jpeg:*,",
        "http-get:*:image/png:*,",
        "http-get:*:image/webp:*,",
        "http-get:*:image/gif:*,",
        "http-get:*:image/bmp:*"
    )
}

pub fn dlna_content_features(info: &MediaTypeInfo) -> String {
    // DLNA.ORG_OP=01 (byte-range seek supported); DLNA.ORG_CI=0 (not transcoded);
    // DLNA.ORG_FLAGS=01700000000000000000000000000000 (streaming + background + interactive)
    if let Some(pn) = info.dlna_profile {
        format!(
            "DLNA.ORG_PN={pn};DLNA.ORG_OP=01;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=01700000000000000000000000000000"
        )
    } else {
        "DLNA.ORG_OP=01;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=01700000000000000000000000000000".to_string()
    }
}

pub fn protocol_info(info: &MediaTypeInfo) -> String {
    format!("http-get:*:{}:{}", info.mime, dlna_content_features(info))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_common_media_and_subtitles() {
        let mkv = classify_media(Path::new("/movies/Test.MKV")).expect("mkv");
        assert_eq!(mkv.kind, MediaKind::Video);
        assert_eq!(mkv.mime, "video/x-matroska");

        let mp3 = classify_media(Path::new("track.mp3")).expect("mp3");
        assert_eq!(mp3.kind, MediaKind::Audio);
        assert_eq!(mp3.dlna_profile, Some("MP3"));

        let jpg = classify_media(Path::new("photo.JPEG")).expect("jpg");
        assert_eq!(jpg.kind, MediaKind::Image);

        let srt = classify_subtitle(Path::new("Test.en.srt")).expect("srt");
        assert_eq!(srt.ext, "srt");
        assert_eq!(srt.mime, "text/srt");

        assert!(classify_media(Path::new("notes.txt")).is_none());
    }
}
