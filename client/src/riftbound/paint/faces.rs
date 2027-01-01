//! Card faces: the printed card when the art pack has it, else a face drawn from pack
//! data (framed cards, runes, battlefield banners, thumbnails), and card backs.

use super::*;
use crate::text::Look;

/// How much of a card to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardSize {
	/// A unit or gear on the board, a hand card: name, cost, Might, status.
	Small,
	/// The detail view: everything, rules text included.
	Full,
}

/// The back of a Main Deck card (`card_back_of` with the blue back).
pub fn card_back(canvas: &Canvas, rect: Rect) {
	card_back_of(canvas, rect, crate::riftbound::art::BACK);
}

/// The back of a hidden card, `back` one of `art::BACK` (Main Deck), `art::BACK_RUNE` (Rune
/// Deck, white) and `art::BACK_DARK` (legends and battlefields, black): the art packs'
/// picture, else a card body with a soft edge and a diamond mark, pale for a rune's and dark
/// for a legend's.
pub fn card_back_of(canvas: &Canvas, rect: Rect, back: &str) {
	let w = rect.width().min(rect.height());
	let radius = w * 0.1;
	let shape = rounded(rect, radius);
	if crate::riftbound::art::back(canvas, back, rect, radius) {
		canvas.draw_rrect(shape, &stroke(theme::line_soft(), 1.0));
		return;
	}
	let body = match back {
		crate::riftbound::art::BACK_RUNE => with_alpha(theme::ink(), 0.55),
		crate::riftbound::art::BACK_DARK => theme::table(),
		_ => theme::card_body(),
	};
	canvas.draw_rrect(shape, &fill(body));
	canvas.draw_rrect(shape, &stroke(theme::line_soft(), 1.0));
	let (cx, cy) = (rect.center_x(), rect.center_y());
	let size = w * 0.16;
	let diamond = Path::polygon(
		&[
			Point::new(cx, cy - size),
			Point::new(cx + size, cy),
			Point::new(cx, cy + size),
			Point::new(cx - size, cy),
		],
		true,
		None,
		None,
	);
	canvas.draw_path(
		&diamond,
		&stroke(theme::ink_disabled(), (w * 0.025).max(1.0)),
	);
}

/// The art packs' icon of a card's type (a champion's own), for `art::glyph_inked`.
pub fn type_glyph(card: &CardDef) -> &'static str {
	match card.card_type {
		_ if card.champion => "champion",
		CardType::Unit => "card_type_unit",
		CardType::Gear => "card_type_gear",
		CardType::Spell => "card_type_spell",
		CardType::Rune => "card_type_rune",
		CardType::Battlefield => "card_type_battlefield",
		CardType::Legend => "card_type_legend",
	}
}

/// A card's type line: "Champion Unit · Mira · Zaun" (token, champion and signature first).
pub fn type_line(card: &CardDef) -> String {
	let mut kind = String::new();
	for (flag, word) in [
		(card.token, "Token"),
		(card.champion, "Champion"),
		(card.signature, "Signature"),
	] {
		if flag {
			kind.push_str(word);
			kind.push(' ');
		}
	}
	kind.push_str(&format!("{:?}", card.card_type));
	// The tag naming the card's champion first ("Corvin" on "`ogn-027-298`"), so a short
	// line keeps it.
	let champion = card.name.split(',').next().unwrap_or_default().trim();
	let mut tags = card.tags.clone();
	tags.sort_by_key(|tag| tag != champion);
	std::iter::once(kind)
		.chain(tags)
		.collect::<Vec<_>>()
		.join(" · ")
}

/// Smooth sampling for scaled art.
pub fn sampling() -> SamplingOptions {
	SamplingOptions::new(FilterMode::Linear, MipmapMode::Linear)
}

/// Draws the part `source` (in fractions of the image) of an image into `dest`, cropped from the
/// middle to keep its proportions.
pub fn draw_cover(canvas: &Canvas, image: &Image, source: Rect, dest: Rect, alpha: f32) {
	let (iw, ih) = (image.width() as f32, image.height() as f32);
	let mut src = Rect::from_ltrb(
		source.left * iw,
		source.top * ih,
		source.right * iw,
		source.bottom * ih,
	);
	let wanted = dest.width() / dest.height().max(1.0);
	if src.width() / src.height() > wanted {
		let width = src.height() * wanted;
		src = Rect::from_xywh(src.center_x() - width / 2.0, src.top, width, src.height());
	} else {
		let height = src.width() / wanted;
		src = Rect::from_xywh(src.left, src.center_y() - height / 2.0, src.width(), height);
	}
	let mut paint = Paint::default();
	paint.set_anti_alias(true).set_alpha_f(alpha);
	canvas.draw_image_rect_with_sampling_options(
		image,
		Some((&src, skia_safe::canvas::SrcRectConstraint::Fast)),
		dest,
		sampling(),
		&paint,
	);
}

/// Where the art is on a printed card, in fractions of the image.
pub fn art_window(landscape: bool) -> Rect {
	if landscape {
		// Between the upside-down text at the top and the type label and name at the bottom
		// left (from 0.6 of the height down).
		Rect::from_ltrb(0.04, 0.2, 0.96, 0.585)
	} else {
		Rect::from_ltrb(0.1, 0.13, 0.9, 0.52)
	}
}

