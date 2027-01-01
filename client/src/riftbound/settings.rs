//! The player's preferences, shown on the Settings page and kept between runs in `settings.cfg`
//! beside the player's decks (the browser's local storage on the web): `key = value` lines,
//! unknown keys and values ignored.

use std::path::{Path, PathBuf};
use std::time::Duration;

pub use arbiter_x_play::settings::UiSize;
use arbiter_x_play::settings::{lines, on_off, server};

use crate::riftbound::paint::CardStyle;
use crate::riftbound::session::{BotKind, Recipe, Stops};

/// How long the bot waits between its actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotSpeed {
	Slow,
	Normal,
	Fast,
	Instant,
}

impl BotSpeed {
	pub const ALL: [BotSpeed; 4] = [
		BotSpeed::Slow,
		BotSpeed::Normal,
		BotSpeed::Fast,
		BotSpeed::Instant,
	];

	pub fn delay(self) -> Duration {
		Duration::from_millis(match self {
			BotSpeed::Slow => 1000,
			BotSpeed::Normal => 500,
			BotSpeed::Fast => 180,
			BotSpeed::Instant => 0,
		})
	}

	pub fn label(self) -> &'static str {
		match self {
			BotSpeed::Slow => "Slow",
			BotSpeed::Normal => "Normal",
			BotSpeed::Fast => "Fast",
			BotSpeed::Instant => "Instant",
		}
	}

	fn key(self) -> &'static str {
		match self {
			BotSpeed::Slow => "slow",
			BotSpeed::Normal => "normal",
			BotSpeed::Fast => "fast",
			BotSpeed::Instant => "instant",
		}
	}
}

/// The react popup's times, in seconds (0: no popup).
pub const REACT_TIMES: [u32; 4] = [0, 3, 5, 10];

/// How the player is called when a game against a person waits for them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Alerts {
	Off,
	/// The window's entry blinks while it is not in front (a browser: the page's title, and
	/// a notification when allowed).
	Blink,
	/// And a short chime.
	#[default]
	Sound,
}

impl Alerts {
	fn name(self) -> &'static str {
		match self {
			Alerts::Off => "off",
			Alerts::Blink => "blink",
			Alerts::Sound => "sound",
		}
	}
}

/// How loud the client's sound is when the player never set it (0 to 100).
pub const VOLUME: u8 = 100;

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
	pub bot_speed: BotSpeed,
	pub animations: bool,
	pub card_style: CardStyle,
	pub tips: bool,
	/// Seconds the react popup waits (0: no popup).
	pub react_seconds: u32,
	/// When a window to react stops for the player.
	pub stops: Stops,
	pub alerts: Alerts,
	/// How loud the client's sound is (the game waits for you in another player's turn),
	/// 0 (off) to 100: the slider of the Settings page.
	pub volume: u8,
	/// The sound plays only while the window is not in front.
	pub sound_away: bool,
	/// Desktop only: the window fills the screen.
	pub fullscreen: bool,
	/// The art packs turned off on the Settings page's Packs tab (their ids, sorted).
	pub art_off: Vec<String>,
	/// The card and deck packs turned off on the Packs tab, by folder name (`id.kind`:
	/// `riftbound-meta.decks`), sorted.
	pub packs_off: Vec<String>,
	/// The size of the cards in the collection and the builder, and of the deck boxes, as a
	/// factor of their default (`ZOOM_MIN` to `ZOOM_MAX`; the sliders under the grids).
	pub card_zoom: f32,
	pub deck_zoom: f32,
	/// The name shown to the other player of a game on the local network.
	pub nickname: String,
	/// Desktop and phone: frames are drawn on the GPU (OpenGL), else on the CPU (read at
	/// start: `desktop::run_window`).
	pub gpu: bool,
	/// Accessibility: a tap picks a card up (its drops lit as in a drag) and a tap on a drop
	/// puts it there, instead of dragging it. Off by default: drag is the way to act.
	pub tap_to_target: bool,
	/// The bot's level picked on the Play page.
	pub level: BotKind,
	/// The custom bot as last set there (kept while another level is picked).
	pub custom: Recipe,
	/// The match picked on the Play page: the best of 1 game, or of 3.
	pub best_of: u8,
	/// The ban list picked on the Play page: on, a deck with a banned card starts no game.
	pub ban_list: bool,
	/// The size of the interface: a menu's units (a larger window then shows less of it,
	/// larger), and the table's text (card faces keep theirs: a card opens large).
	pub ui_size: UiSize,
	/// Card images an art pack only has the address of are fetched from Riot's card gallery
	/// as they are needed. Off on the desktop and phones until the player turns it on; on in
	/// a browser, where there is no other art.
	pub fetch_art: bool,
	/// The server online games meet on, when the player chose another than AxTable's
	/// (`lan::DEFAULT_SERVER`): an address `lan::server_address` accepts, else empty.
	pub server: String,
}

