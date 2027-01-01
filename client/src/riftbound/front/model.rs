//! What the menus are made of: the pages, what a click can land on (`Hit`), what the app is asked to do (`FrontAction`), the card filter.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
	Hub,
	Play,
	Collection,
	Decks,
	Deck(usize),
	Builder,
	Settings,
	/// Finished games, each to watch again.
	History,
	/// What the program is built from.
	About,
	/// A bug to tell the game's makers about.
	Report,
	/// The numbers of every game, and those of one (`Front.game`).
	Statistics,
	Game,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeckFilter {
	All,
	/// One level: 1 the official starters, 2 to 4 the researched lists.
	Level(u8),
	Mine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
	Search,
	DeckName,
	/// The deck grids' search: a legend's or a deck's name.
	DeckSearch,
	/// The code of a game to join (on the local network, or online).
	Code,
	/// The address of another online server (the Settings page's dialog).
	Server,
	/// Your name in games on the local network.
	Nickname,
	/// The import dialog's deck list.
	DeckText,
	/// A room to open online: its name and its password; or the password of one to join.
	RoomName,
	RoomPass,
	/// What is said in the waiting room.
	RoomChat,
	/// What happened, in a bug report.
	Report,
}

/// The bug report being written.
pub type ReportForm = arbiter_x_play::report::Form<crate::riftbound::history::GameRecord>;

/// The waiting room, and where a meeting stands: the app copies them from the meeting it
/// holds.
pub use arbiter_x_play_rift::meeting::{Lobby, Stage as LanShown};

pub use arbiter_x_play::rooms::ServerEdit;

/// The tabs of the Settings page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
	General,
	Display,
	Packs,
}

/// What a "?" button explains, in a popup.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Help {
	/// Settings, Packs: where packs come from, what turning them off does.
	Packs,
}

impl Help {
	pub fn title(self) -> &'static str {
		match self {
			Help::Packs => "Packs",
		}
	}

	pub fn text(self) -> &'static str {
		let files = cfg!(not(any(
			target_arch = "wasm32",
			target_os = "android",
			target_os = "ios"
		)));
		match self {
			Help::Packs if files => {
				"Packs you install (the button, or a .axpak file dropped on the window) are copied \
				 to your folder and can be removed. Those that come with AxTable stay: turn them \
				 off instead.\n\nA game needs a card pack: with every card pack off, no deck is \
				 valid. A deck pack goes with the card pack it uses.\n\nFor a card two art packs \
				 have, the lower one wins."
			}
			Help::Packs => {
				"A game needs a card pack: with every card pack off, no deck is valid. A deck pack \
				 goes with the card pack it uses.\n\nFor a card two art packs have, the lower one \
				 wins."
			}
		}
	}
}

/// A change to the player's installed packs, carried out by the app.
#[derive(Debug, Clone, PartialEq)]
pub enum PackAction {
	/// Open the system's file dialog.
	Pick,
	/// Remove this installed file or folder.
	Remove(std::path::PathBuf),
}

