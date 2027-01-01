//! The hub: the home screen (its painting and fan, the rail of pages, the tiles to play, the
//! credits).

use std::cell::RefCell;
use std::rc::Rc;

use super::*;
use crate::text::Look;
use arbiter_x_kit::layout::{Area, Cut, FILL, fill};
use arbiter_x_kit::theme::look;
use arbiter_x_kit::{cols, rows};

/// A tile's title, its hint and where it leads.
pub(super) type Tile<'a> = (&'a str, &'a str, Hit);

/// The hub's other pages, in the rail's order.
const PAGES: [(&str, Page); 6] = [
	("Decks", Page::Decks),
	("Collection", Page::Collection),
	("History", Page::History),
	("Statistics", Page::Statistics),
	("Settings", Page::Settings),
	("About", Page::About),
];

/// The project's Discord: where players meet, ask and report.
pub(super) const DISCORD: &str = "https://discord.gg/654JegnR7T";

/// The rail's width and the width of the tiles at the right, on a wide hub.
const RAIL_W: f32 = 240.0;
const TILES_W: f32 = 340.0;

impl Front {
	/// Where the hub's table light falls (behind its fan), on a wide hub only.
	pub(super) fn hub_light(&self) -> Option<Rect> {
		let w = self.width;
		(self.page == Page::Hub && w >= crate::riftbound::board::COMPACT_WIDTH)
			.then(|| Rect::from_ltrb(RAIL_W, 0.0, w - TILES_W - 36.0, self.height()))
	}

	/// The hub's fan of five cards around `center`, dealt in on open (`dealt`): `size` is the
	/// card's width and height and the spread between centers; the lift scales with the
	/// height.
	pub(super) fn draw_fan(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		catalog: &Catalog,
		center: Point,
		size: (f32, f32, f32),
		face: CardSize,
	) {
		// The card's width and height, and how far apart their centers are.
		let (card_w, card_h, spread) = size;
		// Dealt and still (no motion), the fan is drawn once as one picture, then copied.
		if !self.dealing() && !self.motion() {
			let reach = spread * 2.0 + card_w * 0.5 + card_h * 0.25 + 40.0;
			let bounds = Rect::from_ltrb(
				center.x - reach,
				center.y - card_h * 0.75,
				center.x + reach,
				center.y + card_h * 0.85,
			);
			let key = arbiter_x_kit::cache::key_of_args(format_args!(
				"fanned|{card_h:.0}|{spread:.0}|{face:?}"
			));
			painter.layer_keyed(canvas, bounds, key, |canvas, _| {
				self.draw_fan_cards(canvas, painter, catalog, center, size, face);
			});
			return;
		}
		self.draw_fan_cards(canvas, painter, catalog, center, size, face);
	}

	/// How card `index` of the fan floats now: how far down, and how far turned (degrees).
	/// Each card rises and falls on its own beat and sways a little; still without motion.
	fn fan_float(&self, index: usize) -> (f32, f32) {
		if !self.motion() {
			return (0.0, 0.0);
		}
		let (time, place) = (self.ember_time(), index as f32);
		(
			(time * 1.3 + place * 1.7).sin() * crate::riftbound::sizes::FAN_FLOAT_RISE,
			(time * 0.8 + place * 2.3).sin() * crate::riftbound::sizes::FAN_FLOAT_SWAY,
		)
	}

