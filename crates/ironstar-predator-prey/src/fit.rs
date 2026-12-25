//! What a fit of the predator-prey equations brings: draws from the distribution of their
//! parameters. The fit itself is `worker/fit.py`.

use std::collections::HashSet;

/// The parameters in their order, each with its unit.
pub const PARAMETERS: [(&str, &str); 8] = [
    ("prey_growth", "per year"),
    ("predator_loss", "per year"),
    ("prey_level", "thousand pelts"),
    ("predator_level", "thousand pelts"),
    ("prey_start", "thousand pelts"),
    ("predator_start", "thousand pelts"),
    ("prey_error", "of the logarithm"),
    ("predator_error", "of the logarithm"),
];

pub const CHAINS: u32 = 4;
/// Of each chain.
pub const DRAWS: u32 = 1000;

#[derive(Clone, Debug, PartialEq)]
pub struct Draw {
    pub chain: u32,
    pub draw: u32,
    /// The sampler has gone wrong at this step ("divergence").
    pub wrong_step: bool,
    pub parameters: [f64; PARAMETERS.len()],
}

/// Every draw of every chain once, with parameters that are positive numbers.
#[must_use]
pub fn is_a_fit(draws: &[Draw]) -> bool {
    let places: HashSet<_> = draws.iter().map(|d| (d.chain, d.draw)).collect();
    let expected = (0..CHAINS).flat_map(|chain| (0..DRAWS).map(move |draw| (chain, draw)));
    places == expected.collect()
        && places.len() == draws.len()
        && draws
            .iter()
            .flat_map(|d| d.parameters)
            .all(|x| x.is_finite() && x > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fit_has_every_draw_once_and_positive_parameters() {
        let place = |chain| {
            (0..DRAWS).map(move |draw| Draw {
                chain,
                draw,
                wrong_step: false,
                parameters: [1.0; 8],
            })
        };
        let whole: Vec<Draw> = (0..CHAINS).flat_map(place).collect();
        assert!(is_a_fit(&whole));
        let changed = |change: fn(&mut Vec<Draw>)| {
            let mut draws = whole.clone();
            change(&mut draws);
            is_a_fit(&draws)
        };
        assert!(!changed(|d| d.truncate(3999)));
        assert!(!changed(|d| d.extend(d.first().cloned())));
        assert!(!changed(|d| d.iter_mut().take(1).for_each(|d| d.draw = 1)));
        assert!(!changed(|d| d.iter_mut().take(1).for_each(|d| d.chain = 4)));
        for wrong in [f64::NAN, f64::INFINITY, 0.0, -1.0] {
            let mut draws = whole.clone();
            draws
                .iter_mut()
                .skip(17)
                .take(1)
                .for_each(|d| d.parameters[2] = wrong);
            assert!(!is_a_fit(&draws), "{wrong}");
        }
    }
}
