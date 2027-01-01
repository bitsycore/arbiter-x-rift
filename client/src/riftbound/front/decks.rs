//! The decks page and a deck's page: the grid of decks, the import dialog, a deck's numbers and tiles.

use super::*;
use crate::text::Look;
use arbiter_x_kit::layout::{Area, Cut, FILL};
use arbiter_x_kit::theme::look;
use arbiter_x_kit::{cols, rows};
use arbiter_x_kit_card::decks::{self, Line};

impl Front {
	pub(super) fn draw_decks(&self, canvas: &Canvas, painter: &Painter, catalog: &Catalog) {
		self.top_bar(canvas, painter, "Decks");
		let decks = self.shown_decks(catalog, false);
		let grid_top = self.deck_tools(canvas, painter, decks.len(), true);
		self.deck_grid(
			canvas,
			painter,
			catalog,
			grid_top,
			&decks,
			None,
			true,
			Hit::DeckBox,
		);
	}

	pub(super) fn draw_deck(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		catalog: &Catalog,
		index: usize,
	) {
		let ui = self.ui(canvas, painter);
		let Some(deck) = catalog.decks.get(index) else {
			return;
		};
		if self.upright() {
			self.draw_deck_phone(canvas, painter, catalog, index);
			return;
		}
		self.top_bar(canvas, painter, &deck.label);
		let pool = catalog.pool();
		// The legend, large; the list as card tiles; the numbers and the buttons.
		let page = self.screen().trim(40.0, 100.0, 40.0, 30.0);
		let [legend_column, _, list_area, _, side] =
			cols!(page, 0.0; 280.0, 40.0, 340.0, 30.0, FILL);
		let [legend_rect, origin_at] =
			rows!(legend_column.top_strip(280.0 / CARD_RATIO + 36.0), 14.0; FILL, 22.0);
		if let Some(card) = deck.legend().and_then(|id| pool.get(id)) {
			ui::shadow(canvas, paint::rounded(legend_rect, 12.0), 12.0, 8.0, 0.6);
			paint::card_face(painter, canvas, legend_rect, card, None, CardSize::Full);
			ui.spot(legend_rect, Hit::Look(card.id.clone()));
		}
		let origin = match deck.origin {
			Origin::Starter => "Official starter".to_string(),
			Origin::Level(level) => format!("Researched list · level {level}"),
			Origin::Mine => "My deck".to_string(),
		};
		ui.text(
			origin_at,
			&origin,
			look::lead().color(theme::ink_muted()).center(),
		);
		let mut buttons_top = 560.0;
		// A short window: the buttons go in the top bar, where they always show.
		let bar = self.screen().trim(0.0, 22.0, 24.0, 0.0).top_strip(44.0);
		if let Some(list) = &deck.list {
			let draft = Draft::from_list(&deck.name, list, None);
			self.deck_tiles(canvas, painter, catalog, list_area, &draft, false);
			let bottom = self.deck_numbers(canvas, painter, catalog, deck, &draft, side.left);
			buttons_top = bottom + 28.0;
		} else {
			ui.text(
				list_area,
				deck.problem.as_deref().unwrap_or("unreadable"),
				look::lead().color(theme::ink_muted()),
			);
		}
		// Play stands taller than the others, which sit on its middle.
		let short = buttons_top + 64.0 > page.bottom;
		let mut buttons = Cut::row(
			if short {
				bar.right_strip(680.0_f32.min(bar.width() - 560.0))
			} else {
				Rect::from_ltrb(side.left, buttons_top, side.right, buttons_top + 64.0)
			},
			if short { 10.0 } else { 16.0 },
		);
		if deck.playable() {
			ui.button(
				buttons.take(if short { 170.0 } else { 200.0 }),
				"Play this deck",
				Style::Primary,
				Hit::PlayDeck(index),
			);
		}
		if deck.list.is_some() {
			let label = if deck.origin == Origin::Mine {
				"Edit"
			} else {
				"Copy and edit"
			};
			ui.button(
				buttons.take(170.0).pad_xy(0.0, 8.0),
				label,
				Style::Normal,
				Hit::EditDeck(index),
			);
			ui.button(
				buttons.take(130.0).pad_xy(0.0, 8.0),
				"Export",
				Style::Normal,
				Hit::ExportDeck(index),
			);
		}
		if deck.origin == Origin::Mine {
			ui.button(
				buttons.take(120.0).pad_xy(0.0, 8.0),
				"Delete",
				Style::Danger,
				Hit::DeleteDeck(index),
			);
		}
	}

