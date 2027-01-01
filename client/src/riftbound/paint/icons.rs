//! The icons of rules text (Energy, Power, Might, exhaust) and the small marks drawn with
//! them: a keyword's tag, the Energy badge, the Power gem; and the glyphs of the interface (a
//! pack's kind, the action bar's chain and turn).

use super::*;
use crate::riftbound::board::{PoolPart, Resource};
use crate::text::Look;

/// An inline icon of rules text, placed after layout.
#[derive(Debug, Clone)]
pub enum Icon {
	Energy(String),
	/// A domain's Power, or any domain (`None`).
	Power(Option<Domain>),
	/// A keyword tag ("Action", "Assault 2"); `pointed` when an arrow follows it.
	Tag {
		word: String,
		size: f32,
		pointed: bool,
	},
	/// An icon of the art packs, in the text's color.
	Glyph(&'static str, Color),
	Placed(Box<Icon>, Rect),
	/// A card named in the text ("[[Name]]"): where its small card stands, and its name.
	Link {
		name: String,
		thumb: Rect,
		spans: Vec<Rect>,
	},
}

/// The first word of `plain` an icon stands for: where it is, its length and the icon.
/// "Exhaust" in a cost (before a colon or a comma), "Might" after a number ("+2 Might").
pub(super) fn icon_word(
	plain: &str,
	exhaust: bool,
	might: bool,
) -> Option<(usize, usize, &'static str)> {
	let alone = |at: usize, word: &str| {
		let before = plain[..at].chars().next_back();
		let after = plain[at + word.len()..].chars().next();
		(
			before,
			after,
			!before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric),
		)
	};
	let found = |word: &'static str, fits: &dyn Fn(usize) -> bool| {
		plain
			.match_indices(word)
			.map(|(at, _)| at)
			.find(|&at| alone(at, word).2 && fits(at))
	};
	let first = exhaust
		.then(|| {
			found("Exhaust", &|at| {
				matches!(alone(at, "Exhaust").1, Some(':' | ','))
			})
		})
		.flatten()
		.map(|at| (at, "Exhaust".len(), "exhaust"));
	let second = might
		.then(|| {
			found("Might", &|at| {
				let before = plain[..at].strip_suffix(' ');
				before.is_some_and(|before| before.ends_with(|c: char| c.is_ascii_digit()))
			})
		})
		.flatten()
		.map(|at| (at, "Might".len(), "might"));
	[first, second]
		.into_iter()
		.flatten()
		.min_by_key(|found| found.0)
}

impl Icon {
	pub(super) fn place(&mut self, rect: Rect) {
		if let Icon::Link { thumb, .. } = self {
			*thumb = rect;
			return;
		}
		*self = Icon::Placed(Box::new(self.clone()), rect);
	}

	pub(super) fn draw(&self, painter: &Painter, canvas: &Canvas, origin: Point) {
		if let Icon::Link { name, thumb, spans } = self {
			// A name of no card of the game stays plain bold text.
			if let Some(card) = painter.named(name) {
				let thumb = thumb.with_offset(origin);
				painter.link_card(canvas, thumb, &card);
				let mut links = painter.links.borrow_mut();
				links.push((thumb, card.id.clone()));
				links.extend(
					spans
						.iter()
						.map(|span| (span.with_offset(origin), card.id.clone())),
				);
			}
			return;
		}
		let Icon::Placed(icon, rect) = self else {
			return;
		};
		let rect = rect.with_offset(origin);
		match icon.as_ref() {
			Icon::Energy(amount) => energy_badge(painter, canvas, rect, amount),
			Icon::Power(domain) => power_gem(canvas, rect, *domain),
			Icon::Glyph(name, color) => {
				crate::riftbound::art::glyph_inked(canvas, name, rect, *color);
			}
			Icon::Tag {
				word,
				size,
				pointed,
			} => keyword_tag(painter, canvas, rect, word, *size, *pointed),
			Icon::Placed(..) | Icon::Link { .. } => {}
		}
	}
}

/// The height from which a keyword tag has an edge.
const TAG_EDGE_FROM: f32 = 9.0;

/// A keyword tag around its word, in sizes of its text: the word's own size, how high the
/// box is, and the room on each side of the word.
pub(super) const TAG_WORD: f32 = 0.92;
const TAG_HIGH: f32 = 1.4;
const TAG_PAD: f32 = 0.6;