	/// The fan's cards, each where `dealt` has it (`draw_fan`).
	pub(super) fn draw_fan_cards(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		catalog: &Catalog,
		center: Point,
		size: (f32, f32, f32),
		face: CardSize,
	) {
		let (card_w, card_h, spread) = size;
		let unit = card_h / crate::riftbound::sizes::CARD_LARGE_H;
		let picks = hub_fan(catalog);
		let count = picks.len();
		let place = |index: usize| {
			let t = index as f32 - (count as f32 - 1.0) / 2.0;
			let rect = Rect::from_xywh(
				center.x - card_w / 2.0 + t * spread,
				center.y - card_h / 2.0 + t * t * 9.0 * unit,
				card_w,
				card_h,
			);
			(t, rect)
		};
		// Laid out once, then turned and moved as an image.
		let face = |canvas: &Canvas, rect: Rect, card: &CardDef| {
			painter.cached(
				canvas,
				rect,
				40.0 * unit,
				&format!("fan|{}|{:.0}", card.id.0, card_h),
				|canvas, rect| {
					ui::shadow(
						canvas,
						paint::rounded(rect, crate::cardkit::sizes::RADIUS_CARD_LARGE * unit),
						18.0 * unit,
						14.0 * unit,
						0.5,
					);
					paint::card_face(painter, canvas, rect, card, None, face);
				},
			);
		};
		// Before the deal, the faces are drawn out of sight: their pictures are asked for,
		// decoded and kept, and the fan is dealt in once none is missing. A fresh page would
		// else play the deal through the frames that fetch and decode them.
		if self.motion() && self.opened.get().is_none() {
			let waited = || painter.art.as_ref().map_or(0, |art| art.pictures.waited());
			let before = waited();
			// Drawn to ask for their art, not to be seen: a layer of one unit keeps nothing.
			canvas.save_layer_alpha_f(Rect::from_wh(1.0, 1.0), 0.0);
			for (index, card) in picks.iter().enumerate() {
				face(canvas, place(index).1, card);
			}
			canvas.restore();
			self.fan_ready(waited() == before);
		}
		for (index, card) in picks.into_iter().enumerate() {
			let (t, rect) = place(index);
			// Dealt in on open: up from below the fan's center, then fanned out.
			let dealt = self.dealt(index);
			if dealt <= 0.0 {
				continue;
			}
			let saved = canvas.save();
			canvas.translate((
				(center.x - rect.center_x()) * (1.0 - dealt),
				260.0 * unit * (1.0 - dealt),
			));
			// A layer only around the card while it fades in.
			if dealt < 1.0 {
				canvas.save_layer_alpha_f(
					rect.with_outset((card_h * 0.3, card_h * 0.3)),
					(dealt * 2.5).min(1.0),
				);
			}
			let (float, sway) = self.fan_float(index);
			canvas.translate((0.0, float * unit * dealt));
			canvas.rotate(
				t * 7.0 * dealt + sway * dealt,
				Some(Point::new(rect.center_x(), rect.bottom)),
			);
			face(canvas, rect, card);
			canvas.restore_to_count(saved);
		}
	}

