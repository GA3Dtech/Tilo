//! Lightweight media. Every file is decoded then re-encoded:
//! - still images become JPEGs of at most 1080 px and 150 KB;
//! - animated GIFs are shrunk (320 px, 40 frames, 6 s, 500 KB at most).
//!
//! Re-encoding also strips EXIF metadata, including the GPS position
//! of photos: only the account's 5 km zone is shared.

use std::io::Cursor;

use image::codecs::gif::{GifDecoder, GifEncoder, Repeat};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{AnimationDecoder, Delay, DynamicImage, Frame, ImageDecoder, ImageFormat, ImageReader, RgbaImage};
use serde::{Deserialize, Serialize};

use crate::limites::*;
use crate::{Erreur, Resultat};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypeMedia {
    /// Still image, always JPEG.
    Image,
    /// Short animation, as a GIF, standing in for video.
    Gif,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Media {
    pub type_media: TypeMedia,
    pub largeur: u32,
    pub hauteur: u32,
    pub donnees: Vec<u8>,
}

impl std::fmt::Debug for Media {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Media({:?}, {}x{}, {} octets)",
            self.type_media,
            self.largeur,
            self.hauteur,
            self.donnees.len()
        )
    }
}

impl Media {
    pub fn mime(&self) -> &'static str {
        match self.type_media {
            TypeMedia::Image => "image/jpeg",
            TypeMedia::Gif => "image/gif",
        }
    }

    /// Checks a media item received from the network: format, size and dimensions.
    pub fn verifier(&self) -> Resultat<()> {
        let (format_attendu, max_octets, max_cote) = match self.type_media {
            TypeMedia::Image => (ImageFormat::Jpeg, IMAGE_MAX_OCTETS, IMAGE_MAX_COTE),
            TypeMedia::Gif => (ImageFormat::Gif, GIF_MAX_OCTETS, GIF_MAX_COTE),
        };
        if self.donnees.len() > max_octets {
            return Err(Erreur::MediaRefuse(format!(
                "{} octets, maximum {max_octets}",
                self.donnees.len()
            )));
        }
        let lecteur = ImageReader::new(Cursor::new(&self.donnees))
            .with_guessed_format()
            .map_err(|e| Erreur::MediaRefuse(e.to_string()))?;
        if lecteur.format() != Some(format_attendu) {
            return Err(Erreur::MediaRefuse("format inattendu".into()));
        }
        let (l, h) = lecteur.into_dimensions()?;
        if l.max(h) > max_cote || (l, h) != (self.largeur, self.hauteur) {
            return Err(Erreur::MediaRefuse(format!("dimensions {l}x{h} non conformes")));
        }
        // A received GIF is checked frame by frame too (each frame is small, so this is cheap).
        if self.type_media == TypeMedia::Gif {
            let mut n = 0;
            for image in GifDecoder::new(Cursor::new(&self.donnees))?.into_frames() {
                image?;
                n += 1;
                if n > GIF_MAX_IMAGES {
                    return Err(Erreur::MediaRefuse(format!("plus de {GIF_MAX_IMAGES} images")));
                }
            }
        }
        Ok(())
    }
}

/// Hard decoding limits (decompression bombs).
fn limites_decodage() -> image::Limits {
    let mut l = image::Limits::default();
    l.max_image_width = Some(crate::limites::DECODAGE_COTE_MAX);
    l.max_image_height = Some(crate::limites::DECODAGE_COTE_MAX);
    l.max_alloc = Some(crate::limites::DECODAGE_MEMOIRE_MAX);
    l
}

/// Prepares a file chosen by the user (JPEG, PNG, WebP or GIF).
pub fn preparer(octets: &[u8]) -> Resultat<Media> {
    if octets.len() > ENTREE_MAX_OCTETS {
        return Err(Erreur::MediaRefuse(format!(
            "fichier de {} Mo, maximum {} Mo",
            octets.len() / 1_048_576,
            ENTREE_MAX_OCTETS / 1_048_576
        )));
    }
    let mut lecteur = ImageReader::new(Cursor::new(octets))
        .with_guessed_format()
        .map_err(|e| Erreur::MediaRefuse(e.to_string()))?;
    lecteur.limits(limites_decodage());
    match lecteur.format() {
        Some(ImageFormat::Gif) => preparer_gif(octets),
        Some(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP) => {
            let mut decodeur = lecteur.into_decoder()?;
            let orientation = decodeur.orientation()?;
            let mut image = DynamicImage::from_decoder(decodeur)?;
            image.apply_orientation(orientation);
            preparer_image_fixe(image)
        }
        _ => Err(Erreur::MediaRefuse(
            "format non pris en charge (JPEG, PNG, WebP ou GIF)".into(),
        )),
    }
}