/// How long the point of a tag is, for its height.
const TAG_POINT: f32 = 0.4;

/// The box a keyword tag needs for `word`: the same room around every word.
pub fn tag_box(painter: &Painter, word: &str, size: f32, pointed: bool) -> (f32, f32) {
	let high = size * TAG_HIGH;
	let word = painter.width(&word.to_uppercase(), size * TAG_WORD, Face::Bold);
	let point = if pointed { high * TAG_POINT } else { 0.0 };
	(word + 2.0 * TAG_PAD * size + point, high)
}

/// How far a keyword tag leans, for its height.
const TAG_LEAN: f32 = 0.2;

/// The shape of a keyword tag, as on the printed cards: a box that leans to the right, with a
/// point on its right side when `pointed`.
pub fn tag_shape(body: Rect, pointed: bool) -> skia_safe::Path {
	let lean = body.height() * TAG_LEAN;
	let mut path = skia_safe::PathBuilder::new();
	path.move_to((body.left + lean, body.top));
	if pointed {
		let point = body.height() * TAG_POINT;
		path.line_to((body.right - point, body.top));
		path.line_to((body.right, body.center_y()));
		path.line_to((body.right - point, body.bottom));
	} else {
		path.line_to((body.right, body.top));
		path.line_to((body.right - lean, body.bottom));
	}
	path.line_to((body.left, body.bottom));
	path.close();
	path.detach()
}

/// A keyword tag in rules text: a leaning label in upper case (`tag_shape`), with a point on
/// the right when the printed card has an arrow after it ("[Action][>]"), colored by the
/// keyword's kind. It is as wide as `rect` (`tag_box`) and in the middle of its height.
pub fn keyword_tag(
	painter: &Painter,
	canvas: &Canvas,
	rect: Rect,
	word: &str,
	size: f32,
	pointed: bool,
) {
	let high = size * TAG_HIGH;
	let body = Rect::from_xywh(rect.left, rect.center_y() - high / 2.0, rect.width(), high);
	// Colored by kind, in the table's muted tones (as printed cards color their keywords).
	let (color, edge) = match crate::riftbound::keywords::tag_kind(word) {
		crate::riftbound::keywords::TagKind::Timing => (
			crate::cardkit::theme::TAG_TIMING,
			crate::cardkit::theme::TAG_TIMING_EDGE,
		),
		crate::riftbound::keywords::TagKind::Condition => (
			crate::cardkit::theme::TAG_CONDITION,
			crate::cardkit::theme::TAG_CONDITION_EDGE,
		),
		crate::riftbound::keywords::TagKind::Trigger => (
			crate::cardkit::theme::TAG_TRIGGER,
			crate::cardkit::theme::TAG_TRIGGER_EDGE,
		),
		crate::riftbound::keywords::TagKind::Plain => {
			(crate::cardkit::theme::tag_fill(), theme::line_soft())
		}
	};
	let line = stroke(edge, (body.height() * 0.07).max(0.6));
	let shape = tag_shape(body, pointed);
	canvas.draw_path(&shape, &fill(color));
	// A tag of a small card's text is too small for an edge: it would blur its shape.
	if body.height() >= TAG_EDGE_FROM {
		canvas.draw_path(&shape, &line);
	}
	let text_right = if pointed {
		body.right - body.height() * TAG_POINT
	} else {
		body.right
	};
	painter.draw(
		canvas,
		&word.to_uppercase(),
		Rect::from_ltrb(body.left, body.top, text_right, body.bottom),
		Look::new(size * TAG_WORD, theme::ink()).bold().center(),
	);
}

/// A round Energy badge in rules text: the art packs' icon for that amount, else a dark disc
/// with an ivory edge and number.
pub fn energy_badge(painter: &Painter, canvas: &Canvas, rect: Rect, amount: &str) {
	if amount.parse::<u8>().is_ok()
		&& crate::riftbound::art::glyph(canvas, &format!("energy_{amount}"), rect)
	{
		return;
	}
	let radius = rect.width().min(rect.height()) / 2.0;
	let center = Point::new(rect.center_x(), rect.center_y());
	canvas.draw_circle(center, radius, &fill(theme::table()));
	canvas.draw_circle(
		center,
		radius - 0.5,
		&stroke(with_alpha(theme::ink(), 0.7), (radius * 0.12).max(0.8)),
	);
	painter.draw(
		canvas,
		amount,
		Rect::from_xywh(
			center.x - radius,
			center.y - radius,
			radius * 2.0,
			radius * 2.0,
		),
		Look::new(radius * 1.3, theme::ink()).bold().center(),
	);
}

