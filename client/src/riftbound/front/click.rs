//! What a click on the menus does: one arm a `Hit`.

use super::*;
use arbiter_x_play::rooms::Act;

/// What a deck with a banned card is told while the ban list is on.
const BANNED_DECK: &str = "This deck holds a banned card, and the ban list is on.";
const NO_DECK: &str = "This deck can't be played: choose another.";

/// The two decks a game starts with, of `decks` (each: it can be played, it is banned
/// now): the ones chosen, or for the other seat one taken by `seed` among those that can
/// be played. A chosen deck that is gone, unfinished or banned starts nothing, and neither
/// does a list with no deck to take.
pub(super) fn start_decks(
	decks: &[(bool, bool)],
	yours: usize,
	theirs: Option<usize>,
	seed: usize,
) -> Result<(usize, usize), &'static str> {
	for chosen in [Some(yours), theirs].into_iter().flatten() {
		match decks.get(chosen) {
			Some((true, false)) => {}
			Some((_, true)) => return Err(BANNED_DECK),
			_ => return Err(NO_DECK),
		}
	}
	if let Some(theirs) = theirs {
		return Ok((yours, theirs));
	}
	let free: Vec<usize> = (0..decks.len())
		.filter(|index| decks[*index] == (true, false))
		.collect();
	free.get(seed.wrapping_mul(7919) % free.len().max(1))
		.map(|theirs| (yours, *theirs))
		.ok_or(NO_DECK)
}

impl Front {
	/// Removes one of the player's decks, file and all.
	fn delete_deck(&mut self, index: usize, catalog: &mut Catalog) {
		let Some(path) = catalog.decks.get(index).and_then(|deck| deck.path.clone()) else {
			return;
		};
		match crate::platform::files::remove(&path) {
			Ok(()) => {
				catalog.reload();
				self.yours = None;
				self.theirs = None;
				self.say("Deck deleted.");
				self.go(Page::Decks);
			}
			Err(error) => self.say(error),
		}
	}

	/// Removes one finished game, its file alone.
	fn delete_game(&mut self, index: usize, catalog: &Catalog) {
		use crate::riftbound::history;
		let Some(saved) = self.history.get(index) else {
			return;
		};
		if let Err(error) = history::remove_save(saved) {
			self.say(format!("This game was not removed: {error}"));
		}
		self.history = history::list(&catalog.user_dir);
	}

	/// Reads the statistics kept, and finds the games of the history they lack.
	fn open_stats(&mut self, catalog: &Catalog) {
		use crate::riftbound::{history, stats};
		let games = stats::load(&catalog.user_dir);
		let kept: Vec<_> = history::list(&catalog.user_dir)
			.into_iter()
			.map(|saved| saved.record)
			.collect();
		let waiting = stats::missing(&kept, &games);
		let page = &mut self.stats;
		page.legend = None;
		page.forget();
		page.asked = waiting.len();
		page.waiting = waiting;
		page.games = games;
	}

