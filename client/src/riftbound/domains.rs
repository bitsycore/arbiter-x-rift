//! The names and colors of Riftbound's six domains, in the Midnight gold theme.

use arbiter_x_kernel_rift::cards::Domain;
use skia_safe::Color;

/// A domain's name, as players read it.
pub fn domain_name(domain: Domain) -> &'static str {
	match domain {
		Domain::Fury => "Fury",
		Domain::Calm => "Calm",
		Domain::Mind => "Mind",
		Domain::Body => "Body",
		Domain::Chaos => "Chaos",
		Domain::Order => "Order",
	}
}

/// Domain color for card edges, cost rings, rune counts and legend chips. Never on panels or buttons.
pub fn domain_edge(domain: Domain) -> Color {
	match domain {
		Domain::Fury => Color::from_rgb(210, 85, 63),
		Domain::Calm => Color::from_rgb(95, 163, 106),
		Domain::Mind => Color::from_rgb(79, 143, 209),
		Domain::Body => Color::from_rgb(224, 138, 60),
		Domain::Chaos => Color::from_rgb(155, 107, 207),
		Domain::Order => Color::from_rgb(217, 184, 74),
	}
}

/// Darker domain ground behind missing art, and the rune card fill.
pub fn domain_ground(domain: Domain) -> Color {
	match domain {
		Domain::Fury => Color::from_rgb(107, 46, 36),
		Domain::Calm => Color::from_rgb(47, 81, 54),
		Domain::Mind => Color::from_rgb(40, 70, 106),
		Domain::Body => Color::from_rgb(110, 67, 32),
		Domain::Chaos => Color::from_rgb(71, 48, 95),
		Domain::Order => Color::from_rgb(106, 88, 36),
	}
}
