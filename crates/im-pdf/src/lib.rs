//! Pages of a PDF as pictures, and what is written on them. Documents come from strangers, so the application never
//! does this itself: see `main.rs`, which does it in a process of its own.

pub mod jail;
mod words;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::{DecryptionError, LoadPdfError, Pdf};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};

pub use words::Word;

/// More of them are not told.
pub const MOST_PAGES: usize = 5000;
/// In points of the screen.
pub const WIDEST: u16 = 4000;
const MOST_POINTS: f32 = 40e6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfError {
    /// It is none, or makes no sense.
    Unreadable,
    /// It takes a password.
    Locked,
}

pub struct Document(Pdf);

/// Four bytes for each point: blue, green, red and one that means nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    pub width: u16,
    pub height: u16,
    pub points: Vec<u8>,
}

impl Document {
    pub fn open(bytes: Vec<u8>) -> Result<Self, PdfError> {
        let pdf = Pdf::new(bytes).map_err(|error| match error {
            LoadPdfError::Decryption(DecryptionError::PasswordProtected) => PdfError::Locked,
            _ => PdfError::Unreadable,
        })?;
        if pdf.pages().is_empty() {
            return Err(PdfError::Unreadable);
        }
        Ok(Self(pdf))
    }

    /// Width and height of each page, as they are to be seen.
    pub fn sizes(&self) -> Vec<(f32, f32)> {
        let pages = self.0.pages().iter().take(MOST_PAGES);
        pages.map(|page| page.render_dimensions()).collect()
    }

    /// Draws the pages. It remembers letters from page to page.
    pub fn painter(&self) -> Painter<'_> {
        Painter {
            pdf: &self.0,
            cache: RenderCache::new(),
        }
    }

    /// What is written on a page, in the order in which the document says it.
    pub fn words(&self, page: usize) -> Vec<Word> {
        words::on_page(&self.0, page)
    }
}

pub struct Painter<'a> {
    pdf: &'a Pdf,
    cache: RenderCache<'a>,
}

impl Painter<'_> {
    /// `None` if there is no such page, or if it would be too large.
    pub fn draw(&self, page: usize, width: u16) -> Option<Picture> {
        let page = self.pdf.pages().get(page)?;
        let (own_width, own_height) = page.render_dimensions();
        if !(own_width >= 1.0 && own_height >= 1.0 && (1..=WIDEST).contains(&width)) {
            return None;
        }
        let wide = f32::from(width);
        let height = (own_height * wide / own_width).floor();
        let fits = (1.0..=f32::from(u16::MAX)).contains(&height) && height * wide <= MOST_POINTS;
        if !fits {
            return None;
        }
        let looks = PixmapSettings {
            // Half a point more, because what is left over is cut off.
            x_scale: (wide + 0.5) / own_width,
            y_scale: (height + 0.5) / own_height,
            bg_color: WHITE,
        };
        let settings = InterpreterSettings::default();
        let how = RenderSettings::default();
        let drawn = render(page, &self.cache, &settings, &how, &looks);
        let points = drawn.data().iter();
        let points = points.flat_map(|point| [point.b, point.g, point.r, 255]);
        Some(Picture {
            width: drawn.width(),
            height: drawn.height(),
            points: points.collect(),
        })
    }
}
