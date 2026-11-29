//! Text drawing with an embedded font that has Cyrillic letters.

use macroquad::prelude::*;
use std::cell::RefCell;

thread_local! {
    // leaked on purpose: dropping it after the GL context is gone crashes on exit
    static FONT: RefCell<Option<&'static Font>> = const { RefCell::new(None) };
}

pub fn init() {
    let font = load_ttf_font_from_bytes(include_bytes!("../assets/JetBrainsMono-Bold.ttf"))
        .ok()
        .map(|f| &*Box::leak(Box::new(f)));
    FONT.with(|f| *f.borrow_mut() = font);
}

fn with_font<R>(f: impl FnOnce(Option<&Font>) -> R) -> R {
    FONT.with(|cell| f(*cell.borrow()))
}

pub fn draw(text: &str, x: f32, y: f32, size: f32, color: Color) {
    with_font(|font| {
        draw_text_ex(
            text,
            x,
            y,
            TextParams {
                font,
                // render glyphs at device resolution so text stays sharp on high-res screens
                font_size: (size * crate::ui::dpi()).round().max(1.0) as u16,
                font_scale: 1.0 / crate::ui::dpi(),
                color,
                ..Default::default()
            },
        );
    });
}

pub fn measure(text: &str, size: u16) -> TextDimensions {
    let d = crate::ui::dpi();
    with_font(|font| measure_text(text, font, ((size.max(1) as f32) * d).round() as u16, 1.0 / d))
}
