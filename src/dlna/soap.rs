use crate::dlna::didl::render_didl_lite;
use crate::dlna::xml::xml_escape;
use crate::library::mime::{MediaKind, source_protocol_info_csv};
use crate::library::{BrowseNode, MediaLibrary, ROOT_ID};
use quick_xml::Reader;
use quick_xml::events::Event;
use std::collections::HashMap;

pub struct SoapResponse {
    pub status_ok: bool,
    pub body: String,
}

pub fn handle_content_directory(
    soap_action: Option<&str>,
    body: &str,
    lib: &MediaLibrary,
    base_url: &str,
) -> SoapResponse {
    let parsed = parse_soap_request(body);
    let action = extract_action_name(soap_action).unwrap_or_else(|| parsed.action.clone());

    match action.as_str() {
        "Browse" => handle_browse(&parsed.args, lib, base_url),
        "Search" => handle_search(&parsed.args, lib, base_url),
        "GetSearchCapabilities" => ok_soap(
            "ContentDirectory",
            "GetSearchCapabilities",
            "<SearchCaps>dc:title,upnp:class</SearchCaps>",
        ),
        "GetSortCapabilities" => ok_soap(
            "ContentDirectory",
            "GetSortCapabilities",
            "<SortCaps>dc:title</SortCaps>",
        ),
        "GetSystemUpdateID" => ok_soap(
            "ContentDirectory",
            "GetSystemUpdateID",
            &format!("<Id>{}</Id>", lib.system_update_id),
        ),
        _ => soap_fault(401, "Invalid Action"),
    }
}

pub fn handle_connection_manager(soap_action: Option<&str>, body: &str) -> SoapResponse {
    let parsed = parse_soap_request(body);
    let action = extract_action_name(soap_action).unwrap_or_else(|| parsed.action.clone());

    match action.as_str() {
        "GetProtocolInfo" => ok_soap(
            "ConnectionManager",
            "GetProtocolInfo",
            &format!(
                "<Source>{}</Source><Sink></Sink>",
                source_protocol_info_csv()
            ),
        ),
        "GetCurrentConnectionIDs" => ok_soap(
            "ConnectionManager",
            "GetCurrentConnectionIDs",
            "<ConnectionIDs>0</ConnectionIDs>",
        ),
        "GetCurrentConnectionInfo" => ok_soap(
            "ConnectionManager",
            "GetCurrentConnectionInfo",
            "<RcsID>-1</RcsID><AVTransportID>-1</AVTransportID><ProtocolInfo></ProtocolInfo><PeerConnectionManager></PeerConnectionManager><PeerConnectionID>-1</PeerConnectionID><Direction>Output</Direction><Status>OK</Status>",
        ),
        _ => soap_fault(401, "Invalid Action"),
    }
}