	/// The hub: the pages down a dark rail, the fan on the painting, and what to play as tiles
	/// of art at the right. A phone has its own (`draw_hub_phone`).
	pub(super) fn draw_hub(&self, canvas: &Canvas, painter: &Painter, catalog: &Catalog) {
		let ui = self.ui(canvas, painter);
		let (w, h) = (self.width, self.height());
		let implemented = hub_facts(catalog).implemented;
		let picks = hub_tiles(catalog);
		let plays = self.hub_plays(&picks);
		if w < crate::riftbound::board::COMPACT_WIDTH {
			return self.draw_hub_phone(canvas, painter, catalog, plays, implemented);
		}
		let bleed = self.bleed();
		let rail = Rect::from_ltrb(bleed.left, bleed.top, RAIL_W, bleed.bottom);
		canvas.draw_rect(rail, &paint::fill(theme::rail().with_a(238)));
		canvas.draw_line(
			(rail.right, rail.top),
			(rail.right, rail.bottom),
			&paint::stroke(theme::frame(), theme::LINE_HAIR_W),
		);
		painter.draw_at(
			canvas,
			"AxTable",
			34.0,
			92.0,
			Look::new(40.0, theme::ink()).display(),
		);
		painter.draw_at(
			canvas,
			"Riftbound Mod",
			36.0,
			118.0,
			Look::new(theme::TYPE_BODY, theme::ink_muted()),
		);
		// The one accent, then the other pages as rows.
		let mut column = Cut::column(Rect::from_ltrb(0.0, 162.0, rail.right, h), 0.0);
		ui.button(
			column.take(theme::BUTTON_PRIMARY_H).pad_xy(30.0, 0.0),
			"Play",
			Style::Primary,
			Hit::Go(Page::Play),
		);
		column.skip(26.0);
		// Under the pages, the bug report and the way out to the project's Discord.
		let rows = PAGES
			.into_iter()
			.map(|(label, page)| (label, Hit::Go(page)))
			.chain([("Report a bug", Hit::Report), ("Discord", Hit::Discord)]);
		// A short window's rows are lower, clear of Quit.
		let row_h = ((column.rest().height() - 82.0) / (PAGES.len() + 2) as f32).min(62.0);
		for (label, hit) in rows {
			let rect = column.take(row_h);
			if ui.over(&hit) {
				canvas.draw_rect(rect, &paint::fill(theme::hover_fill()));
			}
			ui.pressed(paint::rounded(rect, 0.0), &hit);
			ui.text(
				rect.trim(36.0, 0.0, 14.0, 0.0),
				label,
				look::heading().size(theme::TYPE_TITLE),
			);
			ui.spot(rect, hit);
		}
		// No Quit on a tablet or in a browser (the wide hub shows there too).
		let foot = Rect::from_wh(rail.right, h)
			.trim(30.0, 0.0, 30.0, 34.0)
			.bottom_strip(38.0);
		let games = arbiter_x_table::games::several();
		if crate::platform::CAN_QUIT {
			let width = if games { 86.0 } else { 110.0 };
			ui.button(foot.left_strip(width), "Quit", Style::Normal, Hit::Quit);
		}
		if games {
			ui.button(foot.right_strip(86.0), "Games", Style::Normal, Hit::Games);
		}
		// What to play, as tiles down the right.
		let tiles = Rect::from_wh(w, h)
			.trim(0.0, 60.0, 36.0, 96.0)
			.right_strip(TILES_W);
		let places = arbiter_x_kit::layout::split_column(tiles, plays.len(), 18.0);
		for ((card, tile), place) in plays.into_iter().zip(places) {
			self.hub_tile(canvas, painter, place, card, tile);
		}
		let scale = ((tiles.left - rail.right - 80.0) / 900.0).clamp(0.6, 1.0);
		self.draw_fan(
			canvas,
			painter,
			catalog,
			Point::new((rail.right + tiles.left) / 2.0, h / 2.0),
			(
				crate::riftbound::sizes::CARD_LARGE_W * scale,
				crate::riftbound::sizes::CARD_LARGE_H * scale,
				120.0 * scale,
			),
			CardSize::Full,
		);
		self.credits(canvas, painter, catalog, implemented, h - 62.0);
	}

	/// The credits at the very bottom, centered and faint: the counts, Riot's notice, then the
	/// versions (`versions`).
	pub(super) fn credits(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		catalog: &Catalog,
		implemented: usize,
		top: f32,
	) {
		let ink = paint::with_alpha(theme::ink_muted(), 0.55);
		let lines = [
			format!(
				"{} cards · {} fully played by the engine · {} decks",
				arbiter_x_kit::text::grouped(catalog.collection.len()),
				arbiter_x_kit::text::grouped(implemented),
				catalog.decks.len()
			),
			"Riot Games does not endorse or sponsor this project.".to_string(),
			versions(painter, catalog),
		];
		let ui = self.ui(canvas, painter);
		let mut column = Cut::column(Rect::from_ltrb(0.0, top, self.width, top + 51.0), 1.0);
		for line in &lines {
			ui.text(
				column.take(16.0),
				line,
				look::small()
					.size(theme::TYPE_BODY - 2.0)
					.color(ink)
					.center(),
			);
		}
	}