	/// The import dialog over the page: a text area with the list (pasted in, edited), then
	/// Paste, Cancel and Import.
	pub(super) fn draw_import(&self, canvas: &Canvas, painter: &Painter, text: &str) {
		let ui = self.ui(canvas, painter);
		// As tall as the page allows, less the dialog's own title and buttons.
		let body = ui.dialog(
			arbiter_x_kit::widgets::Dialog::new("Import a deck list")
				.width(560.0)
				.body((self.height() - 140.0).min(620.0) - 156.0)
				.button("Import", Style::Primary, Hit::ImportConfirm)
				.button("Cancel", Style::Ghost, Hit::ImportCancel)
				.button_left("Paste", Style::Normal, Hit::ImportPaste),
		);
		ui.area(
			body,
			text,
			"Paste or type a list:\nLegend:\n1 …\nChampion:\n1 …\nMainDeck:\n3 …\nBattlefields:\n1 …\nRunes:\n7 …",
			Hit::Field(Field::DeckText),
		);
	}

	/// A deck's page on a phone: the legend and the buttons (play, edit or copy, export,
	/// delete) side by side, then the whole list in one scrolling column (a card opens whole).
	pub(super) fn draw_deck_phone(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		catalog: &Catalog,
		index: usize,
	) {
		let ui = self.ui(canvas, painter);
		let Some(deck) = catalog.decks.get(index) else {
			return;
		};
		self.top_bar(canvas, painter, &deck.label);
		let pool = catalog.pool();
		let page = self.screen().trim(16.0, 86.0, 16.0, 16.0);
		let [legend_column, side] = cols!(page, 14.0; 118.0, FILL);
		let legend_rect = legend_column.top_strip(118.0 / CARD_RATIO);
		if let Some(card) = deck.legend().and_then(|id| pool.get(id)) {
			ui::shadow(canvas, paint::rounded(legend_rect, 8.0), 8.0, 5.0, 0.5);
			paint::card_face(painter, canvas, legend_rect, card, None, CardSize::Small);
			ui.spot(legend_rect, Hit::Look(card.id.clone()));
		}
		let origin = match deck.origin {
			Origin::Starter => "Official starter".to_string(),
			Origin::Level(level) => format!("Researched · level {level}"),
			Origin::Mine => "My deck".to_string(),
		};
		let mut column = Cut::column(side, 6.0);
		ui.text(column.take(18.0), &origin, look::note());
		if deck.playable() {
			ui.button(
				column.take(40.0),
				"Play this deck",
				Style::Primary,
				Hit::PlayDeck(index),
			);
		}
		if deck.list.is_some() {
			let label = if deck.origin == Origin::Mine {
				"Edit"
			} else {
				"Copy and edit"
			};
			ui.button(
				column.take(40.0),
				label,
				Style::Normal,
				Hit::EditDeck(index),
			);
			ui.button(
				column.take(40.0),
				"Export list",
				Style::Normal,
				Hit::ExportDeck(index),
			);
		}
		if deck.origin == Origin::Mine {
			ui.button(
				column.take(40.0),
				"Delete",
				Style::Danger,
				Hit::DeleteDeck(index),
			);
		}
		let top = legend_rect.bottom.max(column.rest().top) + 14.0;
		let area = Rect::from_ltrb(page.left, top, page.right, page.bottom);
		match &deck.list {
			Some(list) => {
				let draft = Draft::from_list(&deck.name, list, None);
				self.deck_tiles(canvas, painter, catalog, area, &draft, false);
			}
			None => {
				painter.wrapped(
					canvas,
					deck.problem.as_deref().unwrap_or("unreadable"),
					area,
					theme::TEXT_STRONG,
					theme::ink_muted(),
				);
			}
		}
	}

