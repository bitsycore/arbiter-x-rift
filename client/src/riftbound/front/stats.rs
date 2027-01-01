//! The statistics of every game kept (`crate::riftbound::stats`): how they ended, what was
//! played, by legend, by deck and by card.

use std::cell::RefCell;
use std::rc::Rc;

use super::game::card_thumb;
use super::*;
use crate::riftbound::history::GameRecord;
use crate::riftbound::stats::{self, Against, CardUse, Scope, Summary, Totals};
use arbiter_x_kit::cols;
use arbiter_x_kit::layout::{Area, Cut, FILL};
use arbiter_x_kit::theme::look;
use arbiter_x_play::tally::{Score, by};

use crate::cardkit::stats::{self as kit, HEAD_H, LAST, ROW_H};

/// The tabs of the Statistics page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatsTab {
	#[default]
	Overview,
	Legends,
	Decks,
	Cards,
}

impl StatsTab {
	const ALL: [(StatsTab, &'static str); 4] = [
		(StatsTab::Overview, "Overview"),
		(StatsTab::Legends, "Legends"),
		(StatsTab::Decks, "Decks"),
		(StatsTab::Cards, "Cards"),
	];
}

/// A legend, a deck: its name, the card it is shown by, and its games.
struct Group {
	name: String,
	card: Option<CardId>,
	totals: Totals,
}

/// What a scope shows, worked out once for it.
struct Shown {
	totals: Totals,
	/// How the last games ended, the newest last.
	last: Vec<Option<bool>>,
	yours: Vec<Group>,
	/// The enemy legends of the games with the legend picked, or of all.
	theirs: Vec<Group>,
	decks: Vec<Group>,
	cards: Vec<CardUse>,
}

/// What `Shown` depends on: the scope, the legend picked, how many games there are.
type ShownKey = (Scope, Option<String>, usize);

/// The Statistics page.
#[derive(Default)]
pub struct StatsPage {
	pub tab: StatsTab,
	pub scope: Scope,
	/// Your legend whose pairings are shown.
	pub legend: Option<String>,
	/// Every game kept in the statistics, oldest first.
	pub games: Vec<Summary>,
	/// Games of the history not counted yet, and how many there were.
	pub waiting: Vec<GameRecord>,
	pub asked: usize,
	shown: RefCell<Option<(ShownKey, Rc<Shown>)>>,
}

const CARDS_SHOWN: usize = 60;

impl StatsPage {
	/// The games changed: what they show is worked out again.
	pub(super) fn forget(&mut self) {
		*self.shown.get_mut() = None;
	}

