//! Médias d'exemple fabriqués dans le navigateur : une vraie grande photo (lourde)
//! et une petite animation. Ils passent ensuite par le vrai pipeline d'allègement.

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::{Rgb, RgbImage};

/// Bruit déterministe dans [-1, 1], comme le grain d'un capteur photo.
fn bruit(x: u32, y: u32, graine: u32) -> f32 {
    let mut h = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263) ^ graine.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h & 0xffff) as f32 / 32_768.0 - 1.0
}

fn melange(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Coucher de soleil sur le lac, 2400 × 1600 px, JPEG de haute qualité (comme un téléphone).
pub fn photo_lac() -> Vec<u8> {
    let (l, h) = (2400u32, 1600u32);
    let horizon = h as f32 * 0.58;
    let (sx, sy, rayon) = (l as f32 * 0.66, h as f32 * 0.47, l as f32 * 0.045);
    let haut = [38.0, 46.0, 96.0];
    let milieu = [196.0, 104.0, 120.0];
    let bas = [250.0, 176.0, 92.0];
    let montagne = |x: f32| -> f32 {
        horizon
            - h as f32
                * (0.07 + 0.045 * (x * 0.0031).sin() + 0.03 * (x * 0.0093 + 1.3).sin() + 0.012 * (x * 0.031).sin())
    };
    let ciel = |y: f32| -> [f32; 3] {
        let t = (y / horizon).clamp(0.0, 1.0);
        if t < 0.6 {
            melange(haut, milieu, t / 0.6)
        } else {
            melange(milieu, bas, (t - 0.6) / 0.4)
        }
    };
    let image = RgbImage::from_fn(l, h, |x, y| {
        let (xf, yf) = (x as f32, y as f32);
        let mut c = if yf < horizon {
            let mut c = ciel(yf);
            let d = ((xf - sx).powi(2) + (yf - sy).powi(2)).sqrt();
            if d < rayon {
                c = [255.0, 236.0, 190.0];
            } else {
                let lueur = (1.0 - (d - rayon) / (l as f32 * 0.35)).max(0.0).powi(2);
                c = melange(c, [255.0, 214.0, 150.0], lueur * 0.8);
            }
            let crete = montagne(xf);
            if yf > crete {
                let brume = ((yf - crete) / (horizon - crete)).clamp(0.0, 1.0);
                c = melange([58.0, 52.0, 92.0], [104.0, 84.0, 118.0], brume);
            }
            c
        } else {
            // Le lac reflète le ciel, avec des rides et une colonne de lumière sous le soleil.
            let miroir = horizon - (yf - horizon) * 0.9;
            let mut c = melange(
                ciel(miroir.max(0.0)),
                [30.0, 40.0, 70.0],
                0.35 + 0.4 * (yf - horizon) / (h as f32 - horizon),
            );
            let ride = ((yf * 0.42 + (xf * 0.012).sin() * 3.0).sin() * 0.5 + 0.5) * ((yf - horizon) / 300.0).min(1.0);
            c = melange(c, [20.0, 26.0, 52.0], ride * 0.25);
            let colonne = (1.0 - ((xf - sx).abs() / (rayon * (1.2 + (yf - horizon) / 220.0)))).max(0.0);
            let scintille = ((xf * 0.9 + yf * 1.7).sin() * (yf * 0.6).cos()).max(0.0);
            c = melange(c, [255.0, 220.0, 160.0], colonne * scintille * 0.9);
            c
        };
        let grain = bruit(x, y, 7) * 7.0;
        for v in c.iter_mut() {
            *v = (*v + grain).clamp(0.0, 255.0);
        }
        Rgb([c[0] as u8, c[1] as u8, c[2] as u8])
    });
    let mut sortie = Vec::new();
    JpegEncoder::new_with_quality(&mut Cursor::new(&mut sortie), 95)
        .encode_image(&image)
        .expect("encodage JPEG");
    sortie
}

/// Une feuille de tilleul qui tombe en se balançant : 48 images, 400 × 300 px, 40 ms par image.
pub fn gif_feuille() -> Vec<u8> {
    let (l, h) = (400u16, 300u16);
    // Palette : 8 bleus de ciel, 4 verts de feuille, 2 bruns pour la tige, blanc.
    let mut palette = Vec::new();
    for i in 0..8 {
        let t = i as f32 / 7.0;
        palette.extend_from_slice(&[
            (170.0 + 60.0 * t) as u8,
            (205.0 + 35.0 * t) as u8,
            (235.0 + 15.0 * t) as u8,
        ]);
    }
    palette.extend_from_slice(&[64, 112, 36, 98, 150, 52, 140, 186, 76, 186, 214, 110]);
    palette.extend_from_slice(&[110, 78, 42, 150, 110, 64, 255, 255, 255, 230, 200, 80]);
    let mut sortie = Vec::new();
    {
        let mut encodeur = gif::Encoder::new(&mut sortie, l, h, &palette).expect("gif");
        encodeur.set_repeat(gif::Repeat::Infinite).expect("gif");
        for image in 0..48u32 {
            let t = image as f32 / 48.0;
            let cx = l as f32 * 0.5 + (t * std::f32::consts::TAU * 1.5).sin() * 110.0;
            let cy = -40.0 + t * (h as f32 + 80.0);
            let angle = (t * std::f32::consts::TAU * 1.5).cos() * 0.8;
            let (sa, ca) = angle.sin_cos();
            let mut pixels = vec![0u8; l as usize * h as usize];
            for y in 0..h as u32 {
                for x in 0..l as u32 {
                    // Ciel en bandes nettes : un GIF compresse mal le bruit.
                    let mut indice = ((y as f32 / h as f32) * 7.99) as u8;
                    let (dx, dy) = (x as f32 - cx, y as f32 - cy);
                    let (u, v) = (dx * ca + dy * sa, -dx * sa + dy * ca);
                    // Feuille en cœur : deux lobes et une pointe.
                    let coeur = ((u / 34.0).powi(2) + ((v - (u.abs() * 0.55)) / 30.0).powi(2)) < 1.0 && v > -26.0;
                    if coeur {
                        let nervure = u.abs() < 1.6 || ((v - u.abs() * 0.8) % 12.0).abs() < 1.2;
                        indice = if nervure {
                            11
                        } else if u < 0.0 {
                            9
                        } else {
                            10
                        };
                    } else if u.abs() < 1.8 && v < -24.0 && v > -46.0 {
                        indice = 12;
                    }
                    pixels[(y * l as u32 + x) as usize] = indice;
                }
            }
            let mut cadre = gif::Frame::default();
            cadre.width = l;
            cadre.height = h;
            cadre.delay = 4;
            cadre.buffer = std::borrow::Cow::Owned(pixels);
            encodeur.write_frame(&cadre).expect("gif");
        }
    }
    sortie
}