/// The zoom sliders' range.
pub const ZOOM_MIN: f32 = 0.6;
pub const ZOOM_MAX: f32 = 1.6;

impl Default for Settings {
	fn default() -> Settings {
		Settings {
			bot_speed: BotSpeed::Normal,
			animations: true,
			card_style: CardStyle::Clean,
			tips: false,
			react_seconds: 10,
			stops: Stops::CanAct,
			alerts: Alerts::Sound,
			volume: VOLUME,
			sound_away: false,
			fullscreen: false,
			art_off: Vec::new(),
			packs_off: Vec::new(),
			card_zoom: 1.0,
			deck_zoom: 1.0,
			nickname: String::new(),
			gpu: true,
			tap_to_target: false,
			level: BotKind::Skilled,
			custom: Recipe::DEFAULT,
			best_of: 1,
			ban_list: false,
			ui_size: UiSize::Normal,
			fetch_art: cfg!(target_arch = "wasm32"),
			server: String::new(),
		}
	}
}

/// One change made on the Settings page.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
	BotSpeed(BotSpeed),
	Animations(bool),
	CardStyle(CardStyle),
	Tips(bool),
	React(u32),
	Stops(Stops),
	Alerts(Alerts),
	/// The sound only while the window is not in front (on), or always.
	SoundAway(bool),
	UiSize(UiSize),
	Fullscreen(bool),
	/// Drawing on the GPU (on) or the CPU (off), from the next start.
	Gpu(bool),
	/// Tap a card, then where it goes (on), instead of dragging it.
	TapToTarget(bool),
	/// An art pack (its id) on or off.
	Art(String, bool),
	/// A card or deck pack (its folder name, `id.kind`) on or off.
	Pack(String, bool),
	/// Card images are fetched from Riot's card gallery as they are needed.
	FetchArt(bool),
	/// Online games meet on this server (empty: AxTable's own).
	Server(String),
	/// Back to the defaults.
	Reset,
}

impl Settings {
	pub fn apply(&mut self, change: &Change) {
		match change {
			Change::BotSpeed(speed) => self.bot_speed = *speed,
			Change::Animations(on) => self.animations = *on,
			Change::CardStyle(style) => self.card_style = *style,
			Change::Tips(on) => self.tips = *on,
			Change::React(seconds) => self.react_seconds = *seconds,
			Change::Stops(stops) => self.stops = *stops,
			Change::Alerts(alerts) => self.alerts = *alerts,
			Change::SoundAway(on) => self.sound_away = *on,
			Change::UiSize(size) => self.ui_size = *size,
			Change::Fullscreen(on) => self.fullscreen = *on,
			Change::Gpu(on) => self.gpu = *on,
			Change::TapToTarget(on) => self.tap_to_target = *on,
			Change::Art(id, on) => {
				self.art_off.retain(|off| off != id);
				if !on {
					self.art_off.push(id.clone());
					self.art_off.sort();
				}
			}
			Change::Pack(name, on) => {
				self.packs_off.retain(|off| off != name);
				if !on {
					self.packs_off.push(name.clone());
					self.packs_off.sort();
				}
			}
			Change::FetchArt(on) => self.fetch_art = *on,
			Change::Server(address) => {
				self.server = crate::riftbound::lan::server_address(address).unwrap_or_default();
			}
			Change::Reset => {
				*self = Settings {
					nickname: std::mem::take(&mut self.nickname),
					level: self.level,
					custom: self.custom,
					best_of: self.best_of,
					ban_list: self.ban_list,
					..Settings::default()
				}
			}
		}
	}