/// The whole printed card, rounded, with live marks on top.
pub(super) fn printed_card(
	painter: &Painter,
	canvas: &Canvas,
	rect: Rect,
	card: &CardDef,
	image: &Image,
	live: Option<&CardView>,
) {
	let radius = rect.width() * 0.05;
	canvas.save();
	canvas.clip_rrect(rounded(rect, radius), None, true);
	draw_cover(
		canvas,
		image,
		Rect::from_ltrb(0.0, 0.0, 1.0, 1.0),
		rect,
		1.0,
	);
	canvas.restore();
	canvas.draw_rrect(
		rounded(rect, radius),
		&card_edge((rect.width() * 0.012).max(1.0)),
	);
	let Some(view) = live else {
		return;
	};
	let w = rect.width();
	// Might when it differs from the printed one: the clean card's ivory disc, over the
	// printed Might in the top right corner.
	if let (Some(might), Some(printed)) = (view.might, card.might)
		&& might != printed
	{
		let badge = w * 0.26;
		let at = Rect::from_xywh(
			rect.right - badge - w * 0.035,
			rect.top + w * 0.035,
			badge,
			badge,
		);
		might_disc(painter, canvas, at, might, might.cmp(&printed));
	}
	status_marks(
		painter,
		canvas,
		rect,
		view,
		None,
		rect.width() / crate::cardkit::sizes::CARD_SMALL_W,
	);
}

/// Draws a card face from pack data, with its live state when it is on the board. Three
/// sizes share one anatomy (theme "Midnight gold"): a dark body with the domain color on its
/// edge and cost ring, the art at the top, the name, keyword tags and text under it, and the
/// Might on an ivory disc. A board card is about 80 wide, a hand card 125, a large one 200.
pub fn card_face(
	painter: &Painter,
	canvas: &Canvas,
	rect: Rect,
	card: &CardDef,
	live: Option<&CardView>,
	size: CardSize,
) {
	let image = painter.image(&card.id, canvas, rect, crate::riftbound::art::CARD_SOURCE);
	// A rune has no text to set: with its picture, it is the printed card in every style.
	if (painter.style == CardStyle::FullArt || card.card_type == CardType::Rune)
		&& let Some(image) = &image
	{
		printed_card(painter, canvas, rect, card, image, live);
		card_warning(painter, canvas, rect, card);
		return;
	}
	let kind = Kind::of(rect, size);
	let s = rect.width() / kind.base_width();
	let radius = kind.radius() * s;
	let shape = rounded(rect, radius);
	crate::ui::shadow(canvas, shape, 9.0 * s, 4.0 * s, 0.35);
	canvas.draw_rrect(shape, &fill(theme::card_body()));
	match card.card_type {
		CardType::Rune => rune_face(painter, canvas, rect, card, s, kind),
		CardType::Battlefield => banner_face(painter, canvas, rect, card, s, kind, image.as_ref()),
		// The small card beside a name in a text: a mark would cover it whole.
		_ if rect.width() < MARKS_FROM => {
			canvas.draw_rrect(shape, &fill(card_color(card)));
			if let Some(image) = &image {
				thumb_art(canvas, rect, card, radius, image);
			}
		}
		// Too small for text (the legend and champion chips on a player plate): the art alone.
		_ if rect.width() < THUMB_WIDTH && image.is_some() => {
			thumb_face(painter, canvas, rect, card, live, radius, image.as_ref())
		}
		_ => framed_face(painter, canvas, rect, card, live, s, kind, image.as_ref()),
	}
	// A neutral hairline: the card's color is in its name band, not its edge.
	canvas.draw_rrect(
		shape,
		&card_edge((crate::cardkit::sizes::CARD_EDGE_W * s).max(1.0)),
	);
	card_warning(painter, canvas, rect, card);
}

/// The warning sign on a card the engine does not fully play, in its top right corner (left
/// out on faces too small to read).
pub(super) fn card_warning(painter: &Painter, canvas: &Canvas, rect: Rect, card: &CardDef) {
	if let Some(status) = painter.unplayed(&card.id)
		&& rect.width() >= 28.0
	{
		let size = (rect.width() * 0.15).clamp(12.0, 30.0);
		// Units show their Might in that corner: the sign goes below it.
		let down = if card.card_type == CardType::Unit {
			size * 2.7
		} else {
			size * 0.8
		};
		let center = Point::new(rect.right - size * 0.8, rect.top + down);
		warning_sign(painter, canvas, center, size, status);
	}
}

/// A warning sign: a triangle with "!", orange when part of a card's text does nothing in the
/// engine (`Status::Partial`), red when only its stats are played (`Status::Missing`); the
/// card sheet says which in words.
/// The band of a banned card or of a deck that holds one, across `rect` (a card, a deck's
/// art): the word on the warning color, a third of the way down.
pub fn banned_band(painter: &Painter, canvas: &Canvas, rect: Rect) {
	let height = (rect.width() * 0.13).clamp(12.0, 26.0);
	let band = Rect::from_xywh(
		rect.left,
		rect.top + rect.height() * 0.3 - height / 2.0,
		rect.width(),
		height,
	);
	canvas.draw_rect(band, &fill(theme::warning()));
	painter.draw(
		canvas,
		"BANNED",
		band,
		Look::new(height * 0.62, theme::on_accent()).bold().center(),
	);
}

