use std::{
    fmt::Write as _,
    io::Write as _,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4},
    path::Path,
};

use tempfile::NamedTempFile;

use super::{CameraSource, Error};

/// Loopback listeners for WebRTC signaling and media. A zero port requests an available port.
#[derive(Clone, Copy)]
pub struct PreviewAddresses {
    pub http: SocketAddr,
    pub udp: SocketAddr,
}

impl PreviewAddresses {
    pub const DESKTOP: Self = Self::loopback(8889, 8189);

    pub const fn loopback(http: u16, udp: u16) -> Self {
        Self {
            http: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, http)),
            udp: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, udp)),
        }
    }
}

pub(crate) struct ConfigFile(NamedTempFile);

impl ConfigFile {
    pub(crate) fn create(
        sources: &[CameraSource],
        access_password: &str,
        addresses: PreviewAddresses,
    ) -> Result<Self, Error> {
        let contents = render(sources, access_password, addresses)?;
        let mut file = NamedTempFile::new().map_err(Error::CreateConfig)?;
        file.write_all(contents.as_bytes())
            .and_then(|()| file.flush())
            .map_err(Error::WriteConfig)?;
        Ok(Self(file))
    }

    pub(crate) fn path(&self) -> &Path {
        self.0.path()
    }
}

fn render(
    sources: &[CameraSource],
    access_password: &str,
    addresses: PreviewAddresses,
) -> Result<String, Error> {
    let mut contents = format!(
        concat!(
            "logDestinations: [stdout]\n",
            "api: false\n",
            "metrics: false\n",
            "pprof: false\n",
            "playback: false\n",
            "rtsp: false\n",
            "rtmp: false\n",
            "hls: false\n",
            "webrtc: true\n",
            "webrtcAddress: {}\n",
            "webrtcAllowOrigins: ['*']\n",
            "webrtcLocalUDPAddress: {}\n",
            "webrtcLocalTCPAddress: ''\n",
            "webrtcIPsFromInterfaces: false\n",
            "webrtcAdditionalHosts: [127.0.0.1]\n",
            "srt: false\n",
            "authInternalUsers:\n",
            "  - user: leo-preview\n",
        ),
        addresses.http, addresses.udp
    );
    writeln!(
        contents,
        "    pass: {}",
        serde_json::to_string(access_password)?
    )
    .expect("writing to a String cannot fail");
    contents.push_str(concat!(
        "    ips: [127.0.0.1, '::1']\n",
        "    permissions:\n",
    ));

    for index in 0..sources.len() {
        write!(
            contents,
            "      - action: read\n        path: camera-{index}\n"
        )
        .expect("writing to a String cannot fail");
    }

    contents.push_str("paths:\n");
    for (index, source) in sources.iter().enumerate() {
        let source = serde_json::to_string(&source.rtsp_url)?;
        write!(
            contents,
            concat!(
                "  camera-{index}:\n",
                "    source: {source}\n",
                "    sourceOnDemand: true\n",
                "    sourceOnDemandStartTimeout: 10s\n",
                "    sourceOnDemandCloseAfter: 10s\n",
                "    rtspTransport: tcp\n",
                "    record: false\n",
            ),
            index = index,
            source = source,
        )
        .expect("writing to a String cannot fail");
    }

    Ok(contents)
}

#[cfg(test)]
#[path = "tests/config.rs"]
mod tests;
