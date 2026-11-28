use std::{io::Write, net::SocketAddr, path::Path};

use tempfile::NamedTempFile;

use crate::rtsp::Error;

/// Holds the RTSP server configuration until MediaMTX exits.
#[derive(Debug)]
pub struct ConfigFile(NamedTempFile);

impl ConfigFile {
    pub fn create(address: SocketAddr) -> Result<Self, Error> {
        let mut file = NamedTempFile::new().map_err(Error::CreateConfig)?;
        let publisher_ip = super::mediamtx::probe_address(address).ip();
        write!(
            file,
            r#"logDestinations: [stdout]
api: false
metrics: false
pprof: false
playback: false
rtsp: true
rtspAddress: "{address}"
rtspTransports: [tcp]
rtmp: false
hls: false
webrtc: false
srt: false
authInternalUsers:
  - user: any
    ips: ["{publisher_ip}"]
    permissions:
      - action: publish
        path: axis-media/media.amp
  - user: any
    permissions:
      - action: read
paths:
  axis-media/media.amp:
    overridePublisher: false
"#
        )
        .map_err(Error::WriteConfig)?;
        Ok(Self(file))
    }

    pub fn path(&self) -> &Path {
        self.0.path()
    }
}

#[cfg(test)]
mod tests {
    use super::ConfigFile;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[test]
    fn temporary_configuration_is_private_and_removed_on_drop() {
        let config = ConfigFile::create("[::1]:8554".parse().unwrap()).unwrap();
        let path = config.path().to_owned();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        drop(config);
        assert!(!path.exists());
    }
}