/// The Power symbol of a cost: its domains' rune, split between two of them ([C] of a card of
/// two domains), or the rune of any domain when there are none.
pub fn power_symbol(canvas: &Canvas, rect: Rect, domains: &[Domain]) {
	let [first, second, ..] = domains else {
		power_gem(canvas, rect, domains.first().copied());
		return;
	};
	// Cut on the diagonal, as printed cards do.
	let half = |canvas: &Canvas, domain: Domain, corner: Point| {
		let cut = Path::polygon(
			&[
				Point::new(rect.right, rect.top),
				corner,
				Point::new(rect.left, rect.bottom),
			],
			true,
			None,
			None,
		);
		canvas.save();
		canvas.clip_path(&cut, None, true);
		power_gem(canvas, rect, Some(domain));
		canvas.restore();
	};
	half(canvas, *first, Point::new(rect.left, rect.top));
	half(canvas, *second, Point::new(rect.right, rect.bottom));
}

/// The domains a cost's Power symbol is drawn with (`power_symbol`): its own, or the card's
/// for Power of the card's domain.
pub fn symbol_domains(
	symbol: arbiter_x_kernel_rift::cards::Power,
	card_domains: &[Domain],
) -> Vec<Domain> {
	use arbiter_x_kernel_rift::cards::Power;
	match symbol {
		Power::Domain(domain) => vec![domain],
		Power::Card => card_domains.to_vec(),
		Power::Any => Vec::new(),
	}
}

/// The size of a pool chip's symbols and words before it is fitted to its room.
const POOL_GEM: f32 = 14.0;
const POOL_GAP: f32 = 7.0;

/// How wide each part of a pool is at full size.
fn pool_widths(painter: &Painter, parts: &[PoolPart]) -> Vec<f32> {
	parts
		.iter()
		.map(|part| {
			let amount = match part.what {
				Resource::Energy => 0.0,
				Resource::Power(_) => {
					painter.width(&part.amount.to_string(), theme::TEXT_XS, Face::Bold) + 1.0
				}
			};
			let word = part.only.map_or(0.0, |word| {
				painter.width(word, theme::TEXT_XS, Face::Regular) + 3.0
			});
			amount + POOL_GEM + word
		})
		.collect()
}

/// The width of a pool's chip: what it needs, `room` at most.
pub fn pool_width(painter: &Painter, parts: &[PoolPart], room: f32) -> f32 {
	let widths = pool_widths(painter, parts);
	(widths.iter().sum::<f32>() + POOL_GAP * (parts.len() as f32 + 1.0)).min(room.max(28.0))
}

/// What a rune pool holds, in a chip: Energy as its badge, Power as its domain's rune after
/// the count, and a short word for what it pays only. Smaller when `chip` is too narrow.
pub fn pool_chip(painter: &Painter, canvas: &Canvas, chip: Rect, parts: &[PoolPart]) {
	let shape = rounded(chip, chip.height() / 2.0);
	canvas.draw_rrect(shape, &fill(theme::table()));
	canvas.draw_rrect(
		shape,
		&stroke(with_alpha(theme::ink(), 0.6), theme::LINE_HAIR_W),
	);
	let widths = pool_widths(painter, parts);
	let needed = widths.iter().sum::<f32>() + POOL_GAP * (parts.len() as f32 + 1.0);
	let s = (chip.width() / needed).min(1.0);
	let size = theme::TEXT_XS * s;
	let mut x = chip.center_x() - needed * s / 2.0 + POOL_GAP * s;
	for (part, width) in parts.iter().zip(widths) {
		let end = x + width * s;
		let amount = part.amount.to_string();
		let gem = |x: f32| {
			let d = POOL_GEM * s;
			Rect::from_xywh(x, chip.center_y() - d / 2.0, d, d)
		};
		let after = match part.what {
			Resource::Energy => {
				energy_badge(painter, canvas, gem(x), &amount);
				gem(x).right
			}
			Resource::Power(domain) => {
				let count = Rect::from_ltrb(x, chip.top, end, chip.bottom);
				painter.draw(canvas, &amount, count, Look::new(size, theme::ink()).bold());
				let gem = gem(x + painter.width(&amount, size, Face::Bold) + s);
				power_gem(canvas, gem, domain);
				gem.right
			}
		};
		if let Some(word) = part.only {
			let rect = Rect::from_ltrb(after + 3.0 * s, chip.top, end + 2.0, chip.bottom);
			painter.draw(canvas, word, rect, Look::new(size, theme::ink_muted()));
		}
		x = end + POOL_GAP * s;
	}
}