	/// Whether `change` is what the settings already say (its chip shows selected).
	pub fn is(&self, change: &Change) -> bool {
		let mut changed = self.clone();
		changed.apply(change);
		changed == *self
	}

	/// The server online games meet on: the player's, else AxTable's; none when neither is set.
	pub fn server_address(&self) -> Option<&str> {
		server(&self.server, crate::riftbound::lan::DEFAULT_SERVER)
	}

	/// The react popup's time.
	pub fn react_time(&self) -> Option<Duration> {
		(self.react_seconds > 0).then(|| Duration::from_secs(u64::from(self.react_seconds)))
	}

	/// Where the settings are kept: beside the player's decks.
	pub fn path(user_dir: &Path) -> PathBuf {
		user_dir.join("settings.cfg")
	}

	pub fn load(user_dir: &Path) -> Settings {
		crate::platform::files::read(&Settings::path(user_dir))
			.map(|text| Settings::parse(&text))
			.unwrap_or_default()
	}

	pub fn save(&self, user_dir: &Path) -> Result<(), String> {
		crate::platform::files::write(&Settings::path(user_dir), &self.text())
	}

	pub fn parse(text: &str) -> Settings {
		let mut settings = Settings::default();
		let on = |value: &str| matches!(value, "on" | "true" | "yes");
		for (key, value) in lines(text) {
			match key {
				"bot_speed" => {
					if let Some(speed) =
						BotSpeed::ALL.into_iter().find(|speed| speed.key() == value)
					{
						settings.bot_speed = speed;
					}
				}
				"animations" => settings.animations = on(value),
				"card_style" => {
					settings.card_style = if value == "art" {
						CardStyle::FullArt
					} else {
						CardStyle::Clean
					}
				}
				"tips" => settings.tips = on(value),
				"alerts" => {
					settings.alerts = match value {
						"off" => Alerts::Off,
						"blink" => Alerts::Blink,
						_ => Alerts::Sound,
					}
				}
				"sound_away" => settings.sound_away = on(value),
				"volume" => {
					if let Ok(volume) = value.parse::<u8>() {
						settings.volume = volume.min(100);
					}
				}
				"react_seconds" => {
					if let Ok(seconds) = value.parse() {
						settings.react_seconds = seconds;
					}
				}
				"stops" => {
					settings.stops = match value {
						"always" => Stops::Always,
						"mine" => Stops::Mine,
						_ => Stops::CanAct,
					}
				}
				"fullscreen" => settings.fullscreen = on(value),
				"gpu" => settings.gpu = on(value),
				"tap_to_target" => settings.tap_to_target = on(value),
				"card_zoom" | "deck_zoom" => {
					if let Ok(zoom) = value.parse::<f32>()
						&& zoom.is_finite()
					{
						let zoom = zoom.clamp(ZOOM_MIN, ZOOM_MAX);
						if key == "card_zoom" {
							settings.card_zoom = zoom;
						} else {
							settings.deck_zoom = zoom;
						}
					}
				}
				"nickname" => {
					settings.nickname = value
						.chars()
						.take(crate::riftbound::lan::NAME_MAX)
						.collect();
				}
				"best_of" => settings.best_of = if value == "3" { 3 } else { 1 },
				"ban_list" => settings.ban_list = on(value),
				"level" => {
					if value.eq_ignore_ascii_case("custom") {
						settings.level = BotKind::Custom(settings.custom);
					} else if let Some(level) = BotKind::LEVELS
						.into_iter()
						.find(|level| level.title().eq_ignore_ascii_case(value))
					{
						settings.level = level;
					}
				}
				"custom_bot" => {
					if let Some(recipe) = Recipe::parsed(value) {
						settings.custom = recipe;
						if matches!(settings.level, BotKind::Custom(_)) {
							settings.level = BotKind::Custom(recipe);
						}
					}
				}
				"ui_size" => {
					settings.ui_size = UiSize::named(value).unwrap_or_default();
				}
				// An address that is not one (edited by hand, or by someone else) is dropped.
				"server" => {
					settings.server =
						crate::riftbound::lan::server_address(value).unwrap_or_default();
				}
				"art_online" => settings.fetch_art = on(value),
				"art_off" => settings.art_off = id_list(value),
				"packs_off" => settings.packs_off = id_list(value),
				_ => {}
			}
		}
		settings
	}

