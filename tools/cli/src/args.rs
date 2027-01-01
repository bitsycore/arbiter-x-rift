//! A command's arguments, read one way by every command, and how a command ends.

use std::path::PathBuf;
use std::str::FromStr;

/// Why a command did not do its work.
#[derive(Debug)]
pub(crate) enum Stop {
	/// The arguments can't be read: said with the command's usage.
	Usage(String),
	Failed(String),
	/// It said what is wrong itself.
	Said,
}

pub(crate) type Done = Result<(), Stop>;

impl From<String> for Stop {
	fn from(why: String) -> Stop {
		Stop::Failed(why)
	}
}

/// What a command was given, read from the first to the last.
pub(crate) struct Args<'a> {
	rest: std::slice::Iter<'a, String>,
	/// The last one read: whose value a wrong one is.
	flag: &'a str,
}

impl<'a> Args<'a> {
	pub(crate) fn new(args: &'a [String]) -> Args<'a> {
		Args {
			rest: args.iter(),
			flag: "",
		}
	}

	/// The next flag or word.
	pub(crate) fn next(&mut self) -> Option<&'a str> {
		self.flag = self.rest.next()?;
		Some(self.flag)
	}

	/// The value of the flag just read.
	pub(crate) fn value(&mut self) -> Result<&'a str, Stop> {
		self.rest
			.next()
			.map(String::as_str)
			.ok_or_else(|| Stop::Usage(format!("{} needs a value", self.flag)))
	}

	pub(crate) fn path(&mut self) -> Result<PathBuf, Stop> {
		self.value().map(PathBuf::from)
	}

	pub(crate) fn number<T: FromStr>(&mut self) -> Result<T, Stop> {
		let value = self.value()?;
		value
			.parse()
			.map_err(|_| Stop::Usage(format!("{} needs a number, not `{value}`", self.flag)))
	}

	/// The word just read as a number (`selfplay GAMES SEED`).
	pub(crate) fn word<T: FromStr>(&self) -> Result<T, Stop> {
		self.flag.parse().map_err(|_| self.unknown())
	}

	/// The word just read as a path; a flag is none.
	pub(crate) fn place(&self) -> Result<PathBuf, Stop> {
		if self.flag.starts_with("--") {
			return Err(self.unknown());
		}
		Ok(PathBuf::from(self.flag))
	}

	/// The error for an argument the command does not have.
	pub(crate) fn unknown(&self) -> Stop {
		Stop::Usage(format!("unknown argument {}", self.flag))
	}
}

/// Every core: the threads of a run that is not told how many.
pub(crate) fn cores() -> usize {
	std::thread::available_parallelism().map_or(1, usize::from)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_wrong_argument_is_said_by_its_name() {
		let words = ["--seed", "7", "--games", "many", "--out"].map(String::from);
		let mut args = Args::new(&words);
		assert_eq!(args.next(), Some("--seed"));
		assert_eq!(args.number::<u64>().unwrap(), 7);
		args.next();
		let said = |stop: Stop| match stop {
			Stop::Usage(why) => why,
			other => panic!("{other:?}"),
		};
		let wrong = said(args.number::<u64>().unwrap_err());
		assert_eq!(wrong, "--games needs a number, not `many`");
		args.next();
		assert_eq!(said(args.value().unwrap_err()), "--out needs a value");
		assert_eq!(said(args.place().unwrap_err()), "unknown argument --out");
		assert_eq!(args.next(), None);
	}
}