/// A Power symbol: the art packs' rune of its domain (of any domain), else a diamond in its
/// domain's color (striped for any domain).
pub fn power_gem(canvas: &Canvas, rect: Rect, domain: Option<Domain>) {
	let rune = match domain {
		Some(Domain::Fury) => "rune_fury",
		Some(Domain::Calm) => "rune_calm",
		Some(Domain::Mind) => "rune_mind",
		Some(Domain::Body) => "rune_body",
		Some(Domain::Chaos) => "rune_chaos",
		Some(Domain::Order) => "rune_order",
		None => "rune_rainbow",
	};
	if crate::riftbound::art::glyph(canvas, rune, rect) {
		return;
	}
	let size = rect.width().min(rect.height()) * 0.5;
	let (cx, cy) = (rect.center_x(), rect.center_y());
	let path = Path::polygon(
		&[
			Point::new(cx, cy - size),
			Point::new(cx + size * 0.8, cy),
			Point::new(cx, cy + size),
			Point::new(cx - size * 0.8, cy),
		],
		true,
		None,
		None,
	);
	match domain {
		Some(domain) => {
			canvas.draw_path(&path, &fill(domain_color(domain)));
		}
		None => {
			canvas.save();
			canvas.clip_path(&path, None, true);
			let colors = [
				Domain::Fury,
				Domain::Body,
				Domain::Order,
				Domain::Calm,
				Domain::Mind,
				Domain::Chaos,
			];
			let band = size * 2.0 / colors.len() as f32;
			for (index, domain) in colors.iter().enumerate() {
				canvas.draw_rect(
					Rect::from_xywh(
						cx - size,
						cy - size + band * index as f32,
						size * 2.0,
						band + 0.5,
					),
					&fill(domain_color(*domain)),
				);
			}
			canvas.restore();
		}
	}
	canvas.draw_path(&path, &stroke(theme::icon_outline(), size * 0.15));
}

// ==================
// MARK: Interface glyphs
// ==================

/// What a pack holds, for its icon in the pack list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackGlyph {
	Cards,
	Decks,
	Art,
}

/// A pack's icon: a rounded tile in its kind's color with a glyph (two cards, a list, a
/// picture), filling `rect`.
pub fn pack_icon(canvas: &Canvas, rect: Rect, glyph: PackGlyph) {
	let (ground, edge) = match glyph {
		PackGlyph::Cards => (
			crate::cardkit::theme::TAG_TIMING,
			crate::cardkit::theme::TAG_TIMING_EDGE,
		),
		PackGlyph::Decks => (
			crate::cardkit::theme::TAG_CONDITION,
			crate::cardkit::theme::TAG_CONDITION_EDGE,
		),
		PackGlyph::Art => (
			crate::cardkit::theme::TAG_TRIGGER,
			crate::cardkit::theme::TAG_TRIGGER_EDGE,
		),
	};
	let shape = rounded(rect, theme::RADIUS_BUTTON);
	canvas.draw_rrect(shape, &fill(ground));
	canvas.draw_rrect(shape, &stroke(edge, theme::LINE_HAIR_W));
	let size = rect.width().min(rect.height());
	let center = rect.center();
	let line = (size * 0.05).max(1.4);
	let ink = stroke(theme::ink(), line);
	match glyph {
		PackGlyph::Cards => {
			// Two cards, the back one turned.
			let card = Rect::from_xywh(-size * 0.17, -size * 0.23, size * 0.34, size * 0.46);
			canvas.save();
			canvas.translate(center + Point::new(-size * 0.06, 0.0));
			canvas.rotate(-12.0, None);
			canvas.draw_rrect(rounded(card, size * 0.05), &fill(ground));
			canvas.draw_rrect(rounded(card, size * 0.05), &ink);
			canvas.restore();
			canvas.save();
			canvas.translate(center + Point::new(size * 0.07, size * 0.02));
			canvas.rotate(8.0, None);
			canvas.draw_rrect(rounded(card, size * 0.05), &fill(ground));
			canvas.draw_rrect(rounded(card, size * 0.05), &ink);
			canvas.restore();
		}
		PackGlyph::Decks => {
			// A list: dots and lines.
			for row in 0..3 {
				let y = center.y + (row as f32 - 1.0) * size * 0.17;
				canvas.draw_circle((center.x - size * 0.18, y), line * 0.9, &fill(theme::ink()));
				canvas.draw_line(
					(center.x - size * 0.08, y),
					(center.x + size * 0.22, y),
					&ink,
				);
			}
		}
		PackGlyph::Art => {
			// A picture: a frame, a sun and a hill.
			let frame = Rect::from_xywh(
				center.x - size * 0.26,
				center.y - size * 0.2,
				size * 0.52,
				size * 0.4,
			);
			canvas.draw_rrect(rounded(frame, size * 0.05), &ink);
			canvas.draw_circle(
				(frame.left + size * 0.14, frame.top + size * 0.12),
				size * 0.05,
				&fill(theme::ink()),
			);
			let mut hill = skia_safe::PathBuilder::new();
			hill.move_to((frame.left + size * 0.04, frame.bottom - size * 0.04));
			hill.line_to((frame.left + size * 0.2, frame.top + size * 0.2));
			hill.line_to((frame.left + size * 0.3, frame.bottom - size * 0.12));
			hill.line_to((frame.left + size * 0.38, frame.top + size * 0.24));
			hill.line_to((frame.right - size * 0.04, frame.bottom - size * 0.04));
			hill.close();
			canvas.draw_path(&hill.detach(), &fill(theme::ink()));
		}
	}
}

