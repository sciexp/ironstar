"""Fits the predator-prey equations to yearly pelt counts.

Gets the years as an Arrow stream on its standard input (year, hare, lynx) and writes the
draws of the parameters as one to its standard output. It opens no file and no store.
"""

import sys

import jax
import jax.numpy as jnp
import numpy as np
import numpyro
import numpyro.distributions as dist
import pyarrow as pa
from numpyro.infer import MCMC, NUTS, init_to_median

jax.config.update("jax_enable_x64", True)

# On the logarithmic scale. Levels, starts and counts are relative to the middle of the series.
PARAMETERS = {
    "prey_growth": (0.6, 0.6),
    "predator_loss": (0.6, 0.6),
    "prey_level": (1.0, 0.5),
    "predator_level": (1.0, 0.5),
    "prey_start": (1.0, 1.0),
    "predator_start": (1.0, 1.0),
    "prey_error": (0.25, 0.5),
    "predator_error": (0.25, 0.5),
}
MIDDLE = np.log([middle for middle, _ in PARAMETERS.values()])
WIDTH = np.array([width for _, width in PARAMETERS.values()])
STEPS_IN_A_YEAR = 10


def curve(z, years):
    """The logarithms of prey and predator in each year, by Runge and Kutta's method."""
    growth, loss, prey, predator = jnp.exp(z[:4])

    def slope(x):
        return jnp.array(
            [
                growth * (1 - jnp.exp(x[1]) / predator),
                loss * (jnp.exp(x[0]) / prey - 1),
            ]
        )

    def step(x, _):
        d = 1 / STEPS_IN_A_YEAR
        k1 = slope(x)
        k2 = slope(x + d / 2 * k1)
        k3 = slope(x + d / 2 * k2)
        k4 = slope(x + d * k3)
        return jnp.clip(x + d / 6 * (k1 + 2 * k2 + 2 * k3 + k4), -50, 50), None

    def year(x, _):
        x, _ = jax.lax.scan(step, x, None, length=STEPS_IN_A_YEAR)
        return x, x

    start = z[4:6]
    _, later = jax.lax.scan(year, start, None, length=years - 1)
    return jnp.concatenate([start[None], later])


def model(y):
    z = numpyro.sample("z", dist.Normal(MIDDLE, WIDTH).to_event(1))
    numpyro.sample("y", dist.Normal(curve(z, y.shape[0]), jnp.exp(z[6:])), obs=y)


def fit(pelts, seed, chains, draws):
    y = np.log(pelts)
    middle = y.mean(0)
    sampler = NUTS(model, init_strategy=init_to_median, target_accept_prob=0.9)
    mcmc = MCMC(
        sampler,
        num_warmup=1000,
        num_samples=draws,
        num_chains=chains,
        chain_method="sequential",
        progress_bar=False,
    )
    mcmc.run(jax.random.PRNGKey(seed), jnp.array(y - middle), extra_fields=("diverging",))
    z = np.array(mcmc.get_samples()["z"])
    # Back to the unit of the counts.
    z[:, 2:4] += middle
    z[:, 4:6] += middle
    return np.exp(z), np.asarray(mcmc.get_extra_fields()["diverging"])


def main():
    years = pa.ipc.open_stream(sys.stdin.buffer).read_all()
    asked = {k.decode(): int(v) for k, v in years.schema.metadata.items()}
    chains, draws = asked["chains"], asked["draws"]
    pelts = np.column_stack([years["hare"].to_numpy(), years["lynx"].to_numpy()])
    x, diverging = fit(pelts, asked["seed"], chains, draws)
    columns = {
        "chain": pa.array(np.repeat(np.arange(chains), draws), pa.uint32()),
        "draw": pa.array(np.tile(np.arange(draws), chains), pa.uint32()),
        "wrong_step": pa.array(diverging, pa.uint32()),
    }
    columns |= {name: pa.array(x[:, i], pa.float64()) for i, name in enumerate(PARAMETERS)}
    table = pa.table(columns)
    with pa.ipc.new_stream(sys.stdout.buffer, table.schema) as out:
        out.write_table(table)


if __name__ == "__main__":
    main()
