//! Airport pins from OurAirports, prepared by scripts/export-airports.mjs and shared with the website.
use crate::map::World;
use std::sync::{Arc, OnceLock};

/// The zoom at which large, medium and small airports appear, as on the website.
pub const ZOOM: [f64; 3] = [6.0, 8.0, 10.0];
/// From this zoom, pins show the airport's name under its code.
pub const NAME_ZOOM: f64 = 11.0;

pub struct Airport { pub code: String, pub name: String, pub at: World, pub size: u8 }

/// Largest first. Empty until the list has been read.
#[derive(Clone, Default)]
pub struct Airports(Arc<OnceLock<Vec<Airport>>>);

impl Airports {
    /// Reads the list on another thread, so the window opens without waiting for it.
    pub fn load(wake: impl Fn() + Send + 'static) -> Self {
        let airports = Self::default();
        let list = airports.clone();
        std::thread::spawn(move || { let _ = list.0.set(read()); wake(); });
        airports
    }

    pub fn visible(&self, zoom: f64) -> impl Iterator<Item = &Airport> {
        let list = if zoom >= ZOOM[0] { self.0.get().map_or(&[][..], Vec::as_slice) } else { &[] };
        list.iter().take_while(move |airport| zoom >= ZOOM[usize::from(airport.size)])
    }
}

fn read() -> Vec<Airport> {
    type Row = (String, String, String, f64, f64, u8);
    let mut list: Vec<Airport> = [include_str!("../../assets/airports/airports.json"), include_str!("../../assets/airports/airfields.json")].iter()
        .flat_map(|file| serde_json::from_str::<Vec<Row>>(file).expect("the airport lists are valid"))
        .map(|(code, iata, name, lat, lon, size)| Airport { code: if iata.is_empty() { code } else { iata }, name, at: World::new(lat, lon), size })
        .collect();
    list.sort_by_key(|airport| airport.size);
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn airports_appear_in_steps() {
        let airports = Airports::default();
        assert_eq!(airports.visible(12.0).count(), 0);
        assert!(airports.0.set(read()).is_ok());
        let largest = |zoom| airports.visible(zoom).map(|airport| airport.size).max();
        assert_eq!([5.9, 6.0, 8.0, 10.0].map(largest), [None, Some(0), Some(1), Some(2)]);
        assert!(airports.visible(10.0).all(|airport| !airport.code.is_empty() && !airport.name.is_empty()));
        let (lat, lon) = airports.visible(6.0).find(|airport| airport.code == "LHR").unwrap().at.lat_lon();
        assert!((lat - 51.47).abs() < 0.02 && (lon + 0.46).abs() < 0.02);
    }
}