	/// The hub on a phone: the logo and the name, the two ways to play as tiles of art, the
	/// game left as the one accent, the pages as a grid of buttons, then the credits (no Quit:
	/// a phone's app is left with its own gestures).
	fn draw_hub_phone(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		catalog: &Catalog,
		plays: Vec<(Option<&CardDef>, Tile)>,
		implemented: usize,
	) {
		let ui = self.ui(canvas, painter);
		let (w, h) = (self.width, self.height());
		let (margin, gap) = (14.0, 10.0);
		// The logo beside the name, the two centered together.
		let name_w = 150.0;
		let logo = self.logo.as_ref().map(|image| {
			(
				image,
				34.0 * image.width() as f32 / image.height().max(1) as f32,
			)
		});
		let logo_w = logo.as_ref().map_or(0.0, |(_, width)| width + 10.0);
		let left = (w - logo_w - name_w) / 2.0;
		if let Some((image, width)) = logo {
			canvas.draw_image_rect_with_sampling_options(
				image,
				None,
				Rect::from_xywh(left, 26.0, width, 34.0),
				skia_safe::SamplingOptions::from(skia_safe::CubicResampler::mitchell()),
				&skia_safe::Paint::default(),
			);
		}
		painter.draw(
			canvas,
			"AxTable",
			Rect::from_xywh(left + logo_w, 20.0, name_w, 44.0),
			Look::new(36.0, theme::ink()).display(),
		);
		painter.draw(
			canvas,
			"Riftbound Mod",
			Rect::from_xywh(0.0, 64.0, w, 18.0),
			Look::new(theme::TYPE_BODY, theme::ink_muted()).center(),
		);
		ui.chip(
			Rect::from_ltrb(w - margin - 84.0, 28.0, w - margin, 58.0),
			"Discord",
			false,
			None,
			Hit::Discord,
		);
		ui.chip(
			Rect::from_ltrb(margin, 28.0, margin + 72.0, 58.0),
			"About",
			false,
			None,
			Hit::Go(Page::About),
		);
		if arbiter_x_table::games::several() {
			ui.chip(
				Rect::from_ltrb(w - margin - 84.0, 64.0, w - margin, 92.0),
				"Games",
				false,
				None,
				Hit::Games,
			);
		}
		ui.chip(
			Rect::from_ltrb(margin, 64.0, margin + 108.0, 92.0),
			"Report a bug",
			false,
			None,
			Hit::Report,
		);
		// From the bottom: the pages as a grid, the game left, and the two tiles in what is
		// left above them.
		let mut column = Cut::column(Rect::from_wh(w, h).trim(margin, 102.0, margin, 66.0), gap);
		let grid = column.take_end(46.0 * 3.0 + gap * 2.0);
		if self.resumable {
			ui.button(
				column.take_end(theme::BUTTON_PRIMARY_H),
				"Resume game",
				Style::Primary,
				Hit::Resume,
			);
		}
		// The game left is a button here, not a tile.
		let tiles = plays.into_iter().filter(|(_, tile)| tile.2 != Hit::Resume);
		for ((card, tile), rect) in tiles.zip(rows!(column.rest(), gap; fill(0.6), fill(0.4))) {
			self.hub_tile(canvas, painter, rect, card, tile);
		}
		// The grid has the pages a player goes to, Settings across its foot; About is a chip at
		// the top.
		let [first, second, foot] = rows!(grid, gap; FILL, FILL, FILL);
		let cells = [first, second].map(|row| cols!(row, gap; FILL, FILL));
		let cells = cells.into_iter().flatten().chain([foot]);
		for ((label, page), cell) in PAGES.into_iter().zip(cells) {
			ui.button(cell, label, Style::Normal, Hit::Go(page));
		}
		self.credits(canvas, painter, catalog, implemented, h - 57.0);
	}

