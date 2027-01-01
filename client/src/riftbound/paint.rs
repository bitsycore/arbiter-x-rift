//! Drawing helpers on a Skia canvas: colors, fonts, text that fits a box, rules text with inline
//! icons, and card faces: drawn from pack data, with the card's art from the art pack when there
//! is one (in the art window, or the whole printed card).

use arbiter_x_kernel::CardId;
use arbiter_x_kernel_rift::cards::{CardDef, CardPool, CardType, Domain, Keyword};
use arbiter_x_kernel_rift::pack::Status;
use arbiter_x_kernel_rift::view::CardView;
pub use arbiter_x_kit::draw::{fill, rounded, stroke, with_alpha};
use std::rc::Rc;

use skia_safe::textlayout::{
	Paragraph, ParagraphBuilder, ParagraphStyle, PlaceholderAlignment, PlaceholderStyle,
	RectHeightStyle, RectWidthStyle, TextBaseline, TextStyle,
};
use skia_safe::{
	Canvas, Color, FilterMode, FontStyle, Image, MipmapMode, Paint, Path, Point, RRect, Rect,
	SamplingOptions,
};

use crate::riftbound::art::ArtPack;
pub use crate::text::{Face, Text};
use crate::theme;

mod faces;
mod icons;
mod status;

pub use faces::*;
pub use icons::*;
pub use status::*;

// ==================
// MARK: Colors
// ==================

// The palette of the theme (`theme.rs`), under the names the screens use. There are no player
// colors: position tells whose side is whose, and the one accent marks what you can act on.

/// A domain's color: card edges, cost rings, rune counts, legend chips.
pub fn domain_color(domain: Domain) -> Color {
	crate::riftbound::domains::domain_edge(domain)
}

/// Whether a label holds a cost's symbol or a keyword ("{1}", "[Chaos]", "[Assault 2]"), which
/// rules text draws; "[yours]" is a word.
pub fn has_symbols(text: &str) -> bool {
	text.contains('{')
		|| text
			.split('[')
			.skip(1)
			.any(|inside| inside.starts_with(|c: char| c.is_ascii_uppercase()))
}

/// The edge color of a card: its first domain, a neutral line without one.
pub fn card_color(card: &CardDef) -> Color {
	card.domains
		.first()
		.map_or(crate::riftbound::theme::NO_DOMAIN, |domain| {
			domain_color(*domain)
		})
}

/// A card's edge line over `rect`: its domain color, or for a card of two domains the first
/// at the top left blending into the second at the bottom right. `alpha` fades it.
pub fn edge_stroke(card: &CardDef, rect: Rect, width: f32, alpha: f32) -> Paint {
	let mut paint = stroke(with_alpha(card_color(card), alpha), width);
	if let [first, second, ..] = card.domains[..]
		&& first != second
	{
		let colors = [
			with_alpha(domain_color(first), alpha),
			with_alpha(domain_color(second), alpha),
		];
		if let Some(shader) = arbiter_x_kit::draw::linear(
			Point::new(rect.left, rect.top),
			Point::new(rect.right, rect.bottom),
			&colors,
			Some(&[0.4, 0.6]),
		) {
			paint.set_shader(shader);
		}
	}
	paint
}

/// The ground behind a card's missing art (and a rune's fill): its first domain, darker.
pub fn card_ground(card: &CardDef) -> Color {
	card.domains.first().map_or(theme::card_body(), |domain| {
		crate::riftbound::domains::domain_ground(*domain)
	})
}

// ==================
// MARK: Text
// ==================

/// How cards are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardStyle {
	/// A clean frame drawn from pack data (name, cost, Might readable from afar), the art seen
	/// through its window.
	Clean,
	/// The whole printed card, with live marks (Might, damage, status) on top.
	FullArt,
}

impl CardStyle {
	pub fn label(self) -> &'static str {
		match self {
			CardStyle::Clean => "Clean",
			CardStyle::FullArt => "Art",
		}
	}
}

