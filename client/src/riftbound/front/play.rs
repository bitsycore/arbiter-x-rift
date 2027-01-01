//! The play page: the deck picked, the opponent, the local network and Start.

use super::decks::deck_box;
use super::*;
use arbiter_x_kit::cols;
use arbiter_x_kit::layout::{Anchor, Area, Cut, FILL};
use arbiter_x_kit::widgets::Ui;
use arbiter_x_kit_card::rooms;
use arbiter_x_play::rooms::Act;

/// What a deck's level is called.
/// The deck filters by level, in order: the filter, its name, its name on a phone.
const DECK_LEVELS: [(DeckFilter, &str, &str); 6] = [
	(DeckFilter::All, "All", "All"),
	(DeckFilter::Level(1), "Starter", "1"),
	(DeckFilter::Level(2), "Beginner", "2"),
	(DeckFilter::Level(3), "Confirmed", "3"),
	(DeckFilter::Level(4), "Champion", "4"),
	(DeckFilter::Mine, "My decks", "Mine"),
];

pub(super) fn level_name(level: u8) -> &'static str {
	match level {
		1 => "Starter",
		2 => "Beginner",
		3 => "Confirmed",
		4 => "Champion",
		_ => "Other",
	}
}

impl Front {
	/// The decks a filter keeps, by index.
	pub fn shown_decks(&self, catalog: &Catalog, playable_only: bool) -> Vec<usize> {
		(0..catalog.decks.len())
			.filter(|index| {
				let deck = &catalog.decks[*index];
				let origin = match self.deck_filter {
					DeckFilter::All => true,
					DeckFilter::Level(1) => deck.origin == Origin::Starter,
					DeckFilter::Level(level) => deck.origin == Origin::Level(level),
					DeckFilter::Mine => deck.origin == Origin::Mine,
				};
				let legend = deck.legend().and_then(|id| catalog.pool().get(id));
				let domains = self
					.deck_domains
					.iter()
					.all(|domain| legend.is_some_and(|legend| legend.domains.contains(domain)));
				let search = self.deck_search.trim().to_lowercase();
				let named = search.is_empty()
					|| deck.label.to_lowercase().contains(&search)
					|| legend.is_some_and(|legend| legend.name.to_lowercase().contains(&search));
				origin && domains && named && (!playable_only || deck.playable())
			})
			.collect()
	}

	/// What is above a grid of decks: on a wide window the strip of tools (a search on the
	/// legend's or the deck's name, the legend's domains, the level or the player's own
	/// decks, Clear when any is set, the boxes' size, how many are `shown`); on a phone the
	/// filters on two rows, then with `actions` New deck and Import list (a wide window has
	/// them beside the title). Returns where the grid starts.
	pub(super) fn deck_tools(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		shown: usize,
		actions: bool,
	) -> f32 {
		let ui = self.ui(canvas, painter);
		let w = self.width;
		if self.upright() {
			self.deck_filters(
				canvas,
				painter,
				Rect::from_ltrb(14.0, 80.0, w - 14.0, 156.0),
			);
			if !actions {
				return 164.0;
			}
			let [new, import] =
				cols!(Rect::from_ltrb(14.0, 164.0, w - 14.0, 204.0), 10.0; FILL, FILL);
			ui.button(new, "New deck", Style::Primary, Hit::NewDeck);
			ui.button(import, "Import list", Style::Normal, Hit::ImportDeck);
			return 216.0;
		}
		if actions {
			let bar = Rect::from_ltrb(24.0, 22.0, w - 24.0, 62.0);
			let [_, import, new] = cols!(bar, 10.0; FILL, 160.0, 160.0);
			ui.button(new, "New deck", Style::Primary, Hit::NewDeck);
			ui.button(import, "Import list", Style::Normal, Hit::ImportDeck);
		}
		let any = self.deck_filter != DeckFilter::All
			|| !self.deck_domains.is_empty()
			|| !self.deck_search.is_empty();
		let mut widths = vec![240.0, tools::DOMAINS_W + 6.0];
		widths.extend(
			DECK_LEVELS
				.iter()
				.map(|(_, label, _)| self.chip_width(painter, label)),
		);
		if any {
			widths.push(self.chip_width(painter, "Clear"));
		}
		let strip = tools::strip(24.0, 80.0, w - 24.0, &widths);
		self.strip_frame(
			canvas,
			painter,
			&strip,
			Zoom::Decks,
			&format!("{shown} decks"),
		);
		ui.field(
			strip.slots[0],
			&self.deck_search,
			"Legend or deck name",
			Hit::Field(Field::DeckSearch),
		);
		self.domain_toggles(&ui, strip.slots[1], &self.deck_domains, Hit::DeckDomain);
		for (position, (filter, label, _)) in DECK_LEVELS.into_iter().enumerate() {
			self.strip_chip(
				canvas,
				painter,
				strip.slots[2 + position],
				label,
				(self.deck_filter == filter, Hit::DeckFilter(filter)),
			);
		}
		if any {
			self.strip_chip(
				canvas,
				painter,
				strip.slots[2 + DECK_LEVELS.len()],
				"Clear",
				(false, Hit::ClearDeckFilters),
			);
		}
		strip.rect.bottom + tools::UNDER
	}