	/// What a hub offers to play, each with its picture: a new match, a game with someone,
	/// and the game left.
	fn hub_plays<'a>(&self, picks: &[&'a CardDef]) -> Vec<(Option<&'a CardDef>, Tile<'static>)> {
		let art = |index: usize| picks.get(index).copied();
		let mut tiles: Vec<(Option<&CardDef>, Tile)> = vec![
			(art(0), ("Play against AI", "", Hit::PlayWith(false))),
			(art(1), ("Play Online", "", Hit::PlayWith(true))),
		];
		if self.resumable {
			tiles.push((art(2), ("Resume game", "", Hit::Resume)));
		}
		tiles
	}

	/// A tile of art in a frame: the picture to its edges, dark toward the bottom where its
	/// title and hint are written.
	fn hub_tile(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		rect: Rect,
		art: Option<&CardDef>,
		tile: Tile,
	) {
		let art = art.map(|card| (card, paint::art_window(false)));
		self.art_tile(canvas, painter, rect, art, tile);
	}

	/// A tile of `art` (a card and the window of its picture to show) in a frame: the picture
	/// to its edges, dark toward the bottom where its title and hint are written. Kept as one
	/// picture for each look it has (at rest, under the pointer); the press's ripple and the
	/// keyboard's ring are drawn over it.
	pub(super) fn art_tile(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		rect: Rect,
		art: Option<(&CardDef, Rect)>,
		tile: Tile,
	) {
		let ui = self.ui(canvas, painter);
		let (title, hint, hit) = tile;
		let hover = ui.over(&hit);
		let card = art.map(|(card, _)| &card.id);
		let window = art.map(|(_, window)| {
			[window.left, window.top, window.right, window.bottom].map(f32::to_bits)
		});
		let key = arbiter_x_kit::cache::key_of((
			"tile",
			card,
			window,
			title,
			hint,
			hover,
			painter.scale().to_bits(),
		));
		painter.keyed(
			canvas,
			rect,
			crate::riftbound::sizes::TILE_SHADOW_REACH,
			key,
			|canvas, rect| tile_picture(canvas, painter, rect, art, (title, hint), hover),
		);
		ui.pressed(paint::rounded(rect, 4.0), &hit);
		ui.spot(rect, hit);
	}
}

/// What a tile of art shows (`Front::art_tile`): its shadow, the picture in its frame, its
/// title and hint. Brighter and lined when `hover`.
fn tile_picture(
	canvas: &Canvas,
	painter: &Painter,
	rect: Rect,
	art: Option<(&CardDef, Rect)>,
	(title, hint): (&str, &str),
	hover: bool,
) {
	ui::shadow(
		canvas,
		paint::rounded(rect, 4.0),
		crate::riftbound::sizes::TILE_SHADOW_BLUR,
		crate::riftbound::sizes::TILE_SHADOW_DROP,
		0.45,
	);
	canvas.save();
	canvas.clip_path(&ui::art_outline(rect), None, true);
	canvas.draw_rect(rect, &paint::fill(theme::panel()));
	// Without its picture, a tile is its card's ground and the name's initial, as a card
	// without art is.
	if let Some((card, window)) = art {
		canvas.draw_rect(rect, &paint::fill(paint::card_ground(card)));
		match painter.image(&card.id, canvas, rect, window) {
			Some(image) => {
				paint::draw_cover(canvas, &image, window, rect, if hover { 1.0 } else { 0.88 });
			}
			None => {
				let initial: String = card.name.chars().take(1).collect();
				painter.draw(
					canvas,
					&initial,
					rect.with_offset((0.0, -rect.height() * 0.12)),
					Look::new(
						rect.height().min(rect.width()) * 0.5,
						paint::with_alpha(theme::ink(), 0.22),
					)
					.display()
					.center(),
				);
			}
		}
	}
	let shade = Rect::from_ltrb(
		rect.left,
		rect.bottom - (rect.height() * 0.7).min(200.0),
		rect.right,
		rect.bottom,
	);
	canvas.draw_rect(
		shade,
		&ui::vertical(shade, theme::table().with_a(0), theme::table().with_a(245)),
	);
	canvas.restore();
	ui::art_frame(canvas, rect);
	if hover {
		canvas.draw_path(
			&ui::art_outline(rect),
			&paint::stroke(theme::line_soft(), 1.5),
		);
	}
	// Written from the bottom up: the hint, then the title over it.
	let big = rect.height() > 200.0;
	let hinted = !hint.is_empty();
	let mut foot = Cut::column(
		rect.pad_xy(if big { 22.0 } else { 14.0 }, 0.0)
			.trim(0.0, 0.0, 0.0, 14.0),
		0.0,
	);
	if hinted {
		painter.draw(canvas, hint, foot.take_end(22.0), look::small());
	}
	let (title_h, title_look) = if big {
		(40.0, look::display())
	} else {
		(30.0, look::title())
	};
	let under = if big { 4.0 } else { 2.0 } - if hinted { 2.0 } else { 0.0 };
	painter.draw(
		canvas,
		title,
		foot.take_end(title_h + under).top_strip(title_h),
		title_look,
	);
}