	/// The right side of a deck page: the Energy curve and the deck's make-up, the runes by
	/// domain, and the battlefields as art tiles.
	pub(super) fn deck_numbers(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		catalog: &Catalog,
		deck: &deckbuild::DeckEntry,
		draft: &Draft,
		left: f32,
	) -> f32 {
		let ui = self.ui(canvas, painter);
		let pool = catalog.pool();
		let right = self.width - 40.0;
		let stats = Rect::from_ltrb(left, 100.0, right, 440.0);
		ui::panel(canvas, stats, false);
		let main: Vec<CardId> = draft.main.iter().chain(&draft.champion).cloned().collect();
		let cards: Vec<&CardDef> = main.iter().filter_map(|id| pool.get(id)).collect();
		// The make-up counts the main deck as the list beside it does (the champion apart).
		let listed: Vec<&CardDef> = draft.main.iter().filter_map(|id| pool.get(id)).collect();
		let curve_w = (stats.width() * 0.5 - 48.0).clamp(240.0, 420.0);
		painter.draw_at(
			canvas,
			"Energy curve",
			stats.left + 24.0,
			stats.top + 28.0,
			Look::new(theme::TEXT_LEAD, theme::ink()).bold(),
		);
		decks::curve(
			painter,
			canvas,
			Rect::from_xywh(stats.left + 24.0, stats.top + 40.0, curve_w, 160.0),
			&deckbuild::curve(pool, &main),
		);
		let average = if cards.is_empty() {
			0.0
		} else {
			cards
				.iter()
				.map(|card| card.energy_cost as f32)
				.sum::<f32>()
				/ cards.len() as f32
		};
		let lines = [
			format!("Average Energy cost {average:.1}"),
			format!(
				"{} of {} main deck cards fully played by the engine",
				main.len() - deck.unfinished,
				main.len()
			),
			match &deck.problem {
				Some(problem) => format!("Not playable: {problem}"),
				None => "Ready to play".to_string(),
			},
		];
		let mut rows = Cut::column(stats.trim(24.0, 236.0, 24.0, 0.0), 4.0);
		for (row, line) in lines.iter().enumerate() {
			let look = if row == 2 && deck.problem.is_some() {
				look::lead().color(theme::ink_muted())
			} else {
				look::lead()
			};
			ui.text(
				rows.take(24.0),
				line,
				if row == 2 { look.bold() } else { look },
			);
		}
		// The make-up: one bar split by card type, then the runes by domain.
		let column = Rect::from_ltrb(
			stats.left + 24.0 + curve_w + 48.0,
			stats.top + 28.0,
			stats.right - 24.0,
			stats.bottom,
		);
		if column.width() > 160.0 {
			painter.draw_at(
				canvas,
				"Make-up",
				column.left,
				column.top,
				Look::new(theme::TEXT_LEAD, theme::ink()).bold(),
			);
			let kinds = [
				(CardType::Unit, 0.92),
				(CardType::Spell, 0.6),
				(CardType::Gear, 0.32),
			];
			let total = listed.len().max(1) as f32;
			let bar = Rect::from_xywh(column.left, column.top + 18.0, column.width(), 12.0);
			canvas.save();
			canvas.clip_rrect(paint::rounded(bar, 6.0), None, true);
			let mut x = bar.left;
			for (kind, shade) in kinds {
				let count = listed.iter().filter(|card| card.card_type == kind).count();
				let part = bar.width() * count as f32 / total;
				canvas.draw_rect(
					Rect::from_xywh(x, bar.top, part, bar.height()),
					&paint::fill(theme::ink().with_a((255.0 * shade) as u8)),
				);
				x += part;
			}
			canvas.restore();
			let mut rows = Cut::column(column.trim(0.0, 48.0, 0.0, 0.0), 4.0);
			for (kind, shade) in kinds {
				let count = listed.iter().filter(|card| card.card_type == kind).count();
				let row = rows.take(22.0);
				canvas.draw_circle(
					Point::new(row.left + 5.0, row.center_y()),
					5.0,
					&paint::fill(theme::ink().with_a((255.0 * shade) as u8)),
				);
				let words = row.trim(18.0, 0.0, 0.0, 0.0);
				ui.text(
					words,
					kind_label(kind),
					look::strong().face(paint::Face::Regular),
				);
				ui.text(words, &count.to_string(), look::strong().right());
			}
			let runes_top = bar.bottom + 18.0 + 3.0 * 26.0 + 22.0;
			painter.draw_at(
				canvas,
				"Runes",
				column.left,
				runes_top,
				Look::new(theme::TEXT_LEAD, theme::ink()).bold(),
			);
			let mut domains: Vec<(Domain, usize)> = Vec::new();
			for card in draft.runes.iter().filter_map(|id| pool.get(id)) {
				for domain in &card.domains {
					match domains.iter_mut().find(|(each, _)| each == domain) {
						Some((_, count)) => *count += 1,
						None => domains.push((*domain, 1)),
					}
				}
			}
			let mut rows = Cut::column(
				Rect::from_ltrb(column.left, runes_top + 14.0, column.right, f32::MAX),
				6.0,
			);
			for (domain, count) in &domains {
				let row = rows.take(22.0);
				let name = crate::riftbound::domains::domain_name(*domain);
				let laid = painter.rules(
					&format!("[{name}]  {name}"),
					200.0,
					theme::TEXT_STRONG,
					theme::ink(),
				);
				painter.paint_rules(canvas, &laid, Point::new(row.left, row.top));
				ui.text(row, &count.to_string(), look::strong().right());
			}
		}
		// The battlefields, as their art.
		let fields: Vec<&CardDef> = draft
			.battlefields
			.iter()
			.filter_map(|id| pool.get(id))
			.collect();
		if fields.is_empty() {
			return stats.bottom;
		}
		let top = stats.bottom + 24.0;
		// A short window shows them lower, or not at all: the list beside has them.
		let room = self.height() - 30.0 - top - 34.0;
		if room < 56.0 {
			return stats.bottom;
		}
		painter.draw_at(
			canvas,
			"Battlefields",
			left + 4.0,
			top + 18.0,
			Look::new(theme::TEXT_LEAD, theme::ink()).bold(),
		);
		let gap = 14.0;
		let count = fields.len() as f32;
		let tile_w = ((right - left - gap * (count - 1.0)) / count).min(300.0);
		let tile_h = (tile_w * 0.5).min(300.0).min(room);
		let mut tiles = Cut::row(
			Rect::from_ltrb(left, top + 34.0, right, top + 34.0 + tile_h),
			gap,
		);
		for card in fields {
			let rect = tiles.take(tile_w);
			let hit = Hit::Look(card.id.clone());
			let hover = ui.over(&hit);
			let shape = paint::rounded(rect, theme::RADIUS_BUTTON_SMALL);
			canvas.draw_rrect(shape, &paint::fill(theme::rail()));
			canvas.save();
			canvas.clip_rrect(shape, None, true);
			if let Some(image) = painter.image(&card.id, canvas, rect, paint::BATTLEFIELD_PICTURE) {
				paint::draw_cover(canvas, &image, paint::BATTLEFIELD_PICTURE, rect, 1.0);
			}
			let shade = Rect::from_ltrb(rect.left, rect.bottom - 54.0, rect.right, rect.bottom);
			canvas.draw_rect(
				shade,
				&ui::vertical(shade, theme::table().with_a(0), theme::table().with_a(235)),
			);
			if painter.banned(&card.id) {
				paint::banned_band(painter, canvas, rect);
			}
			canvas.restore();
			ui.text(
				rect.trim(12.0, 0.0, 12.0, 8.0).bottom_strip(24.0),
				&card.name,
				look::strong(),
			);
			canvas.draw_rrect(
				shape,
				&paint::stroke(
					if hover {
						theme::ink_muted()
					} else {
						theme::line_hair()
					},
					theme::LINE_HAIR_W,
				),
			);
			ui.spot(rect, hit);
		}
		top + 34.0 + tile_h
	}