	/// A phone's deck filters in `area` (two rows): the level or the player's own decks, then
	/// the legend's domains and the search, with Clear when any is set.
	fn deck_filters(&self, canvas: &Canvas, painter: &Painter, area: Rect) {
		let ui = self.ui(canvas, painter);
		let short = area.width() < 560.0;
		let step = (area.width() / DECK_LEVELS.len() as f32).min(104.0);
		let mut levels = Cut::row(area.top_strip(32.0), 8.0);
		for (filter, label, brief) in DECK_LEVELS {
			ui.chip(
				levels.take(step - 8.0),
				if short { brief } else { label },
				self.deck_filter == filter,
				None,
				Hit::DeckFilter(filter),
			);
		}
		// Under them: the domains, the search, and Clear when a filter is set.
		let mut row = Cut::row(area.trim(0.0, 40.0, 0.0, 0.0).top_strip(36.0), 5.0);
		let gem = if short { 28.0 } else { 32.0 };
		for domain in DOMAINS {
			let rect = row
				.take(gem)
				.place((gem, gem), Anchor::Start, Anchor::Start)
				.with_offset((0.0, 2.0));
			let selected = self.deck_domains.contains(&domain);
			let hover = ui.over(&Hit::DeckDomain(domain));
			paint::domain_toggle(canvas, rect, domain, selected, hover);
			ui.spot(rect, Hit::DeckDomain(domain));
		}
		let any = self.deck_filter != DeckFilter::All
			|| !self.deck_domains.is_empty()
			|| !self.deck_search.is_empty();
		let clear_w = if any { 64.0 + 8.0 } else { 0.0 };
		let field_w = (row.skip(8.0).gap(8.0).left() - clear_w).min(280.0);
		ui.field(
			row.take(field_w.max(80.0)),
			&self.deck_search,
			if short {
				"Legend"
			} else {
				"Legend or deck name"
			},
			Hit::Field(Field::DeckSearch),
		);
		if any {
			ui.chip(
				row.take(64.0).pad_xy(0.0, 2.0),
				"Clear",
				false,
				None,
				Hit::ClearDeckFilters,
			);
		}
	}