	fn shown(&self, catalog: &Catalog) -> Rc<Shown> {
		let key = (self.scope, self.legend.clone(), self.games.len());
		if let Some((held, shown)) = &*self.shown.borrow()
			&& *held == key
		{
			return shown.clone();
		}
		let pool = catalog.pool();
		let now = crate::platform::unix_seconds();
		let games: Vec<&Summary> = self
			.games
			.iter()
			.filter(|game| self.scope.holds(game, now))
			.collect();
		let name = |card: &CardId| {
			pool.get(card)
				.map_or_else(|| card.0.to_string(), |card| card.name.clone())
		};
		let legends = |games: &[&Summary], side: usize| -> Vec<Group> {
			by(games, |game| name(&game.legends[side]))
				.into_iter()
				.map(|(name, list)| Group {
					name,
					card: list.last().map(|game| game.legends[side].clone()),
					totals: stats::totals(list),
				})
				.collect()
		};
		let picked: Vec<&Summary> = games
			.iter()
			.copied()
			.filter(|game| {
				self.legend
					.as_ref()
					.is_none_or(|legend| *legend == name(&game.legends[0]))
			})
			.collect();
		let shown = Rc::new(Shown {
			totals: stats::totals(games.iter().copied()),
			last: games[games.len().saturating_sub(LAST)..]
				.iter()
				.map(|game| game.won)
				.collect(),
			yours: legends(&games, 0),
			theirs: legends(&picked, 1),
			decks: by(&games, |game| game.decks[0].clone())
				.into_iter()
				.map(|(name, list)| Group {
					name,
					card: list.last().map(|game| game.legends[0].clone()),
					totals: stats::totals(list),
				})
				.collect(),
			cards: stats::cards(&games, pool),
		});
		*self.shown.borrow_mut() = Some((key, shown.clone()));
		shown
	}
}

impl Front {
	pub(super) fn draw_stats(&self, canvas: &Canvas, painter: &Painter, catalog: &Catalog) {
		let ui = self.ui(canvas, painter);
		ui.top_bar(self.screen(), "Statistics", Hit::Back);
		let page = &self.stats;
		let compact = self.upright();
		let width = 1100.0_f32.min(self.width - if compact { 20.0 } else { 80.0 });
		let area = self.screen().trim(0.0, 90.0, 0.0, 34.0).middle_strip(width);
		if page.games.is_empty() && page.waiting.is_empty() {
			ui::panel(canvas, area, false);
			ui.empty(
				area,
				"No game yet",
				"The games you finish are counted here, on this device only.",
				Some(("Play a game", Hit::Go(Page::Play))),
			);
			return;
		}
		let mut column = Cut::column(area, 10.0);
		self.stats_scope(&ui, &mut column, compact);
		let tabs = StatsTab::ALL.map(|(tab, label)| (label, page.tab == tab, Hit::StatsTab(tab)));
		ui.tabs(column.take(40.0), 140.0, tabs);
		let panel = column.rest();
		ui::panel(canvas, panel, false);
		let mut view = panel.pad_xy(if compact { 12.0 } else { 22.0 }, 16.0);
		if !page.waiting.is_empty() {
			let row = view.top_strip(24.0);
			let [words, track] = cols!(row, 12.0; 190.0, FILL);
			ui.text(words, "Counting your earlier games…", look::note());
			let done = page.asked.saturating_sub(page.waiting.len());
			ui.progress(
				Rect::from_xywh(
					track.left,
					track.center_y() - 3.0,
					track.width() - theme::BAR_STRIP,
					6.0,
				),
				Some(done as f32 / page.asked.max(1) as f32),
			);
			view = view.trim(0.0, 34.0, 0.0, 0.0);
		}
		view.right += theme::BAR_STRIP;
		let shown = page.shown(catalog);
		if shown.totals.score.games == 0 {
			if page.waiting.is_empty() {
				ui.empty(panel, "No game like this", "Show other games above.", None);
			}
			return;
		}
		match page.tab {
			StatsTab::Overview => overview(&ui, view, &shown, compact),
			StatsTab::Legends => self.legends(&ui, painter, catalog, view, &shown),
			StatsTab::Decks => {
				let deck = |totals: &Totals| {
					(totals.counted > 0).then(|| {
						if compact {
							return format!(
								"Cost {:.1} · {:.0} cards · {:.0} Energy",
								totals.sums.average_cost(),
								totals.each(totals.sums.played()),
								totals.each(totals.sums.energy),
							);
						}
						format!(
							"Average cost {:.1} · a game: {:.0} Energy, {:.0} units, {:.0} spells, {:.0} gear",
							totals.sums.average_cost(),
							totals.each(totals.sums.energy),
							totals.each(totals.sums.units),
							totals.each(totals.sums.spells),
							totals.each(totals.sums.gear),
						)
					})
				};
				ui.scroll(
					Hit::List,
					view,
					shown.decks.len() as f32 * ROW_H,
					|content| {
						let mut rows =
							Cut::column(content.trim(0.0, 0.0, theme::BAR_STRIP, 0.0), 0.0);
						for group in &shown.decks {
							let row = rows.take(ROW_H);
							if ui.visible(row) {
								let line = deck(&group.totals).unwrap_or_default();
								let card =
									group.card.as_ref().and_then(|id| catalog.pool().get(id));
								self.score_row(
									&ui,
									painter,
									row,
									(card, &group.name, &line),
									group.totals.score,
								);
							}
						}
					},
				);
			}
			StatsTab::Cards => {
				let cards = &shown.cards[..shown.cards.len().min(CARDS_SHOWN)];
				if cards.is_empty() {
					ui.empty(
						panel,
						"No card counted",
						"These games no longer play again with this version.",
						None,
					);
					return;
				}
				let content_h = HEAD_H + cards.len() as f32 * ROW_H;
				ui.scroll(Hit::List, view, content_h, |content| {
					let mut rows = Cut::column(content.trim(0.0, 0.0, theme::BAR_STRIP, 0.0), 0.0);
					let head = rows.take(HEAD_H);
					ui.section(head, "Most played");
					ui.text(
						head.top_strip(20.0),
						"won when played",
						look::small().color(theme::ink_muted()).right(),
					);
					for count in cards {
						let row = rows.take(ROW_H);
						if !ui.visible(row) {
							continue;
						}
						let Some(card) = catalog.pool().get(&count.card) else {
							continue;
						};
						ui.spot(row, Hit::Look(card.id.clone()));
						let line = format!("Played {}", plural(count.played, "time"));
						self.score_row(
							&ui,
							painter,
							row,
							(Some(card), &card.name, &line),
							count.score,
						);
					}
				});
			}
		}
	}

