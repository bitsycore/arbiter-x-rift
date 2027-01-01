//! The card sheet: a right click on any card shows it over the whole screen, the printed image
//! (when the art pack has it, else the clean card) beside everything known about it: type line,
//! costs, Might, domains, tags, keywords, the rules text with its icons, what an Equipment gives,
//! the card's state on the table (in a game), how much of it the engine plays, its printing and
//! artist. A click, a right click or Esc closes it.

use crate::text::Look;
use arbiter_x_kernel::CardId;
use arbiter_x_kernel_rift::cards::{CardDef, CardType};
use arbiter_x_kernel_rift::pack::Status;
use arbiter_x_kernel_rift::view::CardView;
use skia_safe::{Canvas, Point, Rect};

use crate::riftbound::board::CARD_RATIO;
use crate::riftbound::paint::{self, CardSize, Painter};
use crate::theme;
use crate::ui;

/// A screen lower than this has no room for the sheet's panel: the sheet fills it.
const FULL_BELOW: f32 = 590.0;

/// True where the sheet fills the screen and scrolls: an upright one (a phone, a tablet)
/// and a page on a low one (a phone on its side).
pub fn full(width: f32, height: f32) -> bool {
	crate::riftbound::board::is_compact(width) || height < FULL_BELOW
}

/// The card shown, and its state on the table when it is a card in play.
#[derive(Clone)]
pub struct Inspect {
	pub card: CardId,
	pub live: Option<CardView>,
}

/// What the sheet shows beside the card itself (found by the app: catalog, game view).
#[derive(Default)]
pub struct Facts {
	pub status: Option<Status>,
	/// Whether the viewer controls the card in play.
	pub yours: bool,
	/// The unit an Equipment is attached to, by name.
	pub attached_to: Option<String>,
	/// The Equipment attached to a unit, by name.
	pub attachments: Vec<String>,
	/// The card a copy copies, by name.
	pub copy_of: Option<String>,
	/// Where a unit's Might comes from besides its printed value: each source by name (a
	/// battlefield, a unit, a legend, an Equipment, "Empowered") and what it gives.
	pub might_from: Vec<(String, i64)>,
	/// What changes the cost of a card in hand: each source by name (a card on the table,
	/// "your next card", "its own text").
	pub cost_from: Vec<String>,
	/// A showdown is under way (Might left unexplained is a combat bonus: Assault, Shield).
	pub in_showdown: bool,
}

/// The set and number of a printing key (`rb:ogn-001-298` → "OGN 001/298").
fn printing(card: &CardId) -> String {
	let key = card
		.0
		.split_once(':')
		.map_or(card.0.as_ref(), |(_, rest)| rest);
	let mut parts = key.split('-');
	match (parts.next(), parts.next(), parts.next()) {
		(Some(set), Some(number), Some(total)) => {
			format!("{} {number}/{total}", set.to_uppercase())
		}
		_ => key.to_string(),
	}
}

/// A title and its value, one line: "Might  3".
fn fact(painter: &Painter, canvas: &Canvas, x: f32, y: f32, width: f32, name: &str, value: &str) {
	painter.draw_at(
		canvas,
		name,
		x,
		y,
		Look::new(theme::TEXT_STRONG, theme::ink_muted()),
	);
	painter.draw(
		canvas,
		value,
		Rect::from_xywh(x + 150.0, y - 15.0, width - 150.0, 20.0),
		Look::new(theme::TEXT_LEAD, theme::ink()),
	);
}

/// A section title (the kit's: an upper-case label over a hairline); returns the y below.
fn heading(painter: &Painter, canvas: &Canvas, x: f32, y: f32, width: f32, title: &str) -> f32 {
	ui::section(painter, canvas, x, y, width, title)
}

/// A phone's sheet: where its close button is.
pub fn close_rect(screen: Rect) -> Rect {
	Rect::from_xywh(screen.right - 60.0, screen.top + 8.0, 50.0, 50.0)
}

