//! `arbiter-x-kernel-rift-cli`: Riftbound's tools, one command each (`COMMANDS`).
//!
//! `arbiter-x-kernel-rift-cli --help` lists them and says how a bot is written (`bots.rs`);
//! `arbiter-x-kernel-rift-cli COMMAND --help` says what one does and its options: the `USAGE`
//! at the top of its file.
//!
//! One environment variable: `AX_TRACE=1` prints more of what went wrong (`trace.rs`).

mod args;
mod bots;
mod cards;
mod coverage;
mod explain;
mod features;
mod guess;
mod judge;
mod lists;
mod pack;
mod puzzles;
mod random_decks;
mod real_decks;
mod replay;
mod scenarios;
mod selfplay;
mod tournament;
mod trace;
mod unread;

use std::process::ExitCode;

use args::{Done, Stop};

/// A command, its usage (how it is written, an empty line, what it does) and what runs it.
type Command = (&'static str, &'static str, fn(&[String]) -> Done);

const COMMANDS: [Command; 13] = [
	("scenarios", scenarios::USAGE, scenarios::scenarios),
	("coverage", coverage::USAGE, coverage::coverage),
	("puzzles", puzzles::USAGE, puzzles::puzzles),
	("selfplay", selfplay::USAGE, selfplay::selfplay),
	("tournament", tournament::USAGE, tournament::tournament),
	("judge", judge::USAGE, judge::judge),
	("explain", explain::USAGE, explain::explain),
	("replay", replay::USAGE, replay::replay),
	("cards", cards::USAGE, cards::cards),
	("guess", guess::USAGE, guess::guess),
	("features", features::USAGE, features::features),
	("pack", pack::USAGE, pack::pack),
	("version", VERSION, version),
];

const VERSION: &str = "\
version

This program's version, and that of every library it is built from.";

fn main() -> ExitCode {
	let args: Vec<String> = std::env::args().skip(1).collect();
	let code = run(&args);
	#[cfg(feature = "prof")]
	print!("{}", arbiter_x_kernel::prof::report());
	code
}

fn run(args: &[String]) -> ExitCode {
	let name = args.first().map_or("", String::as_str);
	let asks_help = |arg: &String| matches!(arg.as_str(), "--help" | "-h");
	let known = COMMANDS
		.iter()
		.find(|(command, ..)| *command == name.trim_start_matches("--"));
	let Some((_, usage, command)) = known else {
		if args.first().is_some_and(asks_help) {
			println!("{}", help());
			return ExitCode::SUCCESS;
		}
		eprintln!("{}", help());
		return ExitCode::from(2);
	};
	if args[1..].iter().any(asks_help) {
		println!("{}", usage_of(usage));
		return ExitCode::SUCCESS;
	}
	match command(&args[1..]) {
		Ok(()) => ExitCode::SUCCESS,
		Err(Stop::Usage(why)) => {
			eprintln!("{why}\n\n{}", usage_of(usage));
			ExitCode::from(2)
		}
		Err(Stop::Failed(why)) => {
			eprintln!("{why}");
			ExitCode::FAILURE
		}
		Err(Stop::Said) => ExitCode::FAILURE,
	}
}

/// How one command is written and what it does, with the bots if it takes one.
fn usage_of(usage: &str) -> String {
	let bots = if usage.contains("BOT") {
		format!("\n\n{}", bots::SYNTAX)
	} else {
		String::new()
	};
	format!("usage: {} {usage}{bots}", env!("CARGO_PKG_NAME"))
}

/// How every command is written.
fn help() -> String {
	let mut text = format!("usage: {} COMMAND\n\n", env!("CARGO_PKG_NAME"));
	for (_, usage, _) in COMMANDS {
		let written = usage.split("\n\n").next().unwrap_or(usage);
		for line in written.lines() {
			text.push_str(&format!("  {line}\n"));
		}
	}
	format!(
		"{text}\nCOMMAND --help says what it does and its options.\n\n{}",
		bots::SYNTAX
	)
}

/// Prints this program's version and that of every library it is built from.
fn version(_: &[String]) -> Done {
	println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
	for (name, version) in [
		arbiter_x_kernel_rift::version_info(),
		arbiter_x_kernel_rift_bots::version_info(),
		arbiter_x_kernel_rift_recognizer::version_info(),
		arbiter_x_kernel_rift_scenario::version_info(),
		arbiter_x_kernel_rift_printings::version_info(),
		arbiter_x_kernel::version_info(),
		arbiter_x_pack::version_info(),
	] {
		println!("  {name} {version}");
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A command's help names every flag its file reads.
	#[test]
	fn every_flag_is_in_the_help_of_its_command() {
		let sources = [
			("scenarios", include_str!("scenarios.rs")),
			("puzzles", include_str!("puzzles.rs")),
			("selfplay", include_str!("selfplay.rs")),
			("tournament", include_str!("tournament.rs")),
			("judge", include_str!("judge.rs")),
			("explain", include_str!("explain.rs")),
			("replay", include_str!("replay.rs")),
			("cards", include_str!("cards.rs")),
			("guess", include_str!("guess.rs")),
			("features", include_str!("features.rs")),
			("pack", include_str!("pack.rs")),
			("pack", include_str!("unread.rs")),
		];
		for (name, source) in sources {
			let (_, usage, _) = COMMANDS.iter().find(|(known, ..)| *known == name).unwrap();
			let flags: Vec<&str> = source
				.split('"')
				.filter(|text| {
					text.strip_prefix("--").is_some_and(|name| {
						!name.is_empty()
							&& name
								.bytes()
								.all(|byte| byte.is_ascii_lowercase() || byte == b'-')
					})
				})
				.collect();
			assert!(!flags.is_empty(), "{name}");
			for flag in flags {
				assert!(usage.contains(flag), "{name}: {flag} is not in its help");
			}
		}
	}

	#[test]
	fn help_names_every_command() {
		let text = help();
		for (name, usage, _) in COMMANDS {
			assert!(text.contains(&format!("\n  {name}")), "{name}");
			assert!(usage.starts_with(name), "{name}");
			assert!(usage.contains("\n\n"), "{name}: what does it do?");
		}
	}
}
