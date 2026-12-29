//! The computer's location, asked from Windows only when the user presses the button.
use windows::{Devices::Geolocation::Geolocator, Foundation::TimeSpan};

const SECOND: i64 = 10_000_000;

/// Latitude and longitude. Blocks for up to 9 seconds, so call it from its own thread.
pub fn find() -> Option<(f64, f64)> {
    let request = || -> windows::core::Result<(f64, f64)> {
        let place = Geolocator::new()?.GetGeopositionAsyncWithAgeAndTimeout(TimeSpan { Duration: 300 * SECOND }, TimeSpan { Duration: 9 * SECOND })?.join()?;
        let position = place.Coordinate()?.Point()?.Position()?;
        Ok((position.Latitude, position.Longitude))
    };
    request().ok().filter(|(lat, lon)| lat.is_finite() && lon.is_finite())
}