/// The hub's fan, left to right: five champions of five domains whose art crops well in the
/// clean card's window (the face whole and centered), the middle one the most striking.
pub(super) const HUB_FAN: [&str; 5] = [
	"rb:ogn-076-298",
	"rb:ogn-117-298",
	"rb:ogn-027-298",
	"rb:ogs-010-024",
	"rb:ogs-007-024",
];

/// The art of the hub's tiles (against a bot, with someone, the game left): champions the
/// fan does not show, so no picture is on the hub twice.
const HUB_TILES: [&str; 3] = ["rb:ogn-202-298", "rb:ogn-066-298", "rb:ogs-006-024"];

/// The cards whose art the hub's tiles show: `HUB_TILES`, and for one a card pack
/// does not have, a card of the fan.
pub(crate) fn hub_tiles(catalog: &Catalog) -> Vec<&CardDef> {
	let pool = catalog.pool();
	let facts = hub_facts(catalog);
	facts.tiles.iter().filter_map(|id| pool.get(id)).collect()
}

/// What the hub shows of a catalogue's cards: the fan's and the tiles' cards, and how many
/// cards are implemented.
#[derive(Debug, Default)]
struct HubFacts {
	fan: Vec<CardId>,
	tiles: Vec<CardId>,
	implemented: usize,
}

thread_local! {
	/// The last catalogue's facts, with its stamp.
	static HUB_FACTS: RefCell<Option<(u64, Rc<HubFacts>)>> = const { RefCell::new(None) };
}

/// The hub's cards and counts, looked for once per catalogue: the hub is drawn many times
/// a second.
fn hub_facts(catalog: &Catalog) -> Rc<HubFacts> {
	HUB_FACTS.with_borrow_mut(|kept| {
		if let Some((stamp, facts)) = kept
			&& *stamp == catalog.stamp
		{
			return facts.clone();
		}
		let ids = |cards: Vec<&CardDef>| cards.into_iter().map(|card| card.id.clone()).collect();
		let facts = Rc::new(HubFacts {
			fan: ids(find_fan(catalog)),
			tiles: ids(find_tiles(catalog)),
			implemented: catalog
				.collection
				.iter()
				.filter(|id| catalog.status(id) == Status::Implemented)
				.count(),
		});
		*kept = Some((catalog.stamp, facts.clone()));
		facts
	})
}

fn find_tiles(catalog: &Catalog) -> Vec<&CardDef> {
	let pool = catalog.pool();
	let fan = find_fan(catalog);
	HUB_TILES
		.iter()
		.zip([3, 4, 2])
		.filter_map(|(id, spare)| {
			pool.get(&CardId::new(*id))
				.or_else(|| fan.get(spare).copied())
		})
		.collect()
}

/// Five cards for the hub's fan: `HUB_FAN`, else (another card pack) a champion unit
/// of each domain.
pub(crate) fn hub_fan(catalog: &Catalog) -> Vec<&CardDef> {
	let pool = catalog.pool();
	let facts = hub_facts(catalog);
	facts.fan.iter().filter_map(|id| pool.get(id)).collect()
}

