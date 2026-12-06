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

    /// Validate every requested axis before updating the simulated lens.
    pub fn move_relative(
        &self,
        pan: Option<f64>,
        tilt: Option<f64>,
        zoom: Option<i32>,
    ) -> Result<(), Error> {
        for angle in [pan, tilt].into_iter().flatten() {
            if !(-360.0..=360.0).contains(&angle) {
                return Err(Error::PanOutOfRange);
            }
        }
        if let Some(offset) = zoom {
            if !(-9999..=9999).contains(&offset) {
                return Err(Error::ZoomOutOfRange);
            }
            self.zoom
                .send_modify(|position| *position = (*position + offset).clamp(1, 9999));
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
        camera.move_relative(None, None, Some(9999)).unwrap();
        assert_eq!(*camera.zoom.borrow(), 9999);
        assert_eq!(
            camera.move_relative(None, None, Some(-10000)),
            Err(Error::ZoomOutOfRange)
        );
        assert_eq!(*camera.zoom.borrow(), 9999);
        camera.move_relative(None, None, Some(-9999)).unwrap();
        assert_eq!(*camera.zoom.borrow(), 1);
    }

    #[test]
    fn invalid_angles_leave_the_zoom_position_unchanged() {
        let camera = Camera::new();
        for angle in [-361.0, 361.0, f64::NAN, f64::NEG_INFINITY, f64::INFINITY] {
            for (pan, tilt) in [(Some(angle), None), (None, Some(angle))] {
                assert_eq!(
                    camera.move_relative(pan, tilt, Some(1000)),
                    Err(Error::PanOutOfRange)
                );
                assert_eq!(*camera.zoom.borrow(), 1);
            }
        }
    }
}