	pub(crate) fn click(&mut self, hit: Hit, catalog: &mut Catalog) -> FrontAction {
		match hit {
			// A slider is dragged from the press (`pressed`), never clicked.
			Hit::Zoom(_) | Hit::Volume => {}
			Hit::Go(page) => {
				if page == Page::Builder && self.draft.is_none() {
					self.draft = Some(Draft {
						name: "New deck".into(),
						..Draft::default()
					});
					self.section = Section::Legend;
				}
				if page == Page::History {
					self.history = crate::riftbound::history::list(&catalog.user_dir);
					self.saves = crate::riftbound::history::saves(&catalog.user_dir);
				}
				if page == Page::Statistics {
					self.open_stats(catalog);
				}
				self.go(page);
			}
			Hit::Watch(index) => return FrontAction::Watch(index),
			Hit::Game(index) => return FrontAction::Game(index),
			Hit::WatchAt(at) => return FrontAction::WatchAt(at),
			Hit::Review => return FrontAction::Review,
			Hit::StatsTab(tab) => {
				self.stats.tab = tab;
				self.input.scroll_reset(&Hit::List);
			}
			Hit::StatsScope(scope) => {
				self.stats.scope = scope;
				self.stats.legend = None;
				self.input.scroll_reset(&Hit::List);
			}
			Hit::StatsLevels => {}
			Hit::StatsLegend(legend) => self.stats.legend = legend,
			Hit::LoadSave(index) => return FrontAction::LoadSave(index),
			Hit::DeleteSave(index) => self.ask = Some(Ask::DeleteSave(index)),
			Hit::DeleteGame(index) => self.ask = Some(Ask::DeleteGame(index)),
			Hit::InviteSave(index) => return FrontAction::InviteSave(index),
			Hit::ExportGame { saved, index } => return FrontAction::ExportGame { saved, index },
			Hit::ImportGame => {
				// The clipboard's text, when it comes (`App::poll_game_import`).
				if !self.game_wanted.ask() {
					self.say("Paste the game with Ctrl+V");
				}
			}
			Hit::Back => {
				if self.leave_to_game() {
					return FrontAction::Resume;
				}
				self.back();
			}
			Hit::Quit => return FrontAction::Quit,
			Hit::Games => return FrontAction::Games,
			Hit::Discord => crate::platform::open_link(hub::DISCORD),
			Hit::Source => crate::platform::open_link(arbiter_x_table::about::SOURCE),
			Hit::Report => return FrontAction::OpenReport,
			Hit::ReportAbout(game) => self.report.about = game,
			Hit::ReportSend => return FrontAction::SendReport,
			Hit::CopyAbout => {
				let text = self.about_report.borrow().clone();
				match crate::platform::clipboard::set(&text) {
					Ok(()) => self.say("Copied."),
					Err(error) => self.say(error),
				}
			}
			Hit::Resume => return FrontAction::Resume,
			Hit::YourDeck(index) => {
				if self.ban_list && catalog.decks[index].banned {
					self.say(BANNED_DECK);
				} else if catalog.decks[index].playable() {
					self.yours = Some(index);
					if self.picking_yours {
						self.picking_yours = false;
						self.input.scroll_reset(&Hit::Grid);
					}
				} else {
					let why = catalog.decks[index].problem.clone().unwrap_or_default();
					self.say(format!("Can't play this deck: {why}"));
				}
			}
			Hit::TheirDeck(Some(index)) if self.ban_list && catalog.decks[index].banned => {
				self.say(BANNED_DECK);
			}
			Hit::TheirDeck(index) => {
				self.theirs = index;
				if self.picking_theirs {
					self.picking_theirs = false;
					self.input.scroll_reset(&Hit::Grid);
				}
			}
			Hit::PlayWith(someone) => {
				self.go(Page::Play);
				if someone {
					self.desk.meets(Net::Online);
				}
				self.lan = someone;
				self.watch = false;
			}
			Hit::PickYours(open) => {
				self.picking_yours = open;
				self.input.scroll_reset(&Hit::Grid);
				self.input.gone();
			}
			Hit::PickOpponent(open) => {
				self.picking_theirs = open;
				self.input.scroll_reset(&Hit::Grid);
				self.input.gone();
			}
			Hit::BestOf(games) => {
				self.best_of = games;
				self.settings.best_of = games;
			}
			Hit::BanList(on) => {
				self.ban_list = on;
				self.settings.ban_list = on;
			}
			Hit::Bot(bot) => {
				self.bot = bot;
				self.settings.level = bot;
				self.lan = false;
				return FrontAction::CancelLan;
			}
			Hit::Custom(recipe) => {
				self.bot = BotKind::Custom(recipe);
				self.settings.level = self.bot;
				self.settings.custom = recipe;
			}
			Hit::Versus(watch) => {
				self.watch = watch;
				self.lan = false;
				return FrontAction::CancelLan;
			}
			Hit::Lan | Hit::Online => {
				let net = if hit == Hit::Online {
					Net::Online
				} else {
					Net::Lan
				};
				// From one to the other: what was hosted or looked for stops, the code goes.
				let moved = self.desk.meets(net) && self.lan;
				self.watch = false;
				self.lan = true;
				self.set_focus(Some(Field::Code));
				if moved {
					return FrontAction::CancelLan;
				}
			}
			Hit::Room(Act::Cancel) => return FrontAction::CancelLan,
			Hit::Room(Act::Host)
				if self.ban_list
					&& (self.yours).is_some_and(|yours| catalog.decks[yours].banned) =>
			{
				self.say(BANNED_DECK);
			}
			Hit::Room(Act::Paste) => {
				self.set_focus(Some(Field::Code));
				if !self.import_wanted.ask() {
					self.say("Paste with Ctrl+V");
				}
				self.poll_import();
			}
			Hit::Room(Act::Copy) => {
				if let LanShown::Hosting(code) = &self.lan_shown {
					match crate::platform::clipboard::set(code) {
						Ok(()) => self.say("Code copied"),
						Err(error) => self.say(format!("Can't copy: {error}")),
					}
				}
			}
			Hit::Room(act) => return self.room_click(&act),
			Hit::Setting(change) => {
				self.settings.apply(&change);
				return FrontAction::Settings;
			}
			Hit::SettingsTab(tab) => {
				if self.page != Page::Settings {
					self.go(Page::Settings);
				}
				self.settings_tab = tab;
				self.input.scroll_reset(&Hit::List);
			}
			Hit::Install => self.install_asked = true,
			Hit::Start => {
				let Some(yours) = self.yours else {
					self.say("Choose your deck first.");
					return FrontAction::None;
				};
				// The ban list on: no game with a banned card, and a deck taken at random has
				// none.
				let decks: Vec<(bool, bool)> = catalog
					.decks
					.iter()
					.map(|deck| (deck.playable(), self.ban_list && deck.banned))
					.collect();
				let seed = crate::platform::entropy() as usize;
				let (yours, theirs) = match start_decks(&decks, yours, self.theirs, seed) {
					Ok(pair) => pair,
					Err(why) => {
						self.say(why);
						return FrontAction::None;
					}
				};
				return FrontAction::Start {
					yours,
					theirs,
					bot: self.bot,
					watch: self.watch,
				};
			}
			Hit::DeckFilter(filter) => {
				self.deck_filter = filter;
				self.input.scroll_reset(&Hit::Grid);
			}
			Hit::Domain(domain) => {
				toggle(&mut self.filter.domains, domain);
				self.input.scroll_reset(&Hit::Grid);
			}
			Hit::DeckDomain(domain) => {
				toggle(&mut self.deck_domains, domain);
				self.input.scroll_reset(&Hit::Grid);
			}
			Hit::ClearDeckFilters => {
				self.deck_filter = DeckFilter::All;
				self.deck_domains.clear();
				self.deck_search.clear();
				self.input.scroll_reset(&Hit::Grid);
			}
			Hit::Type(card_type) => {
				toggle(&mut self.filter.types, card_type);
				self.input.scroll_reset(&Hit::Grid);
			}
			Hit::Cost(cost) => {
				self.filter.cost = if self.filter.cost == Some(cost) {
					None
				} else {
					Some(cost)
				};
				self.input.scroll_reset(&Hit::Grid);
			}
			Hit::Set(set) => {
				toggle(&mut self.filter.sets, set);
				self.input.scroll_reset(&Hit::Grid);
			}
			Hit::ClearFilters => {
				self.filter = Filter::default();
				self.input.scroll_reset(&Hit::Grid);
			}
			Hit::Filters => self.filters_open = !self.filters_open,
			Hit::List | Hit::Grid => {}
			Hit::Field(field) => self.set_focus(Some(field)),
			Hit::Card(id) if self.page != Page::Builder => return FrontAction::Inspect(id),
			Hit::Card(id) => {
				if self.page == Page::Builder
					&& let Some(draft) = &mut self.draft
					&& let Some(card) = catalog.pool().get(&id)
				{
					match draft.section_for(catalog.pool(), self.section, card) {
						Some(section) => match draft.add(catalog.pool(), section, &id) {
							Ok(()) => {
								// Next empty part, as a builder walks you through a new deck.
								if section == Section::Legend && draft.champion.is_none() {
									self.section = Section::Champion;
								} else if section == Section::Champion
									&& self.section == Section::Champion
								{
									self.section = Section::Main;
								}
							}
							Err(error) => self.say(error),
						},
						None => self.say(format!("{} does not fit this deck", card.name)),
					}
				}
			}
			Hit::Look(id) => return FrontAction::Inspect(id),
			Hit::DeckBox(index) => self.go(Page::Deck(index)),
			Hit::NewDeck => {
				self.draft = Some(Draft {
					name: "New deck".into(),
					..Draft::default()
				});
				self.section = Section::Legend;
				self.go(Page::Builder);
				self.set_focus(None);
			}
			Hit::ImportDeck => {
				// The dialog opens with what the clipboard holds, ready to edit.
				self.import_text = Some(String::new());
				self.set_focus(Some(Field::DeckText));
				self.import_wanted.ask();
				self.poll_import();
			}
			Hit::ImportPaste => {
				self.set_focus(Some(Field::DeckText));
				if !self.import_wanted.ask() {
					self.say("Paste with Ctrl+V");
				}
				self.poll_import();
			}
			Hit::ServerEdit => {
				self.server_edit = Some(ServerEdit::default());
				self.set_focus(None);
			}
			Hit::ServerAgree => {
				if let Some(edit) = &mut self.server_edit {
					edit.agreed = true;
					edit.text = self.settings.server.clone();
					self.set_focus(Some(Field::Server));
				}
			}
			Hit::ServerPaste => {
				self.set_focus(Some(Field::Server));
				if !self.import_wanted.ask() {
					self.say("Paste with Ctrl+V");
				}
				self.poll_import();
			}
			Hit::ServerCancel => {
				self.server_edit = None;
				self.set_focus(None);
			}
			Hit::ServerConfirm => {
				// Only after the warning, and only an address that passes the checks.
				let Some(edit) = self.server_edit.as_ref().filter(|edit| edit.agreed) else {
					return FrontAction::None;
				};
				match crate::riftbound::lan::server_address(&edit.text) {
					Ok(address) => {
						self.settings
							.apply(&crate::riftbound::settings::Change::Server(address));
						self.server_edit = None;
						self.set_focus(None);
						self.say("Online games now meet on this server");
						return FrontAction::Settings;
					}
					Err(why) => self.say(sentence(why)),
				}
			}
			Hit::Help(help) => self.help = Some(help),
			Hit::CloseHelp => {
				self.help = None;
				self.notice = None;
			}
			Hit::InstallPack => self.pack_action = Some(PackAction::Pick),
			Hit::RemovePack { item, .. } => self.pack_action = Some(PackAction::Remove(item)),
			Hit::ShowPack { file, .. } => {
				if let Err(error) = arbiter_x_table::packs::show(&file) {
					self.say(format!("Can't show it: {error}"));
				}
			}
			Hit::OpenFolder => {
				if let Err(error) = crate::platform::open_folder(&catalog.user_dir) {
					self.say(format!("Can't open it: {error}"));
				}
			}
			Hit::ImportCancel => {
				self.import_text = None;
				self.set_focus(None);
			}
			Hit::ImportConfirm => {
				let text = self.import_text.clone().unwrap_or_default();
				self.import_list(&text, catalog);
			}
			Hit::ExportDeck(index) => {
				if let Some(list) = &catalog.decks[index].list {
					let draft = Draft::from_list(&catalog.decks[index].name, list, None);
					match crate::platform::clipboard::set(&draft.text(catalog.pool())) {
						Ok(()) => self.say("Copied"),
						Err(error) => self.say(format!("Can't copy: {error}")),
					}
				}
			}
			Hit::PlayDeck(index) => {
				self.yours = Some(index);
				self.go(Page::Play);
			}
			Hit::EditDeck(index) => {
				let entry = &catalog.decks[index];
				if let Some(list) = &entry.list {
					let (name, path) = match entry.origin {
						Origin::Mine => (entry.name.clone(), entry.path.clone()),
						_ => (format!("{} copy", entry.label.replace(" · ", " ")), None),
					};
					self.draft = Some(Draft::from_list(&name, list, path));
					self.section = Section::Main;
					self.go(Page::Builder);
				}
			}
			Hit::DeleteDeck(index) => self.ask = Some(Ask::DeleteDeck(index)),
			Hit::AskNo => self.ask = None,
			Hit::AskYes => match self.ask.take() {
				Some(Ask::DropDeck) => {
					self.draft = None;
					self.go(Page::Decks);
				}
				Some(Ask::DeleteSave(index)) => return FrontAction::DeleteSave(index),
				Some(Ask::DeleteGame(index)) => self.delete_game(index, catalog),
				Some(Ask::DeleteDeck(index)) => self.delete_deck(index, catalog),
				None => {}
			},
			Hit::Section(section) => {
				self.section = section;
				self.input.scroll_reset(&Hit::Grid);
				self.builder_deck = false;
			}
			Hit::BuilderDeck(deck) => {
				self.builder_deck = deck;
				self.input.scroll_reset(&Hit::Grid);
				self.input.scroll_reset(&Hit::List);
				self.filters_open = false;
			}
			Hit::Remove(section, id) => {
				if let Some(draft) = &mut self.draft {
					draft.remove_from(catalog.pool(), section, &id);
				}
			}
			Hit::Save => {
				if let Some(draft) = &self.draft {
					match draft.save(catalog.pool(), &catalog.user_dir.clone()) {
						Ok(path) => {
							// The decks chosen to play are found again by their files: the
							// saved one may take a place before them in the list.
							let chosen = [self.yours, self.theirs].map(|index| {
								index.and_then(|index| catalog.decks.get(index)?.path.clone())
							});
							catalog.reload();
							[self.yours, self.theirs] = chosen.map(|path| {
								let path = path?;
								catalog
									.decks
									.iter()
									.position(|deck| deck.path.as_ref() == Some(&path))
							});
							let index = catalog
								.decks
								.iter()
								.position(|deck| deck.path.as_ref() == Some(&path));
							let problem = draft.problem(catalog.pool());
							self.draft = None;
							match index {
								Some(index) => self.go(Page::Deck(index)),
								None => self.go(Page::Decks),
							}
							self.say(match problem {
								Some(problem) => format!("Saved, not playable yet: {problem}"),
								None => "Deck saved.".to_string(),
							});
						}
						Err(error) => self.say(error),
					}
				}
			}
		}
		FrontAction::None
	}

