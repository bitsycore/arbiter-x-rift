//! What Riftbound's table adds to the theme (`arbiter_x_kit::theme`, and the card layer's
//! `cardkit::theme`): its colors, how much of its pictures shows, its banner's timing. Its
//! sizes are in `sizes`.

use skia_safe::Color;

/// Whose turn it is: a faint ivory wash over that player's plate (or phone bar) and base, and
/// a brighter hairline around the plate. Ivory, not amber: amber means "you can act here".
pub const TURN_WASH: Color = Color::from_argb(20, 250, 237, 210);
pub const TURN_EDGE: Color = Color::from_argb(90, 237, 231, 220);
/// Over the table while a question waits (its answers are drawn again above it).
pub const QUESTION_DIM: Color = Color::from_argb(150, 5, 7, 12);
/// The rules text panel under the type line: a touch lighter than the card body.
pub const CARD_TEXT_PANEL: Color = Color::from_rgb(26, 32, 45);
/// A card's name on its colored band: white, with a dark rim around the letters.
pub const NAME_INK: Color = Color::from_rgb(255, 255, 255);
pub const NAME_RIM: Color = Color::from_argb(150, 5, 7, 12);
/// The warning sign on a card the engine does not play (only its stats); a card played only
/// in part wears the kit's `WARNING`.
pub const WARNING_MISSING: Color = Color::from_rgb(196, 58, 44);
/// A card of no domain (its name band and cost ring).
pub const NO_DOMAIN: Color = Color::from_rgb(120, 110, 98);
/// How dark the shade over an exhausted card is (the card stays opaque).
pub const EXHAUSTED_SHADE: f32 = 0.55;
/// A battlefield's picture on its mat: how much of it shows, and the dark of the mat's edges.
pub const MAT_ART: f32 = 0.58;
/// How soft a battlefield's art is on its mat, as a share of the mat's width.
pub const MAT_ART_BLUR: f32 = 0.007;
pub const MAT_VIGNETTE: Color = Color::from_argb(150, 3, 5, 9);
/// The painting on the table's ground: how much of it shows, how soft it is, and the dark
/// its edges fall into (at the middle, halfway, at the corners).
pub const TABLE_SCENE_ART: f32 = 0.25;
pub const TABLE_SCENE_BLUR: f32 = 8.0;
pub const TABLE_SCENE_EDGES: [u8; 3] = [0, 30, 170];
/// Over a table with a ground: the rails as dark glass.
pub const RAIL_GLASS: Color = Color::from_argb(165, 10, 13, 19);
