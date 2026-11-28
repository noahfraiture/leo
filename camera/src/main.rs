mod camera;
mod cli;
mod error;
mod http;
mod rtsp;
mod vapix;

#[tokio::main]
async fn main() -> Result<(), error::Error> {
    run(cli::parse_args()).await
}

async fn run(args: cli::Args) -> Result<(), error::Error> {
    let cli::Args {
        address,
        rtsp_address,
        video,
    } = args;

    let video = video
        .canonicalize()
        .map_err(|source| error::Error::Fixture {
            path: video,
            source,
        })?;
    if !video.is_file() {
        return Err(error::Error::FixtureNotFile(video));
    }
    let camera = camera::Camera::new();
    let shutdown = tokio::signal::ctrl_c();
    tokio::pin!(shutdown);
    let mut rtsp = tokio::select! {
        biased;
        result = &mut shutdown => return result.map_err(error::Error::ShutdownSignal),
        result = rtsp::Server::start(rtsp_address) => result?,
    };

    let mut publisher = tokio::select! {
        biased;
        result = &mut shutdown => {
            rtsp.stop().await?;
            return result.map_err(error::Error::ShutdownSignal);
        }
        result = rtsp::Publisher::start(rtsp_address, &video) => result?,
    };
    let zoom = camera.zoom.subscribe();
    let result = tokio::select! {
        biased;
        result = &mut shutdown => result.map_err(error::Error::ShutdownSignal),
        result = http::serve(camera, address) => result.map_err(|source| error::Error::Http { address, source }),
        result = publisher.run(zoom) => result.map_err(error::Error::Rtsp),
        result = rtsp.wait() => result.map_err(error::Error::Rtsp),
    };

    let stopped = publisher.stop().await;
    rtsp.stop().await?;
    stopped?;
    result
}
