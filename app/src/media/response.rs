use super::MediaRegistry;
use dioxus::desktop::wry::http::{Request, Response, StatusCode};
use std::io::{Read, Seek, SeekFrom};

// WebKit seeks through byte ranges. Cap a single buffer while allowing long demonstrations.
const MAX_RANGE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_FULL_READ: u64 = 64 * 1024 * 1024;

/// Serves a registered MP4, honoring byte ranges used by WebKit for metadata reads and seeking.
pub fn respond(registry: &MediaRegistry, request: Request<Vec<u8>>) -> Response<Vec<u8>> {
    let id = request
        .uri()
        .path()
        .strip_prefix("/leo-media/")
        .unwrap_or("");
    let Some(asset) = registry.lookup(id) else {
        return empty(StatusCode::NOT_FOUND);
    };
    if request.method() != "GET" && request.method() != "HEAD" {
        return empty(StatusCode::METHOD_NOT_ALLOWED);
    }
    let Ok(mut file) = asset.open() else {
        return empty(StatusCode::NOT_FOUND);
    };
    let len = asset.byte_length();
    if len == 0 {
        return empty(StatusCode::PAYLOAD_TOO_LARGE);
    }
    let range = request.headers().get("range").and_then(|v| v.to_str().ok());
    let head = request.method() == "HEAD";
    let (start, end) = if let Some(range) = range {
        match parse_range(range, len) {
            Some((start, end)) => (start, end.min(start.saturating_add(MAX_RANGE_BYTES - 1))),
            None => {
                return Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header("Content-Range", format!("bytes */{len}"))
                    .body(vec![])
                    .unwrap();
            }
        }
    } else {
        if !head && len > MAX_FULL_READ {
            return Response::builder()
                .status(StatusCode::PAYLOAD_TOO_LARGE)
                .header("Accept-Ranges", "bytes")
                .body(Vec::new())
                .unwrap();
        }
        (0, len - 1)
    };
    let mut builder = Response::builder()
        .status(if range.is_some() {
            StatusCode::PARTIAL_CONTENT
        } else {
            StatusCode::OK
        })
        .header("Content-Type", "video/mp4")
        .header("Accept-Ranges", "bytes")
        .header("Cache-Control", "no-store")
        .header("Content-Length", end - start + 1)
        .header("Access-Control-Allow-Origin", "*");
    if range.is_some() {
        builder = builder.header("Content-Range", format!("bytes {start}-{end}/{len}"));
    }
    let mut bytes = Vec::new();
    if !head
        && (file.seek(SeekFrom::Start(start)).is_err()
            || (&mut file)
                .take(end - start + 1)
                .read_to_end(&mut bytes)
                .is_err()
            || bytes.len() as u64 != end - start + 1)
    {
        return empty(StatusCode::INTERNAL_SERVER_ERROR);
    }
    if asset.check_reader(&file).is_err() {
        return empty(StatusCode::NOT_FOUND);
    }
    builder.body(bytes).unwrap()
}
fn empty(status: StatusCode) -> Response<Vec<u8>> {
    Response::builder().status(status).body(vec![]).unwrap()
}
fn parse_range(value: &str, len: u64) -> Option<(u64, u64)> {
    let value = value.strip_prefix("bytes=")?;
    if value.contains(',') {
        return None;
    }
    let (start, end) = value.split_once('-')?;
    if start.is_empty() {
        let suffix = end.parse::<u64>().ok()?;
        return (suffix > 0).then_some((len.saturating_sub(suffix), len - 1));
    }
    let start = start.parse::<u64>().ok()?;
    let end = if end.is_empty() {
        len - 1
    } else {
        end.parse::<u64>().ok()?.min(len - 1)
    };
    (start < len && start <= end).then_some((start, end))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn media() -> (tempfile::TempDir, MediaRegistry, String) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("clip.mp4");
        std::fs::write(&file, b"0123456789").unwrap();
        let registry = MediaRegistry::default();
        let url = registry
            .register(backend::MediaFile::inspect(&file).unwrap())
            .unwrap();
        (dir, registry, url)
    }
    #[test]
    fn serves_requested_bytes_of_registered_media() {
        let (_dir, registry, url) = media();
        let response = respond(
            &registry,
            Request::builder()
                .uri(&url)
                .header("Range", "bytes=4-7")
                .body(vec![])
                .unwrap(),
        );
        assert_eq!(response.status(), 206);
        assert_eq!(response.headers()["content-range"], "bytes 4-7/10");
        assert_eq!(response.body(), b"4567");
    }

    #[test]
    fn replacing_or_editing_media_invalidates_old_range_urls() {
        let (dir, registry, url) = media();
        let path = dir.path().join("clip.mp4");
        let get = |url: &str| {
            respond(
                &registry,
                Request::builder()
                    .uri(url)
                    .header("Range", "bytes=0-1")
                    .body(vec![])
                    .unwrap(),
            )
        };
        let register = || {
            registry
                .register(backend::MediaFile::inspect(&path).unwrap())
                .unwrap()
        };
        let replacement = dir.path().join("replacement");
        std::fs::write(&replacement, b"abcdefghij").unwrap();
        std::fs::rename(&replacement, &path).unwrap();
        assert_eq!(get(&url).status(), 404);
        let next_url = register();
        assert_ne!(url, next_url);
        assert_eq!(get(&next_url).body(), b"ab");

        // A writer can preserve file size and modification time. Unix change time still advances.
        let original_time = path.metadata().unwrap().modified().unwrap();
        std::fs::write(&path, b"zyxwvutsrq").unwrap();
        std::fs::File::open(&path)
            .unwrap()
            .set_modified(original_time)
            .unwrap();
        assert_eq!(get(&next_url).status(), 404);
        assert_eq!(get(&register()).body(), b"zy");
    }
    #[test]
    fn large_demonstrations_can_seek_to_the_end_and_bound_a_full_range_read() {
        let (dir, registry, _) = media();
        let len = 128 * 1024 * 1024;
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(dir.path().join("clip.mp4"))
            .unwrap();
        file.set_len(len).unwrap();
        let url = registry
            .register(backend::MediaFile::inspect(&dir.path().join("clip.mp4")).unwrap())
            .unwrap();
        let fetch = |range: &str| {
            respond(
                &registry,
                Request::builder()
                    .uri(&url)
                    .header("Range", range)
                    .body(vec![])
                    .unwrap(),
            )
        };
        let first = fetch("bytes=0-");
        assert_eq!(first.status(), 206);
        assert_eq!(first.body().len() as u64, MAX_RANGE_BYTES);
        assert_eq!(
            first.headers()["content-range"],
            format!("bytes 0-{}/{len}", MAX_RANGE_BYTES - 1).as_str()
        );
        let last = fetch("bytes=-2");
        assert_eq!(last.body(), &[0, 0]);
        assert_eq!(
            last.headers()["content-range"],
            format!("bytes {}-{}/{len}", len - 2, len - 1).as_str()
        );
    }
    #[test]
    fn unknown_ids_cannot_open_arbitrary_paths() {
        let response = respond(
            &MediaRegistry::default(),
            Request::builder()
                .uri("/leo-media/../../settings.json")
                .body(vec![])
                .unwrap(),
        );
        assert_eq!(response.status(), 404);
    }
    #[test]
    fn head_returns_metadata_without_a_body() {
        let (_dir, registry, url) = media();
        let response = respond(
            &registry,
            Request::builder()
                .method("HEAD")
                .uri(&url)
                .body(vec![])
                .unwrap(),
        );
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers()["content-length"], "10");
        assert_eq!(response.headers()["accept-ranges"], "bytes");
        assert!(response.body().is_empty());
    }
    #[test]
    fn range_boundaries_and_suffixes() {
        for (input, expected) in [
            ("bytes=-2", Some((8, 9))),
            ("bytes=10-", None),
            ("bytes=0-2,5-7", None),
            ("bytes=7-", Some((7, 9))),
            ("bytes=7-100", Some((7, 9))),
            ("bytes=-0", None),
            ("bytes=8-7", None),
        ] {
            assert_eq!(parse_range(input, 10), expected, "{input}");
        }
    }
}