	/// A grid of deck boxes under `top`, scrolled by rows; `large`: a phone's boxes are two a
	/// row (the Decks page) instead of three (a picker).
	#[allow(clippy::too_many_arguments)]
	pub(super) fn deck_grid(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		catalog: &Catalog,
		top: f32,
		decks: &[usize],
		selected: Option<usize>,
		large: bool,
		hit: fn(usize) -> Hit,
	) {
		let ui = self.ui(canvas, painter);
		// A phone has no size slider: the boxes fill the width, in as many columns as fit at
		// their least size.
		let phone = self.upright();
		// A wide window's strip of tools is a panel: the boxes scroll up to its edge.
		let lift = if phone { 0.0 } else { tools::UNDER };
		let area = if phone {
			Rect::from_ltrb(16.0, top, self.width - 22.0, self.height() - 16.0)
		} else {
			Rect::from_ltrb(30.0, top - lift, self.width - 40.0, self.height() - 16.0)
		};
		let zoom = if phone {
			let least = if large { 150.0 } else { 108.0 };
			let gap = 14.0;
			let columns = ((area.width() + gap) / (least + gap)).floor().max(1.0);
			(area.width() - gap * (columns - 1.0)) / columns / 176.0
		} else {
			self.settings.deck_zoom
		};
		let (box_w, box_h, gap) = if phone {
			(176.0 * zoom, 236.0 * zoom, 14.0)
		} else {
			(176.0 * zoom, 236.0 * zoom, 18.0 * zoom.sqrt())
		};
		// A little room above, so a box's glow is not cut.
		let room = (area, 6.0 + lift);
		let sizes = ((box_w, box_h), (gap, gap));
		let count = decks.len();
		crate::cardkit::decks::gallery(
			&ui,
			Hit::Grid,
			room,
			sizes,
			count,
			|_| {},
			|slot, rect| {
				let index = decks[slot];
				let item = hit(index);
				let hover = ui.over(&item);
				let chosen = selected == Some(index);
				let deck = &catalog.decks[index];
				// Everything a box shows: its names, legend, file and checks.
				let content = {
					use std::hash::{Hash, Hasher};
					let mut hasher = std::collections::hash_map::DefaultHasher::new();
					(
						&deck.name,
						&deck.label,
						deck.legend(),
						&deck.path,
						&deck.problem,
						deck.unfinished,
						deck.banned,
					)
						.hash(&mut hasher);
					hasher.finish()
				};
				let key = arbiter_x_kit::cache::key_of(("deck", content, chosen, hover));
				painter.keyed(canvas, rect, 30.0, key, |canvas, rect| {
					deck_box(canvas, painter, catalog, rect, index, chosen, hover);
				});
				ui.spot(rect, item);
			},
		);
	}

	pub(super) fn draw_play(&self, canvas: &Canvas, painter: &Painter, catalog: &Catalog) {
		if self.picking_yours {
			return self.draw_deck_picker(canvas, painter, catalog, true);
		}
		if self.picking_theirs && !self.lan {
			return self.draw_deck_picker(canvas, painter, catalog, false);
		}
		if let Some(lobby) = &self.lobby {
			return self.draw_lobby(canvas, painter, catalog, lobby);
		}
		self.draw_setup(canvas, painter, catalog);
	}

	/// The Play page's LAN part (in place of the opponent's deck): the code to join with, or
	/// the code to give while hosting.
	pub(super) fn draw_lan(&self, canvas: &Canvas, painter: &Painter, area: Rect) {
		let give;
		let hosted = match &self.inviting {
			Some(deck) => {
				give = format!("Who joins plays {deck} and sees its hand.");
				("Your saved game's code", give.as_str())
			}
			None => ("Your game's code", "Give it to the other player."),
		};
		let meet = rooms::Meet {
			stage: &self.lan_shown,
			server: (self.settings.server_address())
				.map(|_| ())
				.ok_or("in Settings, Game, Online server."),
			nickname: &self.settings.nickname,
			deck: self.yours.is_some(),
			typing: self.focus() == Some(Field::Code),
			hosted,
		};
		let ui = self.ui(canvas, painter);
		rooms::meet(&ui, area, &self.desk, &meet, Hit::of);
	}