/// Shrinks then recompresses until it falls under the size limit.
/// If the minimum quality is not enough, we directly estimate the size that will fit.
fn preparer_image_fixe(image: DynamicImage) -> Resultat<Media> {
    let mut reduite = ajuster(&sur_fond_blanc(&image), IMAGE_MAX_COTE);
    loop {
        let mut qualite = IMAGE_QUALITE_DEPART;
        let mut dernier_poids = usize::MAX;
        while qualite >= IMAGE_QUALITE_MIN {
            let mut sortie = Vec::new();
            JpegEncoder::new_with_quality(&mut sortie, qualite).encode_image(&reduite)?;
            if sortie.len() <= IMAGE_MAX_OCTETS {
                return Ok(Media {
                    type_media: TypeMedia::Image,
                    largeur: reduite.width(),
                    hauteur: reduite.height(),
                    donnees: sortie,
                });
            }
            dernier_poids = sortie.len();
            // Proportional jump: no point trying every step when we are very far off.
            qualite = if dernier_poids > IMAGE_MAX_OCTETS * 2 {
                IMAGE_QUALITE_MIN.max(qualite.saturating_sub(25))
            } else {
                qualite.saturating_sub(10)
            };
            if qualite < IMAGE_QUALITE_MIN {
                break;
            }
        }
        let cote = reduite.width().max(reduite.height());
        if cote <= 240 {
            return Err(Erreur::MediaRefuse("image impossible à alléger suffisamment".into()));
        }
        // A JPEG's size roughly follows its area: we aim for 90% of the limit.
        let facteur = ((IMAGE_MAX_OCTETS as f64 * 0.9) / dernier_poids as f64)
            .sqrt()
            .clamp(0.4, 0.9);
        reduite = ajuster(&reduite, ((cote as f64 * facteur) as u32).max(240));
    }
}

/// JPEG has no transparency: the image is laid on white.
fn sur_fond_blanc(image: &DynamicImage) -> DynamicImage {
    if !image.color().has_alpha() {
        return DynamicImage::ImageRgb8(image.to_rgb8());
    }
    let rgba = image.to_rgba8();
    let rgb = image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let p = rgba.get_pixel(x, y).0;
        let a = p[3] as u16;
        let melange = |c: u8| ((c as u16 * a + 255 * (255 - a)) / 255) as u8;
        image::Rgb([melange(p[0]), melange(p[1]), melange(p[2])])
    });
    DynamicImage::ImageRgb8(rgb)
}

/// Shrinks the image so its longest side fits within `cote` (never enlarges).
fn ajuster(image: &DynamicImage, cote: u32) -> DynamicImage {
    if image.width().max(image.height()) <= cote {
        image.clone()
    } else {
        // Triangle: good quality when shrinking, much faster than Lanczos on a phone.
        image.resize(cote, cote, FilterType::Triangle)
    }
}

struct ImageAnimee {
    image: RgbaImage,
    debut_ms: u32,
}

fn preparer_gif(octets: &[u8]) -> Resultat<Media> {
    let mut decodeur = GifDecoder::new(Cursor::new(octets))?;
    decodeur.set_limits(limites_decodage())?;
    // Minimum interval between two kept frames: the 40 frames are spread over 6 s.
    let intervalle = GIF_MAX_DUREE_MS / GIF_MAX_IMAGES as u32;
    let mut gardees: Vec<ImageAnimee> = Vec::new();
    let (mut temps, mut prochaine) = (0u32, 0u32);
    for image in decodeur.into_frames() {
        if temps >= GIF_MAX_DUREE_MS || gardees.len() >= GIF_MAX_IMAGES {
            break;
        }
        let image = image?;
        let (n, d) = image.delay().numer_denom_ms();
        // Browsers treat a delay under 20 ms as 100 ms.
        let duree = if d == 0 || n / d.max(1) < 20 { 100 } else { n / d };
        if temps >= prochaine {
            // Immediate shrinking: memory stays low even for a big GIF.
            let reduite = ajuster(&DynamicImage::ImageRgba8(image.into_buffer()), GIF_MAX_COTE).to_rgba8();
            gardees.push(ImageAnimee {
                image: reduite,
                debut_ms: temps,
            });
            prochaine = temps + intervalle;
        }
        temps += duree;
    }
    let fin = temps.min(GIF_MAX_DUREE_MS);
    match gardees.len() {
        0 => Err(Erreur::MediaRefuse("GIF vide".into())),
        1 => preparer_image_fixe(DynamicImage::ImageRgba8(gardees.remove(0).image)),
        _ => encoder_gif_leger(&gardees, fin),
    }
}

