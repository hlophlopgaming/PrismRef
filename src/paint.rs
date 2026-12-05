// SPDX-License-Identifier: GPL-3.0-or-later
use crate::locale::{Text, text};
use crate::study::{Lab, gamma, linear};

pub struct Pigment {
    pub name: &'static str,
    pub code: &'static str,
    pub rgb: [u8; 3],
    scatter: f32,
}

impl Pigment {
    const fn new(name: &'static str, code: &'static str, rgb: [u8; 3], scatter: f32) -> Self {
        Self {
            name,
            code,
            rgb,
            scatter,
        }
    }
}

// Representative sRGB masstones and relative scattering coefficients for opaque media.
pub const PIGMENTS: [Pigment; 21] = [
    Pigment::new("Titanium White", "PW6", [248, 248, 244], 1.0),
    Pigment::new("Ivory Black", "PBk9", [29, 28, 28], 0.25),
    Pigment::new("Cadmium Yellow Light", "PY35", [250, 224, 37], 0.50),
    Pigment::new("Cadmium Yellow Medium", "PY37", [243, 188, 22], 0.5),
    Pigment::new("Yellow Ochre", "PY43", [193, 147, 59], 0.60),
    Pigment::new("Cadmium Orange", "PO20", [238, 118, 25], 0.40),
    Pigment::new("Cadmium Red Light", "PR108", [224, 57, 38], 0.30),
    Pigment::new("Cadmium Red Medium", "PR108", [191, 38, 37], 0.30),
    Pigment::new("Alizarin Crimson", "PR83", [120, 18, 37], 0.15),
    Pigment::new("Quinacridone Magenta", "PR122", [173, 31, 104], 0.15),
    Pigment::new("Burnt Sienna", "PBr7", [143, 64, 37], 0.35),
    Pigment::new("Burnt Umber", "PBr7", [79, 51, 33], 0.30),
    Pigment::new("Raw Umber", "PBr7", [91, 74, 53], 0.35),
    Pigment::new("Ultramarine Blue", "PB29", [39, 47, 131], 0.35),
    Pigment::new("Phthalo Blue", "PB15:3", [13, 50, 107], 0.10),
    Pigment::new("Cerulean Blue", "PB36", [45, 116, 153], 0.60),
    Pigment::new("Phthalo Green", "PG7", [12, 84, 63], 0.10),
    Pigment::new("Viridian", "PG18", [39, 108, 79], 0.30),
    Pigment::new("Sap Green", "PG7 / PY110", [76, 99, 31], 0.30),
    Pigment::new("Dioxazine Purple", "PV23", [57, 39, 86], 0.14),
    Pigment::new("Payne's Grey", "PBk9 / PB29", [54, 63, 76], 0.30),
];

pub const DEFAULT_PALETTE: u32 =
    (1 << 0) | (1 << 1) | (1 << 2) | (1 << 4) | (1 << 6) | (1 << 8) | (1 << 10) | (1 << 13);

struct Paint {
    id: usize,
    k: [f32; 3],
    scatter: f32,
}

fn active(mask: u32) -> Vec<Paint> {
    PIGMENTS
        .iter()
        .enumerate()
        .filter(|(id, _)| mask & (1 << id) != 0)
        .map(|(id, p)| Paint {
            id,
            scatter: p.scatter,
            k: p.rgb.map(|v| {
                let r = linear(v).clamp(0.03, 0.995);
                (1.0 - r).powi(2) / (2.0 * r)
            }),
        })
        .collect()
}

#[derive(Clone)]
pub struct Recipe {
    ids: [usize; 3],
    fractions: [f32; 3],
    count: usize,
    pub rgb: [u8; 3],
    pub delta: f32,
}

impl Recipe {
    pub fn parts(&self) -> Vec<(usize, u8)> {
        let biggest = self.fractions[..self.count]
            .iter()
            .copied()
            .fold(0.0, f32::max);
        let smallest = self.fractions[..self.count]
            .iter()
            .copied()
            .fold(f32::INFINITY, f32::min);
        let unit = smallest.max(biggest / 10.0);
        let mut parts: Vec<_> = self.ids[..self.count]
            .iter()
            .zip(self.fractions)
            .map(|(&id, amount)| (id, (amount / unit).round().max(1.0) as u8))
            .collect();
        parts.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
        parts
    }
}

fn estimate(paints: &[&Paint], fractions: [f32; 3], target: Lab) -> Recipe {
    let mut ids = [0; 3];
    let mut sum = [0.0; 3];
    let mut weight = 0.0;
    for (i, p) in paints.iter().enumerate() {
        ids[i] = p.id;
        let w = p.scatter * fractions[i];
        weight += w;
        for (component, ks) in sum.iter_mut().zip(p.k) {
            *component += ks * w;
        }
    }
    let rgb = if paints.len() == 1 {
        PIGMENTS[ids[0]].rgb
    } else {
        sum.map(|ks| {
            let x = ks / weight;
            gamma((1.0 + x - (x * x + 2.0 * x).sqrt()).clamp(0.0, 1.0))
        })
    };
    Recipe {
        ids,
        fractions,
        count: paints.len(),
        rgb,
        delta: Lab::from_rgb(rgb).distance_squared(target).sqrt(),
    }
}