/// The text engine with rules text (inline icons), the card art and the drawn faces, made once.
pub struct Painter {
	/// The fonts and plain text (`crate::text`); its methods are the painter's too.
	text: Text,
	pub art: Option<ArtPack>,
	pub style: CardStyle,
	/// Cards the engine plays only in part or not at all, by id (fully played cards are left
	/// out): their faces carry a warning sign (`warning_sign`). Set with `set_unplayed`.
	unplayed: std::collections::HashMap<CardId, Status>,
	/// The cards a ban list names: the menus draw a band on them (`banned_band`). Set with
	/// `set_banned`.
	banned: std::collections::HashSet<CardId>,
	/// Card faces and deck boxes already drawn, as images at their size on screen.
	faces: arbiter_x_kit::cache::ImageCache,
	/// Wrapped texts already laid out (`wrapped`), by text, width, size and color.
	/// The cards a text may name (`set_names`), the longest name first.
	names: std::cell::RefCell<Rc<Vec<CardDef>>>,
	/// The card names painted this frame and where (`take_links`).
	pub(crate) links: std::cell::RefCell<Vec<(Rect, CardId)>>,
	paragraphs: std::cell::RefCell<std::collections::HashMap<ParagraphKey, (String, Rc<Laid>)>>,
	/// The line a board card's text starts from, for the face drawn next (the wheel scrolls
	/// the card under the pointer); a face that shows fewer lines sets it back to its last.
	pub text_from: std::cell::Cell<usize>,
	/// The face drawn last laid a board card's text (and so answered in `text_from`).
	pub text_laid: std::cell::Cell<bool>,
}

/// What a wrapped text's layout depends on: the text (hashed; the text itself is kept beside
/// the paragraph and compared), its width, size and color (as bits).
type ParagraphKey = (u64, u32, u32, u32, u8);

/// A rules text laid out: its paragraph and where each icon goes.
pub type Laid = (Paragraph, Vec<Icon>);

/// The height of the small card beside a card's name in a text, in text sizes.
pub const LINK_CARD: f32 = 1.35;

/// How many laid-out wrapped texts are kept before starting over.
const PARAGRAPHS_KEPT: usize = 512;

/// How many bytes of drawn faces and layers are kept (least recently used out first); less on
/// a phone, a tablet or a browser's page (`crate::platform::TIGHT`).
const FACE_CACHE_BYTES: usize = if crate::platform::TIGHT {
	48 << 20
} else {
	160 << 20
};

impl std::ops::Deref for Painter {
	type Target = Text;

	fn deref(&self) -> &Text {
		&self.text
	}
}

/// The resolution a blurred picture is kept at, of the screen's (`Painter::kept`).
const SOFT_DETAIL: f32 = 0.5;

impl Painter {
	pub fn new() -> Painter {
		Painter {
			text: Text::new(),
			faces: arbiter_x_kit::cache::ImageCache::new(FACE_CACHE_BYTES),
			names: Default::default(),
			links: Default::default(),
			paragraphs: Default::default(),
			text_from: Default::default(),
			text_laid: Default::default(),
			art: None,
			style: CardStyle::Clean,
			unplayed: Default::default(),
			banned: Default::default(),
		}
	}

	/// Draws what `draw` draws into `rect` (and `margin` around it, for a shadow) from an image
	/// made the first time at the size it has on screen. Dense grids of cards redraw a few
	/// hundred faces a frame: text layout, not images, is what costs, so a face is laid out once.
	/// `key` names what is drawn and every state that changes it; the size, the card style and
	/// whether art is on are added. A canvas that turns or skews draws directly.
	pub fn cached(
		&self,
		canvas: &Canvas,
		rect: Rect,
		margin: f32,
		key: &str,
		draw: impl FnOnce(&Canvas, Rect),
	) {
		// A turned card (a fan, an exhausted unit) is cached too: the image is made at the
		// canvas's scale, unturned, and drawn through the turn (`arbiter_x_kit::cache`).
		self.keyed(
			canvas,
			rect,
			margin,
			arbiter_x_kit::cache::key_of(key),
			draw,
		);
	}

	/// As `cached`, named by a hash (`arbiter_x_kit::cache::key_of_args`): what is drawn
	/// every frame builds no text for its name.
	pub fn keyed(
		&self,
		canvas: &Canvas,
		rect: Rect,
		margin: f32,
		key: u64,
		draw: impl FnOnce(&Canvas, Rect),
	) {
		let full = arbiter_x_kit::cache::key_of((key, self.style.label(), self.art.is_some()));
		self.until_art(canvas, rect, margin, full, draw);
	}

