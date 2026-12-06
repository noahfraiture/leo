//! Fixture lookup, camera launch arguments and HTTP readiness shared by integration tests.

use std::{
    io::{self, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

pub fn fixture(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(name);
    assert!(path.is_file(), "missing E2E fixture: {}", path.display());
    path
}

/// Choose distinct loopback ports for the fixture's HTTP and RTSP listeners.
pub fn reserve_addresses() -> (SocketAddr, SocketAddr) {
    let http = TcpListener::bind(("127.0.0.1", 0)).expect("reserve camera HTTP port");
    let rtsp = TcpListener::bind(("127.0.0.1", 0)).expect("reserve camera RTSP port");
    let http_address = http.local_addr().expect("read camera HTTP address");
    let rtsp_address = rtsp.local_addr().expect("read camera RTSP address");
    assert_ne!(http_address.port(), rtsp_address.port());
    (http_address, rtsp_address)
}

/// Build the camera command so each harness can configure its environment and supervise it.
pub fn camera_command(http: SocketAddr, rtsp: SocketAddr, fixture: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_camera"));
    command
        .arg("--address")
        .arg(http.to_string())
        .arg("--rtsp-address")
        .arg(rtsp.to_string())
        .arg("--video")
        .arg(fixture);
    command
}

pub fn health_is_ok(address: SocketAddr) -> io::Result<bool> {
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(250))?;
    stream.set_read_timeout(Some(Duration::from_millis(500)))?;
    stream.set_write_timeout(Some(Duration::from_millis(500)))?;
    write!(
        stream,
        "GET /health HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
    )?;
    let mut response = [0; 64];
    let length = stream.read(&mut response)?;
    Ok(response[..length].starts_with(b"HTTP/1.1 200")
        || response[..length].starts_with(b"HTTP/1.0 200"))
}
