//! The Play page: who you play first (a bot, someone on the network or online, two bots), the
//! decks face to face, each opening the picker (`draw_deck_picker`), and that way's settings
//! with the main button on a panel: at the right on a wide window, at the bottom on a phone.
//! A new setting is a row of that panel (`play_options`).

use super::decks::deck_box;
use super::*;
use crate::text::Look;
use arbiter_x_kit::cols;
use arbiter_x_kit::layout::{Area, Cut, FILL};

/// A deck box's height for its width.
pub(super) const SLOT_RATIO: f32 = 236.0 / 176.0;

/// The height of one of the custom bot's settings, its label over its chips.
const CUSTOM_ROW: f32 = 58.0;

/// Two bots to watch are a development tool: a build that is given away has no such tab.
pub(crate) const WATCHABLE: bool = cfg!(debug_assertions);

/// A choice in a row of chips: its label, whether it is the one chosen, what a click does.
pub(super) type Choice = (&'static str, bool, Hit);

impl Front {
	/// The ways to play, in order.
	fn ways(&self) -> Vec<Choice> {
		let mut ways = vec![
			("Bot", !self.lan && !self.watch, Hit::Versus(false)),
			("LAN", self.lan && self.desk.net == Net::Lan, Hit::Lan),
			(
				"Online",
				self.lan && self.desk.net == Net::Online,
				Hit::Online,
			),
		];
		if WATCHABLE {
			ways.push(("Bot v Bot", !self.lan && self.watch, Hit::Versus(true)));
		}
		if self.no_lan {
			ways.remove(1);
		}
		ways
	}

	/// The way chosen, as the panel's title.
	fn way_title(&self) -> &'static str {
		match (self.lan, self.desk.net, self.watch) {
			(true, Net::Online, _) => "Online",
			(true, _, _) => "On your network",
			(false, _, true) => "Two bots",
			(false, _, false) => "Against a bot",
		}
	}

	/// The bot's levels (both bots' when you watch).
	fn levels(&self) -> Vec<Choice> {
		let custom = BotKind::Custom(self.settings.custom);
		BotKind::LEVELS
			.into_iter()
			.map(|kind| (kind.title(), self.bot == kind, Hit::Bot(kind)))
			.chain([(custom.title(), self.bot == custom, Hit::Bot(custom))])
			.collect()
	}

	/// The custom bot's settings, one row each: its label, then its choices.
	fn custom_rows(&self, recipe: Recipe) -> [(&'static str, Vec<Choice>); 4] {
		let row = |names: &[(&'static str, u32)], chosen: u8, set: &dyn Fn(u8) -> Recipe| {
			names
				.iter()
				.enumerate()
				.map(|(index, (name, _))| {
					let index = index as u8;
					(*name, chosen == index, Hit::Custom(set(index)))
				})
				.collect::<Vec<Choice>>()
		};
		[
			(
				"THINKS",
				row(&Recipe::SIGHT, recipe.sight, &|sight| Recipe {
					sight,
					..recipe
				}),
			),
			(
				"MISTAKES",
				row(&Recipe::SLIPS, recipe.slips, &|slips| Recipe {
					slips,
					..recipe
				}),
			),
			(
				"HANDS IT IMAGINES FOR YOU",
				row(&Recipe::WORLDS, recipe.worlds, &|worlds| Recipe {
					worlds,
					..recipe
				}),
			),
			(
				"PLANS ITS TURN",
				row(
					&[("Once", 0), ("At every answer", 1)],
					u8::from(recipe.rethink),
					&|rethink| Recipe {
						rethink: rethink == 1,
						..recipe
					},
				),
			),
		]
	}

	/// The match: one game, or the best of three.
	pub(super) fn formats(&self) -> Vec<Choice> {
		[("Best of 1", 1), ("Best of 3", 3)]
			.into_iter()
			.map(|(label, games)| (label, self.best_of == games, Hit::BestOf(games)))
			.collect()
	}

	/// The ban list: off (any deck plays), or on.
	pub(super) fn ban_lists(&self) -> Vec<Choice> {
		[("Off", false), ("On", true)]
			.into_iter()
			.map(|(label, on)| (label, self.ban_list == on, Hit::BanList(on)))
			.collect()
	}

	/// A seat's deck: its title, what an empty one says, the deck and what a click does.
	fn seat(&self, yours: bool) -> (&'static str, &'static str, Option<usize>, Hit) {
		match (yours, self.watch) {
			(true, false) => (
				"Your deck",
				"Choose your deck",
				self.yours,
				Hit::PickYours(true),
			),
			(true, true) => (
				"First bot's deck",
				"Choose a deck",
				self.yours,
				Hit::PickYours(true),
			),
			(false, false) => (
				"Bot's deck",
				"Random deck",
				self.theirs,
				Hit::PickOpponent(true),
			),
			(false, true) => (
				"Second bot's deck",
				"Random deck",
				self.theirs,
				Hit::PickOpponent(true),
			),
		}
	}

	/// A seat's deck as a slot: its title over a deck box, or a well that asks for one (yours
	/// with the accent: it is what to do next); a click opens the picker.
	fn deck_slot(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		catalog: &Catalog,
		rect: Rect,
		yours: bool,
	) {
		let ui = self.ui(canvas, painter);
		let (title, empty, deck, hit) = self.seat(yours);
		painter.draw(
			canvas,
			title,
			Rect::from_xywh(rect.left - 30.0, rect.top - 32.0, rect.width() + 60.0, 22.0),
			Look::new(theme::TEXT_SUBHEAD, theme::ink_muted())
				.bold()
				.center(),
		);
		let hover = ui.over(&hit);
		match deck {
			Some(index) => deck_box(canvas, painter, catalog, rect, index, false, hover),
			None => {
				if yours {
					ui::act_ring(
						canvas,
						paint::rounded(rect, theme::RADIUS_BUTTON_SMALL),
						hover,
					);
				}
				ui::well(canvas, rect);
				painter.draw(
					canvas,
					if yours { "+" } else { "?" },
					rect.with_offset((0.0, -rect.height() * 0.07)),
					Look::new(theme::TEXT_PLACEHOLDER, theme::line_soft())
						.bold()
						.center(),
				);
				painter.draw(
					canvas,
					empty,
					rect.with_offset((0.0, rect.height() * 0.25)),
					Look::new(
						if rect.width() < 200.0 {
							theme::TYPE_BODY
						} else {
							theme::TEXT_SUBHEAD
						},
						if yours {
							theme::ink()
						} else {
							theme::ink_muted()
						},
					)
					.bold()
					.center(),
				);
			}
		}
		ui.spot(rect, hit);
	}

	/// The chips under a seat's deck, centered on `center`: change it, and for the bot's, a
	/// random one.
	fn seat_chips(&self, canvas: &Canvas, painter: &Painter, center: f32, top: f32, yours: bool) {
		let ui = self.ui(canvas, painter);
		let (_, _, deck, hit) = self.seat(yours);
		let row = Rect::from_xywh(center - 116.0, top, 232.0, 32.0);
		if yours {
			ui.chip(
				row.middle_strip(112.0),
				if deck.is_some() {
					"Change…"
				} else {
					"Choose…"
				},
				false,
				Some(theme::line_soft()),
				hit,
			);
			return;
		}
		let [choose, random] = cols!(row, 8.0; FILL, FILL);
		ui.chip(choose, "Choose…", false, Some(theme::line_soft()), hit);
		ui.chip(
			random,
			"Random",
			deck.is_none(),
			Some(theme::line_soft()),
			Hit::TheirDeck(None),
		);
	}

	/// Where the decks stand in `area`: yours, and the bot's when there is one, at most
	/// `widest`, centered, with room between them for "vs".
	fn seat_rects(&self, area: Rect, widest: f32) -> (Rect, Option<Rect>) {
		let two = !self.lan;
		let gap = (area.width() * 0.16).min(150.0);
		let room = if two {
			(area.width() - gap) / 2.0
		} else {
			area.width()
		};
		let width = room.min(widest).min(area.height() / SLOT_RATIO);
		let height = width * SLOT_RATIO;
		let total = if two { width * 2.0 + gap } else { width };
		let left = area.center_x() - total / 2.0;
		let top = area.center_y() - height / 2.0;
		(
			Rect::from_xywh(left, top, width, height),
			two.then(|| Rect::from_xywh(left + width + gap, top, width, height)),
		)
	}

	/// "vs" on a disc between two decks.
	pub(super) fn versus(&self, canvas: &Canvas, painter: &Painter, yours: Rect, theirs: Rect) {
		let center = Point::new((yours.right + theirs.left) / 2.0, yours.center_y());
		let radius = ((theirs.left - yours.right) * 0.3).clamp(16.0, 34.0);
		canvas.draw_circle(center, radius, &paint::fill(theme::panel()));
		canvas.draw_circle(
			center,
			radius,
			&paint::stroke(theme::frame(), theme::LINE_HAIR_W),
		);
		canvas.draw_circle(
			center,
			radius - 4.0,
			&paint::stroke(
				paint::with_alpha(theme::frame(), theme::PLAQUE_LINE),
				theme::LINE_HAIR_W,
			),
		);
		painter.draw(
			canvas,
			"vs",
			Rect::from_xywh(
				center.x - radius,
				center.y - radius,
				radius * 2.0,
				radius * 2.0,
			),
			Look::new(radius * 0.8, theme::ink()).display().center(),
		);
	}

	/// The decks face to face in `area`, at most `widest` each; with their chips under them
	/// when `chips` (a phone has none: a tap on a deck opens its picker).
	fn seats(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		catalog: &Catalog,
		area: Rect,
		(widest, chips): (f32, bool),
	) {
		let under = if chips { 52.0 } else { 0.0 };
		let inner = Rect::from_ltrb(area.left, area.top + 40.0, area.right, area.bottom - under);
		let (yours, theirs) = self.seat_rects(inner, widest);
		self.deck_slot(canvas, painter, catalog, yours, true);
		if chips {
			self.seat_chips(canvas, painter, yours.center_x(), yours.bottom + 14.0, true);
		}
		if let Some(theirs) = theirs {
			self.versus(canvas, painter, yours, theirs);
			self.deck_slot(canvas, painter, catalog, theirs, false);
			if chips {
				self.seat_chips(
					canvas,
					painter,
					theirs.center_x(),
					theirs.bottom + 14.0,
					false,
				);
			}
		}
	}

	/// How tall `play_options` is.
	fn options_height(&self) -> f32 {
		match (self.lan, self.bot) {
			(true, _) => 292.0 + 58.0 + 58.0,
			(false, BotKind::Custom(_)) => 70.0 + 4.0 * CUSTOM_ROW + 12.0 + 58.0 + 58.0,
			(false, _) => 78.0 + 58.0 + 58.0,
		}
	}

	/// The way's settings down `area` from its top, one group under the other: the bot's
	/// level, or the code to join or give; then the match and the ban list. A new setting is a group here (and
	/// its height in `options_height`).
	fn play_options(&self, canvas: &Canvas, painter: &Painter, area: Rect) {
		let ui = self.ui(canvas, painter);
		let mut column = Cut::column(area, 0.0);
		if self.lan {
			let lan = column.take(292.0).top_strip(282.0);
			self.draw_lan(canvas, painter, lan.trim(-14.0, 0.0, -14.0, 0.0));
		} else if let BotKind::Custom(recipe) = self.bot {
			ui.segments(
				ui.titled(column.take(70.0).top_strip(60.0), "LEVEL", 24.0),
				self.levels(),
			);
			for (label, choices) in self.custom_rows(recipe) {
				ui.segments(
					ui.titled(column.take(CUSTOM_ROW).top_strip(52.0), label, 22.0),
					choices,
				);
			}
			column.skip(12.0);
		} else {
			ui.segments(
				ui.titled(column.take(78.0).top_strip(60.0), "LEVEL", 24.0),
				self.levels(),
			);
		}
		ui.segments(ui.titled(column.take(58.0), "MATCH", 24.0), self.formats());
		ui.segments(
			ui.titled(column.take(58.0), "BAN LIST", 24.0),
			self.ban_lists(),
		);
	}

	/// The Play page: the ways as tabs, the decks face to face, the way's settings and the
	/// main button on a panel at the right.
	pub(super) fn draw_setup(&self, canvas: &Canvas, painter: &Painter, catalog: &Catalog) {
		if self.upright() {
			return self.draw_setup_phone(canvas, painter, catalog);
		}
		let screen = self.screen();
		self.top_bar(canvas, painter, "Play");
		let ways = self.ways();
		let tabs = screen.trim(40.0, 88.0, 40.0, 0.0).top_strip(40.0);
		let tab_w = (tabs.width() / ways.len() as f32).min(150.0);
		self.ui(canvas, painter).tabs(tabs, tab_w, ways);
		let [seats, mut side] = cols!(screen.trim(30.0, 156.0, 24.0, 30.0), 30.0; FILL, 380.0);
		// A short window: the panel starts higher, beside the tabs, so its settings and the
		// main button still fit.
		let needed = 64.0 + self.options_height() + 14.0 + 70.0 + 24.0;
		side.top = side.top.min(side.bottom - needed).max(8.0);
		let button = if side.height() < needed { 58.0 } else { 70.0 };
		self.seats(canvas, painter, catalog, seats, (280.0, true));
		ui::panel(canvas, side, true);
		let options_top = ui::panel_title(painter, canvas, side, self.way_title());
		self.play_options(
			canvas,
			painter,
			side.trim(20.0, options_top - side.top, 20.0, 0.0),
		);
		self.start_button(
			canvas,
			painter,
			catalog,
			side.trim(24.0, 0.0, 24.0, 24.0).bottom_strip(button),
			false,
		);
	}

	/// The Play page on a phone: the ways as tabs, the decks face to face, then the way's
	/// settings and the main button on a panel at the bottom.
	fn draw_setup_phone(&self, canvas: &Canvas, painter: &Painter, catalog: &Catalog) {
		let screen = self.screen();
		self.top_bar(canvas, painter, "Play");
		let ways = self.ways();
		let tabs = screen.trim(12.0, 80.0, 12.0, 0.0).top_strip(40.0);
		self.ui(canvas, painter)
			.tabs(tabs, tabs.width() / ways.len() as f32, ways);
		// The way's settings and the main button on a panel at the bottom, the decks over it.
		let side = screen
			.pad(8.0)
			.bottom_strip(16.0 + self.options_height() + 14.0 + 56.0 + 12.0);
		self.seats(
			canvas,
			painter,
			catalog,
			Rect::from_ltrb(tabs.left, 126.0, tabs.right, side.top - 10.0),
			// A tablet has the room for larger decks.
			(self.classes().width.pick(170.0, 260.0, 260.0), false),
		);
		ui::panel(canvas, side, true);
		self.play_options(canvas, painter, side.trim(14.0, 16.0, 14.0, 0.0));
		self.start_button(
			canvas,
			painter,
			catalog,
			side.trim(12.0, 0.0, 12.0, 12.0).bottom_strip(56.0),
			true,
		);
	}
}