	/// A face drawn while its art was still on its way is kept only until some art comes
	/// (`Pictures::arrived`): it is then drawn again, and for good once nothing is missing.
	/// Slow or failing art costs one drawing per arrival, not one per frame.
	fn until_art(
		&self,
		canvas: &Canvas,
		rect: Rect,
		margin: f32,
		key: u64,
		draw: impl FnOnce(&Canvas, Rect),
	) {
		let waited = || self.art.as_ref().map_or(0, |art| art.pictures.waited());
		let before = waited();
		let arrived = self.art.as_ref().map(|art| art.pictures.arrived());
		self.faces
			.keyed_until(canvas, rect, margin, key, arrived, |canvas, rect| {
				draw(canvas, rect);
				waited() == before
			});
	}

	/// As `cached`, with no margin and whatever the card style: for what moves as one picture
	/// and is blurred (the menus' drifting wall, the table's ground). Kept at half the
	/// screen's resolution: a wall wider than the screen is tens of megabytes otherwise.
	pub fn kept(&self, canvas: &Canvas, rect: Rect, key: &str, draw: impl FnOnce(&Canvas, Rect)) {
		let full = arbiter_x_kit::cache::key_of((key, self.art.is_some()));
		let waited = || self.art.as_ref().map_or(0, |art| art.pictures.waited());
		let before = waited();
		let arrived = self.art.as_ref().map(|art| art.pictures.arrived());
		self.faces
			.keyed_soft(canvas, rect, full, arrived, SOFT_DETAIL, |canvas, rect| {
				draw(canvas, rect);
				waited() == before
			});
	}

	/// A card's image at the smallest size, never decoded in the frame (`ArtPack::small`).
	pub fn small_image(
		&self,
		card: &arbiter_x_kernel::CardId,
		canvas: &Canvas,
		source: Rect,
	) -> Option<Image> {
		self.art.as_ref()?.small(card, canvas, source)
	}

	/// Sets the cards the engine does not fully play (from the card pack's statuses); faces
	/// drawn before are forgotten when the list changes.
	pub fn set_unplayed(&mut self, unplayed: std::collections::HashMap<CardId, Status>) {
		if self.unplayed != unplayed {
			self.unplayed = unplayed;
			self.faces.clear();
		}
	}

	/// Sets the cards a ban list names (from the deck packs read).
	pub fn set_banned(&mut self, banned: std::collections::HashSet<CardId>) {
		if self.banned != banned {
			self.banned = banned;
			self.faces.clear();
		}
	}

	/// A ban list names this card.
	pub fn banned(&self, id: &CardId) -> bool {
		self.banned.contains(id)
	}

	/// How much of a card the engine plays, when not all of it.
	pub fn unplayed(&self, id: &CardId) -> Option<Status> {
		self.unplayed.get(id).copied()
	}

	/// While on, nothing new is kept as an image (faces, layers): what is drawn has another
	/// size each frame (a window being resized).
	pub fn set_passing(&self, on: bool) {
		self.faces.set_passing(on);
		self.text.set_passing(on);
	}

	/// Forgets every drawn face (art packs turned on or off).
	pub fn forget_faces(&self) {
		self.faces.clear();
		self.text.forget_layers();
	}

	/// Lets go of what can be made again (low memory, the app in the background): drawn
	/// faces, laid-out texts and decoded art.
	pub fn release_memory(&self) {
		self.faces.clear();
		self.text.forget_layers();
		self.paragraphs.borrow_mut().clear();
		if let Some(art) = &self.art {
			art.pictures.forget();
		}
	}

	/// The card's printed image, large enough for its part `source` (fractions of the image)
	/// to cover `dest` on `canvas` (`ArtPack::image`).
	pub fn image(
		&self,
		card: &arbiter_x_kernel::CardId,
		canvas: &Canvas,
		dest: Rect,
		source: Rect,
	) -> Option<Image> {
		self.art.as_ref()?.image(card, canvas, dest, source)
	}

	/// Wrapped plain text from the top of `rect`; returns the height used.
	pub fn wrapped(&self, canvas: &Canvas, text: &str, rect: Rect, size: f32, color: Color) -> f32 {
		let laid = self.rules(text, rect.width(), size, color);
		laid.0.paint(canvas, (rect.left, rect.top));
		laid.0.height()
	}

	/// Rules text with icons for `{N}` (Energy) and `[Domain]` / `[Rainbow]` (Power) and bold
	/// `[Keywords]`, laid out to `width`. Returns the paragraph and where each icon goes.
	pub fn rules(&self, text: &str, width: f32, size: f32, color: Color) -> Rc<Laid> {
		self.rules_with(text, width, size, color, false)
	}

