//! Tooltips of the menus' buttons: what one does, shown once the pointer rests on it.

use super::*;
use arbiter_x_play::rooms::Act;

/// What a button of the menus does (`None`: its label says it all).
pub(super) fn tip_of(hit: &Hit) -> Option<String> {
	Some(
		match hit {
			Hit::Quit => "Close AxTable",
			Hit::Games => "Choose another game",
			Hit::Discord => "Open the project's Discord in your browser",
			Hit::Source => "Open the project's source in your browser",
			Hit::CopyAbout => "Copy all of this to the clipboard, for a report",
			Hit::Install => "Keep this page on your device as an app",
			Hit::NewDeck => "Build a deck from your cards",
			Hit::ImportDeck => "Read a deck list from the clipboard",
			Hit::ExportDeck(_) => "Copy this deck's list to the clipboard",
			Hit::PlayDeck(_) => "Play a game with this deck",
			Hit::EditDeck(_) => "Open this deck in the builder",
			Hit::DeleteDeck(_) => "Remove this deck for good",
			Hit::Save => "Keep the deck as it is now",
			Hit::ImportPaste | Hit::ServerPaste | Hit::Room(Act::Paste) => {
				"Paste the clipboard here"
			}
			Hit::Room(Act::Copy) => "Copy the code to the clipboard",
			Hit::OpenFolder => "The folder with your decks, settings and games",
			Hit::InstallPack => "Add packs from files on this device",
			Hit::ShowPack { .. } => "Show this pack's file",
			Hit::RemovePack { .. } => "Remove this pack from your packs",
			Hit::Help(_) => "What this is",
			Hit::ClearFilters | Hit::ClearDeckFilters => "Show everything again",
			Hit::Zoom(Zoom::Cards) => "The size of the cards",
			Hit::Zoom(Zoom::Decks) => "The size of the deck boxes",
			Hit::Game(_) => "This game in numbers",
			Hit::Review => "Every turn of yours is looked at again: a few seconds",
			Hit::Watch(_) => "Watch this game again",
			Hit::LoadSave(_) => "Take this game up where it stopped",
			Hit::DeleteSave(_) => "Remove this saved game",
			Hit::DeleteGame(_) => "Remove this game from your history",
			Hit::InviteSave(_) => "A person takes the other seat: they see its hand",
			Hit::Versus(false) => "You against a bot",
			Hit::Versus(true) => "Two bots play, you watch",
			Hit::Lan => "Someone on your local network",
			Hit::Online => "Someone anywhere, by a code",
			Hit::ServerEdit => "Name another online server",
			Hit::Domain(domain) | Hit::DeckDomain(domain) => {
				crate::riftbound::domains::domain_name(*domain)
			}
			Hit::Cost(cost) => return Some(format!("Cost {cost}")),
			_ => return None,
		}
		.to_string(),
	)
}