/// Encodes at 320 px, then directly estimates the size that will fit under 500 KB.
/// As a last resort, keeps every other frame.
fn encoder_gif_leger(images: &[ImageAnimee], fin_ms: u32) -> Resultat<Media> {
    let tous: Vec<&ImageAnimee> = images.iter().collect();
    let une_sur_deux: Vec<&ImageAnimee> = images.iter().step_by(2).collect();
    for selection in [&tous, &une_sur_deux] {
        let mut cote = GIF_MAX_COTE;
        for _essai in 0..3 {
            let (donnees, largeur, hauteur) = encoder_gif(selection, fin_ms, cote)?;
            if donnees.len() <= GIF_MAX_OCTETS {
                return Ok(Media {
                    type_media: TypeMedia::Gif,
                    largeur,
                    hauteur,
                    donnees,
                });
            }
            if cote == GIF_COTE_MIN {
                break;
            }
            // Size follows area: we aim for 90% of the limit.
            let facteur = ((GIF_MAX_OCTETS as f64 * 0.9) / donnees.len() as f64).sqrt();
            cote = ((cote as f64 * facteur) as u32).clamp(GIF_COTE_MIN, cote - 16);
        }
    }
    Err(Erreur::MediaRefuse(
        "GIF trop lourd même réduit : essayez une animation plus courte".into(),
    ))
}

fn encoder_gif(images: &[&ImageAnimee], fin_ms: u32, cote: u32) -> Resultat<(Vec<u8>, u32, u32)> {
    let mut sortie = Vec::new();
    let (mut largeur, mut hauteur) = (0, 0);
    {
        // Speed 10: better palette, hence smaller GIFs at equal dimensions.
        let mut encodeur = GifEncoder::new_with_speed(&mut sortie, 10);
        encodeur.set_repeat(Repeat::Infinite)?;
        for (i, courante) in images.iter().enumerate() {
            let suivante = images
                .get(i + 1)
                .map(|s| s.debut_ms)
                .unwrap_or(fin_ms.max(courante.debut_ms + 100));
            let duree = (suivante - courante.debut_ms).max(20);
            let image = ajuster(&DynamicImage::ImageRgba8(courante.image.clone()), cote).to_rgba8();
            largeur = image.width();
            hauteur = image.height();
            encodeur.encode_frame(Frame::from_parts(image, 0, 0, Delay::from_numer_denom_ms(duree, 1)))?;
        }
    }
    Ok((sortie, largeur, hauteur))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Synthetic 3000 × 2000 px photo, rich in detail (hard to compress).
    fn grande_photo() -> Vec<u8> {
        let image = RgbaImage::from_fn(3000, 2000, |x, y| {
            let v = ((x * 7 + y * 13) ^ (x * y)) as u8;
            image::Rgba([v, v.wrapping_mul(3), (x / 12) as u8, 255])
        });
        let mut png = Vec::new();
        DynamicImage::ImageRgba8(image)
            .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        png
    }

    fn gif_anime(images: u32, cote: u32) -> Vec<u8> {
        let mut sortie = Vec::new();
        {
            let mut enc = GifEncoder::new_with_speed(&mut sortie, 30);
            enc.set_repeat(Repeat::Infinite).unwrap();
            for i in 0..images {
                let img = RgbaImage::from_fn(cote, cote, |x, y| {
                    image::Rgba([
                        ((x + i * 10) % 256) as u8,
                        ((y * 2) % 256) as u8,
                        (i * 5 % 256) as u8,
                        255,
                    ])
                });
                enc.encode_frame(Frame::from_parts(img, 0, 0, Delay::from_numer_denom_ms(50, 1)))
                    .unwrap();
            }
        }
        sortie
    }

    #[test]
    fn grande_photo_allegee() {
        let entree = grande_photo();
        let debut = std::time::Instant::now();
        let media = preparer(&entree).unwrap();
        eprintln!(
            "photo : {} Ko -> {:?} en {:?}",
            entree.len() / 1024,
            media,
            debut.elapsed()
        );
        assert_eq!(media.type_media, TypeMedia::Image);
        assert!(media.donnees.len() <= IMAGE_MAX_OCTETS, "{} bytes", media.donnees.len());
        assert!(media.largeur.max(media.hauteur) <= IMAGE_MAX_COTE);
        assert!(media.verifier().is_ok());
    }

    #[test]
    fn gif_long_reduit() {
        // 200 frames of 50 ms = 10 s at 600 × 600 px
        let entree = gif_anime(200, 600);
        let debut = std::time::Instant::now();
        let media = preparer(&entree).unwrap();
        eprintln!(
            "gif : {} Ko -> {:?} en {:?}",
            entree.len() / 1024,
            media,
            debut.elapsed()
        );
        assert_eq!(media.type_media, TypeMedia::Gif);
        assert!(media.donnees.len() <= GIF_MAX_OCTETS, "{} bytes", media.donnees.len());
        assert!(media.largeur <= GIF_MAX_COTE);
        assert!(media.verifier().is_ok());
        let images = GifDecoder::new(Cursor::new(&media.donnees))
            .unwrap()
            .into_frames()
            .count();
        assert!(images <= GIF_MAX_IMAGES, "{images} frames");
    }

    #[test]
    fn fichier_inconnu_refuse() {
        assert!(preparer(b"ceci n'est pas une image").is_err());
    }

    #[test]
    fn media_falsifie_refuse() {
        let mut media = preparer(&grande_photo()).unwrap();
        media.largeur += 1;
        assert!(media.verifier().is_err());
    }
}