	pub fn text(&self) -> String {
		format!(
			"# axtable settings\nbot_speed = {}\nanimations = {}\ncard_style = {}\ntips = {}\nreact_seconds = {}\nstops = {}\nfullscreen = {}\ngpu = {}\ntap_to_target = {}\nart_off = {}\npacks_off = {}\ncard_zoom = {:.2}\ndeck_zoom = {:.2}\nnickname = {}\nlevel = {}\ncustom_bot = {}\nbest_of = {}\nban_list = {}\nui_size = {}\nserver = {}\nart_online = {}\nalerts = {}\nvolume = {}\nsound_away = {}\n",
			self.bot_speed.key(),
			on_off(self.animations),
			match self.card_style {
				CardStyle::Clean => "clean",
				CardStyle::FullArt => "art",
			},
			on_off(self.tips),
			self.react_seconds,
			self.stops.name(),
			on_off(self.fullscreen),
			on_off(self.gpu),
			on_off(self.tap_to_target),
			self.art_off.join(","),
			self.packs_off.join(","),
			self.card_zoom,
			self.deck_zoom,
			self.nickname.trim(),
			self.level.title().to_lowercase(),
			self.custom.text(),
			self.best_of,
			on_off(self.ban_list),
			self.ui_size.label().to_lowercase(),
			self.server,
			on_off(self.fetch_art),
			self.alerts.name(),
			self.volume,
			on_off(self.sound_away),
		)
	}
}

/// A comma-separated list of ids, sorted.
fn id_list(value: &str) -> Vec<String> {
	let mut ids: Vec<String> = value
		.split(',')
		.map(str::trim)
		.filter(|id| !id.is_empty())
		.map(str::to_string)
		.collect();
	ids.sort();
	ids
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn settings_read_back_what_they_write() {
		let custom = Recipe {
			sight: 3,
			slips: 2,
			worlds: 1,
			rethink: true,
		};
		// A custom bot's name in a kept game gives it back; settings out of range name none.
		let kind = BotKind::Custom(custom);
		assert_eq!(BotKind::named(&kind.label()), Some(kind));
		assert_eq!(BotKind::named("custom bot 9.0.0.0"), None);
		assert_eq!(kind.level().map(|level| level.budget.nodes), Some(12_000));
		let settings = Settings {
			bot_speed: BotSpeed::Fast,
			animations: false,
			card_style: CardStyle::FullArt,
			tips: true,
			react_seconds: 3,
			stops: Stops::Mine,
			fullscreen: true,
			art_off: vec!["fan-art".into(), "riftbound-art".into()],
			packs_off: vec!["riftbound-meta.decks".into()],
			card_zoom: 0.75,
			deck_zoom: 1.25,
			nickname: "Bitsy the Bold".into(),
			gpu: false,
			tap_to_target: true,
			level: BotKind::Custom(custom),
			custom,
			best_of: 3,
			ban_list: true,
			ui_size: UiSize::Large,
			server: "wss://play.example.org:8443".into(),
			fetch_art: !cfg!(target_arch = "wasm32"),
			alerts: Alerts::Blink,
			volume: 35,
			sound_away: true,
		};
		assert_eq!(Settings::parse(&settings.text()), settings);
		// An address that is not one is dropped, wherever it comes from.
		for bad in [
			"http://example.org",
			"ws://example.org",
			"wss://a b",
			"javascript:1",
		] {
			assert_eq!(Settings::parse(&format!("server = {bad}")).server, "");
			let mut changed = settings.clone();
			changed.apply(&Change::Server(bad.into()));
			assert_eq!(changed.server, "");
		}
		// With none chosen, AxTable's own (none while it has none).
		assert_eq!(
			Settings::default().server_address().unwrap_or(""),
			crate::riftbound::lan::DEFAULT_SERVER
		);
		assert_eq!(
			settings.server_address(),
			Some("wss://play.example.org:8443")
		);
		assert_eq!(
			Settings::parse("nonsense\nbot_speed = warp"),
			Settings::default()
		);
	}
}