	/// Which games count: against whom, the level of the bot, how long ago.
	fn stats_scope(&self, ui: &Ui<Hit>, column: &mut Cut, compact: bool) {
		let scope = self.stats.scope;
		let against = [
			("All", Against::All),
			("Players", Against::Players),
			("Bots", Against::Bots),
		]
		.map(|(label, against)| {
			let to = Scope {
				against,
				level: None,
				..scope
			};
			(label, scope.against == against, Hit::StatsScope(to))
		});
		let period = [("All time", false), ("30 days", true)].map(|(label, recent)| {
			(
				label,
				scope.recent == recent,
				Hit::StatsScope(Scope { recent, ..scope }),
			)
		});
		let bots = scope.against == Against::Bots;
		let (first, second) = if compact && bots {
			(column.take(36.0), column.take(36.0))
		} else {
			let row = column.take(36.0);
			(row, row)
		};
		let mut left = Cut::row(first, 12.0);
		let half = (first.width() - 12.0) / 2.0;
		ui.segments(left.take(if compact { half * 1.1 } else { 300.0 }), against);
		ui.segments(
			if compact {
				left.rest()
			} else {
				first.right_strip(220.0)
			},
			period,
		);
		if bots {
			let labels: Vec<&str> = std::iter::once("Any level")
				.chain(BotKind::LEVELS.iter().map(|level| level.title()))
				.collect();
			let selected = scope
				.level
				.and_then(|level| BotKind::LEVELS.iter().position(|kind| *kind == level))
				.map_or(0, |index| index + 1);
			let rect = if compact { second } else { left.take(160.0) };
			ui.dropdown(rect, &labels, selected, Hit::StatsLevels, |index| {
				Hit::StatsScope(Scope {
					level: index.checked_sub(1).map(|index| BotKind::LEVELS[index]),
					..scope
				})
			});
		}
	}

	/// Your legends, and those across the table: a legend of yours pressed keeps the pairings
	/// of its games.
	fn legends(
		&self,
		ui: &Ui<Hit>,
		painter: &Painter,
		catalog: &Catalog,
		view: Rect,
		shown: &Shown,
	) {
		let stacked = self.upright();
		let height = |groups: &[Group]| HEAD_H + groups.len() as f32 * ROW_H + 16.0;
		let (yours_h, theirs_h) = (height(&shown.yours), height(&shown.theirs));
		let content_h = if stacked {
			yours_h + theirs_h
		} else {
			yours_h.max(theirs_h)
		};
		ui.scroll(Hit::List, view, content_h, |content| {
			let area = content.trim(0.0, 0.0, theme::BAR_STRIP, 0.0);
			let (left, right) = if stacked {
				(area, area.trim(0.0, yours_h, 0.0, 0.0))
			} else {
				let [left, right] = cols!(area, 36.0; FILL, FILL);
				(left, right)
			};
			let against = match &self.stats.legend {
				Some(legend) => format!("{legend} against"),
				None => "Against".to_string(),
			};
			for (mine, title, groups, side) in [
				(true, "You play", &shown.yours, left),
				(false, against.as_str(), &shown.theirs, right),
			] {
				let mut rows = Cut::column(side, 0.0);
				ui.section(rows.take(HEAD_H), title);
				for group in groups {
					let row = rows.take(ROW_H);
					if !ui.visible(row) {
						continue;
					}
					if mine {
						let picked = self.stats.legend.as_ref() == Some(&group.name);
						let to = (!picked).then(|| group.name.clone());
						ui.row(row.trim(-6.0, 0.0, 6.0, 4.0), picked, Hit::StatsLegend(to));
					}
					let card = group.card.as_ref().and_then(|id| catalog.pool().get(id));
					let line = group.totals.score.count();
					self.score_row(
						ui,
						painter,
						row,
						(card, &group.name, &line),
						group.totals.score,
					);
				}
			}
		});
	}

	/// A thing and its share of victories: its picture, its name and a line, the share as a
	/// bar and in words.
	fn score_row(
		&self,
		ui: &Ui<Hit>,
		painter: &Painter,
		row: Rect,
		(card, name, line): (Option<&CardDef>, &str, &str),
		score: Score,
	) {
		let art = kit::score_row(ui, row, name, line, score);
		if let Some(card) = card {
			card_thumb(ui, painter, art, card);
		}
	}
}

/// The numbers that sum up the games, then what a game of them holds.
fn overview(ui: &Ui<Hit>, view: Rect, shown: &Shown, compact: bool) {
	let totals = &shown.totals;
	let sums = &totals.sums;
	let points = totals.each(sums.conquer + sums.hold + sums.other);
	let lines = [
		("Cards played", totals.each(sums.played())),
		("Cost of a card played", sums.average_cost()),
		("Energy spent", totals.each(sums.energy)),
		("Energy left unused", totals.each(sums.unused)),
		("Power spent", totals.each(sums.power)),
		("Points", points),
	];
	let kinds = [
		("Units", sums.units),
		("Spells", sums.spells),
		("Gear", sums.gear),
	];
	let from = [
		("Conquering", sums.conquer),
		("Holding", sums.hold),
		("Card effects", sums.other),
	];
	let shown = kit::Overview {
		totals,
		last: &shown.last,
		lines: &lines,
		wholes: &[("Cards played", &kinds), ("Points from", &from)],
	};
	kit::overview(ui, Hit::List, view, compact, &shown);
}
