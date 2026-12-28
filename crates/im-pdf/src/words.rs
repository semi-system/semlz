//! A document draws its letters one by one, each at its place. Here they become words and lines again.

use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, TransformExt, interpret_page,
};
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::{BezPath, Point, Rect, Vec2};

/// Places are parts of the width and the height of the page, from 0 to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    /// Counted from 0.
    pub line: u32,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Nobody marks more on one page.
const MOST_LETTERS: usize = 200_000;
/// In how many parts fonts count.
const PARTS: f64 = 1000.0;

struct Letter {
    text: String,
    /// Where it stands on its line, and where the next one is expected.
    from: Point,
    to: Point,
    /// Upwards, as high as letters of this kind are.
    up: Vec2,
}

impl Letter {
    /// The direction in which one reads, with the length 1.
    fn along(&self) -> Vec2 {
        let way = self.to - self.from;
        // Marks above others have no width of their own.
        let way = if way.hypot() > 0.0 {
            way
        } else {
            Vec2::new(-self.up.y, self.up.x)
        };
        way / way.hypot().max(f64::MIN_POSITIVE)
    }

    fn place(&self) -> Rect {
        let (above, below) = (self.up * 0.85, self.up * -0.22);
        let corners = [
            self.from + above,
            self.from + below,
            self.to + above,
            self.to + below,
        ];
        let start = Rect::from_points(corners[0], corners[1]);
        corners[2..]
            .iter()
            .fold(start, |place, corner| place.union_pt(*corner))
    }
}

#[derive(Default)]
struct Reader(Vec<Letter>);

impl Device<'_> for Reader {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, '_>, props: DrawProps<'_>, _: &DrawMode) {
        for glyph in run.glyphs() {
            if self.0.len() >= MOST_LETTERS {
                return;
            }
            let text = match glyph.as_unicode() {
                Some(BfString::Char(letter)) => letter.to_string(),
                Some(BfString::String(letters)) => letters,
                None => continue,
            };
            // What fonts say that do not know which letter it is.
            let is_none = |c: char| {
                c.is_control() || matches!(c, '\u{fffd}'..='\u{ffff}' | '\u{e000}'..='\u{f8ff}')
            };
            let text: String = text.chars().filter(|c| !is_none(*c)).collect();
            if text.is_empty() {
                continue;
            }
            let wide = match &**glyph {
                Glyph::Outline(glyph) => glyph.advance_width(),
                Glyph::Type3(glyph) => glyph.advance_width(),
            };
            let place = props.transform * glyph.transform();
            let from = place * Point::ZERO;
            self.0.push(Letter {
                text,
                from,
                to: place * Point::new(wide.unwrap_or(500.0).into(), 0.0),
                up: place * Point::new(0.0, PARTS) - from,
            });
        }
    }

    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'_>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'_>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn draw_image(&mut self, _: Image<'_, '_>, _: ImageDrawProps<'_>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

pub(crate) fn on_page(pdf: &Pdf, page: usize) -> Vec<Word> {
    let Some(page) = pdf.pages().get(page) else {
        return Vec::new();
    };
    let (width, height) = page.render_dimensions();
    if !(width >= 1.0 && height >= 1.0) {
        return Vec::new();
    }
    let whole = Rect::new(0.0, 0.0, width.into(), height.into());
    let cache = InterpreterCache::new();
    let mut context = Context::new(
        page.initial_transform(true).to_kurbo(),
        whole,
        &cache,
        pdf.xref(),
        InterpreterSettings::default(),
    );
    let mut reader = Reader::default();
    interpret_page(page, &mut context, &mut reader);
    gather(&reader.0, whole)
}

/// Letters that follow each other closely are a word. What stands higher or lower, or begins further left, is another
/// line.
fn gather(letters: &[Letter], whole: Rect) -> Vec<Word> {
    let mut words = Vec::new();
    let (mut text, mut place) = (String::new(), Rect::ZERO);
    let mut line = 0;
    let mut end = |text: &mut String, place: Rect, line| {
        let seen = place.intersect(whole);
        let text = std::mem::take(text);
        if text.is_empty() || seen.width() <= 0.0 || seen.height() <= 0.0 {
            return;
        }
        #[allow(clippy::cast_possible_truncation)] // Parts from 0 to 1.
        let part = |of: f64, all: f64| (of / all) as f32;
        words.push(Word {
            text,
            line,
            x: part(seen.x0, whole.width()),
            y: part(seen.y0, whole.height()),
            width: part(seen.width(), whole.width()),
            height: part(seen.height(), whole.height()),
        });
    };
    let mut before: Option<&Letter> = None;
    for letter in letters {
        let high = letter.up.hypot();
        if !(high > 0.0 && high.is_finite() && letter.from.is_finite() && letter.to.is_finite()) {
            continue;
        }
        if let Some(last) = before {
            // Some draw a letter twice to make it bold.
            if last.text == letter.text && last.from.distance(letter.from) < high * 0.1 {
                continue;
            }
            let gap = letter.from - last.to;
            let along = last.along();
            let (ahead, aside) = (gap.dot(along), gap.cross(along).abs());
            let small = high.min(last.up.hypot());
            let new_line = aside > small * 0.6 || ahead < -small * 1.5;
            if new_line || !(-0.5..0.2).contains(&(ahead / small)) || aside > small * 0.45 {
                end(&mut text, place, line);
            }
            line += u32::from(new_line);
        }
        before = Some(letter);
        if letter.text.trim().is_empty() {
            end(&mut text, place, line);
            continue;
        }
        place = if text.is_empty() {
            letter.place()
        } else {
            place.union(letter.place())
        };
        text.push_str(&letter.text);
    }
    end(&mut text, place, line);
    words
}
