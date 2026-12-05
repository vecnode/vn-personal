//! The one thing vn-personal supplies to the suite's look: its brand.
//!
//! The palette, the type scale, the spacing, the radii, the geometry and the crystal's
//! geometry all live in [`vn_ui::theme`]; an application brings its name, its sentence, its
//! accent family, its mark inlay and the few geometry numbers it disagrees with. That is a
//! value, not a file, so there is nothing to keep in step by hand.

use vn_ui::theme::{Accent, Brand, Geometry, Mark};

/// vn-personal's identity.
///
/// The tagline is the Portuguese sentence the top bar has always carried. The accent and
/// the inlay are the suite's teal — the same crystal with the same verdigris facet the
/// window has drawn since 0.1.0 — and the geometry is the suite's spacious layout, which
/// is the one this application's rail and top bar were measured against.
pub const BRAND: Brand = Brand {
    name: "vn-personal",
    tagline: "Documentos, transferências e a máquina.",
    accent: Accent::TEAL,
    mark: Mark::TEAL,
    geometry: Geometry::SPACIOUS,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_brand_names_the_application_and_keeps_its_sentence() {
        assert_eq!(BRAND.name, "vn-personal");
        assert_eq!(BRAND.tagline, "Documentos, transferências e a máquina.");
    }

    #[test]
    fn the_accent_and_the_mark_are_the_same_family() {
        // A teal accent beside an ember crystal would read as two products in one bar.
        assert_eq!(BRAND.accent, Accent::TEAL);
        assert_eq!(BRAND.mark, Mark::TEAL);
        assert_eq!(BRAND.geometry, Geometry::SPACIOUS);
    }
}