/// What can be clicked on a front screen.
#[derive(Debug, Clone, PartialEq)]
pub enum Hit {
	Go(Page),
	/// The builder's view on a phone: the deck (true) or the cards to add (false).
	BuilderDeck(bool),
	/// A tab of the Settings page (from another page, it opens there).
	SettingsTab(SettingsTab),
	/// Install the page on the device as an app.
	Install,
	Back,
	Quit,
	/// To the screen that chooses among the program's games.
	Games,
	/// Open the project's Discord in the browser.
	Discord,
	/// Open the project's source in the browser.
	Source,
	/// Opens the bug report's page; the game it is about; sends it.
	Report,
	ReportAbout(Option<usize>),
	ReportSend,
	/// Put the About page's facts on the clipboard.
	CopyAbout,
	Resume,
	YourDeck(usize),
	TheirDeck(Option<usize>),
	/// Opens (true) or closes the Play page's picker of the opponent's deck.
	PickOpponent(bool),
	/// Opens (true) or closes the Play page's picker of your deck.
	PickYours(bool),
	/// The hub's tiles: the Play page against a bot, or (true) with someone online.
	PlayWith(bool),
	Bot(BotKind),
	/// The custom bot with one setting changed.
	Custom(Recipe),
	/// Who plays: you against a bot, or two bots you watch (true).
	Versus(bool),
	/// The match: the best of this many games.
	BestOf(u8),
	/// The ban list, on or off.
	BanList(bool),
	Start,
	DeckFilter(DeckFilter),
	/// A domain the decks shown must have (their legend's).
	DeckDomain(Domain),
	ClearDeckFilters,
	Domain(Domain),
	Type(CardType),
	Cost(usize),
	Set(&'static str),
	ClearFilters,
	/// A phone's filter panel: opens it, or closes it ("Done").
	Filters,
	/// The names of the page's two scroll areas (a list, a grid of cards): never clicked.
	List,
	Grid,
	Field(Field),
	Card(CardId),
	DeckBox(usize),
	NewDeck,
	/// Reads a deck list from the clipboard into the builder.
	ImportDeck,
	/// Copies a deck's list to the clipboard.
	ExportDeck(usize),
	/// The import dialog's buttons: paste the clipboard in, close, read the list.
	ImportPaste,
	ImportCancel,
	ImportConfirm,
	/// Opens the folder with your decks, settings, the running game and the finished ones.
	OpenFolder,
	/// Settings, Packs: open the file dialog to install packs; show a pack's file in the file
	/// manager; remove an installed pack (its file or folder in the player's packs).
	InstallPack,
	/// `row` keeps apart the buttons of packs that share one file (a zipped pack).
	ShowPack {
		row: usize,
		file: std::path::PathBuf,
	},
	RemovePack {
		row: usize,
		item: std::path::PathBuf,
	},
	/// A "?" button: opens its help popup; any click closes it.
	Help(Help),
	CloseHelp,
	/// The answers to a question asked before something is lost (`Ask`).
	AskYes,
	AskNo,
	PlayDeck(usize),
	EditDeck(usize),
	DeleteDeck(usize),
	Section(Section),
	Remove(Section, CardId),
	Save,
	/// A card shown only for reading (zoom on hover).
	Look(CardId),
	/// A choice on the Settings page.
	Setting(crate::riftbound::settings::Change),
	/// A zoom slider (pressed: dragged until released).
	Zoom(Zoom),
	/// The sound's volume on the Settings page (a slider too).
	Volume,
	/// Watch a finished game again (an index into `Front.history`).
	Watch(usize),
	/// The numbers of a finished game (an index into `Front.history`); on its page, watch it
	/// from this step, and look for its key moments.
	Game(usize),
	WatchAt(usize),
	Review,
	/// The Statistics page: its tabs, the games that count, the list of bot levels, your
	/// legend whose pairings show.
	StatsTab(StatsTab),
	StatsScope(crate::riftbound::stats::Scope),
	StatsLevels,
	StatsLegend(Option<String>),
	/// Take up or remove a saved game (an index into `Front.saves`), or open a room on it
	/// for a person to take its other seat.
	LoadSave(usize),
	DeleteSave(usize),
	InviteSave(usize),
	/// Remove a finished game (an index into `Front.history`).
	DeleteGame(usize),
	/// The other player is on the local network (instead of a bot), or anywhere, through the
	/// common server.
	Lan,
	Online,
	/// Settings: open the dialog that names another online server; its buttons (accept the
	/// warning, paste, close, use the address typed).
	ServerEdit,
	ServerAgree,
	ServerPaste,
	ServerCancel,
	ServerConfirm,
	/// A game of the History page as a file: a save (`saved`) or a finished game.
	ExportGame {
		saved: bool,
		index: usize,
	},
	/// A game from the clipboard into the History page.
	ImportGame,
	/// Where the other player of a game is found: the code, the rooms, the room of the two.
	Room(arbiter_x_play::rooms::Act),
}

/// What a zoom slider sizes: the cards of the collection and the builder, or the deck boxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zoom {
	Cards,
	Decks,
}

/// What the app must do after a click.
pub enum FrontAction {
	None,
	Start {
		yours: usize,
		theirs: usize,
		bot: BotKind,
		/// Bots play both seats.
		watch: bool,
	},
	Resume,
	/// Open the bug report's page, or send the report written there.
	OpenReport,
	SendReport,
	Quit,
	/// Another game of the program: this one is put away as when the window closes.
	Games,
	/// The settings changed: apply and save them.
	Settings,
	/// Watch the finished game `Front.history[index]`.
	Watch(usize),
	/// Open the page of `Front.history[index]`; watch the game shown from this step; review it.
	Game(usize),
	WatchAt(usize),
	Review,
	/// Take up, or remove, the saved game `Front.saves[index]`, or invite a person to it.
	LoadSave(usize),
	DeleteSave(usize),
	InviteSave(usize),
	/// Host a game with deck `yours`, on the local network or online.
	Host {
		yours: usize,
		net: Net,
	},
	/// Join the game with this code, with deck `yours`.
	Join {
		yours: usize,
		code: String,
		net: Net,
	},
	/// Stop hosting or looking for a game.
	CancelLan,
	/// Export `Front.saves[index]` (`saved`) or `Front.history[index]`.
	ExportGame {
		saved: bool,
		index: usize,
	},
	/// Open a room online with deck `yours`: the two wait in it until the host starts.
	HostRoom {
		yours: usize,
		room: crate::riftbound::lan::Room,
	},
	/// Join the room `code` online with deck `yours` and this password (empty: none).
	JoinRoom {
		yours: usize,
		code: String,
		pass: String,
	},
	/// The waiting room: say this; start the game.
	LobbySay(String),
	LobbyStart,
	/// Show this card whole (a tap on a card that has nothing else to do).
	Inspect(CardId),
}

/// A question asked before something is lost for good.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
	/// Leave the builder with a deck that was changed and not saved.
	DropDeck,
	DeleteDeck(usize),
	DeleteSave(usize),
	DeleteGame(usize),
}

/// What `Front::filtered` depends on: the filter, and in the builder its section and legend.
pub(super) type FilterKey = (Filter, Option<(Section, Option<CardId>)>);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filter {
	pub search: String,
	pub domains: Vec<Domain>,
	pub types: Vec<CardType>,
	pub cost: Option<usize>,
	pub sets: Vec<&'static str>,
}

impl Filter {
	pub(super) fn is_clear(&self) -> bool {
		self.search.is_empty()
			&& self.domains.is_empty()
			&& self.types.is_empty()
			&& self.cost.is_none()
			&& self.sets.is_empty()
	}
}