/// The same word for a row of a list, its right edge at `right`: returns its width.
pub fn banned_chip(painter: &Painter, canvas: &Canvas, right: f32, row: Rect) -> f32 {
	let height = (row.height() * 0.5).clamp(12.0, 18.0);
	let size = height * 0.62;
	let width = painter.label_width("BANNED", size) + height;
	let chip = Rect::from_xywh(right - width, row.center_y() - height / 2.0, width, height);
	canvas.draw_rrect(rounded(chip, height / 2.0), &fill(theme::warning()));
	painter.draw(
		canvas,
		"BANNED",
		chip,
		Look::new(size, theme::on_accent()).bold().center(),
	);
	width
}

pub fn warning_sign(painter: &Painter, canvas: &Canvas, center: Point, size: f32, status: Status) {
	let (color, ink) = match status {
		Status::Missing => (crate::riftbound::theme::WARNING_MISSING, theme::on_damage()),
		_ => (theme::warning(), theme::on_accent()),
	};
	let half = size / 2.0;
	let height = size * 0.88;
	let top = center.y - height * 0.55;
	let bottom = center.y + height * 0.45;
	let path = Path::polygon(
		&[
			Point::new(center.x, top),
			Point::new(center.x + half, bottom),
			Point::new(center.x - half, bottom),
		],
		true,
		None,
		None,
	);
	let mut edge = stroke(theme::icon_outline(), (size * 0.12).max(1.5));
	edge.set_stroke_join(skia_safe::paint::Join::Round);
	canvas.draw_path(&path, &edge);
	let mut body = fill(color);
	body.set_stroke_join(skia_safe::paint::Join::Round);
	body.set_style(skia_safe::paint::Style::StrokeAndFill);
	body.set_stroke_width(size * 0.06);
	canvas.draw_path(&path, &body);
	painter.draw(
		canvas,
		"!",
		Rect::from_ltrb(center.x - half, top + height * 0.2, center.x + half, bottom),
		Look::new(size * 0.62, ink).bold().center(),
	);
}

/// A card's edge: the same faint line on every card, whatever its domains (they show in the
/// name band, `name_band`).
pub(super) fn card_edge(width: f32) -> Paint {
	stroke(with_alpha(theme::ink(), 0.22), width)
}

/// The band behind a card's name, in its domain's color (two domains: the first blending into
/// the second, left to right; none: a neutral tone), as printed cards color their name bar.
pub(super) fn name_band(canvas: &Canvas, band: Rect, radius: f32, card: &CardDef) {
	let mut paint = fill(card_color(card));
	if let [first, second, ..] = card.domains[..]
		&& first != second
		&& let Some(shader) = arbiter_x_kit::draw::linear(
			Point::new(band.left, band.top),
			Point::new(band.right, band.top),
			&[domain_color(first), domain_color(second)],
			Some(&[0.35, 0.65]),
		) {
		paint.set_shader(shader);
	}
	canvas.draw_rrect(rounded(band, radius), &paint);
}

/// Below this width a card shows its art only (`thumb_face`).
pub(super) const THUMB_WIDTH: f32 = 56.0;

/// Below this width a card is its art and nothing on it.
const MARKS_FROM: f32 = 24.0;

/// The art of a card too small to read, filling it (a legend's from its printed upper part).
fn thumb_art(canvas: &Canvas, rect: Rect, card: &CardDef, radius: f32, image: &Image) {
	canvas.save();
	canvas.clip_rrect(rounded(rect, radius), None, true);
	let landscape = image.width() > image.height();
	let source = if card.card_type == CardType::Legend && !landscape {
		Rect::from_ltrb(0.21, 0.05, 0.94, 0.6)
	} else {
		art_window(landscape)
	};
	draw_cover(canvas, image, source, rect, 1.0);
	canvas.restore();
}

/// A card too small to read: its art filling the card (a legend's from its printed upper part)
/// under the card's edge, its domains as small dots at the bottom; a unit's Might sits on
/// them, ringed in its domain's color.
pub(super) fn thumb_face(
	painter: &Painter,
	canvas: &Canvas,
	rect: Rect,
	card: &CardDef,
	live: Option<&CardView>,
	radius: f32,
	image: Option<&Image>,
) {
	let Some(image) = image else {
		return;
	};
	thumb_art(canvas, rect, card, radius, image);
	let might = live.and_then(|view| view.might).or(card.might);
	if let Some(might) = might {
		let d = (rect.width() * 0.46).clamp(14.0, 24.0);
		let at = Rect::from_xywh(rect.center_x() - d / 2.0, rect.bottom - d - 2.0, d, d);
		let printed = card.might.unwrap_or(might);
		might_disc(painter, canvas, at, might, might.cmp(&printed));
		if let Some(domain) = card.domains.first() {
			canvas.draw_circle(
				at.center(),
				d / 2.0 + 1.0,
				&stroke(crate::riftbound::domains::domain_edge(*domain), 2.0),
			);
		}
		return;
	}
	let dot = (rect.width() * 0.09).max(2.5);
	let count = card.domains.len() as f32;
	for (index, domain) in card.domains.iter().enumerate() {
		let center = Point::new(
			rect.center_x() + (index as f32 - (count - 1.0) / 2.0) * dot * 2.6,
			rect.bottom - dot * 2.0,
		);
		canvas.draw_circle(center, dot + 1.0, &fill(theme::glass()));
		canvas.draw_circle(
			center,
			dot,
			&fill(crate::riftbound::domains::domain_edge(*domain)),
		);
	}
}

/// The three card sizes, picked by the drawn width: a board card, a hand card, a large card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
	Board,
	Hand,
	Large,
}