	// ==================
	// MARK: Drawing
	// ==================
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Start never reads past the list: a chosen deck that is gone or unfinished, a banned
	/// one and a list with nothing to take each say why, and a deck taken at random is one
	/// that can be played.
	#[test]
	fn start_takes_only_decks_that_can_be_played() {
		let (fine, unfinished, banned) = ((true, false), (false, false), (true, true));
		assert_eq!(start_decks(&[], 0, None, 3), Err(NO_DECK));
		assert_eq!(start_decks(&[fine], 4, None, 3), Err(NO_DECK));
		assert_eq!(start_decks(&[unfinished, fine], 0, None, 3), Err(NO_DECK));
		assert_eq!(
			start_decks(&[fine, unfinished], 0, Some(1), 3),
			Err(NO_DECK)
		);
		assert_eq!(start_decks(&[fine, fine], 0, Some(9), 3), Err(NO_DECK));
		assert_eq!(start_decks(&[banned, fine], 0, None, 3), Err(BANNED_DECK));
		assert_eq!(
			start_decks(&[fine, banned], 0, Some(1), 3),
			Err(BANNED_DECK)
		);
		assert_eq!(start_decks(&[fine, fine], 0, Some(1), 3), Ok((0, 1)));
		for seed in 0..50 {
			assert_eq!(
				start_decks(&[unfinished, fine, banned, unfinished], 1, None, seed),
				Ok((1, 1))
			);
			let (_, theirs) =
				start_decks(&[fine, unfinished, fine, banned], 0, None, seed).unwrap();
			assert!(theirs == 0 || theirs == 2);
		}
	}
}