fn find_fan(catalog: &Catalog) -> Vec<&CardDef> {
	use arbiter_x_kernel_rift::cards::Domain;
	let pool = catalog.pool();
	let cards = || catalog.collection.iter().filter_map(|id| pool.get(id));
	let named: Vec<&CardDef> = HUB_FAN
		.iter()
		.filter_map(|id| pool.get(&CardId::new(*id)))
		.collect();
	if named.len() == HUB_FAN.len() {
		return named;
	}
	[
		Domain::Mind,
		Domain::Calm,
		Domain::Fury,
		Domain::Chaos,
		Domain::Order,
	]
	.iter()
	.filter_map(|domain| {
		cards().find(|card| {
			card.card_type == CardType::Unit
				&& card.champion
				&& card.domains.first() == Some(domain)
		})
	})
	.collect()
}

/// The wall's cards: their width, and the step from one column to the next.
const WALL_CARD: f32 = 150.0;
const WALL_STEP: f32 = WALL_CARD + 10.0;
/// The wall as one picture of an art pack: the card it is packed under, and its columns.
pub(crate) const WALL_PICTURE: &str = "wall";
const WALL_PICTURE_COLUMNS: i32 = 16;

/// The cards a wall can show: every unit of the collection.
fn wall_picks(catalog: &Catalog) -> Vec<&CardId> {
	catalog
		.collection
		.iter()
		.filter(|id| {
			catalog
				.pool()
				.get(id)
				.is_some_and(|card| card.card_type == CardType::Unit)
		})
		.collect()
}

/// The wall's grid over `screen`: the columns of its tile, and its rows.
fn wall_grid(screen: Rect) -> (i32, usize) {
	let card_h = WALL_CARD / CARD_RATIO;
	(
		(screen.width() / WALL_STEP).ceil() as i32 + 2,
		(screen.height() / (card_h + 10.0)).ceil() as usize + 1,
	)
}

/// Which of `count` cards is at a place of the wall.
fn wall_pick(row: usize, column: i32, period: i32, count: usize) -> usize {
	(row * 37 + column.rem_euclid(period) as usize * 101 + 13) % count
}

/// The cards the wall shows on `screen`: what to have ready before it is first drawn.
pub(crate) fn wall_cards(catalog: &Catalog, screen: Rect) -> Vec<&CardId> {
	let picks = wall_picks(catalog);
	if picks.is_empty() {
		return picks;
	}
	let (period, rows) = wall_grid(screen);
	let mut cards: Vec<&CardId> = (0..rows)
		.flat_map(|row| (0..period).map(move |column| (row, column)))
		.map(|(row, column)| picks[wall_pick(row, column, period, picks.len())])
		.collect();
	cards.sort();
	cards.dedup();
	cards
}