	/// A card's rules text: `rules`, and as printed cards do, the art packs' icons in place of
	/// the words "Exhaust" in a cost and "Might" after a number, when a pack has them.
	pub fn card_rules(&self, text: &str, width: f32, size: f32, color: Color) -> Rc<Laid> {
		self.rules_with(text, width, size, color, true)
	}

	/// A label with the symbols of its costs and its keywords drawn (`has_symbols`), in the
	/// middle of `rect`'s height: from its left, or `centered`. A longer one is laid smaller,
	/// then on two lines.
	pub fn draw_symbols(
		&self,
		canvas: &Canvas,
		text: &str,
		rect: Rect,
		size: f32,
		color: Color,
		centered: bool,
	) {
		let mut laid = self.card_rules(text, rect.width(), size, color);
		let mut fit = size;
		while laid.0.height() > rect.height() && fit > size * 0.75 {
			fit -= 0.5;
			laid = self.card_rules(text, rect.width(), fit, color);
		}
		let left = if centered {
			rect.center_x() - laid.0.longest_line() / 2.0
		} else {
			rect.left
		};
		canvas.save();
		canvas.clip_rect(rect, None, true);
		let top = (rect.center_y() - laid.0.height() / 2.0).max(rect.top);
		self.paint_rules(canvas, &laid, Point::new(left, top));
		canvas.restore();
	}

	/// Laid out once and kept (`paragraphs`): the same text is asked for again every frame.
	fn rules_with(&self, text: &str, width: f32, size: f32, color: Color, words: bool) -> Rc<Laid> {
		let exhaust = words && crate::riftbound::art::has_glyph("exhaust");
		let might = words && crate::riftbound::art::has_glyph("might");
		let key = (
			arbiter_x_kit::cache::key_of(text),
			width.to_bits(),
			size.to_bits(),
			u32::from_be_bytes([color.a(), color.r(), color.g(), color.b()]),
			u8::from(exhaust) | u8::from(might) << 1,
		);
		let mut kept = self.paragraphs.borrow_mut();
		if let Some((laid, found)) = kept.get(&key)
			&& laid == text
		{
			return found.clone();
		}
		// A plain bound: past it, start over.
		if kept.len() >= PARAGRAPHS_KEPT {
			kept.clear();
		}
		let laid = Rc::new(self.lay_rules(text, width, size, color, (exhaust, might)));
		kept.insert(key, (text.to_string(), laid.clone()));
		laid
	}

