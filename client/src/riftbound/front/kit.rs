//! The menus draw through the toolkit's `Ui` (`arbiter_x_kit::widgets`) and keep their input
//! in its `Input` (`Front.input`). `Front` stands between the two for what is its own: its
//! tooltips by hit, a disabled button that still says why, its clock.

use arbiter_x_kit::input::{Host, Kind};
use arbiter_x_kit::widgets::Ui;

use super::tips::tip_of;
use super::*;

impl Front {
	/// The toolkit's drawing context on this screen.
	pub(super) fn ui<'a>(&'a self, canvas: &'a Canvas, painter: &'a Painter) -> Ui<'a, Hit> {
		Ui::new(canvas, painter, self, self.bleed())
	}
}

impl Host<Hit> for Front {
	fn inner(&self) -> Option<&dyn Host<Hit>> {
		Some(&self.input)
	}

	fn add(&self, rect: Rect, hit: Option<Hit>, kind: Kind, _enabled: bool) {
		// Worked out only for what is under the pointer: the others would not show.
		if let Some(hit) = &hit
			&& self.input.hover() == Some(hit)
			&& let Some(tip) = tip_of(hit)
		{
			Host::tip(&self.input, hit, &tip);
		}
		// What is disabled keeps its click: `click` says why it cannot be done now.
		self.input.add(rect, hit, kind, true);
	}

	fn focused(&self, hit: &Hit) -> bool {
		// The menus' keyboard is for their fields.
		matches!(hit, Hit::Field(_)) && self.input.focused(hit)
	}

	fn ripple(&self, hit: &Hit) -> Option<(Point, f32)> {
		let (at, seconds) = self.input.ripple(hit)?;
		Some((
			at,
			if self.motion() {
				seconds
			} else {
				arbiter_x_kit::anim::RIPPLE_TIME
			},
		))
	}

	fn add_hidden(&self, hit: Hit, kind: Kind, _enabled: bool, top: f32, bottom: f32) {
		self.input.add_hidden(hit, kind, true, top, bottom);
	}

	fn animate(&self, key: u64, target: f32) -> f32 {
		if self.motion() {
			self.input.animate(key, target)
		} else {
			target
		}
	}

	fn seconds(&self) -> f32 {
		self.ember_time()
	}
}
