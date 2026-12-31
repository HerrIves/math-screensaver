//! Shared font configuration for interactive UI, captures, and UI tests.
use egui::{Context, FontData, FontDefinitions, FontFamily};

pub fn context() -> Context {
    let ctx = Context::default();
    let mut fonts = FontDefinitions::empty();
    fonts.font_data.insert(
        "Hack".into(),
        FontData::from_static(include_bytes!("../fonts/Hack-Regular.ttf")),
    );
    fonts.font_data.insert(
        "Ubuntu-Light".into(),
        FontData::from_static(include_bytes!("../fonts/Ubuntu-Light.ttf")),
    );
    fonts.families.insert(
        FontFamily::Monospace,
        vec!["Hack".into(), "Ubuntu-Light".into()],
    );
    fonts.families.insert(
        FontFamily::Proportional,
        vec!["Ubuntu-Light".into(), "Hack".into()],
    );
    ctx.set_fonts(fonts);
    ctx
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{FontId, RawInput};

    #[test]
    fn both_families_cover_math_ui_latin_and_cyrillic_without_emoji() {
        let ctx = context();
        let _ = ctx.run(RawInput::default(), |ctx| {
            ctx.fonts(|fonts| {
                for font in [FontId::proportional(14.), FontId::monospace(14.)] {
                    let text = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789√π−·…°±≤×²₀′—–‹›ЧжёКриваяαΩ";
                    assert!(fonts.has_glyphs(&font, text), "{font:?}");
                    assert!(!fonts.has_glyph(&font, '😀'), "{font:?}");
                }
            });
        });
    }
}