	fn lay_rules(
		&self,
		text: &str,
		width: f32,
		size: f32,
		color: Color,
		(exhaust, might): (bool, bool),
	) -> Laid {
		let mut style = ParagraphStyle::new();
		// Unhinted, as `face_font`: the paragraph is scaled to the window after layout.
		style.turn_hinting_off();
		let mut base = TextStyle::new();
		base.set_font_families(&[self.family.as_str()])
			.set_font_size(size)
			.set_color(color);
		style.set_text_style(&base);
		let mut builder = ParagraphBuilder::new(&style, self.collection.clone());
		builder.push_style(&base);
		let mut bold = base.clone();
		bold.set_font_style(FontStyle::bold());
		let mut icons = Vec::new();
		// Where the text stands, in UTF-16 units (a placeholder is one): a card's name is
		// found again by its range once the lines are laid.
		let mut units = 0usize;
		let mut links = Vec::new();
		let put = |builder: &mut ParagraphBuilder, units: &mut usize, text: &str| {
			*units += text.encode_utf16().count();
			builder.add_text(text);
		};
		let placeholder = |builder: &mut ParagraphBuilder, units: &mut usize, scale: f32| {
			*units += 1;
			builder.add_placeholder(&PlaceholderStyle::new(
				size * scale,
				size * 1.05,
				PlaceholderAlignment::Middle,
				TextBaseline::Alphabetic,
				0.0,
			));
		};
		let mut rest = text;
		while !rest.is_empty() {
			let next = rest.find(['{', '[']).unwrap_or(rest.len());
			if next > 0 {
				let mut plain = &rest[..next];
				while let Some((at, word, name)) = icon_word(plain, exhaust, might) {
					put(&mut builder, &mut units, &plain[..at]);
					placeholder(&mut builder, &mut units, 1.0);
					icons.push(Icon::Glyph(name, color));
					plain = &plain[at + word..];
				}
				put(&mut builder, &mut units, plain);
				rest = &rest[next..];
				continue;
			}
			// A card named in the text: its small card, then its name in bold.
			if let Some((name, _)) = rest
				.strip_prefix("[[")
				.and_then(|rest| rest.split_once("]]"))
			{
				// The room of the small card is a no-break space as wide as it: a line may
				// break after a placeholder, and the card would stay behind its name.
				let room = size * (LINK_CARD * crate::riftbound::board::CARD_RATIO + 0.1);
				let mut gap = base.clone();
				gap.set_letter_spacing(room - self.width("\u{A0}", size, Face::Regular))
					.set_height(LINK_CARD)
					.set_height_override(true);
				builder.push_style(&gap);
				put(&mut builder, &mut units, "\u{A0}");
				builder.pop();
				let start = units;
				builder.push_style(&bold);
				put(&mut builder, &mut units, name);
				builder.pop();
				links.push((icons.len(), start, units));
				icons.push(Icon::Link {
					name: name.to_string(),
					thumb: Rect::default(),
					spans: Vec::new(),
				});
				rest = &rest[name.len() + 4..];
				continue;
			}
			let close = if rest.starts_with('{') { '}' } else { ']' };
			let Some(end) = rest.find(close) else {
				put(&mut builder, &mut units, rest);
				break;
			};
			let inner = &rest[1..end];
			if close == '}' && inner.chars().all(|c| c.is_ascii_digit()) {
				placeholder(&mut builder, &mut units, 1.1);
				icons.push(Icon::Energy(inner.to_string()));
			} else if let Some(domain) = Domain::named(inner) {
				placeholder(&mut builder, &mut units, 1.0);
				icons.push(Icon::Power(Some(domain)));
			} else if inner == "Rainbow" {
				placeholder(&mut builder, &mut units, 1.0);
				icons.push(Icon::Power(None));
			} else if inner == ">" || inner == ">>" {
				// The arrow after a keyword label is the tag's own point; ">>" nests a label.
			} else {
				let pointed = rest[end + 1..].starts_with("[>]");
				let tag_size = size * 0.8;
				let (width, _) = tag_box(self, inner, tag_size, pointed);
				units += 1;
				builder.add_placeholder(&PlaceholderStyle::new(
					width,
					size * 1.2,
					PlaceholderAlignment::Middle,
					TextBaseline::Alphabetic,
					0.0,
				));
				icons.push(Icon::Tag {
					word: inner.to_string(),
					size: tag_size,
					pointed,
				});
				put(
					&mut builder,
					&mut units,
					if pointed { " " } else { "\u{200A}" },
				);
			}
			rest = &rest[end + 1..];
		}
		let mut paragraph = builder.build();
		// The paragraph is laid on whole units (Skia floors the width). A width that is a
		// whole number but for the rounding of where its card stands (a card that follows
		// the pointer) must not fall to the one below: its lines would break elsewhere.
		paragraph.layout((width + 0.05).floor());
		let rects = paragraph.get_rects_for_placeholders();
		let placeholders = icons
			.iter_mut()
			.filter(|icon| !matches!(icon, Icon::Link { .. }));
		for (icon, rect) in placeholders.zip(rects) {
			icon.place(rect.rect);
		}
		for (at, start, end) in links {
			if let Some(Icon::Link { spans, thumb, .. }) = icons.get_mut(at) {
				let rects = |range| -> Vec<Rect> {
					paragraph
						.get_rects_for_range(range, RectHeightStyle::Tight, RectWidthStyle::Tight)
						.into_iter()
						.map(|found| found.rect)
						.collect()
				};
				*spans = rects(start..end);
				if let (Some(room), Some(name)) = (rects(start - 1..start).first(), spans.first()) {
					let tall = size * LINK_CARD;
					*thumb = Rect::from_xywh(
						room.left,
						name.center_y() - tall / 2.0,
						tall * crate::riftbound::board::CARD_RATIO,
						tall,
					);
				}
			}
		}
		(paragraph, icons)
	}