impl Kind {
	fn of(rect: Rect, size: CardSize) -> Kind {
		let width = rect.width().min(rect.height() * CARD_SHAPE);
		match size {
			CardSize::Full => Kind::Large,
			CardSize::Small if width >= 104.0 => Kind::Hand,
			CardSize::Small => Kind::Board,
		}
	}

	fn base_width(self) -> f32 {
		match self {
			Kind::Board => crate::cardkit::sizes::CARD_SMALL_W,
			Kind::Hand => crate::cardkit::sizes::CARD_HAND_W,
			Kind::Large => crate::riftbound::sizes::CARD_LARGE_W,
		}
	}

	fn radius(self) -> f32 {
		match self {
			Kind::Board => crate::cardkit::sizes::RADIUS_CARD_SMALL,
			Kind::Hand => crate::cardkit::sizes::RADIUS_CARD_HAND,
			Kind::Large => crate::cardkit::sizes::RADIUS_CARD_LARGE,
		}
	}

	/// Index into the theme's cost and Might diameters.
	fn index(self) -> usize {
		match self {
			Kind::Board => 0,
			Kind::Hand => 1,
			Kind::Large => 2,
		}
	}
}

/// Width over height of a portrait card.
pub(super) const CARD_SHAPE: f32 = 0.714;

