# Contributing to Riftbound on Arbiter X

This game builds only inside an Arbiter X checkout, in `games/riftbound`: clone both as the
[README](README.md) says, then follow "Setup" in Arbiter X's
[CONTRIBUTING.md](https://github.com/bitsycore/arbiter-x/blob/main/CONTRIBUTING.md). Its conventions
hold here. The full working notes are [CLAUDE.md](CLAUDE.md).

## Report a bug

Open an issue here. For a rules or card bug, say:

- the cards, what happened, and what should have;
- the rule or ruling you read, with its number or its link;
- the exported game: History, Export in the client (`.axgame`). It plays again exactly.

For the table or the menus: the version (About, on the hub), your system, and a screenshot. A
security problem is not an issue: see [SECURITY.md](SECURITY.md).

## Send a change

- `python3 ax.py verify`, from the Arbiter X root, is clean. It covers this game.
- A rules fix comes with a scenario that fails without it
  ([docs/SCENARIO_FORMAT.md](docs/SCENARIO_FORMAT.md)), on test cards.
- What is not about Riftbound (the kernel, the client's shell, the relay, the scripts) is a
  change to Arbiter X, made there first.
- A change in `data/` (a deck list, a ban, a card's wording) is a change to
  [arbiter-x-rift-data](https://github.com/bitsycore/arbiter-x-rift-data), a submodule here: made there
  first, then here with the commit it points to.
- The card list in `data/cards` is generated: report a wrong card, do not edit it.
- Never add a card image. Never add a win rate measured from bot games.
- One commit per feature, as Conventional Commits: `type(scope): summary`.