	/// The cards a text may name from now on (`link`): the cards of the game on the table.
	/// Asked after every answer: the cards are copied only when they are not the same.
	pub fn set_names(&self, mut cards: Vec<&CardDef>) {
		// The longest name first: "Gold Mine" is not the card "Gold".
		cards.sort_by(|a, b| b.name.len().cmp(&a.name.len()).then(a.name.cmp(&b.name)));
		cards.dedup_by(|a, b| a.name == b.name);
		let same = {
			let names = self.names.borrow();
			names.len() == cards.len() && names.iter().zip(&cards).all(|(a, b)| a.id == b.id)
		};
		if !same {
			*self.names.borrow_mut() = Rc::new(cards.into_iter().cloned().collect());
		}
	}

	/// `text` with every card of the game it names marked as a link ("[[Name]]"), which
	/// `rules` lays as the small card and its name, and `paint_rules` lets the pointer find.
	pub fn link(&self, text: &str) -> String {
		let names = self.names.borrow().clone();
		let names: Vec<&str> = names.iter().map(|card| card.name.as_str()).collect();
		arbiter_x_play::words::link_names(text, &names)
	}

	/// The card of the game with this name.
	pub(crate) fn named(&self, name: &str) -> Option<CardDef> {
		self.names
			.borrow()
			.iter()
			.find(|card| card.name == name)
			.cloned()
	}

	/// The card names painted since the last call, where each stands on the screen.
	pub fn take_links(&self) -> Vec<(Rect, CardId)> {
		std::mem::take(&mut self.links.borrow_mut())
	}

	/// A small card beside a name in a line of plain text (a log line): drawn in `rect`.
	pub fn link_card(&self, canvas: &Canvas, rect: Rect, card: &CardDef) {
		card_face(self, canvas, rect, card, None, CardSize::Small);
	}

	/// Paints a paragraph from `rules` and its icons at `origin`.
	pub fn paint_rules(&self, canvas: &Canvas, laid: &(Paragraph, Vec<Icon>), origin: Point) {
		laid.0.paint(canvas, origin);
		for icon in &laid.1 {
			icon.draw(self, canvas, origin);
		}
	}
}

// ==================
// MARK: Table pieces
// ==================

/// A battlefield's art on its mat: the place itself, a little soft and dimmed so the units
/// stand out on it, darker toward its edges, with the header band kept dark so its title
/// reads. Drawn under the units.
pub fn mat_art(canvas: &Canvas, rect: Rect, radius: f32, header: f32, image: &Image) {
	canvas.save();
	canvas.clip_rrect(rounded(rect, radius), None, true);
	let blur = (rect.width() * crate::riftbound::theme::MAT_ART_BLUR).clamp(2.0, 6.0);
	let mut paint = Paint::default();
	paint
		.set_anti_alias(true)
		.set_alpha_f(crate::riftbound::theme::MAT_ART);
	paint.set_image_filter(skia_safe::image_filters::blur(
		(blur, blur),
		skia_safe::TileMode::Clamp,
		None,
		None,
	));
	canvas.save_layer(&skia_safe::canvas::SaveLayerRec::default().paint(&paint));
	draw_cover(
		canvas,
		image,
		// The art alone: the printed battlefield's picture band, between the upside-down text
		// at the top and the type label and name below.
		BATTLEFIELD_PICTURE,
		rect.with_outset((blur * 2.0, blur * 2.0)),
		1.0,
	);
	canvas.restore();
	// Darker toward the edges: the middle, where the units stand, keeps the picture.
	let mut edges = Paint::default();
	edges.set_anti_alias(true);
	if let Some(shader) = arbiter_x_kit::draw::radial(
		rect.center(),
		(rect.width().powi(2) + rect.height().powi(2)).sqrt() * 0.56,
		&[
			theme::clear(),
			theme::clear(),
			crate::riftbound::theme::MAT_VIGNETTE,
		],
		Some(&[0.0, 0.45, 1.0]),
	) {
		edges.set_shader(shader);
		canvas.draw_rect(rect, &edges);
	}
	// The header band, then a short fade into the art below it.
	let mat = theme::table_mid();
	let solid = Color::from_argb(235, mat.r(), mat.g(), mat.b());
	let clear = Color::from_argb(0, mat.r(), mat.g(), mat.b());
	let fade_to = rect.top + header * 2.2;
	let mut band = Paint::default();
	use skia_safe::gradient::{Colors, Gradient, Interpolation, shaders};
	let stops = [
		skia_safe::Color4f::from(solid),
		skia_safe::Color4f::from(clear),
	];
	band.set_shader(shaders::linear_gradient(
		(
			Point::new(0.0, rect.top + header * 0.6),
			Point::new(0.0, fade_to),
		),
		&Gradient::new(
			Colors::new_evenly_spaced(&stops, skia_safe::TileMode::Clamp, None),
			Interpolation::default(),
		),
		None,
	));
	canvas.draw_rect(
		Rect::from_ltrb(rect.left, rect.top, rect.right, fade_to),
		&band,
	);
	canvas.restore();
}