	/// A seat's deck, picked from the grid and its filters: a tap picks a deck and goes back
	/// to the Play page (Back keeps the choice). The opponent's has "Random" too.
	pub(super) fn draw_deck_picker(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		catalog: &Catalog,
		yours: bool,
	) {
		let ui = self.ui(canvas, painter);
		let compact = self.upright();
		let bar = ui.top_bar(
			self.screen(),
			if yours { "Your deck" } else { "Opponent" },
			Hit::Back,
		);
		let decks = self.shown_decks(catalog, !yours);
		let grid_top = self.deck_tools(canvas, painter, decks.len(), false);
		let random = if compact {
			bar.trim(0.0, 2.0, -12.0, 4.0).right_strip(86.0)
		} else {
			bar.pad_xy(0.0, 2.0).right_strip(150.0)
		};
		if !yours {
			ui.chip(
				random,
				"Random",
				self.theirs.is_none(),
				Some(theme::line_soft()),
				Hit::TheirDeck(None),
			);
		}
		if decks.is_empty() {
			let area = Rect::from_ltrb(16.0, grid_top, self.width - 16.0, self.height() - 16.0);
			return self.no_deck(&ui, catalog, area, yours);
		}
		self.deck_grid(
			canvas,
			painter,
			catalog,
			grid_top,
			&decks,
			if yours { self.yours } else { self.theirs },
			false,
			if yours {
				Hit::YourDeck
			} else {
				|index| Hit::TheirDeck(Some(index))
			},
		);
	}

	/// A picker with nothing to pick: why, and the ways to a deck (or Clear, when the
	/// filters hide them all).
	fn no_deck(&self, ui: &Ui<Hit>, catalog: &Catalog, area: Rect, yours: bool) {
		if catalog.decks.iter().any(|deck| yours || deck.playable()) {
			let clear = Some(("Clear", Hit::ClearDeckFilters));
			ui.empty(area, "No deck matches", "", clear);
			return;
		}
		let packs = Hit::SettingsTab(SettingsTab::Packs);
		if catalog.collection.is_empty() {
			let to = Some(("Packs", packs));
			ui.empty(area, "No cards", "A deck needs a card pack.", to);
			return;
		}
		let (title, line) = if catalog.decks.is_empty() {
			("No deck yet", "Build one, import a list or turn on a pack.")
		} else {
			("No deck to play", "None of your decks is complete.")
		};
		ui.empty(area, title, line, None);
		// Where `Ui::empty` puts its one button.
		let row = area
			.place(
				(area.width().min(480.0), 130.0),
				Anchor::Middle,
				Anchor::Middle,
			)
			.with_offset((0.0, 5.0))
			.bottom_strip(44.0);
		let [new, import, to_packs] = cols!(row, 10.0; FILL, FILL, FILL);
		ui.button(new, "New deck", Style::Primary, Hit::NewDeck);
		ui.button(import, "Import list", Style::Normal, Hit::ImportDeck);
		ui.button(to_packs, "Packs", Style::Normal, packs);
	}

	/// The Play page's main button: Play against a bot, Host a game on the local network, or
	/// Cancel while hosting or looking (`named`: "Play Tilly" instead of "Play").
	pub(super) fn start_button(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		catalog: &Catalog,
		rect: Rect,
		named: bool,
	) {
		let ui = self.ui(canvas, painter);
		let verb = if self.watch { "Watch" } else { "Play" };
		let play = match (self.yours, named) {
			(Some(index), true) => format!("{verb} {}", catalog.decks[index].label),
			(None, true) => "Choose your deck".to_string(),
			_ => verb.to_string(),
		};
		let (label, style, hit) = match (&self.lan_shown, self.lan) {
			(_, false) => (play, Style::Primary, Hit::Start),
			(stage, true) => {
				let (label, style, act) = rooms::host_button(stage, self.desk.net);
				(label.to_string(), style, Hit::of(act))
			}
		};
		ui.disable(self.yours.is_none() && hit != Hit::Room(Act::Cancel));
		ui.button(rect, &label, style, hit);
	}
}