/// A unit, spell, gear or token: art at the top (an arch for spells, a medallion for gear on
/// large cards), then name, type line, tags and text.
#[allow(clippy::too_many_arguments)]
pub(super) fn framed_face(
	painter: &Painter,
	canvas: &Canvas,
	rect: Rect,
	card: &CardDef,
	live: Option<&CardView>,
	s: f32,
	kind: Kind,
	image: Option<&Image>,
) {
	let w = rect.width();
	// The art sits in the body with a margin, like a printed card's window (a board card,
	// too small for a frame, keeps its art to the edge).
	let inset = match kind {
		Kind::Board => 1.5,
		Kind::Hand => 5.0,
		Kind::Large => 7.0,
	} * s;
	let legend = card.card_type == CardType::Legend;
	// A legend's text is short: a taller window for its art.
	let art_h = match kind {
		Kind::Board => crate::cardkit::sizes::CARD_SMALL_ART_H,
		Kind::Hand => crate::cardkit::sizes::CARD_HAND_ART_H,
		Kind::Large => 128.0,
	} * s
		* if legend && kind != Kind::Board {
			1.15
		} else {
			1.0
		};
	let radius = kind.radius() * s;
	let art = Rect::from_xywh(rect.left + inset, rect.top + inset, w - inset * 2.0, art_h);
	let art_radius = match kind {
		Kind::Board => radius - inset,
		_ => (radius - inset).max(4.0 * s),
	};
	// The art window's shape: rounded at the top like the card. A card without art shows its
	// type in the shape behind its letter, readable even on a small board card: a unit's
	// window stays a rectangle, a spell's is an arch, a gear's a hexagon (`type_window`).
	let shaped = match image {
		None => type_window(card.card_type, art, s),
		Some(_) => None,
	};
	let window = match shaped.clone() {
		Some(path) => path,
		_ => {
			let mut path = skia_safe::PathBuilder::new();
			path.add_rrect(
				RRect::new_rect_radii(
					art,
					&match kind {
						Kind::Board => [
							Point::new(art_radius, art_radius),
							Point::new(art_radius, art_radius),
							Point::new(0.0, 0.0),
							Point::new(0.0, 0.0),
						],
						_ => [Point::new(art_radius, art_radius); 4],
					},
				),
				None,
				None,
			);
			path.detach()
		}
	};
	canvas.save();
	canvas.clip_path(&window, None, true);
	let ground = if shaped.is_some() && card.domains.is_empty() {
		crate::cardkit::theme::CARD_GROUND_NEUTRAL
	} else {
		card_ground(card)
	};
	canvas.draw_rect(art, &fill(ground));
	match image {
		Some(image) => {
			let landscape = image.width() > image.height();
			// A printed legend's art runs most of the card; its domain marks sit at the top
			// left, so the window starts right of them.
			let source = if legend && !landscape {
				Rect::from_ltrb(0.21, 0.05, 0.94, 0.6)
			} else {
				art_window(landscape)
			};
			draw_cover(canvas, image, source, art, 1.0);
		}
		None => no_art(painter, canvas, art, card),
	}
	canvas.restore();
	// A hairline around the window (under it on a board card), so the art reads as set in; a
	// type's shape is outlined whole, so it reads even on a card without a domain color.
	if kind == Kind::Board && shaped.is_none() {
		canvas.draw_line(
			(art.left, art.bottom),
			(art.right, art.bottom),
			&stroke(theme::line_soft(), 1.0),
		);
	} else {
		canvas.draw_path(
			&window,
			&stroke(with_alpha(theme::ink(), 0.16), (0.8 * s).max(0.8)),
		);
	}
	// Cost: a ring at the top left (Energy), the Power symbols under it.
	let cost_shown = matches!(
		card.card_type,
		CardType::Unit | CardType::Gear | CardType::Spell
	);
	// A legend has no cost: its domains, as gems, where the cost would be.
	if legend {
		let d = crate::riftbound::sizes::COST_D[kind.index()] * s * 0.85;
		let corner = match kind {
			Kind::Board => 4.0,
			_ => 3.0 + inset / s,
		} * s;
		for (index, domain) in card.domains.iter().enumerate() {
			let gem = Rect::from_xywh(
				rect.left + corner,
				rect.top + corner + d * 0.95 * index as f32,
				d,
				d,
			);
			canvas.draw_circle(gem.center(), d / 2.0, &fill(theme::glass()));
			power_gem(canvas, gem.with_inset((d * 0.16, d * 0.16)), Some(*domain));
		}
	}
	if cost_shown {
		let d = crate::riftbound::sizes::COST_D[kind.index()] * s;
		let corner = match kind {
			Kind::Board => 4.0,
			_ => 3.0 + inset / s,
		} * s;
		let at = Rect::from_xywh(rect.left + corner, rect.top + corner, d, d);
		// In hand, what it costs now: cheaper or dearer than printed, the ring says so.
		let printed = card.power_symbols();
		let (energy, symbols) = match live.and_then(|view| view.cost.as_ref()) {
			Some((energy, symbols)) => (*energy, symbols.clone()),
			None => (card.energy_cost, printed.clone()),
		};
		let change =
			(energy as usize + symbols.len()).cmp(&(card.energy_cost as usize + printed.len()));
		cost_ring(
			painter,
			canvas,
			at,
			&energy.to_string(),
			card_color(card),
			change,
		);
		for (index, power) in symbols.iter().enumerate() {
			let gem = Rect::from_xywh(
				at.left + d * 0.12,
				at.bottom + 1.0 * s + d * 0.78 * index as f32,
				d * 0.76,
				d * 0.76,
			);
			power_symbol(canvas, gem, &symbol_domains(*power, &card.domains));
		}
	}
	// Might: an ivory disc in the art's top right corner (the cost is at the top left).
	let might = live.and_then(|view| view.might).or(card.might);
	if let Some(might) = might {
		let d = crate::riftbound::sizes::MIGHT_D[kind.index()] * s;
		let corner = match kind {
			Kind::Board => 2.5,
			_ => 3.0,
		} * s;
		let at = Rect::from_xywh(art.right - d - corner, art.top + corner, d, d);
		let printed = card.might.unwrap_or(might);
		might_disc(painter, canvas, at, might, might.cmp(&printed));
	}
	// Name, then (large cards) the type line, then tags and text.
	let pad = match kind {
		Kind::Board => 6.0,
		_ => inset / s + 3.0,
	} * s;
	let mut top = art.bottom
		+ match kind {
			Kind::Board => 4.0,
			_ => 6.0,
		} * s;
	let name_right = rect.right - pad;
	let (name_size, name_face) = match kind {
		Kind::Board => (crate::cardkit::sizes::TYPE_CARD_NAME_SMALL * s, Face::Bold),
		Kind::Hand => (
			crate::cardkit::sizes::TYPE_CARD_NAME_HAND * s,
			Face::Display,
		),
		Kind::Large => (16.0 * s, Face::Display),
	};
	let name_h = name_size * 1.4;
	// The name on its band in the card's color, from under the art to under the name.
	let band = Rect::from_ltrb(
		rect.left + inset,
		art.bottom + 1.5 * s,
		rect.right - inset,
		top + name_h,
	);
	name_band(canvas, band, (2.0 * s).max(1.0), card);
	// White lettering with a dark rim (copies nudged around it), read on any domain's color.
	// Centered on the band (which starts just under the art, above `top`).
	let name_rect = Rect::from_ltrb(rect.left + pad, band.top, name_right, band.bottom);
	let rim = (0.9 * s).max(0.6);
	for (dx, dy) in [
		(-rim, 0.0),
		(rim, 0.0),
		(0.0, -rim),
		(0.0, rim),
		(-rim, -rim),
		(rim, -rim),
		(-rim, rim),
		(rim, rim * 1.6),
	] {
		painter.draw(
			canvas,
			&card.name,
			name_rect.with_offset((dx, dy)),
			Look::new(name_size, crate::riftbound::theme::NAME_RIM).face(name_face),
		);
	}
	painter.draw(
		canvas,
		&card.name,
		name_rect,
		Look::new(name_size, crate::riftbound::theme::NAME_INK).face(name_face),
	);
	top += name_h;
	// Between the name and the text, on hand and large cards: the type line centered between
	// two hairlines in the card's color, as printed cards separate art and rules.
	if kind != Kind::Board {
		let (band_h, label_size) = match kind {
			Kind::Large => (14.0, 7.5),
			_ => (11.0, 6.0),
		};
		let (band_h, label_size) = (band_h * s, label_size * s);
		let full = type_line(card);
		let span = rect.width() - pad * 2.0;
		// As many of its parts as fit: tags drop from the end ("Champion Unit · Corvin · Noxus",
		// then "Champion Unit · Corvin"), down to the kind alone.
		let parts: Vec<&str> = full.split(" · ").collect();
		let label = (1..=parts.len())
			.rev()
			.map(|count| parts[..count].join(" · "))
			.find(|label| painter.label_width(label, label_size) <= span - 24.0 * s)
			.unwrap_or_else(|| parts[0].to_string());
		let glyph = type_glyph(card);
		let mark = if crate::riftbound::art::has_glyph(glyph) {
			label_size * 1.9
		} else {
			0.0
		};
		let width = (painter.label_width(&label, label_size) + mark).min(span - 24.0 * s);
		let cy = top + band_h / 2.0;
		let gap = 6.0 * s;
		let hair = stroke(with_alpha(card_color(card), 0.65), (0.8 * s).max(0.8));
		let middle = rect.center_x();
		canvas.draw_line(
			(rect.left + pad, cy),
			(middle - width / 2.0 - gap, cy),
			&hair,
		);
		canvas.draw_line(
			(middle + width / 2.0 + gap, cy),
			(rect.right - pad, cy),
			&hair,
		);
		crate::riftbound::art::glyph_inked(
			canvas,
			glyph,
			Rect::from_xywh(
				middle - width / 2.0,
				cy - label_size * 0.75,
				label_size * 1.5,
				label_size * 1.5,
			),
			theme::ink_muted(),
		);
		painter.label(
			canvas,
			&label,
			middle - width / 2.0 + mark,
			cy + label_size * 0.36,
			label_size,
			theme::ink_muted(),
		);
		top += band_h + 2.0 * s;
	}
	let text = face_text(card);
	let text = match kind {
		Kind::Large => text.map(std::borrow::Cow::into_owned),
		_ => text.as_deref().map(brief),
	};
	let bottom = rect.bottom - pad * 0.8;
	if let Some(text) = text.filter(|text| !text.is_empty()) {
		// A board card has no type line: a gap under the name instead.
		let top = top + if kind == Kind::Board { 2.5 * s } else { 0.0 };
		let mut area = Rect::from_ltrb(rect.left + pad, top, rect.right - pad, bottom);
		// The rules text sits on its own panel, a touch lighter than the body.
		if kind != Kind::Board && area.height() > 10.0 * s {
			let panel = Rect::from_ltrb(rect.left + pad * 0.6, top, rect.right - pad * 0.6, bottom);
			canvas.draw_rrect(
				rounded(panel, 4.0 * s),
				&fill(crate::riftbound::theme::CARD_TEXT_PANEL),
			);
			area = panel.with_inset((pad * 0.6, 3.5 * s));
		}
		// A board card's text keeps one size: shrunk to fit more, it reads less. What does
		// not fit is cut, with its dots.
		let (start, least) = match kind {
			Kind::Board => (BOARD_TEXT * s, BOARD_TEXT * s),
			Kind::Hand => (crate::cardkit::sizes::TYPE_CARD_TEXT * s, 7.5 * s),
			Kind::Large => (10.0 * s, 7.0 * s),
		};
		// The wheel scrolls a board card's text (`Painter::text_from`).
		let from = if kind == Kind::Board {
			painter.text_from.get()
		} else {
			0
		};
		let from = fitted_text(painter, canvas, &text, area, start, least.max(5.5), from);
		if kind == Kind::Board {
			painter.text_from.set(from);
			painter.text_laid.set(true);
		}
	}
	if let Some(view) = live {
		status_marks(painter, canvas, rect, view, None, s);
	}
}