/// A wall of unit art behind the front pages: staggered rows, blurred, dimmed, and a gradient
/// down into the table so text stays readable. Its pictures are small ones, decoded off the
/// frame: a card not there yet is left out, and the wall is drawn again when it comes.
pub(super) fn card_wall(
	canvas: &Canvas,
	painter: &Painter,
	catalog: &Catalog,
	screen: Rect,
	drift: f32,
) {
	if painter.art.is_none() {
		return;
	}
	if catalog.collection.is_empty() {
		return;
	}
	// One blurred tile, `period` columns wide, that repeats seamlessly: its columns wrap and the
	// blur wraps with them. It slides left by `drift`, for good, and is drawn twice to fill
	// the screen.
	let (card_w, card_h) = (WALL_CARD, WALL_CARD / CARD_RATIO);
	let step = WALL_STEP;
	let (period, rows) = wall_grid(screen);
	// An art pack may have the wall as one picture (`art.py`): one file to read, not a
	// hundred cards. Small and plain, it is blurred and repeated here as the cards are.
	let baked = painter.image(
		&CardId(WALL_PICTURE.into()),
		canvas,
		Rect::from_wh(WALL_PICTURE_COLUMNS as f32 * step, screen.height()),
		Rect::from_wh(1.0, 1.0),
	);
	let period = if baked.is_some() {
		WALL_PICTURE_COLUMNS
	} else {
		period
	};
	// The cards are only gone through when the wall is made of them: an art pack's one
	// picture needs none.
	let picks = if baked.is_some() {
		Vec::new()
	} else {
		wall_picks(catalog)
	};
	if baked.is_none() && picks.is_empty() {
		return;
	}
	let tile_w = period as f32 * step;
	let shift = drift.rem_euclid(tile_w);
	canvas.save();
	canvas.clip_rect(screen, None, false);
	for copy in 0..2 {
		let tile = Rect::from_xywh(
			screen.left - shift + copy as f32 * tile_w,
			screen.top,
			tile_w,
			screen.height(),
		);
		let key = format!("wall|{period}|{rows}|{}", baked.is_some());
		painter.kept(canvas, tile, &key, |canvas, tile| {
			canvas.save();
			canvas.clip_rect(tile, None, false);
			let mut layer = skia_safe::Paint::default();
			layer.set_alpha_f(0.22);
			layer.set_image_filter(skia_safe::image_filters::blur(
				(3.5, 3.5),
				skia_safe::TileMode::Repeat,
				None,
				tile,
			));
			canvas.save_layer(&skia_safe::canvas::SaveLayerRec::default().paint(&layer));
			if let Some(image) = &baked {
				// The picture is as tall as a table: a taller page shows it again below.
				let height =
					(tile_w * image.height() as f32 / image.width().max(1) as f32).max(1.0);
				let mut top = tile.top;
				while top < tile.bottom {
					canvas.draw_image_rect_with_sampling_options(
						image,
						None,
						Rect::from_xywh(tile.left, top, tile_w, height),
						skia_safe::SamplingOptions::new(
							skia_safe::FilterMode::Linear,
							skia_safe::MipmapMode::None,
						),
						&skia_safe::Paint::default(),
					);
					top += height;
				}
			}
			for row in 0..if baked.is_some() { 0 } else { rows } {
				for column in -1..=period {
					let index = wall_pick(row, column, period, picks.len());
					let x =
						tile.left + column as f32 * step - if row % 2 == 0 { 40.0 } else { 120.0 };
					let rect = Rect::from_xywh(
						x,
						tile.top + row as f32 * (card_h + 10.0) - 40.0,
						card_w,
						card_h,
					);
					let Some(image) =
						painter.small_image(picks[index], canvas, paint::art_window(false))
					else {
						continue;
					};
					canvas.save();
					canvas.clip_rrect(paint::rounded(rect, 10.0), None, true);
					paint::draw_cover(canvas, &image, paint::art_window(false), rect, 1.0);
					canvas.restore();
				}
			}
			canvas.restore();
			// The fade into the table goes down the screen only, so it slides with the
			// tile unchanged: baked in, not drawn over the screen each frame.
			let top = theme::table().with_a(110);
			let bottom = theme::table().with_a(235);
			canvas.draw_rect(tile, &ui::vertical(tile, top, bottom));
			canvas.restore();
		});
	}
	canvas.restore();
}

/// The versions on the hub's last line: the client's build (`arbiter_x_table::BUILD`), the engine, the card pack and, when one is loaded, the art pack.
pub(super) fn versions(painter: &Painter, catalog: &Catalog) -> String {
	let mut line = format!(
		"AxTable {} · engine {} · {} {}",
		arbiter_x_table::BUILD,
		arbiter_x_kernel_rift::VERSION,
		catalog.pack.manifest.id,
		catalog.pack.manifest.version
	);
	if let Some(art) = &painter.art
		&& let Some(part) = art.parts().iter().rev().find(|part| part.enabled)
	{
		line.push_str(&format!(" · art {}", part.version));
	}
	line
}
