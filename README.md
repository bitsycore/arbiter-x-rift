# Riftbound on Arbiter X

An unofficial fan project: Riftbound is Riot Games' trading card game, and Riot Games does not
endorse or sponsor this ([notices](#license-and-notices)).

Riftbound as a game of [Arbiter X](https://github.com/arbiter-x/arbiter-x): its rules as a strict engine that stops
at every decision, its bots, its tools (scenarios, self-play, the card text recognizer), its
card data as packs, and its table in AxTable, the graphical client.

Play it in a browser: <https://ax.bitsycore.com/riftbound/>.

## Status and limits

- Every card of the sets up to Radiance is implemented: 1,098 cards, under the Core Rules of
  2026-10-09 and the ban list of 2026-11-23.
- Two players, one game or a best of three, against a bot or another person, on the local
  network or through a relay. No multiplayer mode, Sealed or Draft.
- Both players' clients hold the whole game online: a changed client can read hidden cards
  ([SECURITY.md](SECURITY.md)).
- Pre-1.0: formats and names change without notice. A saved game or an installed pack stays
  readable.

What is left: [docs/TODO.md](docs/TODO.md).

## Where it lives

In `games/riftbound` of an Arbiter X checkout, which ignores that folder:

```bash
git clone https://github.com/arbiter-x/arbiter-x
git clone --recurse-submodules https://github.com/arbiter-x/arbiter-x-rift arbiter-x/games/riftbound
```

The card data, `data/`, is a submodule: a repository of its own,
[arbiter-x-rift-data](https://github.com/arbiter-x/arbiter-x-rift-data). In a checkout where `data/` is
empty, and after a pull that moved it: `git submodule update --init`, in `games/riftbound`.

It builds only there. The kernel (`kernel/`, `pack/`), the client's
shell (`table/`) and the project's scripts (`ax.py`) are Arbiter X's: this folder names them by
path, with the version it was written for, and nothing of Arbiter X names this folder. The
scripts find the game by its `ax_game.py`; the build of AxTable adds its table when the
folder is there. Commands run from the root of the checkout.

```
games/riftbound/
├─ engine/       arbiter-x-kernel-rift           the ruleset, the card model, packs, deck lists
├─ bots/         arbiter-x-kernel-rift-bots      the bots and their levels
├─ tools/        arbiter-x-kernel-rift-cli, the scenario runner, scripts (ax.py rift)
├─ client/       arbiter-x-table-rift            its table in AxTable (a workspace of its own)
│  └─ play/      arbiter-x-play-rift             the game below its screen, for any client (docs/PLAY.md)
├─ tests/        scenarios (rules tests, snapshots), bot puzzles, the test card pack
├─ data/         everything about Riot's material, a submodule (data/README.md): the card list, the
│                packs (cards, deck lists), the text recognizer, the rule keys, the rules notes
├─ docs/         the formats, the table, the to-do list
└─ ax_game.py    what the project's scripts take from this game
```

## Quick start

To install by hand: git and Python 3.9 or later, and on Windows the Visual Studio Build Tools and
[scoop](https://scoop.sh) (the commands below are for PowerShell or Git Bash there); a script finds or installs the rest (Arbiter X's `CONTRIBUTING.md`, "Setup"). The first
build takes a few minutes. Nothing here needs card images: without an art pack, cards are drawn
plain and everything else is the same. From the root of the Arbiter X checkout (`python` where
there is no `python3`):

```bash
python3 ax.py setup                                                 # Rust and the other tools
python3 ax.py verify                                                # every check, this game's included
cargo build --release --manifest-path games/riftbound/Cargo.toml    # its tools
target/release/arbiter-x-kernel-rift-cli scenarios                         # rules tests, with a readable report
target/release/arbiter-x-kernel-rift-cli selfplay 1000 42                  # random bots, as a fuzz
python3 ax.py table desktop                                           # AxTable with the games found
python3 ax.py rift -h                                               # its scripts: card data, decks, art
```

## Documents

- [CLAUDE.md](CLAUDE.md): the working notes: how the engine works, how a card feature is
  built, the checks, the status.
- [data/README.md](https://github.com/arbiter-x/arbiter-x-rift-data/blob/main/README.md): the card data: what is in it, and how it is changed.
- [docs/CARD_FORMAT.md](docs/CARD_FORMAT.md): the card YAML the engine reads (every block),
  and packs.
- [docs/SCENARIO_FORMAT.md](docs/SCENARIO_FORMAT.md): rules tests.
- [data/docs/RULES.md](https://github.com/arbiter-x/arbiter-x-rift-data/blob/main/docs/RULES.md): where to read the official rules, and how rule keys and
  rulesets use them.
- [data/docs/CARD_STATUS.md](https://github.com/arbiter-x/arbiter-x-rift-data/blob/main/docs/CARD_STATUS.md): every card: is it implemented, how many positions play it.
- [docs/PLAY.md](docs/PLAY.md): the game below its screen, for another client.
- [data/docs/card-rulings.md](https://github.com/arbiter-x/arbiter-x-rift-data/blob/main/docs/card-rulings.md): rulings on single cards and how the engine
  follows them.
- [data/docs/core-rules-summary.md](https://github.com/arbiter-x/arbiter-x-rift-data/blob/main/docs/core-rules-summary.md): the Core Rules digested for the
  engine.
- [data/docs/tournament-errata-bans.md](https://github.com/arbiter-x/arbiter-x-rift-data/blob/main/docs/tournament-errata-bans.md): tournament rules, errata
  and ban lists.
- [docs/DESIGN.md](docs/DESIGN.md): its table's look, how it behaves and the numbered UX
  decisions. [docs/TABLE.md](docs/TABLE.md): how the table is built: its files, a game in
  progress, drawing, art packs, games with another player, tests, what a build may hold.
- [docs/DEPLOY.md](docs/DEPLOY.md): its page on a public site, with or without card images.
- [docs/TODO.md](docs/TODO.md): what is left. What players report: this repository's
  issues.
- [tools/scripts/README.md](tools/scripts/README.md): `ax.py rift`.
- [CONTRIBUTING.md](CONTRIBUTING.md) and [SECURITY.md](SECURITY.md): how to report a bug, send
  a change, or report a security problem.

## License and notices

The code, and the words this project wrote itself, are under the [MIT license](LICENSE).

Riftbound's card names, card text and rules text are the property of Riot Games, Inc. and are
not covered by the MIT license, wherever they appear: the data repository, `data/` (the card list,
the packs, the wordings read by hand, the rules digests, the rulings, the errata tables, the rule
keys), and, here, the documents, tests and tools that quote them. Deck lists come from the public pages named
in each pack's `SOURCES.md`.

This is a fan project. It is not endorsed or sponsored by Riot Games and does not reflect the
views of Riot Games or anyone officially involved in producing or managing Riot Games
properties. Riot Games and all associated properties are trademarks or registered trademarks of
Riot Games, Inc.

No card image is in this repository, and a build that is given away holds no card face
([docs/TABLE.md](docs/TABLE.md), section 7).