/// The glyphs of the action bar's icons and buttons.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BarGlyph {
	/// Three stacked cards: the chain.
	Chain,
	/// A circular arrow: a turn. `Some(progress)` sweeps the circle as End is held.
	Turn(Option<f32>),
}

/// Draws `glyph`, `size` tall around `center`.
pub fn bar_icon(canvas: &Canvas, glyph: BarGlyph, center: Point, size: f32, color: Color) {
	let u = size;
	let mut stroke = stroke(color, (0.11 * u).max(1.6));
	stroke.set_stroke_cap(skia_safe::paint::Cap::Round);
	stroke.set_stroke_join(skia_safe::paint::Join::Round);
	match glyph {
		BarGlyph::Chain => {
			let mut thin = stroke.clone();
			thin.set_stroke_width((0.08 * u).max(1.3));
			for step in 0..3 {
				let d = step as f32 * 0.16;
				let card = Rect::from_xywh(
					center.x + (-0.38 + d) * u,
					center.y + (-0.44 + d) * u,
					0.48 * u,
					0.62 * u,
				);
				let shape = rounded(card, 0.08 * u);
				if step == 2 {
					canvas.draw_rrect(shape, &fill(color));
				} else {
					canvas.draw_rrect(shape, &thin);
				}
			}
		}
		BarGlyph::Turn(progress) => {
			let radius = 0.36 * u;
			let oval = Rect::from_xywh(
				center.x - radius,
				center.y - radius,
				radius * 2.0,
				radius * 2.0,
			);
			// The circle: three quarters and an arrowhead, or the part held so far.
			let (start, sweep) = match progress {
				Some(done) => (-90.0, 360.0 * done.clamp(0.0, 1.0)),
				None => (-60.0, 290.0),
			};
			if progress.is_some() {
				let mut faint = stroke.clone();
				faint.set_color(with_alpha(color, 0.3));
				canvas.draw_oval(oval, &faint);
			}
			canvas.draw_arc(oval, start, sweep, false, &stroke);
			// The arrowhead at the arc's end, pointing along it (clockwise).
			let end = (start + sweep).to_radians();
			let tip = Point::new(center.x + radius * end.cos(), center.y + radius * end.sin());
			let along = Point::new(-end.sin(), end.cos());
			let out = Point::new(end.cos(), end.sin());
			let h = 0.2 * u;
			let head = skia_safe::Path::polygon(
				&[
					tip + along * (h * 0.9),
					tip + out * (h * 0.7),
					tip - out * (h * 0.7),
				],
				true,
				None,
				None,
			);
			canvas.draw_path(&head, &fill(color));
		}
	}
}
