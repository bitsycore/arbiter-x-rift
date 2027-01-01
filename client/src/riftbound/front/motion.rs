//! The menus' motion: a page coming in, the hub's cards dealt and its wall drifting.

use super::*;

impl Front {
	/// How far the page shown has come in, 0 to 1 (`PAGE_IN`).
	pub(super) fn page_in(&self) -> f32 {
		match self.page_since {
			Some(since) if self.motion() => arbiter_x_kit::anim::progress(since.elapsed(), PAGE_IN),
			_ => 1.0,
		}
	}
}

impl Front {
	/// Moves the hub's clocks back: the wall as after `wall` seconds, the deal `deal` seconds
	/// in (tests).
	#[cfg(all(test, feature = "test-cards"))]
	pub fn rewind(&mut self, wall: f32, deal: f32) {
		let now = Instant::now();
		self.born = now - Duration::from_secs_f32(wall);
		self.opened.set(Some(now - Duration::from_secs_f32(deal)));
	}

	/// Whether the hub's cards are dealt in and the wall drifts (the Animations setting).
	pub(super) fn motion(&self) -> bool {
		self.settings.animations && !self.still
	}

	/// How far the card wall has slid, in pixels.
	pub(super) fn drift(&self) -> f32 {
		if self.motion() {
			self.born.elapsed().as_secs_f32() * WALL_SPEED
		} else {
			0.0
		}
	}

	/// The time the background's embers are drawn at, in seconds: a fixed moment without
	/// motion.
	pub(super) fn ember_time(&self) -> f32 {
		if self.motion() {
			self.born.elapsed().as_secs_f32()
		} else {
			EMBERS_AT_REST
		}
	}

	/// The hub's cards are still being dealt in.
	pub(super) fn dealing(&self) -> bool {
		self.page == Page::Hub
			&& self.motion()
			&& self.opened.get().is_none_or(|opened| {
				opened.elapsed().as_secs_f32() < DEAL_STAGGER * 5.0 + DEAL_TIME + 0.1
			})
	}

	/// How far card `index` of the hub's fan is dealt in, 0 to 1 (eased).
	pub(super) fn dealt(&self, index: usize) -> f32 {
		if !self.motion() {
			return 1.0;
		}
		// Not dealt before its pictures are there (`fan_ready`).
		let Some(opened) = self.opened.get() else {
			return 0.0;
		};
		let start = DEAL_STAGGER * index as f32;
		let t = ((opened.elapsed().as_secs_f32() - start) / DEAL_TIME).clamp(0.0, 1.0);
		1.0 - (1.0 - t).powi(3)
	}

	/// The hub's fan may be dealt in: `drawn_whole` says its faces were just drawn with
	/// their pictures (out of sight); else it waits, `FAN_WAIT` at most.
	pub(super) fn fan_ready(&self, drawn_whole: bool) {
		let asked = self.fan_asked.get().unwrap_or_else(|| {
			let now = Instant::now();
			self.fan_asked.set(Some(now));
			now
		});
		if drawn_whole || asked.elapsed() >= FAN_WAIT {
			self.opened.set(Some(Instant::now()));
		}
	}

	pub fn animating(&self) -> bool {
		self.drift() > 0.0 || self.moving()
	}

	/// Only ambient motion is left (the card wall's slow drift): the host may draw it at a
	/// lower frame rate (`desktop::AMBIENT_FRAME`), as nothing follows a finger or a timer.
	pub fn ambient_only(&self) -> bool {
		self.drift() > 0.0 && !self.moving()
	}

	/// Motion that needs every frame: the hub's cards dealt in, a toast, a scroll.
	pub(super) fn moving(&self) -> bool {
		self.dealing() || self.page_in() < 1.0 || self.input.animating()
	}
}