fn search(paints: &[&Paint], target: Lab) -> Recipe {
    let mut best = estimate(
        paints,
        match paints.len() {
            1 => [1.0, 0.0, 0.0],
            2 => [0.5, 0.5, 0.0],
            _ => [0.3, 0.35, 0.35],
        },
        target,
    );
    if paints.len() == 1 {
        return best;
    }
    for a in 1..20 {
        let b_max = if paints.len() == 2 { 20 - a } else { 19 - a };
        let b_min = if paints.len() == 2 { b_max } else { 1 };
        for b in b_min..=b_max {
            let trial = estimate(
                paints,
                [a as f32 / 20.0, b as f32 / 20.0, (20 - a - b) as f32 / 20.0],
                target,
            );
            if trial.delta < best.delta {
                best = trial;
            }
        }
    }
    best
}

pub fn recipes(target: [u8; 3], mask: u32) -> Vec<Recipe> {
    let paints = active(mask);
    let lab = Lab::from_rgb(target);
    let mut candidates = Vec::new();
    for (i, a) in paints.iter().enumerate() {
        candidates.push(search(&[a], lab));
        for (j, b) in paints.iter().enumerate().skip(i + 1) {
            candidates.push(search(&[a, b], lab));
            for c in paints.iter().skip(j + 1) {
                candidates.push(search(&[a, b, c], lab));
            }
        }
    }
    candidates.sort_by(|a, b| a.delta.total_cmp(&b.delta));
    candidates.truncate(12);
    for best in &mut candidates {
        let set: Vec<_> = paints
            .iter()
            .filter(|p| best.ids[..best.count].contains(&p.id))
            .collect();
        for step in [0.05, 0.025, 0.0125] {
            for _ in 0..16 {
                let previous = best.delta;
                for from in 0..best.count {
                    for to in 0..best.count {
                        if from == to || best.fractions[from] - step < 0.01 {
                            continue;
                        }
                        let mut mix = best.fractions;
                        mix[from] -= step;
                        mix[to] += step;
                        let trial = estimate(&set, mix, lab);
                        if trial.delta + 0.0001 < best.delta {
                            *best = trial;
                        }
                    }
                }
                if best.delta == previous {
                    break;
                }
            }
        }
    }
    candidates.sort_by(|a, b| a.delta.total_cmp(&b.delta));
    candidates.truncate(3);
    candidates
}

pub struct Guidance {
    pub direction: &'static str,
    pub pigment: Option<usize>,
    pub delta: f32,
}

pub fn compare(sample: [u8; 3], target: [u8; 3], mask: u32) -> Guidance {
    let a = Lab::from_rgb(sample);
    let b = Lab::from_rgb(target);
    let delta = a.distance_squared(b).sqrt();
    if delta < 2.3 {
        return Guidance {
            direction: text(Text::Match),
            pigment: None,
            delta,
        };
    }
    let chroma = |c: Lab| c.a.hypot(c.b);
    let deltas = [b.l - a.l, b.warmth() - a.warmth(), chroma(b) - chroma(a)];
    let axes: [fn(Lab) -> f32; 3] = [|p| p.l, Lab::warmth, chroma];
    let directions = [
        [text(Text::Darken), text(Text::Lighten)],
        [text(Text::CoolDown), text(Text::WarmUp)],
        [text(Text::ReduceChroma), text(Text::IncreaseChroma)],
    ];
    let index = (0..3)
        .max_by(|&i, &j| deltas[i].abs().total_cmp(&deltas[j].abs()))
        .unwrap_or(0);
    let sign = deltas[index].signum();
    let axis = axes[index];
    let pigment = PIGMENTS
        .iter()
        .enumerate()
        .filter(|(id, _)| mask & (1 << id) != 0)
        .map(|(id, p)| (id, Lab::from_rgb(p.rgb)))
        .filter(|(_, pigment)| (axis(*pigment) - axis(a)) * sign > 5.0)
        .min_by(|(_, x), (_, y)| x.distance_squared(b).total_cmp(&y.distance_squared(b)))
        .map(|(id, _)| id);
    Guidance {
        direction: directions[index][usize::from(sign > 0.0)],
        pigment,
        delta,
    }
}

pub fn parse_hex(input: &str) -> Option<[u8; 3]> {
    let hex = input.trim().trim_start_matches('#').as_bytes();
    let digit = |v: u8| char::from(v).to_digit(16).map(|n| n as u8);
    let pair = |a: u8, b: u8| Some(digit(a)? * 16 + digit(b)?);
    match *hex {
        [r, g, b] => Some([pair(r, r)?, pair(g, g)?, pair(b, b)?]),
        [r, r2, g, g2, b, b2] => Some([pair(r, r2)?, pair(g, g2)?, pair(b, b2)?]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_pigment_is_the_top_recipe_and_hex_is_validated() {
        let target = PIGMENTS[4].rgb;
        let recipes = recipes(target, DEFAULT_PALETTE);
        assert_eq!(recipes[0].delta, 0.0);
        assert_eq!(recipes[0].parts(), [(4, 1)]);
        assert_eq!(parse_hex("#fa2"), Some([255, 170, 34]));
        assert_eq!(parse_hex("#badhex"), None);
        assert_eq!(
            compare(target, target, DEFAULT_PALETTE).direction,
            "Close match"
        );
        assert_eq!(
            compare([10; 3], [240; 3], DEFAULT_PALETTE).direction,
            "Lighten"
        );
    }
}
