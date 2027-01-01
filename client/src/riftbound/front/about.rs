//! The About page: what this program is built from (the shell's sections: its build, where
//! it runs, every library's version), then this game's cards and packs, with the way to copy
//! it all for a report and the ways out to the project's pages.

use super::*;
use arbiter_x_kit::layout::Area;
use arbiter_x_table::about::{SOURCE, Section};

/// Everything the page lists: the shell's sections, then this game's.
pub(crate) fn about_sections(painter: &Painter, catalog: &Catalog) -> Vec<Section> {
	let mut sections = arbiter_x_table::about::sections();
	let implemented = catalog
		.collection
		.iter()
		.filter(|id| catalog.status(id) == Status::Implemented)
		.count();
	sections.push(
		Section::new("Riftbound")
			.fact(
				"Cards",
				arbiter_x_kit::text::grouped(catalog.collection.len()),
			)
			.fact(
				"Played by the engine",
				arbiter_x_kit::text::grouped(implemented),
			)
			.fact("Decks", catalog.decks.len().to_string()),
	);
	let mut packs = Section::new("Packs");
	match &catalog.shelf {
		Some(shelf) => {
			for shelved in &shelf.packs {
				let manifest = &shelved.manifest;
				packs = packs.fact(&manifest.name, manifest.version.clone());
			}
		}
		None => {
			let manifest = &catalog.pack.manifest;
			packs = packs.fact(&manifest.name, manifest.version.clone());
		}
	}
	if let Some(art) = &painter.art {
		for part in art.parts() {
			let off = if part.enabled { "" } else { " (off)" };
			packs = packs.fact(&part.name, format!("{}{off}", part.version));
		}
	}
	sections.push(packs);
	sections.push(
		Section::new("The project")
			.fact("Code", "MIT license")
			.fact("Cards and their text", "Riot Games")
			.fact("Source", SOURCE.trim_start_matches("https://")),
	);
	sections
}

impl Front {
	/// The About page: the sections in a panel that scrolls, Copy in the bar, and under the
	/// sections the ways out (the Discord, the source).
	pub(super) fn draw_about(&self, canvas: &Canvas, painter: &Painter, catalog: &Catalog) {
		let ui = self.ui(canvas, painter);
		let bar = ui.top_bar(self.screen(), "About", Hit::Back);
		let compact = self.upright();
		let copy = if compact {
			bar.trim(0.0, 2.0, -12.0, 4.0).right_strip(86.0)
		} else {
			bar.right_strip(130.0)
		};
		ui.button(copy, "Copy", Style::Normal, Hit::CopyAbout);
		let sections = about_sections(painter, catalog);
		*self.about_report.borrow_mut() = arbiter_x_table::about::report(&sections);
		let width = 720.0_f32.min(self.width - if compact { 20.0 } else { 80.0 });
		let panel = self.screen().trim(0.0, 96.0, 0.0, 34.0).middle_strip(width);
		arbiter_x_table::about::page(
			&ui,
			panel,
			&sections,
			Hit::List,
			&[("Discord", Hit::Discord), ("Source code", Hit::Source)],
			"Riot Games does not endorse or sponsor this project.",
		);
	}
}
