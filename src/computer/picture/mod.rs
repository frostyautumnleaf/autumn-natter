//! Pictures of the screens: for reading what is drawn, and for the rare look the model asks for.

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(windows)]
pub mod windows;

use super::geometry::Rect;
use image::RgbaImage;

/// A picture and the part of the desktop it shows.
#[derive(Clone)]
pub struct Picture {
    pub image: RgbaImage,
    pub area: Rect,
}

impl Picture {
    /// Pixels to one unit of the desktop.
    pub fn scale(&self) -> f64 {
        if self.area.w > 0.0 {
            f64::from(self.image.width()) / self.area.w
        } else {
            1.0
        }
    }

    /// From the desktop into the picture.
    pub fn pixels(&self, at: &Rect) -> Rect {
        at.shift(-self.area.x, -self.area.y).scale(self.scale())
    }

    /// And back.
    pub fn desktop(&self, at: &Rect) -> Rect {
        at.scale(1.0 / self.scale()).shift(self.area.x, self.area.y)
    }

    /// A part of it, cut to what the picture shows.
    pub fn cut(&self, part: &Rect) -> Option<Picture> {
        let whole = Rect::new(0.0, 0.0, f64::from(self.image.width()), f64::from(self.image.height()));
        let p = self.pixels(part).cut(&whole)?;
        let (x, y) = (p.x.round() as u32, p.y.round() as u32);
        let (w, h) = ((p.w.round() as u32).min(self.image.width() - x), (p.h.round() as u32).min(self.image.height() - y));
        if w == 0 || h == 0 {
            return None;
        }
        let image = image::imageops::crop_imm(&self.image, x, y, w, h).to_image();
        let area = self.desktop(&Rect::new(f64::from(x), f64::from(y), f64::from(w), f64::from(h)));
        Some(Picture { image, area })
    }
}

/// One picture of a part of the desktop that can lie on several screens with different scales. The
/// sharpest of them decides how large it is; nothing is shown where there is no screen.
pub fn join(parts: &[Picture], area: &Rect) -> Option<Picture> {
    let touched: Vec<Picture> = parts.iter().filter_map(|p| p.cut(area)).collect();
    if touched.len() == 1 && touched[0].area.share_in(area) > 0.0 && area.share_in(&touched[0].area.grow(1.0)) > 0.999 {
        return touched.into_iter().next();
    }
    let scale = touched.iter().map(Picture::scale).fold(0.0, f64::max);
    if scale <= 0.0 {
        return None;
    }
    let around = touched.iter().fold(Rect::default(), |all, p| all.join(&p.area));
    let (w, h) = ((around.w * scale).round() as u32, (around.h * scale).round() as u32);
    let mut whole = RgbaImage::from_pixel(w.max(1), h.max(1), image::Rgba([0, 0, 0, 255]));
    for part in touched {
        let (pw, ph) = ((part.area.w * scale).round().max(1.0) as u32, (part.area.h * scale).round().max(1.0) as u32);
        let image = if part.image.dimensions() == (pw, ph) {
            part.image
        } else {
            image::imageops::resize(&part.image, pw, ph, image::imageops::FilterType::Triangle)
        };
        let (x, y) = (((part.area.x - around.x) * scale).round() as i64, ((part.area.y - around.y) * scale).round() as i64);
        image::imageops::replace(&mut whole, &image, x, y);
    }
    Some(Picture { image: whole, area: around })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(w: u32, h: u32, colour: u8, area: Rect) -> Picture {
        Picture { image: RgbaImage::from_pixel(w, h, image::Rgba([colour, 0, 0, 255])), area }
    }

    #[test]
    fn a_window_over_two_screens_is_one_picture() {
        let left = plain(100, 100, 50, Rect::new(-100.0, 0.0, 100.0, 100.0));
        let right = plain(200, 200, 90, Rect::new(0.0, 0.0, 100.0, 100.0));
        let window = Rect::new(-20.0, 10.0, 40.0, 20.0);
        let whole = join(&[left.clone(), right.clone()], &window).unwrap();
        assert_eq!(whole.image.dimensions(), (80, 40));
        assert_eq!(whole.scale(), 2.0);
        assert_eq!(whole.image.get_pixel(10, 10)[0], 50);
        assert_eq!(whole.image.get_pixel(70, 10)[0], 90);
        let one = join(&[left, right], &Rect::new(10.0, 10.0, 20.0, 20.0)).unwrap();
        assert_eq!((one.image.dimensions(), one.area), ((40, 40), Rect::new(10.0, 10.0, 20.0, 20.0)));
    }

    #[test]
    fn places_go_into_the_picture_and_back() {
        let p = plain(300, 150, 1, Rect::new(1920.0, -200.0, 200.0, 100.0));
        let at = Rect::new(1930.0, -190.0, 20.0, 10.0);
        assert_eq!(p.pixels(&at), Rect::new(15.0, 15.0, 30.0, 15.0));
        assert_eq!(p.desktop(&p.pixels(&at)), at);
    }
}
