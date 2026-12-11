//! Approximate location: a 5-character geohash corresponds to a
//! cell of about 4.9 × 4.9 km. Only this cell is shared, never the GPS position.

use crate::{Erreur, Resultat};

const ALPHABET: &[u8; 32] = b"0123456789bcdefghjkmnpqrstuvwxyz";

/// Precision used by the network (≈ 5 km).
pub const PRECISION_ZONE: usize = 5;

/// Encodes a position as a geohash of `precision` characters.
pub fn encoder(lat: f64, lon: f64, precision: usize) -> Resultat<String> {
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) || precision == 0 {
        return Err(Erreur::CoordonneesInvalides);
    }
    let (mut lat_min, mut lat_max) = (-90.0, 90.0);
    let (mut lon_min, mut lon_max) = (-180.0, 180.0);
    let mut resultat = String::with_capacity(precision);
    let mut bit_longitude = true;
    let (mut valeur, mut bits) = (0usize, 0);
    while resultat.len() < precision {
        if bit_longitude {
            let milieu = (lon_min + lon_max) / 2.0;
            if lon >= milieu {
                valeur = (valeur << 1) | 1;
                lon_min = milieu;
            } else {
                valeur <<= 1;
                lon_max = milieu;
            }
        } else {
            let milieu = (lat_min + lat_max) / 2.0;
            if lat >= milieu {
                valeur = (valeur << 1) | 1;
                lat_min = milieu;
            } else {
                valeur <<= 1;
                lat_max = milieu;
            }
        }
        bit_longitude = !bit_longitude;
        bits += 1;
        if bits == 5 {
            resultat.push(ALPHABET[valeur] as char);
            valeur = 0;
            bits = 0;
        }
    }
    Ok(resultat)
}

/// Zone of about 5 km around a position.
pub fn zone(lat: f64, lon: f64) -> Resultat<String> {
    encoder(lat, lon, PRECISION_ZONE)
}

/// Checks that a string is a valid zone geohash.
pub fn zone_valide(zone: &str) -> bool {
    zone.len() == PRECISION_ZONE && zone.bytes().all(|c| ALPHABET.contains(&c))
}

/// Centre of a geohash cell (latitude, longitude).
pub fn centre(code: &str) -> Option<(f64, f64)> {
    let (mut lat, mut lon) = ((-90.0f64, 90.0f64), (-180.0f64, 180.0f64));
    let mut bit_longitude = true;
    for c in code.bytes() {
        let valeur = ALPHABET.iter().position(|&a| a == c)?;
        for decalage in (0..5).rev() {
            let bit = (valeur >> decalage) & 1 == 1;
            let intervalle = if bit_longitude { &mut lon } else { &mut lat };
            let milieu = (intervalle.0 + intervalle.1) / 2.0;
            if bit {
                intervalle.0 = milieu;
            } else {
                intervalle.1 = milieu;
            }
            bit_longitude = !bit_longitude;
        }
    }
    Some(((lat.0 + lat.1) / 2.0, (lon.0 + lon.1) / 2.0))
}

/// Approximate distance between two zones, in kilometres (cell centres).
/// With cells of about 5 km, the precision is a few kilometres: this is intentional.
pub fn distance_km(zone_a: &str, zone_b: &str) -> Option<f64> {
    if zone_a == zone_b {
        return Some(0.0);
    }
    let ((la1, lo1), (la2, lo2)) = (centre(zone_a)?, centre(zone_b)?);
    let (p1, p2) = (la1.to_radians(), la2.to_radians());
    let (dp, dl) = ((la2 - la1).to_radians(), (lo2 - lo1).to_radians());
    let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    Some(6371.0 * 2.0 * a.sqrt().asin())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exemple_de_reference() {
        // Classic example (Jutland, Denmark): u4pruydqqvj
        assert_eq!(encoder(57.64911, 10.40744, 11).unwrap(), "u4pruydqqvj");
        assert_eq!(zone(57.64911, 10.40744).unwrap(), "u4pru");
    }

    #[test]
    fn distances_dans_la_region() {
        let lausanne = zone(46.5197, 6.6323).unwrap();
        let morges = zone(46.5110, 6.4980).unwrap();
        let vevey = zone(46.4620, 6.8430).unwrap();
        let d_morges = distance_km(&lausanne, &morges).unwrap();
        let d_vevey = distance_km(&lausanne, &vevey).unwrap();
        assert!((6.0..16.0).contains(&d_morges), "{d_morges}");
        assert!((12.0..24.0).contains(&d_vevey), "{d_vevey}");
        assert_eq!(distance_km(&lausanne, &lausanne), Some(0.0));
    }

    #[test]
    fn coordonnees_hors_limites() {
        assert!(zone(91.0, 0.0).is_err());
    }
}
