use crate::dlna::xml::xml_escape;
use crate::library::mime::protocol_info;
use crate::library::{BrowseNode, ContainerNode, MediaItem};
use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};
use std::fmt::Write as _;

const PATH_SEGMENT_ENCODE: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'&')
    .add(b'/')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'[')
    .add(b'\\')
    .add(b']')
    .add(b'^')
    .add(b'`')
    .add(b'{')
    .add(b'|')
    .add(b'}');

pub fn encode_path_segment(name: &str) -> String {
    utf8_percent_encode(name, PATH_SEGMENT_ENCODE).to_string()
}

pub fn render_didl_lite(nodes: &[BrowseNode<'_>], base_url: &str) -> String {
    let mut out = String::from(
        r#"<DIDL-Lite xmlns="urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:upnp="urn:schemas-upnp-org:metadata-1-0/upnp/" xmlns:dlna="urn:schemas-dlna-org:metadata-1-0/" xmlns:sec="http://www.sec.co.kr/dlna" xmlns:pv="http://www.pv.com/pvns/">"#,
    );

    for node in nodes {
        match node {
            BrowseNode::Container(c) => append_container(&mut out, c),
            BrowseNode::Item(item) => append_item(&mut out, item, base_url),
        }
    }

    out.push_str("</DIDL-Lite>");
    out
}

fn append_container(out: &mut String, c: &ContainerNode) {
    let _ = write!(
        out,
        r#"<container id="{}" parentID="{}" restricted="1" searchable="1" childCount="{}"><dc:title>{}</dc:title><upnp:class>object.container.storageFolder</upnp:class></container>"#,
        xml_escape(&c.id),
        xml_escape(&c.parent_id),
        c.children.len(),
        xml_escape(&c.title),
    );
}

fn append_item(out: &mut String, item: &MediaItem, base_url: &str) {
    let media_url = format!(
        "{}/media/{}/{}",
        base_url.trim_end_matches('/'),
        item.id,
        encode_path_segment(&item.filename)
    );
    let proto = protocol_info(&item.info);

    let _ = write!(
        out,
        r#"<item id="{}" parentID="{}" restricted="1"><dc:title>{}</dc:title><upnp:class>{}</upnp:class><res protocolInfo="{}" size="{}">{}</res>"#,
        xml_escape(&item.id),
        xml_escape(&item.parent_id),
        xml_escape(&item.title),
        item.info.kind.upnp_class(),
        xml_escape(&proto),
        item.size_bytes,
        xml_escape(&media_url),
    );

    // Expose external sidecar subtitles in all formats recognized by VLC (`upnp.cpp`) and Smart TVs.
    if let Some(primary_sub) = item.subtitles.first() {
        let sub_url = format!(
            "{}/sub/{}/{}",
            base_url.trim_end_matches('/'),
            primary_sub.id,
            encode_path_segment(&primary_sub.filename)
        );
        let sub_url_esc = xml_escape(&sub_url);
        let ext_esc = xml_escape(primary_sub.info.ext);
        let _ = write!(
            out,
            r#"<sec:CaptionInfo sec:type="{ext_esc}">{sub_url_esc}</sec:CaptionInfo><sec:CaptionInfoEx sec:type="{ext_esc}">{sub_url_esc}</sec:CaptionInfoEx><pv:subtitlefile>{sub_url_esc}</pv:subtitlefile>"#,
        );
    }

    for sub in &item.subtitles {
        let sub_url = format!(
            "{}/sub/{}/{}",
            base_url.trim_end_matches('/'),
            sub.id,
            encode_path_segment(&sub.filename)
        );
        let _ = write!(
            out,
            r#"<res protocolInfo="http-get:*:{}:*">{}</res>"#,
            xml_escape(sub.info.mime),
            xml_escape(&sub_url),
        );
    }

    out.push_str("</item>");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::SubtitleTrack;
    use crate::library::mime::{MediaKind, MediaTypeInfo, SubtitleTypeInfo};
    use std::path::PathBuf;

    #[test]
    fn renders_didl_with_escaped_titles_and_subtitles() {
        let item = MediaItem {
            id: "m_1234".into(),
            parent_id: "0".into(),
            title: "Tom & Jerry <HD>".into(),
            filename: "Tom & Jerry.mkv".into(),
            path: PathBuf::from("/tmp/Tom & Jerry.mkv"),
            size_bytes: 123456,
            info: MediaTypeInfo {
                kind: MediaKind::Video,
                mime: "video/x-matroska",
                dlna_profile: None,
            },
            subtitles: vec![SubtitleTrack {
                id: "s_999".into(),
                path: PathBuf::from("/tmp/Tom & Jerry.srt"),
                filename: "Tom & Jerry.srt".into(),
                info: SubtitleTypeInfo {
                    ext: "srt",
                    mime: "text/srt",
                },
            }],
        };

        let xml = render_didl_lite(&[BrowseNode::Item(&item)], "http://192.168.1.10:8200");
        assert!(xml.contains("Tom &amp; Jerry &lt;HD&gt;"));
        assert!(xml.contains("http://192.168.1.10:8200/media/m_1234/Tom%20%26%20Jerry.mkv"));
        assert!(xml.contains("<sec:CaptionInfo sec:type=\"srt\">http://192.168.1.10:8200/sub/s_999/Tom%20%26%20Jerry.srt</sec:CaptionInfo>"));
        assert!(xml.contains("<sec:CaptionInfoEx sec:type=\"srt\">"));
        assert!(xml.contains("<pv:subtitlefile>"));
    }
}
