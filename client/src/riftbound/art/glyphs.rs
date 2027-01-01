//! The skin an art pack gives the table: the back of a card and the icons.

use super::*;

/// The card keys of the backs of a card, in an art pack: the Main Deck's (blue), the Rune
/// Deck's (white), a legend's or battlefield's (black).
pub const BACK: &str = "back-main";
pub const BACK_RUNE: &str = "back-rune";
pub const BACK_DARK: &str = "back-dark";

/// How a glyph's shape is filled.
pub(super) enum Tint {
	Plain(Color),
	/// A linear gradient between two points of the glyph's square: colors and where each is.
	Gradient(Point, Point, Vec<Color>, Vec<f32>),
}

/// An icon of an art pack: shapes in a square of `size`, drawn in order.
pub struct Glyph {
	pub(super) size: f32,
	pub(super) shapes: Vec<(Shape, Tint)>,
}

impl Glyph {
	/// Draws it as large as fits in `rect`, centered; `ink` takes the place of its plain
	/// colors (a glyph of one color, drawn in the text's).
	pub(super) fn draw(&self, canvas: &skia_safe::Canvas, rect: Rect, ink: Option<Color>) {
		let scale = rect.width().min(rect.height()) / self.size;
		canvas.save();
		canvas.translate((
			rect.center_x() - self.size * scale / 2.0,
			rect.center_y() - self.size * scale / 2.0,
		));
		canvas.scale((scale, scale));
		for (shape, tint) in &self.shapes {
			let mut paint = skia_safe::Paint::default();
			paint.set_anti_alias(true);
			match tint {
				Tint::Plain(color) => {
					paint.set_color(ink.unwrap_or(*color));
				}
				Tint::Gradient(from, to, colors, places) => {
					paint.set_shader(arbiter_x_kit::draw::linear(
						*from,
						*to,
						colors,
						Some(places),
					));
				}
			}
			canvas.draw_path(shape, &paint);
		}
		canvas.restore();
	}
}

/// What the art packs in use give beyond card images: the back of a card and the icons.
#[derive(Default)]
pub(super) struct Skin {
	/// The `ArtPack` it comes from (0: none).
	pub(super) owner: u64,
	pub(super) backs: HashMap<&'static str, Image>,
	pub(super) glyphs: HashMap<String, Rc<Glyph>>,
}

thread_local! {
	pub(super) static SKIN: RefCell<Skin> = RefCell::new(Skin::default());
}

/// Draws the art packs' card back `name` (`BACK`, `BACK_RUNE`, `BACK_DARK`) over `rect`
/// (rounded by `radius`), the picture covering it. False, and nothing drawn, when no pack has
/// it.
pub fn back(canvas: &skia_safe::Canvas, name: &str, rect: Rect, radius: f32) -> bool {
	let Some(image) = SKIN.with_borrow(|skin| skin.backs.get(name).cloned()) else {
		return false;
	};
	let (width, height) = (image.width() as f32, image.height() as f32);
	let scale = (rect.width() / width).max(rect.height() / height);
	let (across, down) = (rect.width() / scale, rect.height() / scale);
	let source = Rect::from_xywh((width - across) / 2.0, (height - down) / 2.0, across, down);
	canvas.save();
	canvas.clip_rrect(
		skia_safe::RRect::new_rect_xy(rect, radius, radius),
		None,
		true,
	);
	canvas.draw_image_rect_with_sampling_options(
		&image,
		Some((&source, skia_safe::canvas::SrcRectConstraint::Fast)),
		rect,
		skia_safe::SamplingOptions::new(
			skia_safe::FilterMode::Linear,
			skia_safe::MipmapMode::Linear,
		),
		&skia_safe::Paint::default(),
	);
	canvas.restore();
	true
}

/// Draws the art packs' icon `name` (`rune_fury`, `energy_3`, …) in `rect`. False, and nothing
/// drawn, when no pack has it.
pub fn glyph(canvas: &skia_safe::Canvas, name: &str, rect: Rect) -> bool {
	let Some(glyph) = SKIN.with_borrow(|skin| skin.glyphs.get(name).cloned()) else {
		return false;
	};
	glyph.draw(canvas, rect, None);
	true
}

/// Draws the art packs' icon `name` in `rect`, in `ink` (the icons of one color: `might`,
/// `exhaust`, `artist`, `champion`, `card_type_unit`, …). False when no pack has it.
pub fn glyph_inked(canvas: &skia_safe::Canvas, name: &str, rect: Rect, ink: Color) -> bool {
	let Some(glyph) = SKIN.with_borrow(|skin| skin.glyphs.get(name).cloned()) else {
		return false;
	};
	glyph.draw(canvas, rect, Some(ink));
	true
}

/// Whether an art pack in use has the icon `name`.
pub fn has_glyph(name: &str) -> bool {
	SKIN.with_borrow(|skin| skin.glyphs.contains_key(name))
}

/// `#RRGGBB` as a color.
pub(super) fn parse_color(value: &serde_json::Value) -> Option<Color> {
	let rgb = u32::from_str_radix(value.as_str()?.strip_prefix('#')?, 16).ok()?;
	Some(Color::new(0xFF00_0000 | rgb))
}

/// An icon of an index: `{size, shapes: [{d, fill} or {d, gradient: {from, to, stops}}]}`.
/// A shape that cannot be read is left out.
pub(super) fn parse_glyph(glyph: &serde_json::Value) -> Option<Glyph> {
	let size = glyph["size"].as_f64()? as f32;
	let point = |value: &serde_json::Value| {
		Some(Point::new(
			value[0].as_f64()? as f32,
			value[1].as_f64()? as f32,
		))
	};
	let shapes: Vec<(Shape, Tint)> = glyph["shapes"]
		.as_array()?
		.iter()
		.filter_map(|shape| {
			let path = Shape::from_svg(shape["d"].as_str()?)?;
			let tint = match parse_color(&shape["fill"]) {
				Some(color) => Tint::Plain(color),
				None => {
					let gradient = &shape["gradient"];
					let stops = gradient["stops"].as_array()?;
					Tint::Gradient(
						point(&gradient["from"])?,
						point(&gradient["to"])?,
						stops
							.iter()
							.map(|stop| parse_color(&stop[1]))
							.collect::<Option<_>>()?,
						stops
							.iter()
							.map(|stop| stop[0].as_f64().map(|place| place as f32))
							.collect::<Option<_>>()?,
					)
				}
			};
			Some((path, tint))
		})
		.collect();
	(size > 0.0 && !shapes.is_empty()).then_some(Glyph { size, shapes })
}
