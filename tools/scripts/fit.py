#!/usr/bin/env python3
"""Fits the evaluation's weights to recorded positions.

	python3 ax.py rift fit [FILE] [--parts a,b,c] [--from TURN]

FILE (default target/runs/features.csv) is written by `arbiter-x-kernel-rift-cli features`: one line
for each turn a player ended, the parts of the position (that player's count less the other's)
and whether that player won. A logistic regression gives each part a weight; they are printed
on the evaluation's scale (a point = 1000), beside how well they tell the winner on games kept
out of the fit, and how well today's weights do. Needs numpy. Local numbers only.
"""

import csv
import sys
from pathlib import Path

import numpy

# Today's weights (`games/riftbound/bots/src/search.rs`, `Weights::default`), under the file's
# names for the parts; a part that is not here weighs nothing.
TODAY = {
	"points": 1000, "fields": 350, "units": 40, "might": 25, "hand": 30, "gear": 30,
	"facedown": 40, "runes": 40,
}


def fit(vX, vY, vRidge):
	"""Logistic regression by Newton steps; no intercept (a position mirrored is the other's)."""
	vWeights = numpy.zeros(vX.shape[1])
	for _ in range(50):
		vGuess = 1.0 / (1.0 + numpy.exp(-vX @ vWeights))
		vSlope = vX.T @ (vGuess - vY) + vRidge * vWeights
		vCurve = (vX * (vGuess * (1 - vGuess))[:, None]).T @ vX + vRidge * numpy.eye(vX.shape[1])
		vStep = numpy.linalg.solve(vCurve, vSlope)
		vWeights -= vStep
		if numpy.abs(vStep).max() < 1e-9:
			break
	return vWeights


def told(vX, vY, vWeights):
	"""The share of positions whose sign tells the winner (a zero counts half)."""
	vScore = vX @ vWeights
	return float(((vScore > 0) == (vY > 0.5)).mean() - (vScore == 0).mean() / 2)


def loss(vX, vY, vWeights):
	"""The log loss with the best single scale for these weights."""
	vScore = vX @ vWeights
	vBest = 9.0
	for vScale in numpy.geomspace(1e-5, 10, 60):
		vGuess = numpy.clip(1.0 / (1.0 + numpy.exp(-vScore * vScale)), 1e-9, 1 - 1e-9)
		vBest = min(vBest, float(-(vY * numpy.log(vGuess) + (1 - vY) * numpy.log(1 - vGuess)).mean()))
	return vBest


def main():
	vArgs = sys.argv[1:]
	vFile = str(Path(__file__).resolve().parents[4] / "target/runs/features.csv")
	vParts = None
	vFrom = 0
	while vArgs:
		vArg = vArgs.pop(0)
		if vArg == "--parts":
			vParts = vArgs.pop(0).split(",")
		elif vArg == "--from":
			vFrom = int(vArgs.pop(0))
		else:
			vFile = vArg
	if not Path(vFile).is_file():
		sys.exit(f"no file {vFile}: `arbiter-x-kernel-rift-cli features` writes it")
	with open(vFile, newline="") as vOpened:
		vRows = [vRow for vRow in csv.DictReader(vOpened) if int(vRow["turn"]) >= vFrom]
	vNames = vParts or [vName for vName in vRows[0] if vName not in ("game", "turn", "won")]
	vGames = numpy.array([int(vRow["game"]) for vRow in vRows])
	vY = numpy.array([float(vRow["won"]) for vRow in vRows])
	vX = numpy.array([[float(vRow[vName]) for vName in vNames] for vRow in vRows])
	# One game in five is kept out of the fit.
	vKept = vGames % 5 == 0
	vSpread = vX[~vKept].std(axis=0)
	vSpread[vSpread == 0] = 1.0
	vWeights = fit(vX[~vKept] / vSpread, vY[~vKept], 1.0) / vSpread
	vAll = fit(vX / vSpread, vY, 1.0) / vSpread
	vPoint = vAll[vNames.index("points")] if "points" in vNames else 1.0
	vToday = numpy.array([TODAY.get(vName, 0) for vName in vNames], dtype=float)
	print(f"{len(vRows)} positions of {len(set(vGames))} games, {int(vKept.sum())} kept out")
	print(f"{'part':>14} {'weight':>8} {'today':>6} {'spread':>7}   (a point = 1000)")
	for vName, vWeight, vWide in zip(vNames, vAll, vSpread):
		print(f"{vName:>14} {vWeight / vPoint * 1000:8.0f} {TODAY.get(vName, 0):6d} {vWide:7.2f}")
	print("on the games kept out:")
	print(f"  fitted: winner told {told(vX[vKept], vY[vKept], vWeights) * 100:.1f}%, loss {loss(vX[vKept], vY[vKept], vWeights):.4f}")
	print(f"   today: winner told {told(vX[vKept], vY[vKept], vToday) * 100:.1f}%, loss {loss(vX[vKept], vY[vKept], vToday):.4f}")


if __name__ == "__main__":
	main()
