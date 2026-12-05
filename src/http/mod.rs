use crate::dlna::didl::encode_path_segment;
use crate::dlna::net::{LanInterface, pick_ip_for_peer, resolve_base_url};
use crate::dlna::soap::{handle_connection_manager, handle_content_directory};
use crate::dlna::xml::{CONNECTION_MANAGER_SCPD, CONTENT_DIRECTORY_SCPD, device_description_xml};
use crate::library::MediaLibrary;
use crate::library::mime::dlna_content_features;
use crate::state::Telemetry;
use axum::Router;
use axum::body::Body;
use axum::extract::{ConnectInfo, Path, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use http_body::{Body as HttpBody, Frame, SizeHint};
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Arc, RwLock};
use std::task::{Context, Poll};
use tower::ServiceExt;
use tower_http::services::ServeFile;

pub const APP_ICON_PNG: &[u8] = include_bytes!("../../assets/icon.png");
const ICON_120_PNG: &[u8] = include_bytes!("../../assets/icon-120.png");
const ICON_48_PNG: &[u8] = include_bytes!("../../assets/icon-48.png");

pub struct HttpAppState {
    pub server_name: String,
    pub server_uuid: String,
    pub port: u16,
    pub interfaces: Vec<LanInterface>,
    pub library: Arc<RwLock<MediaLibrary>>,
    pub telemetry: Arc<Telemetry>,
}

pub fn build_router(state: Arc<HttpAppState>) -> Router {
    Router::new()
        .route("/device.xml", get(get_device_xml))
        .route(
            "/scpd/ContentDirectory.xml",
            get(get_content_directory_scpd),
        )
        .route(
            "/scpd/ConnectionManager.xml",
            get(get_connection_manager_scpd),
        )
        .route("/icon.png", get(get_icon_png))
        .route("/icon-120.png", get(get_icon_120_png))
        .route("/icon-48.png", get(get_icon_48_png))
        .route("/ctl/ContentDirectory", post(post_content_directory))
        .route("/ctl/ConnectionManager", post(post_connection_manager))
        .route("/evt/ContentDirectory", axum::routing::any(ok_empty))
        .route("/evt/ConnectionManager", axum::routing::any(ok_empty))
        .route("/media/{id}/{filename}", get(serve_media).head(serve_media))
        .route(
            "/sub/{id}/{filename}",
            get(serve_subtitle).head(serve_subtitle),
        )
        .with_state(state)
}

async fn ok_empty() -> StatusCode {
    StatusCode::OK
}

async fn get_icon_png() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "image/png")], APP_ICON_PNG)
}

async fn get_icon_120_png() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "image/png")], ICON_120_PNG)
}

async fn get_icon_48_png() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "image/png")], ICON_48_PNG)
}

async fn get_content_directory_scpd() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/xml; charset=\"utf-8\"")],
        CONTENT_DIRECTORY_SCPD,
    )
}

async fn get_connection_manager_scpd() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/xml; charset=\"utf-8\"")],
        CONNECTION_MANAGER_SCPD,
    )
}