/// A round domain filter: the domain's gem on a soft disc, filled with the domain's color and
/// ringed in ivory when selected.
pub fn domain_toggle(canvas: &Canvas, rect: Rect, domain: Domain, selected: bool, hover: bool) {
	let radius = rect.width().min(rect.height()) / 2.0;
	canvas.draw_circle(
		rect.center(),
		radius,
		&fill(if selected {
			domain_color(domain)
		} else if hover {
			theme::press_fill()
		} else {
			theme::control_fill()
		}),
	);
	power_gem(
		canvas,
		rect.with_inset((radius * 0.44, radius * 0.44)),
		Some(domain),
	);
	if selected {
		canvas.draw_circle(rect.center(), radius, &stroke(theme::ink(), 2.0));
	}
}

/// A hand seen from the other side: `count` card backs as tall as `area`, overlapping more as
/// they get many, and smaller only when even overlapped they do not fit; returns the right edge.
pub fn hand_backs(canvas: &Canvas, area: Rect, count: usize) -> f32 {
	let backs = crate::cardkit::piles::overlapped(area, count, 0.716);
	for back in &backs {
		card_back(canvas, *back);
	}
	backs.last().map_or(area.left, |back| back.right)
}

#[cfg(test)]
mod tests {
	use super::brief;

	/// The words an icon stands for in a card's text: "Exhaust" in a cost, "Might" after a
	/// number; not the same words elsewhere.
	#[test]
	fn icons_stand_for_cost_and_number_words() {
		let word = |text| super::icon_word(text, true, true).map(|(at, _, name)| (at, name));
		assert_eq!(word("Exhaust: Draw 1."), Some((0, "exhaust")));
		assert_eq!(word("Discard 1, Exhaust: Draw 1."), Some((11, "exhaust")));
		assert_eq!(word("Give a unit +2 Might this turn."), Some((15, "might")));
		assert_eq!(word("Exhaust a unit. Its Might is doubled."), None);
		assert_eq!(word("a 3 Mighty unit"), None);
		assert_eq!(super::icon_word("Exhaust: +2 Might", false, false), None);
	}

	/// A card without art shows its type in its window's shape: a spell an arch, a gear a
	/// hexagon (six corners), a unit the plain window.
	#[test]
	fn cards_without_art_are_shaped_by_type() {
		use arbiter_x_kernel_rift::cards::CardType;
		let art = skia_safe::Rect::from_xywh(0.0, 0.0, 100.0, 60.0);
		let window = |kind| super::type_window(kind, art, 1.0);
		assert!(window(CardType::Unit).is_none());
		let spell = window(CardType::Spell).unwrap();
		let gear = window(CardType::Gear).unwrap();
		assert_eq!(gear.count_points(), 6);
		assert!(spell.bounds().width() < art.width() && gear.bounds().height() < art.height());
		// The arch is round on top: its top corners lie outside it.
		let top_left = skia_safe::Point::new(spell.bounds().left + 1.0, spell.bounds().top + 1.0);
		assert!(!spell.contains(top_left));
	}

	#[test]
	fn small_faces_drop_reminder_text() {
		assert_eq!(
			brief(
				"[Reaction] (Play any time, even before spells and abilities resolve.)\nReturn a unit with 3 Might or less to its owner's hand."
			),
			"[Reaction]\nReturn a unit with 3 Might or less to its owner's hand."
		);
		assert_eq!(
			brief(
				"[Action] (Play on your turn or in showdowns.)\nDeal 2 to a unit at a battlefield."
			),
			"[Action]\nDeal 2 to a unit at a battlefield."
		);
		assert_eq!(
			brief("When I move, discard 1, then draw 1."),
			"When I move, discard 1, then draw 1."
		);
		assert_eq!(
			brief("[Hunt 2] (When I conquer or hold, gain 2 XP.)"),
			"[Hunt 2]"
		);
		assert_eq!(
			brief("[Empower] — {1} (Pay the cost: Empower this.)"),
			"[Empower] — {1}"
		);
	}
}