fn handle_browse(
    args: &HashMap<String, String>,
    lib: &MediaLibrary,
    base_url: &str,
) -> SoapResponse {
    let object_id = args
        .get("ObjectID")
        .map(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(ROOT_ID);
    let browse_flag = args
        .get("BrowseFlag")
        .map(|s| s.as_str())
        .unwrap_or("BrowseDirectChildren");
    let starting_index: usize = args
        .get("StartingIndex")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let requested_count: usize = args
        .get("RequestedCount")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    if browse_flag == "BrowseMetadata" {
        let Some(node) = lib.browse_metadata(object_id) else {
            return soap_fault(701, "No such object");
        };
        let didl = render_didl_lite(&[node], base_url);
        return browse_like_response("Browse", &didl, 1, 1, lib.system_update_id);
    }

    let Some(slice) = lib.browse_children(object_id, starting_index, requested_count) else {
        return soap_fault(701, "No such object");
    };
    let returned = slice.nodes.len();
    let didl = render_didl_lite(&slice.nodes, base_url);
    browse_like_response(
        "Browse",
        &didl,
        returned,
        slice.total_matches,
        lib.system_update_id,
    )
}

fn handle_search(
    args: &HashMap<String, String>,
    lib: &MediaLibrary,
    base_url: &str,
) -> SoapResponse {
    let container_id = args
        .get("ContainerID")
        .or_else(|| args.get("ObjectID"))
        .map(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(ROOT_ID);
    let criteria = args
        .get("SearchCriteria")
        .map(|s| s.as_str())
        .unwrap_or("*");
    let starting_index: usize = args
        .get("StartingIndex")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let requested_count: usize = args
        .get("RequestedCount")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    if lib.get_container(container_id).is_none() {
        return soap_fault(710, "No such container");
    }

    let query = SearchQuery::parse(criteria);
    let mut matched_items: Vec<BrowseNode<'_>> = Vec::new();
    collect_matching_items(lib, container_id, &query, &mut matched_items);

    let total = matched_items.len();
    let sliced: Vec<BrowseNode<'_>> = if starting_index >= total {
        Vec::new()
    } else if requested_count == 0 {
        matched_items.into_iter().skip(starting_index).collect()
    } else {
        matched_items
            .into_iter()
            .skip(starting_index)
            .take(requested_count)
            .collect()
    };

    let didl = render_didl_lite(&sliced, base_url);
    browse_like_response("Search", &didl, sliced.len(), total, lib.system_update_id)
}

struct SearchQuery {
    kind_filter: Option<MediaKind>,
    title_needle: Option<String>,
}

impl SearchQuery {
    fn parse(criteria: &str) -> Self {
        let lower = criteria.to_ascii_lowercase();
        let kind_filter = if lower.contains("object.item.videoitem") {
            Some(MediaKind::Video)
        } else if lower.contains("object.item.audioitem") {
            Some(MediaKind::Audio)
        } else if lower.contains("object.item.imageitem") {
            Some(MediaKind::Image)
        } else {
            None
        };
        let title_needle = extract_quoted_contains(&lower);
        Self {
            kind_filter,
            title_needle,
        }
    }
}

fn collect_matching_items<'a>(
    lib: &'a MediaLibrary,
    container_id: &str,
    query: &SearchQuery,
    out: &mut Vec<BrowseNode<'a>>,
) {
    let Some(container) = lib.get_container(container_id) else {
        return;
    };

    for child in &container.children {
        match child {
            crate::library::ChildRef::Container(cid) => {
                collect_matching_items(lib, cid, query, out);
            }
            crate::library::ChildRef::Item(iid) => {
                if let Some(item) = lib.get_item(iid) {
                    if let Some(expected_kind) = query.kind_filter
                        && item.info.kind != expected_kind
                    {
                        continue;
                    }
                    if let Some(ref needle) = query.title_needle
                        && !item.title.to_ascii_lowercase().contains(needle)
                    {
                        continue;
                    }
                    out.push(BrowseNode::Item(item));
                }
            }
        }
    }
}

fn extract_quoted_contains(criteria_lower: &str) -> Option<String> {
    let idx = criteria_lower.find("contains")?;
    let rest = criteria_lower[idx + "contains".len()..].trim_start();
    let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let after = &rest[1..];
    let end_quote = after.find(quote)?;
    Some(after[..end_quote].to_string())
}

fn browse_like_response(
    action: &str,
    didl: &str,
    number_returned: usize,
    total_matches: usize,
    update_id: u32,
) -> SoapResponse {
    let escaped_didl = xml_escape(didl);
    let inner = format!(
        "<Result>{escaped_didl}</Result><NumberReturned>{number_returned}</NumberReturned><TotalMatches>{total_matches}</TotalMatches><UpdateID>{update_id}</UpdateID>"
    );
    ok_soap("ContentDirectory", action, &inner)
}

fn ok_soap(service: &str, action: &str, inner_xml: &str) -> SoapResponse {
    let body = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/">
  <s:Body>
    <u:{action}Response xmlns:u="urn:schemas-upnp-org:service:{service}:1">
      {inner_xml}
    </u:{action}Response>
  </s:Body>
</s:Envelope>"#
    );
    SoapResponse {
        status_ok: true,
        body,
    }
}