async fn get_device_xml(
    State(state): State<Arc<HttpAppState>>,
    headers: HeaderMap,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> impl IntoResponse {
    let base_url = base_url_from_headers(&state, &headers, Some(peer));
    let xml = device_description_xml(&base_url, &state.server_name, &state.server_uuid);
    ([(header::CONTENT_TYPE, "text/xml; charset=\"utf-8\"")], xml)
}

async fn post_content_directory(
    State(state): State<Arc<HttpAppState>>,
    headers: HeaderMap,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    body: String,
) -> Response {
    let base_url = base_url_from_headers(&state, &headers, Some(peer));
    let soap_action = headers.get("soapaction").and_then(|v| v.to_str().ok());

    let resp = {
        let lib = state
            .library
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        handle_content_directory(soap_action, &body, &lib, &base_url)
    };

    soap_http_response(resp.status_ok, resp.body)
}

async fn post_connection_manager(headers: HeaderMap, body: String) -> Response {
    let soap_action = headers.get("soapaction").and_then(|v| v.to_str().ok());
    let resp = handle_connection_manager(soap_action, &body);
    soap_http_response(resp.status_ok, resp.body)
}

fn soap_http_response(ok: bool, body: String) -> Response {
    let status = if ok {
        StatusCode::OK
    } else {
        StatusCode::INTERNAL_SERVER_ERROR
    };
    (
        status,
        [
            (header::CONTENT_TYPE, "text/xml; charset=\"utf-8\""),
            (HeaderName::from_static("ext"), ""),
        ],
        body,
    )
        .into_response()
}

async fn serve_media(
    State(state): State<Arc<HttpAppState>>,
    Path((id, _filename)): Path<(String, String)>,
    headers: HeaderMap,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    req: Request,
) -> Response {
    let looked_up = {
        let lib = state
            .library
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        lib.get_item(&id).map(|item| {
            (
                item.path.clone(),
                item.title.clone(),
                item.info,
                item.subtitles.first().cloned(),
            )
        })
    };

    let Some((path, title, info, primary_sub)) = looked_up else {
        return (StatusCode::NOT_FOUND, "Media item not found").into_response();
    };

    let is_head = req.method() == Method::HEAD;
    let client_ip = peer.ip().to_string();
    let base_url = base_url_from_headers(&state, &headers, Some(peer));

    let mut resp = ServeFile::new(&path)
        .oneshot(req)
        .await
        .unwrap_or_else(|inf| match inf {});

    if !resp.status().is_success() {
        return resp.map(Body::new);
    }

    let headers_mut = resp.headers_mut();
    if let Ok(val) = HeaderValue::from_str(info.mime) {
        headers_mut.insert(header::CONTENT_TYPE, val);
    }
    headers_mut.insert(
        HeaderName::from_static("transfermode.dlna.org"),
        HeaderValue::from_static("Streaming"),
    );
    if let Ok(cf) = HeaderValue::from_str(&dlna_content_features(&info)) {
        headers_mut.insert(HeaderName::from_static("contentfeatures.dlna.org"), cf);
    }

    if let Some(sub) = primary_sub {
        let sub_url = format!(
            "{}/sub/{}/{}",
            base_url.trim_end_matches('/'),
            sub.id,
            encode_path_segment(&sub.filename)
        );
        if let Ok(val) = HeaderValue::from_str(&sub_url) {
            headers_mut.insert(HeaderName::from_static("captioninfo.sec"), val);
        }
    }

    if is_head {
        return resp.map(Body::new);
    }

    let stream_id = state
        .telemetry
        .begin_stream(client_ip.clone(), title.clone());
    if should_log_stream_start(resp.status(), resp.headers()) {
        state
            .telemetry
            .log(format!("Streaming \"{title}\" -> {client_ip}"));
    }

    let telemetry = state.telemetry.clone();
    resp.map(|inner| {
        Body::new(TrackedBody {
            inner,
            stream_id,
            telemetry,
        })
    })
}

async fn serve_subtitle(
    State(state): State<Arc<HttpAppState>>,
    Path((id, _filename)): Path<(String, String)>,
    req: Request,
) -> Response {
    let looked_up = {
        let lib = state
            .library
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        lib.get_subtitle(&id).map(|s| (s.path.clone(), s.info))
    };

    let Some((path, info)) = looked_up else {
        return (StatusCode::NOT_FOUND, "Subtitle not found").into_response();
    };

    let mut resp = ServeFile::new(&path)
        .oneshot(req)
        .await
        .unwrap_or_else(|inf| match inf {});

    if resp.status().is_success() {
        let content_type = format!("{}; charset=utf-8", info.mime);
        if let Ok(val) = HeaderValue::from_str(&content_type) {
            resp.headers_mut().insert(header::CONTENT_TYPE, val);
        }
    }
    resp.map(Body::new)
}

fn should_log_stream_start(status: StatusCode, headers: &HeaderMap) -> bool {
    if status == StatusCode::OK {
        return true;
    }
    if status != StatusCode::PARTIAL_CONTENT {
        return false;
    }
    let Some(range_val) = headers
        .get(header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    let Some(rest) = range_val.strip_prefix("bytes 0-") else {
        return false;
    };
    let Some((end_str, total_str)) = rest.split_once('/') else {
        return false;
    };
    let Ok(end) = end_str.parse::<u64>() else {
        return false;
    };
    let total = total_str.parse::<u64>().ok();
    total.is_some_and(|t| end + 1 == t) || end >= 1024
}

fn base_url_from_headers(
    state: &HttpAppState,
    headers: &HeaderMap,
    peer: Option<SocketAddr>,
) -> String {
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok());
    let selected_ip = peer
        .and_then(|p| pick_ip_for_peer(p.ip(), &state.interfaces))
        .or_else(|| state.interfaces.first().map(|i| i.ip));
    let local_socket = selected_ip
        .map(|ip| SocketAddr::from((ip, state.port)))
        .unwrap_or_else(|| SocketAddr::from(([127, 0, 0, 1], state.port)));
    resolve_base_url(host, local_socket, &[], state.port)
}

struct TrackedBody<B> {
    inner: B,
    stream_id: u64,
    telemetry: Arc<Telemetry>,
}

impl<B> Drop for TrackedBody<B> {
    fn drop(&mut self) {
        self.telemetry.end_stream(self.stream_id);
    }
}

impl<B> HttpBody for TrackedBody<B>
where
    B: HttpBody + Unpin,
{
    type Data = B::Data;
    type Error = B::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        Pin::new(&mut self.inner).poll_frame(cx)
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{MediaFilters, SharedEntry};
    use crate::library::scanner::scan_library;
    use std::fs;
    use std::net::Ipv4Addr;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn http_range_streaming_and_subtitle_headers() {
        let base = std::env::temp_dir().join(format!("rustdlna_http_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();

        let video_data: Vec<u8> = (0..4096).map(|i| (i % 251) as u8).collect();
        fs::write(base.join("Demo.mp4"), &video_data).unwrap();
        fs::write(
            base.join("Demo.srt"),
            b"1\n00:00:00,000 --> 00:00:01,000\nSub\n",
        )
        .unwrap();

        let lib = scan_library(
            &[SharedEntry::Folder { path: base.clone() }],
            &MediaFilters::default(),
            0,
        );
        let item_id = lib.items.keys().next().unwrap().clone();
        let sub_id = lib.subtitles.keys().next().unwrap().clone();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();

        let state = Arc::new(HttpAppState {
            server_name: "RustDLNA Test".into(),
            server_uuid: "00000000-0000-0000-0000-000000000001".into(),
            port,
            interfaces: vec![LanInterface {
                name: "test0".into(),
                ip: Ipv4Addr::LOCALHOST,
                mask: Ipv4Addr::new(255, 0, 0, 0),
                is_virtual: false,
            }],
            library: Arc::new(RwLock::new(lib)),
            telemetry: Telemetry::new(),
        });

        let app = build_router(state.clone());
        tokio::spawn(async move {
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
            .unwrap();
        });

        // Verify Range streaming over real TCP + Axum + ServeFile
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        let raw_req = format!(
            "GET /media/{item_id}/Demo.mp4 HTTP/1.1\r\nHost: 192.168.1.5:{port}\r\nRange: bytes=100-199\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(raw_req.as_bytes()).await.unwrap();
        let mut resp_bytes = Vec::new();
        stream.read_to_end(&mut resp_bytes).await.unwrap();

        let split_idx = resp_bytes
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("HTTP headers");
        let head = String::from_utf8_lossy(&resp_bytes[..split_idx]);
        let body = &resp_bytes[split_idx + 4..];

        assert!(head.starts_with("HTTP/1.1 206 Partial Content"), "{head}");
        assert!(
            head.to_ascii_lowercase()
                .contains("content-range: bytes 100-199/4096"),
            "{head}"
        );
        assert!(
            head.to_ascii_lowercase()
                .contains("transfermode.dlna.org: streaming"),
            "{head}"
        );
        assert!(
            head.to_ascii_lowercase()
                .contains(&format!("/sub/{sub_id}/")),
            "{head}"
        );
        assert_eq!(body, &video_data[100..200]);

        // Also test subtitle endpoint
        let mut sub_stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        let sub_req = format!(
            "GET /sub/{sub_id}/Demo.srt HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        );
        sub_stream.write_all(sub_req.as_bytes()).await.unwrap();
        let mut sub_resp = Vec::new();
        sub_stream.read_to_end(&mut sub_resp).await.unwrap();
        let sub_text = String::from_utf8_lossy(&sub_resp);
        assert!(sub_text.contains("200 OK"), "{sub_text}");
        assert!(sub_text.contains("text/srt"), "{sub_text}");
        assert!(sub_text.contains("Sub"), "{sub_text}");

        // Verify /device.xml returns UPnP MediaServer description
        let mut dev_stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        let dev_req = format!(
            "GET /device.xml HTTP/1.1\r\nHost: 192.168.1.5:{port}\r\nConnection: close\r\n\r\n"
        );
        dev_stream.write_all(dev_req.as_bytes()).await.unwrap();
        let mut dev_resp = Vec::new();
        dev_stream.read_to_end(&mut dev_resp).await.unwrap();
        let dev_text = String::from_utf8_lossy(&dev_resp);
        assert!(dev_text.contains("200 OK"), "{dev_text}");
        assert!(dev_text.contains("urn:schemas-upnp-org:device:MediaServer:1"));
        assert!(dev_text.contains("RustDLNA Test"));
        assert!(dev_text.contains("/icon-120.png"));
        assert!(dev_text.contains("/icon-48.png"));

        // Verify icon endpoints serve valid PNG bytes
        for icon_path in ["/icon.png", "/icon-120.png", "/icon-48.png"] {
            let mut icon_stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            let icon_req = format!(
                "GET {icon_path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
            );
            icon_stream.write_all(icon_req.as_bytes()).await.unwrap();
            let mut icon_resp = Vec::new();
            icon_stream.read_to_end(&mut icon_resp).await.unwrap();
            let split = icon_resp
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .expect("icon headers");
            let icon_head = String::from_utf8_lossy(&icon_resp[..split]);
            let icon_body = &icon_resp[split + 4..];
            assert!(icon_head.contains("200 OK"), "{icon_head}");
            assert!(
                icon_head.to_ascii_lowercase().contains("image/png"),
                "{icon_head}"
            );
            assert!(icon_body.starts_with(b"\x89PNG\r\n\x1a\n"));
        }

        // Initial byte-0 Range request (like VLC) logs "Streaming ...", whereas 100-199 seek did not.
        assert!(state.telemetry.recent_logs().is_empty());
        let mut play_stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        let play_req = format!(
            "GET /media/{item_id}/Demo.mp4 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nRange: bytes=0-\r\nConnection: close\r\n\r\n"
        );
        play_stream.write_all(play_req.as_bytes()).await.unwrap();
        let mut play_resp = Vec::new();
        play_stream.read_to_end(&mut play_resp).await.unwrap();
        assert!(
            state
                .telemetry
                .recent_logs()
                .iter()
                .any(|l| l.message.contains("Streaming \"Demo\"")),
            "{:?}",
            state.telemetry.recent_logs()
        );

        // Deleted file on disk still returns 404 without bogus media headers
        fs::remove_file(base.join("Demo.mp4")).unwrap();
        let mut missing_stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        let missing_req = format!(
            "GET /media/{item_id}/Demo.mp4 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        );
        missing_stream
            .write_all(missing_req.as_bytes())
            .await
            .unwrap();
        let mut missing_resp = Vec::new();
        missing_stream.read_to_end(&mut missing_resp).await.unwrap();
        let missing_head = String::from_utf8_lossy(&missing_resp);
        assert!(missing_head.starts_with("HTTP/1.1 404"), "{missing_head}");
        assert!(!missing_head.contains("transfermode.dlna.org"));

        let _ = fs::remove_dir_all(&base);
    }
}
