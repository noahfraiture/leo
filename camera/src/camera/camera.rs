use crate::camera::Error;

/// VAPIX state owned by a single fixture camera.
#[derive(Clone)]
pub struct Camera {
    /// VAPIX zoom position, from 1 (wide) to 9999 (tele).
    pub zoom: tokio::sync::watch::Sender<i32>,
}

impl Camera {
    pub fn new() -> Self {
        Self {
            zoom: tokio::sync::watch::Sender::new(1),
        }
    }

    pub fn validate_channel(channel: u8) -> Result<(), Error> {
        if channel != 1 {
            return Err(Error::UnsupportedChannel);
        }
        Ok(())
    }

    /// Move the fixture lens within its simulated wide and tele limits.
    pub fn relative_zoom(&self, offset: i32) -> Result<(), Error> {
        if !(-9999..=9999).contains(&offset) {
            return Err(Error::ZoomOutOfRange);
        }
        self.zoom
            .send_modify(|position| *position = (*position + offset).clamp(1, 9999));
        Ok(())
    }

    pub fn pan(&self, channel: u8, offset: f64) -> Result<(), Error> {
        Self::validate_channel(channel)?;
        if !(-360.0..=360.0).contains(&offset) {
            return Err(Error::PanOutOfRange);
        }
        Ok(())
    }

    pub fn tilt(&self, channel: u8, offset: f64) -> Result<(), Error> {
        Self::validate_channel(channel)?;
        if !(-360.0..=360.0).contains(&offset) {
            return Err(Error::PanOutOfRange);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Camera, Error};

    #[test]
    fn relative_zoom_clamps_position_and_rejects_out_of_range_offsets() {
        let camera = Camera::new();
        camera.relative_zoom(9999).unwrap();
        assert_eq!(*camera.zoom.borrow(), 9999);
        assert_eq!(camera.relative_zoom(-10000), Err(Error::ZoomOutOfRange));
        assert_eq!(*camera.zoom.borrow(), 9999);
        camera.relative_zoom(-9999).unwrap();
        assert_eq!(*camera.zoom.borrow(), 1);
    }

    #[test]
    fn pan_validates_capabilities() {
        assert_eq!(Camera::new().pan(1, 0.0), Ok(()));
        assert_eq!(Camera::new().pan(2, 0.0), Err(Error::UnsupportedChannel));

        for offset in [-361.0, 361.0, f64::NAN, f64::NEG_INFINITY, f64::INFINITY] {
            assert_eq!(Camera::new().pan(1, offset), Err(Error::PanOutOfRange));
        }
    }
}
