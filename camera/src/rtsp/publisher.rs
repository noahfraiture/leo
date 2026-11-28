//! Publishes the looping fixture through a live, centered crop filter.

use std::{io, net::SocketAddr, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, Command},
    sync::watch,
};

use super::{Error, mediamtx::probe_address};

const ZOOM_FILTER: &str = "split[video][reference];[video]crop@lens=w=iw:h=ow*ih/iw[crop];[crop][reference]scale=w=rw:h=rh,setsar=1";

/// Owns the single encoder feeding every RTSP reader of a fixture camera.
pub struct Publisher {
    child: Child,
}

impl Publisher {
    /// Wait for the first published frame before the HTTP health endpoint goes live.
    pub async fn start(address: SocketAddr, video: &Path) -> Result<Self, Error> {
        let mut child = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-nostats", "-stdin"])
            .args(["-progress", "pipe:1", "-re", "-stream_loop", "-1", "-i"])
            .arg(video)
            .args(["-map", "0:v:0", "-an", "-vf", ZOOM_FILTER])
            .args([
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-tune",
                "zerolatency",
            ])
            .args([
                "-pix_fmt",
                "yuv420p",
                "-profile:v",
                "baseline",
                "-g",
                "15",
                "-bf",
                "0",
            ])
            .args(["-rtsp_transport", "tcp", "-f", "rtsp"])
            .arg(format!(
                "rtsp://{}/axis-media/media.amp",
                probe_address(address)
            ))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let mut progress = BufReader::new(child.stdout.take().expect("piped progress"));
        tokio::time::timeout(Duration::from_secs(10), async {
            let mut line = String::new();
            loop {
                line.clear();
                if progress.read_line(&mut line).await? == 0 {
                    return Err(io::Error::other(
                        "fixture publisher stopped before first frame",
                    ));
                }
                if line
                    .strip_prefix("frame=")
                    .and_then(|v| v.trim().parse::<u64>().ok())
                    .is_some_and(|n| n > 0)
                {
                    return Ok(());
                }
            }
        })
        .await
        .map_err(|_| {
            io::Error::new(io::ErrorKind::TimedOut, "waiting for first fixture frame")
        })??;
        tokio::spawn(async move { tokio::io::copy(&mut progress, &mut tokio::io::sink()).await });
        Ok(Self { child })
    }

    /// Each command changes the crop width. Height follows the original aspect ratio.
    pub async fn run(&mut self, mut zoom: watch::Receiver<i32>) -> Result<(), Error> {
        let mut input = self.child.stdin.take().expect("piped filter control");
        loop {
            tokio::select! {
                status = self.child.wait() => return Err(Error::PublisherExit(status?)),
                changed = zoom.changed() => {
                    changed.map_err(|_| io::Error::other("zoom controls closed"))?;
                    let position = *zoom.borrow_and_update();
                    let magnification = 1.0 + f64::from(position - 1) / 3000.0;
                    // FFmpeg's stdin accepts 'c' followed by a filter command. -1 applies it immediately.
                    let command = format!("ccrop@lens -1 w iw/{magnification:.6}\n");
                    input.write_all(command.as_bytes()).await?;
                }
            }
        }
    }

    pub async fn stop(mut self) -> Result<(), Error> {
        self.child.kill().await?;
        Ok(())
    }
}
