"""Gives the program years that follow the equations, and looks whether it finds them again."""

import subprocess
import sys

import numpy as np
import pyarrow as pa

GROWTH, LOSS, PREY, PREDATOR = 0.5, 0.9, 30.0, 20.0
YEARS, CHAINS, DRAWS = 17, 4, 200

states, x = [], np.array([20.0, 10.0])
for step in range((YEARS - 1) * 1000 + 1):
    if step % 1000 == 0:
        states.append(x)
    x = x + 0.001 * x * np.array([GROWTH * (1 - x[1] / PREDATOR), LOSS * (x[0] / PREY - 1)])
noise = np.random.default_rng(1).normal(0, 0.1, (YEARS, 2))
pelts = np.array(states) * np.exp(noise)

table = pa.table(
    {
        "year": pa.array(range(1900, 1900 + YEARS), pa.uint32()),
        "hare": pa.array(pelts[:, 0]),
        "lynx": pa.array(pelts[:, 1]),
    }
).replace_schema_metadata({"seed": "1", "chains": str(CHAINS), "draws": str(DRAWS)})
sent = pa.BufferOutputStream()
with pa.ipc.new_stream(sent, table.schema) as out:
    out.write_table(table)

ran = subprocess.run([sys.argv[1]], input=sent.getvalue().to_pybytes(), stdout=subprocess.PIPE, check=True)
draws = pa.ipc.open_stream(ran.stdout).read_all()
assert draws.num_rows == CHAINS * DRAWS, draws.num_rows
assert sum(draws["wrong_step"].to_pylist()) == 0, "steps went wrong"
for name, truth in [
    ("prey_growth", GROWTH),
    ("predator_loss", LOSS),
    ("prey_level", PREY),
    ("predator_level", PREDATOR),
]:
    low, middle, high = np.quantile(draws[name].to_numpy(), [0.005, 0.5, 0.995])
    print(f"{name}: {low:.3f} {middle:.3f} {high:.3f}, and it was {truth}")
    assert low < truth < high and high < 2 * low, name