	/// A deck as card tiles grouped by section, scrolled by `list`.
	pub(super) fn deck_tiles(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		catalog: &Catalog,
		area: Rect,
		draft: &Draft,
		removable: bool,
	) {
		let ui = self.ui(canvas, painter);
		let pool = catalog.pool();
		let mut lines = Vec::new();
		for section in draft.sections(pool) {
			let cards = draft.cards(section);
			// A deck that is only shown has no empty sideboard to fill.
			if section == Section::Sideboard && cards.is_empty() && !removable {
				continue;
			}
			let count = draft.count(section);
			lines.push(Line::Section {
				title: section.label(),
				count: format!("{count}/{}", section.size()),
				full: section.complete(count) && count > 0,
			});
			let entries = deckbuild::grouped(pool, &cards);
			let mut kind = None;
			for (count, card) in entries.iter().copied() {
				if section == Section::Main && kind != Some(card.card_type) {
					kind = Some(card.card_type);
					let same = |other: &&CardDef| other.card_type == card.card_type;
					let same = entries.iter().filter(|(_, other)| same(other));
					lines.push(Line::Kind {
						label: kind_label(card.card_type),
						copies: same.map(|(copies, _)| copies).sum(),
					});
				}
				lines.push(Line::Card((section, count, card)));
			}
		}
		decks::deck(
			&ui,
			Hit::List,
			area,
			&lines,
			|rect, (section, count, card)| {
				let hit = if removable {
					Hit::Remove(*section, card.id.clone())
				} else {
					Hit::Look(card.id.clone())
				};
				card_tile(canvas, painter, rect, card, *count, ui.over(&hit));
				ui.spot(rect, hit);
			},
		);
	}
}

