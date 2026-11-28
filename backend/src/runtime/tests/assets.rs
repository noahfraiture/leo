use super::*;
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    thread,
};

const BUILD: ModelBuild = ModelBuild {
    repository: "fixture",
    revision: "v1",
    alias: "fixture-v1",
    weights: Asset {
        name: "weights.gguf",
        bytes: 5,
        sha256: "9372c470eeadd5ecd9c3c74c2b3cb633f8e2f2fad799250a0f70d652b6b825e4",
    },
    projector: Asset {
        name: "vision.gguf",
        bytes: 4,
        sha256: "812b9215cd2f0e7ea41f32a8416803de2bcfaed16c43ae540afc65a218a3da0e",
    },
};

/// Serve a finite set of payloads and record which files the installer actually requested.
fn serve(replies: &[&'static str]) -> (String, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let replies = replies.to_vec();
    let handle = thread::spawn(move || {
        let mut requests = Vec::new();
        for payload in replies {
            let (mut stream, _) = listener.accept().unwrap();
            let mut lines = BufReader::new(&stream).lines();
            requests.push(lines.next().unwrap().unwrap());
            for line in lines {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                payload.len()
            )
            .unwrap();
        }
        requests
    });
    (url, handle)
}

#[tokio::test]
async fn a_failed_repair_preserves_local_files_and_the_retry_fetches_only_the_damaged_asset() {
    let cache = tempfile::tempdir().unwrap();
    let original = cache.path().join("vision.gguf");
    fs::write(&original, b"oops").unwrap();
    let (url, server) = serve(&["model", "nope", "lens"]);
    assert!(matches!(
        install(cache.path(), &BUILD, &url, |_, _| {}).await,
        Err(AssetError::Integrity("vision.gguf"))
    ));
    assert_eq!(fs::read(&original).unwrap(), b"oops");
    let installed = install(cache.path(), &BUILD, &url, |_, _| {})
        .await
        .unwrap();
    assert_eq!(fs::read(installed.weights).unwrap(), b"model");
    assert_eq!(fs::read(installed.projector).unwrap(), b"lens");
    assert_eq!(
        server.join().unwrap(),
        [
            "GET /weights.gguf HTTP/1.1",
            "GET /vision.gguf HTTP/1.1",
            "GET /vision.gguf HTTP/1.1",
        ]
    );
}

#[tokio::test]
async fn verified_offline_copies_can_be_used_without_contacting_the_repository() {
    let cache = tempfile::tempdir().unwrap();
    fs::write(cache.path().join(BUILD.weights.name), b"model").unwrap();
    fs::write(cache.path().join(BUILD.projector.name), b"lens").unwrap();
    install(cache.path(), &BUILD, "offline", |_, _| {
        panic!("verified offline copies should never report a download")
    })
    .await
    .unwrap();
}

#[test]
fn a_crashed_download_can_be_retried_without_removing_user_files() {
    let cache = tempfile::tempdir().unwrap();
    fs::write(cache.path().join(STAGING_FILE), b"unfinished").unwrap();
    let other_copy = cache.path().join("my-download.partial");
    fs::write(&other_copy, b"unrelated").unwrap();
    let (_lock, missing) = inspect(cache.path(), &[BUILD.weights, BUILD.projector]).unwrap();
    assert_eq!(missing.len(), 2);
    assert!(!cache.path().join(STAGING_FILE).exists());
    assert!(other_copy.is_file());
}

#[tokio::test]
async fn simultaneous_installers_share_one_verified_pair() {
    let cache = tempfile::tempdir().unwrap();
    let (url, server) = serve(&["model", "lens"]);
    let (one, two) = tokio::join!(
        install(cache.path(), &BUILD, &url, |_, _| {}),
        install(cache.path(), &BUILD, &url, |_, _| {}),
    );
    assert_eq!(one.unwrap().projector, two.unwrap().projector);
    assert_eq!(server.join().unwrap().len(), 2);
}