/// The size of a board card's text, for a card 80 units wide.
const BOARD_TEXT: f32 = 7.5;

/// Rules text in `area`: shrunk from `start` toward `least` to fit, then cut between two
/// lines, never through one, with three dots under the last line for what is left out, and
/// above the first when it starts from a later line (`from`, as far as the last lines still
/// fill the area). Returns the line it starts from.
pub(super) fn fitted_text(
	painter: &Painter,
	canvas: &Canvas,
	text: &str,
	area: Rect,
	start: f32,
	least: f32,
	from: usize,
) -> usize {
	if area.height() < least {
		return 0;
	}
	let mut size = start;
	let mut laid = painter.card_rules(text, area.width(), size, theme::ink_card());
	while laid.0.height() > area.height() && size > least {
		size *= 0.93;
		laid = painter.card_rules(text, area.width(), size, theme::ink_card());
	}
	let mut shown = area;
	let (mut first, mut lift, mut more) = (0, 0.0, false);
	if laid.0.height() > area.height() + 0.5 {
		// The lines that fit whole; the dots stand in the margin around them.
		let room = area.height() + 0.5;
		let bottoms: Vec<f32> = laid
			.0
			.get_line_metrics()
			.iter()
			.map(|line| (line.baseline + line.descent) as f32)
			.collect();
		let top_of = |line: usize| if line == 0 { 0.0 } else { bottoms[line - 1] };
		let end = bottoms.last().copied().unwrap_or(0.0);
		// No further than the line from which the last ones fill the area.
		let last_start = (0..bottoms.len())
			.find(|line| end - top_of(*line) <= room)
			.unwrap_or(0);
		first = from.min(last_start);
		lift = top_of(first);
		let fits = bottoms
			.iter()
			.copied()
			.take_while(|bottom| *bottom - lift <= room)
			.last()
			.unwrap_or(lift);
		more = fits < end;
		shown.bottom = area.top + fits - lift;
	}
	canvas.save();
	canvas.clip_rect(shown, None, true);
	painter.paint_rules(canvas, &laid, Point::new(area.left, area.top - lift));
	canvas.restore();
	let dot = (size * 0.09).max(0.7);
	let dots = |y: f32| {
		for step in [-1.0, 0.0, 1.0] {
			canvas.draw_circle(
				(area.center_x() + step * dot * 3.5, y),
				dot,
				&fill(with_alpha(theme::ink_card(), 0.7)),
			);
		}
	};
	if more {
		dots(shown.bottom + size * 0.25);
	}
	if first > 0 {
		dots(area.top - size * 0.12);
	}
	first
}