/// Draws the sheet over `screen` (design units). A phone's close button (`close_rect`) is
/// the caller's to draw over it.
pub fn draw(
	canvas: &Canvas,
	painter: &Painter,
	card: &CardDef,
	live: Option<&CardView>,
	facts: &Facts,
	screen: Rect,
	scroll: &arbiter_x_kit::scroll::Scroll,
) {
	// A narrow window (a phone): the whole screen, the card on top, everything else under it,
	// scrolled by dragging; an X at the top right closes it (Back too).
	let compact = full(screen.width(), screen.height());
	let panel = if compact {
		screen
	} else {
		let panel_width = (screen.width() - 80.0).min(1500.0);
		Rect::from_xywh(
			screen.center_x() - panel_width / 2.0,
			screen.top + 36.0,
			panel_width,
			screen.height() - 72.0,
		)
	};
	let shape = ui::sheet(canvas, screen, panel);
	if compact {
		scroll.set_extent(panel, scroll.content_height().max(panel.height()));
		scroll.begin(canvas);
	}

	// The card: the printed image when there is one, else the clean card.
	let landscape = card.card_type == CardType::Battlefield;
	let image_rect = if compact {
		let (w, h) = if landscape {
			let w = panel.width() - 40.0;
			(w, w * CARD_RATIO)
		} else {
			let h = (panel.height() * 0.6).min((panel.width() - 60.0) / CARD_RATIO);
			(h * CARD_RATIO, h)
		};
		Rect::from_xywh(panel.center_x() - w / 2.0, panel.top + 64.0, w, h)
	} else {
		let room = panel.height() - 60.0;
		let (w, h) = if landscape {
			let w = (panel.width() * 0.5).min(room / CARD_RATIO);
			(w, w * CARD_RATIO)
		} else {
			(room * CARD_RATIO, room)
		};
		Rect::from_xywh(panel.left + 30.0, panel.top + 30.0 + (room - h) / 2.0, w, h)
	};
	let w = image_rect.width();
	ui::shadow(canvas, paint::rounded(image_rect, 16.0), 18.0, 8.0, 0.6);
	match painter.image(
		&card.id,
		canvas,
		image_rect,
		Rect::from_ltrb(0.0, 0.0, 1.0, 1.0),
	) {
		Some(image) => {
			canvas.save();
			canvas.clip_rrect(paint::rounded(image_rect, w * 0.045), None, true);
			paint::draw_cover(
				canvas,
				&image,
				Rect::from_ltrb(0.0, 0.0, 1.0, 1.0),
				image_rect,
				1.0,
			);
			canvas.restore();
		}
		None => paint::card_face(painter, canvas, image_rect, card, live, CardSize::Full),
	}

	// Everything known about it, on the right (under the card when compact; what does not fit
	// is cut at the panel's edge).
	let (x, mut y) = if compact {
		(panel.left + 18.0, image_rect.bottom + 6.0)
	} else {
		(image_rect.right + 40.0, panel.top + 34.0)
	};
	let width = panel.right - if compact { 18.0 } else { 30.0 } - x;
	// A phone's sheet is clipped by its scroll (a clip here would move with the content and
	// cut it where the screen ends).
	canvas.save();
	if !compact {
		canvas.clip_rrect(shape, None, true);
	}
	painter.draw(
		canvas,
		&card.name,
		Rect::from_xywh(x, y, width, 40.0),
		Look::new(theme::TEXT_SHEET_TITLE, theme::ink()).display(),
	);
	y += 48.0;
	let mark = if crate::riftbound::art::glyph_inked(
		canvas,
		paint::type_glyph(card),
		Rect::from_xywh(x, y + 1.0, 22.0, 22.0),
		theme::ink_muted(),
	) {
		28.0
	} else {
		0.0
	};
	painter.draw(
		canvas,
		&paint::type_line(card),
		Rect::from_xywh(x + mark, y, width - mark, 24.0),
		Look::new(theme::TEXT_HEAD, theme::ink_muted()),
	);
	y += 38.0;

	// Costs, Might and domains in one row of chips.
	let mut chip_x = x;
	if card.energy_cost > 0
		|| matches!(
			card.card_type,
			CardType::Unit | CardType::Spell | CardType::Gear
		) {
		paint::energy_badge(
			painter,
			canvas,
			Rect::from_xywh(chip_x, y, 34.0, 34.0),
			&card.energy_cost.to_string(),
		);
		chip_x += 44.0;
	}
	for _ in 0..card.power_cost {
		let domain = (card.domains.len() == 1).then(|| card.domains[0]);
		paint::power_gem(canvas, Rect::from_xywh(chip_x, y + 3.0, 28.0, 28.0), domain);
		chip_x += 34.0;
	}
	if let Some(might) = card.might {
		chip_x += 8.0;
		painter.draw_at(
			canvas,
			&format!("{might} Might"),
			chip_x,
			y + 24.0,
			Look::new(theme::TEXT_HEADING, theme::ink()).bold(),
		);
		chip_x += painter.width(
			&format!("{might} Might"),
			theme::TEXT_HEADING,
			crate::text::Face::Bold,
		) + 20.0;
	}
	for domain in &card.domains {
		let name = crate::riftbound::domains::domain_name(*domain);
		let chip_w = painter.width(name, theme::TEXT_STRONG, crate::text::Face::Bold) + 38.0;
		let chip = Rect::from_xywh(chip_x, y + 4.0, chip_w, 26.0);
		canvas.draw_rrect(
			paint::rounded(chip, 13.0),
			&paint::fill(theme::control_fill()),
		);
		canvas.draw_rrect(
			paint::rounded(chip, 13.0),
			&paint::stroke(theme::line_soft(), theme::LINE_HAIR_W),
		);
		canvas.draw_circle(
			Point::new(chip.left + 15.0, chip.center_y()),
			5.0,
			&paint::fill(paint::domain_color(*domain)),
		);
		painter.draw(
			canvas,
			name,
			Rect::from_ltrb(chip.left + 26.0, chip.top, chip.right - 10.0, chip.bottom),
			Look::new(theme::TEXT_STRONG, theme::ink()).bold(),
		);
		chip_x += chip_w + 8.0;
	}
	y += 56.0;

	// The rules text, icons drawn.
	if let Some(text) = card.text.as_deref().filter(|text| !text.trim().is_empty()) {
		y = heading(painter, canvas, x, y, width, "Text");
		let laid = painter.card_rules(text, width, theme::TEXT_HEADING, theme::ink());
		painter.paint_rules(canvas, &laid, Point::new(x, y));
		y += laid.0.height() + 18.0;
	}
	if let Some(grant) = &card.equipment {
		let mut gives = Vec::new();
		if grant.might > 0 {
			gives.push(format!("+{} Might", grant.might));
		}
		gives.extend(
			grant
				.keywords
				.iter()
				.map(|key| crate::riftbound::keywords::display(key).unwrap_or_else(|| key.clone()))
				.chain(crate::riftbound::keywords::prohibition_names(
					&grant.prohibitions,
				)),
		);
		if !gives.is_empty() {
			y = heading(
				painter,
				canvas,
				x,
				y,
				width,
				"Gives the unit it is attached to",
			);
			y += painter.wrapped(
				canvas,
				&gives.join(", "),
				Rect::from_xywh(x, y, width, 200.0),
				theme::TEXT_HEAD,
				theme::ink(),
			) + 18.0;
		}
	}
	let given: Vec<String> = live
		.map(crate::riftbound::keywords::given_this_turn)
		.unwrap_or_default();
	let words = crate::riftbound::keywords::on_card(card, &given);
	if !words.is_empty() {
		y = heading(painter, canvas, x, y, width, "Keywords");
		let tag_size = theme::TEXT_BODY;
		let wide = |word: &str| paint::tag_box(painter, word, tag_size, false).0;
		let tag_w = words
			.iter()
			.map(|word| wide(word))
			.fold(0.0f32, f32::max)
			.min(width * 0.35);
		for word in &words {
			paint::keyword_tag(
				painter,
				canvas,
				Rect::from_xywh(x, y, wide(word).min(tag_w), 24.0),
				word,
				tag_size,
				false,
			);
			let text = crate::riftbound::keywords::explain(word).unwrap_or_default();
			let used = painter.wrapped(
				canvas,
				text,
				Rect::from_xywh(x + tag_w + 12.0, y + 1.0, width - tag_w - 12.0, 200.0),
				theme::TEXT_LEAD,
				theme::ink(),
			);
			y += used.max(24.0) + 8.0;
		}
		y += 10.0;
	}

	// The card on the table.
	if let Some(live) = live {
		y = heading(painter, canvas, x, y, width, "On the table");
		let mut rows: Vec<(&str, String)> = Vec::new();
		rows.push((
			"Controller",
			if facts.yours {
				"You".into()
			} else {
				crate::riftbound::session::opponent()
			},
		));
		let mut bonuses: Vec<String> = Vec::new();
		if let Some(might) = live.might {
			let base = card.might.unwrap_or(0);
			let mut value = format!("{might}");
			// Every part, source by source: printed, auras and Equipment, buff, this turn, and
			// what is left (combat keywords, a changed base Might).
			let mut known = base as i64;
			for (source, amount) in &facts.might_from {
				bonuses.push(format!("{amount:+} {source}"));
				known += amount;
			}
			if live.buffed {
				bonuses.push("+1 buff".into());
				known += 1;
			}
			if live.might_bonus != 0 {
				bonuses.push(format!("{:+} this turn", live.might_bonus));
				known += live.might_bonus as i64;
			}
			let left = might as i64 - known.max(0);
			if left != 0 {
				let why = if facts.in_showdown {
					"in combat"
				} else {
					"other"
				};
				bonuses.push(format!("{left:+} {why}"));
			}
			if !bonuses.is_empty() {
				value.push_str(&format!(" (printed {base})"));
			}
			rows.push(("Might", value));
		}
		for bonus in &bonuses {
			rows.push(("", bonus.clone()));
		}
		// In hand: what it costs now, and what changes it.
		if let Some((energy, power)) = &live.cost {
			let cost = |energy: u32, power: usize| match power {
				0 => format!("{energy} Energy"),
				_ => format!("{energy} Energy, {power} Power"),
			};
			rows.push((
				"Cost",
				format!(
					"{} (printed {})",
					cost(*energy, power.len()),
					cost(card.energy_cost, card.power_cost as usize)
				),
			));
			for source in &facts.cost_from {
				rows.push(("", source.clone()));
			}
		}
		if live.damage > 0 {
			rows.push(("Damage", live.damage.to_string()));
		}
		let mut state = vec![if live.exhausted { "Exhausted" } else { "Ready" }];
		for (flag, word) in [
			(live.stunned, "Stunned"),
			(live.empowered, "Empowered"),
			(live.buffed, "Buffed"),
		] {
			if flag {
				state.push(word);
			}
		}
		rows.push(("State", state.join(", ")));
		let given = crate::riftbound::keywords::given_this_turn(live);
		if !given.is_empty() {
			let shown: Vec<String> = given
				.iter()
				.map(|key| crate::riftbound::keywords::display(key).unwrap_or_else(|| key.clone()))
				.collect();
			rows.push(("This turn", shown.join(", ")));
		}
		if let Some(unit) = &facts.attached_to {
			rows.push(("Attached to", unit.clone()));
		}
		if !facts.attachments.is_empty() {
			rows.push(("Equipment", facts.attachments.join(", ")));
		}
		if let Some(copy) = &facts.copy_of {
			rows.push(("Copy of", copy.clone()));
		}
		for (name, value) in rows {
			if name == "Art" {
				crate::riftbound::art::glyph_inked(
					canvas,
					"artist",
					Rect::from_xywh(x + 126.0, y + 2.0, 18.0, 18.0),
					theme::ink_muted(),
				);
			}
			fact(painter, canvas, x, y + 16.0, width, name, &value);
			y += 26.0;
		}
		y += 12.0;
	}

	// About the card.
	y = heading(painter, canvas, x, y, width, "Card");
	let mut rows: Vec<(&str, String)> = vec![("Printing", printing(&card.id))];
	if let Some(status) = facts.status {
		rows.push((
			"In this engine",
			match status {
				Status::Implemented => "Fully played".to_string(),
				Status::Partial => "Partly played (some of its text does nothing)".to_string(),
				Status::Missing => "Not played (only its stats)".to_string(),
			},
		));
	}
	if card.unique {
		rows.push(("Copies", "Unique: one at a time".into()));
	}
	if let Some(artist) = painter.art.as_ref().and_then(|art| art.artist(&card.id)) {
		rows.push(("Art", artist.to_string()));
	}
	for (name, value) in rows {
		fact(painter, canvas, x, y + 16.0, width, name, &value);
		y += 26.0;
	}

	canvas.restore();
	if compact {
		scroll.set_extent(panel, y - panel.top + 40.0);
		scroll.end(canvas, panel.right - 8.0, &crate::theme::scroll());
		return;
	}
	painter.draw(
		canvas,
		"Click, right click or Esc to close",
		Rect::from_xywh(x, panel.bottom - 40.0, width, 20.0),
		Look::new(theme::TEXT_BODY, theme::ink_muted()).right(),
	);
}