fn soap_fault(code: u16, desc: &str) -> SoapResponse {
    let desc_esc = xml_escape(desc);
    let body = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/">
  <s:Body>
    <s:Fault>
      <faultcode>s:Client</faultcode>
      <faultstring>UPnPError</faultstring>
      <detail>
        <UPnPError xmlns="urn:schemas-upnp-org:control-1-0">
          <errorCode>{code}</errorCode>
          <errorDescription>{desc_esc}</errorDescription>
        </UPnPError>
      </detail>
    </s:Fault>
  </s:Body>
</s:Envelope>"#
    );
    SoapResponse {
        status_ok: false,
        body,
    }
}

fn extract_action_name(soap_action: Option<&str>) -> Option<String> {
    let raw = soap_action?.trim().trim_matches('"');
    let (_, action) = raw.rsplit_once('#')?;
    let clean = action.trim();
    if clean.is_empty() {
        None
    } else {
        Some(clean.to_string())
    }
}

struct ParsedSoapRequest {
    action: String,
    args: HashMap<String, String>,
}

fn parse_soap_request(xml: &str) -> ParsedSoapRequest {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut action = String::new();
    let mut args: HashMap<String, String> = HashMap::new();
    let mut in_body = false;
    let mut depth_in_body = 0usize;
    let mut current_arg: Option<String> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.local_name().as_ref().to_string();
                if !in_body {
                    if name.eq_ignore_ascii_case("Body") {
                        in_body = true;
                        depth_in_body = 0;
                    }
                } else {
                    depth_in_body += 1;
                    if depth_in_body == 1 {
                        action = name;
                    } else if depth_in_body == 2 {
                        current_arg = Some(name.clone());
                        args.entry(name).or_default();
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                if in_body {
                    let name = e.local_name().as_ref().to_string();
                    if depth_in_body == 0 {
                        action = name;
                    } else if depth_in_body == 1 {
                        args.entry(name).or_default();
                    }
                }
            }
            Ok(Event::Text(e)) => {
                if let Some(ref key) = current_arg {
                    let text = e.xml10_content();
                    args.entry(key.clone())
                        .and_modify(|v| v.push_str(text.as_ref()))
                        .or_insert_with(|| text.into_owned());
                }
            }
            Ok(Event::CData(e)) => {
                if let Some(ref key) = current_arg {
                    let text: &str = e.as_ref();
                    args.entry(key.clone())
                        .and_modify(|v| v.push_str(text))
                        .or_insert_with(|| text.to_string());
                }
            }
            Ok(Event::End(e)) => {
                let local_name = e.local_name();
                let name = local_name.as_ref();
                if in_body {
                    if depth_in_body == 0 && name.eq_ignore_ascii_case("Body") {
                        in_body = false;
                    } else {
                        if depth_in_body == 2 {
                            current_arg = None;
                        }
                        depth_in_body = depth_in_body.saturating_sub(1);
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    ParsedSoapRequest { action, args }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{MediaFilters, SharedEntry};
    use crate::library::scanner::scan_library;
    use std::fs;

    #[test]
    fn soap_browse_root_and_children() {
        let base = std::env::temp_dir().join(format!("rustdlna_soap_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        fs::write(base.join("Video1.mp4"), b"1234").unwrap();
        fs::write(base.join("Video2.mkv"), b"5678").unwrap();

        let lib = scan_library(
            &[SharedEntry::Folder { path: base.clone() }],
            &MediaFilters::default(),
            0,
        );

        let body = r#"<?xml version="1.0"?>
        <s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/">
          <s:Body>
            <u:Browse xmlns:u="urn:schemas-upnp-org:service:ContentDirectory:1">
              <ObjectID>0</ObjectID>
              <BrowseFlag>BrowseDirectChildren</BrowseFlag>
              <Filter>*</Filter>
              <StartingIndex>0</StartingIndex>
              <RequestedCount>0</RequestedCount>
              <SortCriteria></SortCriteria>
            </u:Browse>
          </s:Body>
        </s:Envelope>"#;

        let resp = handle_content_directory(
            Some("\"urn:schemas-upnp-org:service:ContentDirectory:1#Browse\""),
            body,
            &lib,
            "http://192.168.1.50:8200",
        );

        assert!(resp.status_ok);
        assert!(resp.body.contains("<NumberReturned>1</NumberReturned>"));
        assert!(resp.body.contains("container"));

        // Browse children of the folder container with pagination
        let folder_id = lib
            .containers
            .keys()
            .find(|id| id.as_str() != ROOT_ID)
            .unwrap()
            .clone();
        let page_body = format!(
            r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><u:Browse xmlns:u="urn:schemas-upnp-org:service:ContentDirectory:1"><ObjectID>{folder_id}</ObjectID><BrowseFlag>BrowseDirectChildren</BrowseFlag><StartingIndex>1</StartingIndex><RequestedCount>1</RequestedCount></u:Browse></s:Body></s:Envelope>"#
        );
        let page_resp =
            handle_content_directory(None, &page_body, &lib, "http://192.168.1.50:8200");
        assert!(page_resp.status_ok);
        assert!(
            page_resp
                .body
                .contains("<NumberReturned>1</NumberReturned>")
        );
        assert!(page_resp.body.contains("<TotalMatches>2</TotalMatches>"));

        // Search by title substring
        let search_body = r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><u:Search xmlns:u="urn:schemas-upnp-org:service:ContentDirectory:1"><ContainerID>0</ContainerID><SearchCriteria>dc:title contains "video2"</SearchCriteria><StartingIndex>0</StartingIndex><RequestedCount>0</RequestedCount></u:Search></s:Body></s:Envelope>"#;
        let search_resp =
            handle_content_directory(None, search_body, &lib, "http://192.168.1.50:8200");
        assert!(search_resp.status_ok);
        assert!(search_resp.body.contains("Video2"));
        assert!(!search_resp.body.contains("Video1"));

        // Unknown object returns UPnP 701 fault
        let missing_body = r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><u:Browse xmlns:u="urn:schemas-upnp-org:service:ContentDirectory:1"><ObjectID>missing</ObjectID><BrowseFlag>BrowseDirectChildren</BrowseFlag></u:Browse></s:Body></s:Envelope>"#;
        let fault_resp =
            handle_content_directory(None, missing_body, &lib, "http://192.168.1.50:8200");
        assert!(!fault_resp.status_ok);
        assert!(fault_resp.body.contains("<errorCode>701</errorCode>"));

        // Self-closing SOAP action element works without SOAPAction header
        let self_closing = r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><u:GetSystemUpdateID xmlns:u="urn:schemas-upnp-org:service:ContentDirectory:1"/></s:Body></s:Envelope>"#;
        let uid_resp =
            handle_content_directory(None, self_closing, &lib, "http://192.168.1.50:8200");
        assert!(uid_resp.status_ok);
        assert!(uid_resp.body.contains("<Id>1</Id>"));

        // Single-quoted SearchCriteria and CDATA arguments are parsed properly
        let single_q = r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><u:Search xmlns:u="urn:schemas-upnp-org:service:ContentDirectory:1"><ContainerID>0</ContainerID><SearchCriteria><![CDATA[dc:title contains 'video1']]></SearchCriteria><StartingIndex>0</StartingIndex><RequestedCount>0</RequestedCount></u:Search></s:Body></s:Envelope>"#;
        let single_resp =
            handle_content_directory(None, single_q, &lib, "http://192.168.1.50:8200");
        assert!(single_resp.status_ok);
        assert!(single_resp.body.contains("Video1"));
        assert!(!single_resp.body.contains("Video2"));

        // ConnectionManager GetProtocolInfo stays synchronized with mime.rs
        let cm_resp = handle_connection_manager(
            Some("\"urn:schemas-upnp-org:service:ConnectionManager:1#GetProtocolInfo\""),
            r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><u:GetProtocolInfo xmlns:u="urn:schemas-upnp-org:service:ConnectionManager:1"/></s:Body></s:Envelope>"#,
        );
        assert!(cm_resp.status_ok);
        assert!(cm_resp.body.contains("audio/opus"));
        assert!(cm_resp.body.contains("video/x-matroska"));

        let _ = fs::remove_dir_all(&base);
    }
}