/// A rune without its picture: the one solid card, its domain's ground with a glyph in a
/// ring and the name.
pub(super) fn rune_face(
	painter: &Painter,
	canvas: &Canvas,
	rect: Rect,
	card: &CardDef,
	s: f32,
	kind: Kind,
) {
	let radius = kind.radius() * s;
	canvas.draw_rrect(rounded(rect, radius), &fill(card_ground(card)));
	let ring = rect.width() * 0.26;
	let center = Point::new(rect.center_x(), rect.top + rect.height() * 0.4);
	canvas.draw_circle(
		center,
		ring,
		&stroke(with_alpha(theme::ink(), 0.55), (1.2 * s).max(1.0)),
	);
	if let Some(domain) = card.domains.first() {
		let gem = Rect::from_xywh(center.x - ring * 0.5, center.y - ring * 0.5, ring, ring);
		power_gem(canvas, gem, Some(*domain));
	}
	let name_size = match kind {
		Kind::Large => 16.0,
		_ => 11.0,
	} * s;
	painter.draw(
		canvas,
		&card.name,
		Rect::from_xywh(
			rect.left + 6.0 * s,
			center.y + ring + 6.0 * s,
			rect.width() - 12.0 * s,
			name_size * 1.4,
		),
		Look::new(name_size, theme::ink()).display().center(),
	);
}

/// A battlefield or a legend: full-bleed art, the name and text on a dark strip at the bottom;
/// a legend has an inner ivory hairline and a "LEGEND" overline.
#[allow(clippy::too_many_arguments)]
/// The picture of a printed battlefield, as fractions of the card: between its text along the
/// top and its name along the bottom.
pub const BATTLEFIELD_PICTURE: Rect = Rect {
	left: 0.08,
	top: 0.23,
	right: 0.92,
	bottom: 0.57,
};

pub(super) fn banner_face(
	painter: &Painter,
	canvas: &Canvas,
	rect: Rect,
	card: &CardDef,
	s: f32,
	kind: Kind,
	image: Option<&Image>,
) {
	let radius = kind.radius() * s;
	canvas.save();
	canvas.clip_rrect(rounded(rect, radius), None, true);
	canvas.draw_rect(rect, &fill(card_ground(card)));
	let legend = card.card_type == CardType::Legend;
	let text_shown = kind != Kind::Board;
	let strip_h = if text_shown {
		rect.height() * if legend { 0.42 } else { 0.36 }
	} else {
		rect.height() * 0.28
	};
	match image {
		Some(image) => {
			let landscape = image.width() > image.height();
			let (source, dest) = match (card.card_type, landscape) {
				// A printed battlefield has its text along the top and its name at the bottom:
				// only the picture between them, above the strip, so no text shows twice.
				(CardType::Battlefield, _) => (
					BATTLEFIELD_PICTURE,
					Rect::from_ltrb(
						rect.left,
						rect.top,
						rect.right,
						rect.bottom - strip_h + 4.0 * s,
					),
				),
				// A printed legend's art runs most of the card: its upper part, drawn above the
				// text strip (about the same shape, so it is not zoomed in).
				(_, false) => (
					Rect::from_ltrb(0.04, 0.04, 0.96, 0.6),
					Rect::from_ltrb(
						rect.left,
						rect.top,
						rect.right,
						rect.bottom - strip_h + 4.0 * s,
					),
				),
				(_, true) => (art_window(true), rect),
			};
			draw_cover(canvas, image, source, dest, 1.0);
		}
		None => no_art(painter, canvas, rect, card),
	}
	let strip = Rect::from_ltrb(rect.left, rect.bottom - strip_h, rect.right, rect.bottom);
	// Over a battlefield's picture the strip is solid (the printed name lies under it).
	let solid = card.card_type == CardType::Battlefield;
	canvas.draw_rect(
		strip,
		&fill(if solid {
			theme::card_body()
		} else {
			theme::strip()
		}),
	);
	canvas.restore();
	if legend {
		let inner = rect.with_inset((5.0 * s, 5.0 * s));
		canvas.draw_rrect(
			rounded(inner, (radius - 4.0 * s).max(2.0)),
			&stroke(with_alpha(theme::ink(), 0.5), (0.8 * s).max(0.8)),
		);
	}
	let pad = 8.0 * s;
	let mut top = strip.top + 5.0 * s;
	if legend && text_shown {
		painter.label(
			canvas,
			"Legend",
			strip.left + pad,
			top + 7.0 * s,
			7.0 * s,
			theme::ink_muted(),
		);
		top += 10.0 * s;
	}
	let name_size = match kind {
		Kind::Board => 8.5,
		Kind::Hand => 11.5,
		Kind::Large => 15.0,
	} * s;
	painter.draw(
		canvas,
		&card.name,
		Rect::from_xywh(
			strip.left + pad,
			top,
			strip.width() - pad * 2.0,
			name_size * 1.4,
		),
		Look::new(name_size, theme::ink()).face(if kind == Kind::Board {
			Face::Bold
		} else {
			Face::Display
		}),
	);
	top += name_size * 1.4;
	if text_shown && let Some(text) = face_text(card) {
		let text = if kind == Kind::Large {
			text.into_owned()
		} else {
			brief(&text)
		};
		let area = Rect::from_ltrb(
			strip.left + pad,
			top,
			strip.right - pad,
			strip.bottom - pad * 0.6,
		);
		fitted_text(painter, canvas, &text, area, 9.0 * s, 6.0 * s, 0);
	}
}