/// What a deck box shows of a deck: one of the catalog's, or the other player's as a room
/// tells it (a name and a legend: no origin).
pub(super) struct DeckFace<'a> {
	pub label: &'a str,
	pub legend: Option<&'a CardId>,
	pub origin: Option<Origin>,
	pub playable: bool,
	/// Its cards the engine does not fully play.
	pub unfinished: usize,
	/// It holds a banned card.
	pub banned: bool,
}

/// A deck box: the legend's art, the deck's name, its domains and where it comes from.
pub(super) fn deck_box(
	canvas: &Canvas,
	painter: &Painter,
	catalog: &Catalog,
	rect: Rect,
	index: usize,
	selected: bool,
	hover: bool,
) {
	let deck = &catalog.decks[index];
	let face = DeckFace {
		label: &deck.label,
		legend: deck.legend(),
		origin: Some(deck.origin),
		playable: deck.playable(),
		unfinished: deck.unfinished,
		banned: deck.banned,
	};
	deck_face(canvas, painter, catalog, rect, &face, (selected, hover));
}

/// A deck box of `deck`; `selected` rings it, `hover` lifts it.
pub(super) fn deck_face(
	canvas: &Canvas,
	painter: &Painter,
	catalog: &Catalog,
	rect: Rect,
	deck: &DeckFace,
	(selected, hover): (bool, bool),
) {
	// Everything inside follows the box's size (the zoom slider).
	let s = rect.width() / 176.0;
	let legend = deck.legend.and_then(|id| catalog.pool().get(id));
	let lifted = if hover {
		rect.with_offset((0.0, -4.0))
	} else {
		rect
	};
	let shape = paint::rounded(lifted, crate::cardkit::sizes::RADIUS_CARD_HAND);
	ui::shadow(canvas, shape, 10.0, if hover { 12.0 } else { 6.0 }, 0.5);
	let (name, tier) = match deck.label.split_once(" · ") {
		Some((name, tier)) => (name, tier),
		None => (deck.label, ""),
	};
	// A tier that only says a level is left to the level's chip.
	const LEVEL_WORDS: [&str; 6] = [
		"official",
		"starter",
		"beginner",
		"intermediate",
		"confirmed",
		"champion",
	];
	let tier = if deck.origin != Some(Origin::Mine)
		&& LEVEL_WORDS
			.iter()
			.any(|word| tier.eq_ignore_ascii_case(word))
	{
		""
	} else {
		tier
	};
	// A legend's subtitle, when the label has one (a champion with several legends).
	let (name, subtitle) = match name.split_once(", ") {
		Some((name, subtitle)) if legend.is_some() => (name, Some(subtitle)),
		_ => (name, None),
	};
	// A card-like box: the legend's art on top, a plain body with the name below.
	let body_h = if subtitle.is_some() { 82.0 } else { 70.0 } * s;
	canvas.save();
	canvas.clip_rrect(shape, None, true);
	canvas.draw_rect(lifted, &paint::fill(theme::card_body()));
	let art = Rect::from_ltrb(
		lifted.left,
		lifted.top,
		lifted.right,
		lifted.bottom - body_h,
	);
	match legend.and_then(|legend| painter.image(&legend.id, canvas, art, paint::art_window(false)))
	{
		Some(image) => paint::draw_cover(canvas, &image, paint::art_window(false), art, 1.0),
		None => {
			let ground = legend.map_or(crate::cardkit::theme::mat(), paint::card_ground);
			canvas.draw_rect(art, &paint::fill(ground));
		}
	}
	canvas.restore();
	let alpha = if hover { 1.0 } else { 0.7 };
	canvas.draw_rrect(
		shape,
		&match legend {
			Some(legend) => {
				paint::edge_stroke(legend, rect, crate::cardkit::sizes::CARD_EDGE_W, alpha)
			}
			None => paint::stroke(
				paint::with_alpha(theme::line_soft(), alpha),
				crate::cardkit::sizes::CARD_EDGE_W,
			),
		},
	);
	if selected {
		ui::act_ring(canvas, shape, false);
	}
	painter.draw(
		canvas,
		name,
		Rect::from_xywh(
			lifted.left + 12.0 * s,
			lifted.bottom - body_h + 10.0 * s,
			lifted.width() - 24.0 * s,
			26.0 * s,
		),
		Look::new(17.0 * s, theme::ink()).display(),
	);
	if let Some(subtitle) = subtitle {
		painter.draw(
			canvas,
			subtitle,
			Rect::from_xywh(
				lifted.left + 12.0 * s,
				lifted.bottom - body_h + 34.0 * s,
				lifted.width() - 24.0 * s,
				16.0 * s,
			),
			Look::new(12.0 * s, theme::ink_muted()),
		);
	}
	let row = Rect::from_xywh(
		lifted.left + 12.0 * s,
		lifted.bottom - 30.0 * s,
		lifted.width() - 24.0 * s,
		18.0 * s,
	);
	let mut dots_end = row.left;
	if let Some(legend) = legend {
		for (position, domain) in legend.domains.iter().enumerate() {
			let center = Point::new(
				row.left + 5.0 * s + position as f32 * 15.0 * s,
				row.center_y(),
			);
			let gem = 7.0 * s;
			paint::power_gem(
				canvas,
				Rect::from_xywh(center.x - gem, center.y - gem, gem * 2.0, gem * 2.0),
				Some(*domain),
			);
			dots_end = center.x + 5.0 * s;
		}
	}
	// The tier at the right, after the dots (shrunk, then cut, when the box is small).
	painter.draw(
		canvas,
		tier,
		Rect::from_ltrb(dots_end + 6.0 * s, row.top, row.right, row.bottom),
		Look::new((theme::TYPE_BODY - 1.0) * s, theme::ink_muted()).right(),
	);
	let badge = match deck.origin {
		Some(Origin::Starter) => "Starter".to_string(),
		Some(Origin::Level(level)) => super::play::level_name(level).to_string(),
		Some(Origin::Mine) => "Mine".to_string(),
		None => String::new(),
	};
	// Chips stay readable on small boxes (at least 80% of their size).
	let chip_s = s.max(0.8);
	let margin = 8.0 * s;
	let mut badge_right = lifted.left + margin;
	if !badge.is_empty() {
		ui::glass_chip(
			painter,
			canvas,
			&badge,
			Point::new(lifted.left + margin, lifted.top + margin),
			false,
			theme::ink(),
			chip_s,
		);
		badge_right += ui::glass_chip_width(painter, &badge, chip_s);
	}
	if deck.banned {
		paint::banned_band(painter, canvas, art);
	}
	if !deck.playable {
		canvas.draw_rrect(shape, &paint::fill(theme::shade_unplayable()));
		painter.draw(
			canvas,
			"can't play",
			art,
			Look::new(16.0 * s, theme::ink_muted()).bold().center(),
		);
	} else if deck.unfinished > 0 {
		// Cards the engine does not fully play: the warning sign, with their count when it fits
		// beside the origin chip.
		let note = format!("{}", deck.unfinished);
		let width = ui::glass_chip_width(painter, &note, chip_s);
		let size = 20.0 * chip_s;
		let right = lifted.right - margin;
		let fits = right - width - size > badge_right + 4.0 * s;
		let sign_right = if fits { right - width - 3.0 * s } else { right };
		if sign_right - size > badge_right {
			paint::warning_sign(
				painter,
				canvas,
				Point::new(sign_right - size / 2.0, lifted.top + margin + size / 2.0),
				size,
				arbiter_x_kernel_rift::pack::Status::Partial,
			);
		}
		if fits {
			ui::glass_chip(
				painter,
				canvas,
				&note,
				Point::new(right, lifted.top + margin),
				true,
				theme::ink(),
				chip_s,
			);
		}
	}
}

/// A card type's header label in a deck list.
pub(super) fn kind_label(kind: CardType) -> &'static str {
	TYPES
		.iter()
		.find(|(each, _)| *each == kind)
		.map_or("Cards", |(_, label)| label)
}