/// The rules text of a card's face. A token prints none: its keywords as tags, then its
/// abilities in words.
pub fn face_text(card: &CardDef) -> Option<std::borrow::Cow<'_, str>> {
	if !card.token || (card.keywords.is_empty() && card.triggers.is_empty()) {
		return card.text.as_deref().map(std::borrow::Cow::Borrowed);
	}
	let tags: Vec<String> = card
		.keywords
		.iter()
		.filter_map(|keyword| crate::riftbound::keywords::display(keyword))
		.map(|name| format!("[{name}]"))
		.collect();
	let mut lines = Vec::new();
	if !tags.is_empty() {
		lines.push(tags.join(" "));
	}
	if !card.triggers.is_empty() {
		let mut abilities = CardDef::simple("", "", card.card_type, &[]);
		abilities.triggers = card.triggers.clone();
		let rules = arbiter_x_kernel_rift::narrate::card_columns(&abilities).rules;
		lines.extend(rules.split(" · ").map(str::to_string));
	}
	Some(lines.join("\n").into())
}

/// The cost ring: a dark disc with the card's domain on its edge and the Energy in ivory.
pub(super) fn cost_ring(
	painter: &Painter,
	canvas: &Canvas,
	rect: Rect,
	amount: &str,
	edge: Color,
	change: std::cmp::Ordering,
) {
	let radius = rect.width().min(rect.height()) / 2.0;
	let center = Point::new(rect.center_x(), rect.center_y());
	// A cost lower than printed is good news, a higher one bad: the ring and the number say
	// so, as the Might disc does.
	let changed = match change {
		std::cmp::Ordering::Less => Some(theme::good()),
		std::cmp::Ordering::Greater => Some(theme::damage()),
		std::cmp::Ordering::Equal => None,
	};
	canvas.draw_circle(center, radius, &fill(theme::table()));
	canvas.draw_circle(
		center,
		radius - 0.6,
		&stroke(
			changed.unwrap_or(edge),
			(radius * if changed.is_some() { 0.2 } else { 0.12 }).max(1.0),
		),
	);
	painter.draw(
		canvas,
		amount,
		rect,
		Look::new(radius * 1.15, changed.unwrap_or(theme::ink()))
			.bold()
			.center(),
	);
}

/// The Might disc: ivory with a dark number; a higher or lower Might than printed gets a thin
/// ring of its own.
pub fn might_disc(
	painter: &Painter,
	canvas: &Canvas,
	rect: Rect,
	might: u32,
	change: std::cmp::Ordering,
) {
	let radius = rect.width() / 2.0;
	let center = Point::new(rect.center_x(), rect.center_y());
	canvas.draw_circle(
		Point::new(center.x, center.y + radius * 0.08),
		radius,
		&fill(theme::shade_disc()),
	);
	canvas.draw_circle(center, radius, &fill(theme::ink()));
	let ring = match change {
		std::cmp::Ordering::Greater => Some(theme::good()),
		std::cmp::Ordering::Less => Some(theme::damage()),
		std::cmp::Ordering::Equal => None,
	};
	if let Some(ring) = ring {
		canvas.draw_circle(center, radius - radius * 0.1, &stroke(ring, radius * 0.2));
	}
	painter.draw(
		canvas,
		&might.to_string(),
		rect,
		Look::new(radius * 1.25, theme::ink_on_ivory())
			.bold()
			.center(),
	);
}

/// The art area of a card without art (tokens, or art not loaded): its domain's ground with
/// the name's initial, faint.
/// The window of a card without art, shaped by its type so it is known from afar: a spell's
/// an arch (round on top), a gear's a hexagon (pointed at both sides), inside `art` with a
/// margin. A unit (and any other type) keeps the plain window (`None`).
pub(super) fn type_window(card_type: CardType, art: Rect, s: f32) -> Option<skia_safe::Path> {
	let margin = (art.height() * 0.08).max(2.0 * s);
	let inner = art.with_inset((margin * 1.5, margin));
	let mut path = skia_safe::PathBuilder::new();
	match card_type {
		CardType::Spell => {
			// Round on top: a half circle when the window is tall enough, else a dome.
			let rx = inner.width() / 2.0;
			let ry = rx.min(inner.height() * 0.8);
			let low = (2.5 * s).min(inner.height() / 4.0);
			path.add_rrect(
				RRect::new_rect_radii(
					inner,
					&[
						Point::new(rx, ry),
						Point::new(rx, ry),
						Point::new(low, low),
						Point::new(low, low),
					],
				),
				None,
				None,
			);
		}
		CardType::Gear => {
			let point = (inner.height() * 0.5).min(inner.width() * 0.3);
			let cy = inner.center_y();
			path.move_to((inner.left + point, inner.top));
			path.line_to((inner.right - point, inner.top));
			path.line_to((inner.right, cy));
			path.line_to((inner.right - point, inner.bottom));
			path.line_to((inner.left + point, inner.bottom));
			path.line_to((inner.left, cy));
			path.close();
		}
		_ => return None,
	}
	Some(path.detach())
}

pub(super) fn no_art(painter: &Painter, canvas: &Canvas, art: Rect, card: &CardDef) {
	let initial: String = card.name.chars().take(1).collect();
	let size = art.height().min(art.width()) * 0.5;
	painter.draw(
		canvas,
		&initial,
		art,
		Look::new(size, with_alpha(theme::ink(), 0.28))
			.display()
			.center(),
	);
}
