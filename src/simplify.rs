// SPDX-License-Identifier: GPL-3.0-or-later
use crate::locale::{Text, text};
use crate::study::{Lab, Tone};
use image::{Rgba, RgbaImage};
use std::collections::BTreeMap;

const HIDDEN: usize = usize::MAX;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Method {
    #[default]
    Clusters,
    Regions,
    Poster,
}

impl Method {
    pub const ALL: [Self; 3] = [Self::Clusters, Self::Regions, Self::Poster];

    pub fn label(self) -> &'static str {
        match self {
            Self::Clusters => text(Text::Clusters),
            Self::Regions => text(Text::Regions),
            Self::Poster => text(Text::Poster),
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Clusters => text(Text::ClustersHint),
            Self::Regions => text(Text::RegionsHint),
            Self::Poster => text(Text::PosterHint),
        }
    }
}

fn random(seed: &mut u64) -> f64 {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (*seed >> 32) as f64 / 4_294_967_296.0
}

fn mean(sum: [f64; 3], count: u32) -> Lab {
    let [l, a, b] = sum.map(|value| (value / f64::from(count)) as f32);
    Lab { l, a, b }
}

fn nearest(centers: &[Lab], point: Lab) -> usize {
    let mut best = (0, f32::INFINITY);
    for (index, center) in centers.iter().enumerate() {
        let d = point.distance_squared(*center);
        if d < best.1 {
            best = (index, d);
        }
    }
    best.0
}

fn quantize(
    input: &RgbaImage,
    lab: &[Lab],
    colors: usize,
    limit: usize,
    passes: usize,
    mut seed: u64,
) -> (Vec<usize>, usize) {
    let visible: Vec<_> = input
        .pixels()
        .enumerate()
        .filter_map(|(i, p)| (p[3] > 0).then_some(i))
        .collect();
    if visible.is_empty() {
        return (vec![HIDDEN; lab.len()], 0);
    }
    let samples = if visible.len() > limit {
        (0..limit)
            .map(|_| lab[visible[(random(&mut seed) * visible.len() as f64) as usize]])
            .collect::<Vec<_>>()
    } else {
        visible.iter().map(|&i| lab[i]).collect()
    };
    let mut centers = vec![samples[(random(&mut seed) * samples.len() as f64) as usize]];
    let mut distances = vec![f32::INFINITY; samples.len()];
    while centers.len() < colors.min(samples.len()) {
        let last = centers[centers.len() - 1];
        let weight: f64 = samples
            .iter()
            .zip(&mut distances)
            .map(|(&p, d)| {
                *d = d.min(p.distance_squared(last));
                f64::from(*d)
            })
            .sum();
        if weight == 0.0 {
            break;
        }
        let mut remaining = random(&mut seed) * weight;
        let Some(index) = distances.iter().position(|&d| {
            remaining -= f64::from(d);
            remaining < 0.0
        }) else {
            break;
        };
        centers.push(samples[index]);
    }
    let mut sums = vec![([0.0_f64; 3], 0); centers.len()];
    for _ in 0..passes {
        sums.fill(([0.0; 3], 0));
        for &p in &samples {
            let (sum, count) = &mut sums[nearest(&centers, p)];
            for (s, x) in sum.iter_mut().zip([p.l, p.a, p.b]) {
                *s += f64::from(x);
            }
            *count += 1;
        }
        let mut moved = false;
        for (center, &(sum, count)) in centers.iter_mut().zip(&sums) {
            if count != 0 {
                let next = mean(sum, count);
                moved |= center.distance_squared(next) > 0.0001;
                *center = next;
            }
        }
        if !moved {
            break;
        }
    }
    let mut labels = vec![HIDDEN; lab.len()];
    for i in visible {
        labels[i] = nearest(&centers, lab[i]);
    }
    (labels, centers.len())
}

fn rgb_totals(input: &RgbaImage, labels: &[usize], count: usize) -> Vec<([u64; 3], u64)> {
    let mut totals = vec![([0; 3], 0); count];
    for (pixel, &label) in input.pixels().zip(labels) {
        if label == HIDDEN {
            continue;
        }
        let (sum, count) = &mut totals[label];
        for (sum, &p) in sum.iter_mut().zip(&pixel.0[..3]) {
            *sum += u64::from(p);
        }
        *count += 1;
    }
    totals
}

pub fn palette(input: &RgbaImage, lab: &[Lab], colors: u8) -> Vec<Tone> {
    let (labels, count) = quantize(input, lab, usize::from(colors), 20_000, 12, 7);
    let totals = rgb_totals(input, &labels, count);
    let visible: u64 = totals.iter().map(|&(_, count)| count).sum();
    let mut result: Vec<_> = totals
        .into_iter()
        .filter(|&(_, count)| count > 0)
        .map(|(sum, count)| Tone {
            rgb: sum.map(|x| ((x + count / 2) / count) as u8),
            share: count as f32 / visible as f32,
        })
        .collect();
    result.sort_by(|a, b| b.share.total_cmp(&a.share));
    result
}

fn neighbors(i: usize, width: usize, len: usize) -> impl Iterator<Item = usize> {
    [
        (!i.is_multiple_of(width)).then(|| i - 1),
        (i % width + 1 < width).then_some(i + 1),
        i.checked_sub(width),
        (i + width < len).then_some(i + width),
    ]
    .into_iter()
    .flatten()
}

fn tidy_islands(labels: &mut [usize], width: usize, min_size: usize) {
    if min_size <= 1 {
        return;
    }
    let mut visited = vec![false; labels.len()];
    let mut region = Vec::new();
    let mut contact = BTreeMap::new();
    for _ in 0..8 {
        visited.fill(false);
        let mut changed = false;
        for start in 0..labels.len() {
            let label = labels[start];
            if visited[start] || label == HIDDEN {
                continue;
            }
            visited[start] = true;
            region.clear();
            region.push(start);
            contact.clear();
            let mut i = 0;
            while i < region.len() {
                for other in neighbors(region[i], width, labels.len()) {
                    let neighbor_label = labels[other];
                    if neighbor_label == label {
                        if !visited[other] {
                            visited[other] = true;
                            region.push(other);
                        }
                    } else if neighbor_label != HIDDEN {
                        *contact.entry(neighbor_label).or_insert(0u32) += 1;
                    }
                }
                i += 1;
            }
            if region.len() < min_size
                && let Some((&next, _)) = contact.iter().max_by_key(|&(_, &n)| n)
            {
                for &p in &region {
                    labels[p] = next;
                }
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}

fn box_blur(values: &[f32], width: usize, radius: usize) -> Vec<f32> {
    fn blur_lines(
        input: &[f32],
        output: &mut [f32],
        lines: usize,
        length: usize,
        stride: usize,
        line_stride: usize,
        radius: usize,
    ) {
        for line in 0..lines {
            let start = line * line_stride;
            let first = (radius + 1).min(length);
            let mut sum: f64 = (0..first)
                .map(|i| f64::from(input[start + i * stride]))
                .sum();
            for i in 0..length {
                if i > radius {
                    sum -= f64::from(input[start + (i - radius - 1) * stride]);
                }
                if i > 0 && i + radius < length {
                    sum += f64::from(input[start + (i + radius) * stride]);
                }
                let count = (i + radius + 1).min(length) - i.saturating_sub(radius);
                output[start + i * stride] = (sum / count as f64) as f32;
            }
        }
    }
    let height = values.len() / width;
    let mut horizontal = vec![0.0; values.len()];
    let mut output = vec![0.0; values.len()];
    blur_lines(values, &mut horizontal, height, width, 1, width, radius);
    blur_lines(&horizontal, &mut output, width, height, width, 1, radius);
    output
}

fn normalize(values: &mut [f32]) {
    let min = values.iter().copied().fold(f32::INFINITY, f32::min);
    let max = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    if max > min {
        for value in values {
            *value =
                ((f64::from(*value) - f64::from(min)) / (f64::from(max) - f64::from(min))) as f32;
        }
    } else {
        values.fill(0.0);
    }
}

fn distance(a: Lab, b: Lab) -> f64 {
    let difference = |x, y| (f64::from(x) - f64::from(y)).powi(2);
    difference(a.l, b.l) + difference(a.a, b.a) + difference(a.b, b.b)
}

fn detail_mask(lab: &[Lab], visible: &[bool], width: usize, height: usize) -> Vec<bool> {
    let mut total = [0.0; 3];
    let mut count = 0;
    for (&pixel, &visible) in lab.iter().zip(visible) {
        if visible {
            for (total, channel) in total.iter_mut().zip([pixel.l, pixel.a, pixel.b]) {
                *total += f64::from(channel);
            }
            count += 1;
        }
    }
    if count == 0 {
        return vec![false; lab.len()];
    }
    let mean = total.map(|v| v / f64::from(count));
    let radius = ((width.min(height) as f64 * 0.05).round() as usize).clamp(5, 50);
    let blurred = [|p: Lab| p.l, |p: Lab| p.a, |p: Lab| p.b]
        .into_iter()
        .zip(mean)
        .map(|(channel, average)| {
            let plane: Vec<_> = lab
                .iter()
                .zip(visible)
                .map(|(&p, &visible)| if visible { channel(p) } else { average as f32 })
                .collect();
            box_blur(&plane, width, radius.min(30))
        })
        .collect::<Vec<_>>();
    let mut global = vec![0.0; lab.len()];
    let mut local = vec![0.0; lab.len()];
    for (i, p) in lab.iter().enumerate() {
        if !visible[i] {
            continue;
        }
        global[i] = [p.l, p.a, p.b]
            .iter()
            .zip(mean)
            .map(|(&a, b)| (f64::from(a) - b).powi(2))
            .sum::<f64>()
            .sqrt() as f32;
        local[i] = distance(
            *p,
            Lab {
                l: blurred[0][i],
                a: blurred[1][i],
                b: blurred[2][i],
            },
        )
        .sqrt() as f32;
    }
    let global_max = global.iter().copied().fold(0.0, f32::max);
    let local_max = local.iter().copied().fold(0.0, f32::max);
    for (i, (global, local)) in global.iter_mut().zip(local).enumerate() {
        let x = ((i % width) as f64 - width as f64 * 0.5) / (width as f64 * 0.4);
        let y = ((i / width) as f64 - height as f64 * 0.5) / (height as f64 * 0.4);
        let scaled = |value, max| {
            if max > 0.0 {
                f64::from((f64::from(value) / f64::from(max)) as f32)
            } else {
                0.0
            }
        };
        // Combine global and local Lab contrast with a weak center weighting.
        *global = (0.4 * scaled(*global, global_max)
            + 0.4 * scaled(local, local_max)
            + 0.2 * (-0.5 * (x * x + y * y)).exp()) as f32;
    }
    normalize(&mut global);
    let mut importance = box_blur(&global, width, radius);
    normalize(&mut importance);
    importance
        .iter()
        .zip(visible)
        .map(|(&v, &visible)| visible && f64::from(v) > 0.6)
        .collect()
}

fn eight_neighbors(i: usize, width: usize, height: usize) -> impl Iterator<Item = usize> {
    let x = i % width;
    let y = i / width;
    [
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
        (1, 1),
        (-1, -1),
        (1, -1),
        (-1, 1),
    ]
    .into_iter()
    .filter_map(move |(dx, dy)| {
        let x = x.checked_add_signed(dx)?;
        let y = y.checked_add_signed(dy)?;
        (x < width && y < height).then_some(y * width + x)
    })
}

fn add_detail_centers(
    detail: &[bool],
    width: usize,
    step: usize,
    mut add_center: impl FnMut(usize, usize),
) {
    let spacing = ((step as f64 / std::f64::consts::SQRT_2).round() as usize)
        .min(step - 1)
        .max(3);
    let mut visited = vec![false; detail.len()];
    let mut region = Vec::new();
    for (start, &detailed) in detail.iter().enumerate() {
        if !detailed || visited[start] {
            continue;
        }
        region.clear();
        region.push(start);
        visited[start] = true;
        let (mut left, mut right, mut top, mut bottom) =
            (start % width, start % width, start / width, start / width);
        let mut cursor = 0;
        while cursor < region.len() {
            let p = region[cursor];
            left = left.min(p % width);
            right = right.max(p % width);
            top = top.min(p / width);
            bottom = bottom.max(p / width);
            for n in neighbors(p, width, detail.len()) {
                if detail[n] && !visited[n] {
                    visited[n] = true;
                    region.push(n);
                }
            }
            cursor += 1;
        }
        if region.len() >= 500 {
            for y in (top + spacing / 2..=bottom).step_by(spacing) {
                for x in (left + spacing / 2..=right).step_by(spacing) {
                    if detail[y * width + x] {
                        add_center(x, y);
                    }
                }
            }
        }
    }
}

fn tidy_clusters(labels: &mut [usize], width: usize, count: usize, detail: &[bool]) {
    let height = labels.len() / width;
    let min_size = labels.len() as f64 / count as f64 * 0.5;
    let detailed_min = (min_size / 8.0).round() as usize;
    let normal_min = min_size.round() as usize;
    let mut visited = vec![false; labels.len()];
    let mut stack = Vec::new();
    let mut region = Vec::new();
    let mut contacts = vec![(0, 0); count];
    let mut generation = 0;
    for _ in 0..10 {
        let mut changed = false;
        visited.fill(false);
        for start in 0..labels.len() {
            let label = labels[start];
            if visited[start] || label == HIDDEN {
                continue;
            }
            generation += 1;
            stack.push(start);
            region.clear();
            let mut min_size = normal_min;
            let mut best = (HIDDEN, 0);
            while let Some(i) = stack.pop() {
                if visited[i] {
                    continue;
                }
                visited[i] = true;
                region.push(i);
                if detail[i] {
                    min_size = detailed_min;
                }
                for next in eight_neighbors(i, width, height) {
                    let neighbor = labels[next];
                    if neighbor == label {
                        if !visited[next] {
                            stack.push(next);
                        }
                    } else if neighbor != HIDDEN {
                        let (seen, hits) = &mut contacts[neighbor];
                        if *seen != generation {
                            *seen = generation;
                            *hits = 0;
                        }
                        *hits += 1;
                        if *hits > best.1 {
                            best = (neighbor, *hits);
                        }
                    }
                }
            }
            if region.len() < min_size && best.0 != HIDDEN {
                for &pixel in &region {
                    labels[pixel] = best.0;
                }
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}

fn superpixels(input: &RgbaImage, lab: &[Lab], wanted: usize) -> (Vec<usize>, usize) {
    let (w, h) = (input.width() as usize, input.height() as usize);
    // Keep the finest setting useful on small inputs by retaining a two-pixel grid.
    let step = ((lab.len() as f64 / wanted as f64).sqrt().round() as usize).max(2);
    let visible: Vec<_> = input.pixels().map(|p| p[3] != 0).collect();
    let mut gradient = vec![0.0; lab.len()];
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            let lightness = |j: usize| f64::from(lab[if visible[j] { j } else { i }].l);
            let dx = lightness(i + 1) - lightness(i - 1);
            let dy = lightness(i + w) - lightness(i - w);
            gradient[i] = (dx * dx + dy * dy) as f32;
        }
    }
    let detailed = detail_mask(lab, &visible, w, h);
    let mut centers = Vec::new();
    let mut add_center = |x: usize, y: usize| {
        let mut best = (x, y, f32::INFINITY);
        for cy in y.saturating_sub(1).max(1)..=(y + 1).min(h.saturating_sub(2)) {
            for cx in x.saturating_sub(1).max(1)..=(x + 1).min(w.saturating_sub(2)) {
                let i = cy * w + cx;
                if visible[i] && gradient[i] < best.2 {
                    best = (cx, cy, gradient[i]);
                }
            }
        }
        let (x, y, _) = best;
        if visible[y * w + x] {
            centers.push((x as f32, y as f32, lab[y * w + x]));
        }
    };
    for y in (step.min(h) / 2..h).step_by(step) {
        for x in (step.min(w) / 2..w).step_by(step) {
            add_center(x, y);
        }
    }
    add_detail_centers(&detailed, w, step, add_center);
    let mut labels = vec![HIDDEN; lab.len()];
    if centers.is_empty() {
        return (labels, 0);
    }
    let mut previous = labels.clone();
    let mut distances = vec![f32::INFINITY; lab.len()];
    let mut sums = vec![([0.0_f64; 5], 0u32); centers.len()];
    let spatial = (10.0 / step as f64).powi(2);
    for iteration in 0..7 {
        previous.copy_from_slice(&labels);
        distances.fill(f32::INFINITY);
        for (label, &(cx, cy, color)) in centers.iter().enumerate() {
            let left = (cx.floor() as usize).saturating_sub(step);
            let right = (cx.ceil() as usize + step).min(w - 1);
            let top = (cy.floor() as usize).saturating_sub(step);
            let bottom = (cy.ceil() as usize + step).min(h - 1);
            for y in top..=bottom {
                let dy = (y as f64 - f64::from(cy)).powi(2);
                for x in left..=right {
                    let i = y * w + x;
                    if !visible[i] {
                        continue;
                    }
                    let dx = (x as f64 - f64::from(cx)).powi(2);
                    let cost = distance(lab[i], color) + spatial * (dx + dy);
                    if cost < f64::from(distances[i]) {
                        distances[i] = cost as f32;
                        labels[i] = label;
                    }
                }
            }
        }
        let changed = labels.iter().zip(&previous).filter(|(a, b)| a != b).count();
        sums.fill(([0.0; 5], 0));
        for (i, &label) in labels.iter().enumerate() {
            if label == HIDDEN {
                continue;
            }
            let (sum, n) = &mut sums[label];
            for (sum, x) in sum.iter_mut().zip([
                (i % w) as f64,
                (i / w) as f64,
                f64::from(lab[i].l),
                f64::from(lab[i].a),
                f64::from(lab[i].b),
            ]) {
                *sum += x;
            }
            *n += 1;
        }
        for (center, &(sum, n)) in centers.iter_mut().zip(&sums) {
            if n != 0 {
                *center = (
                    (sum[0] / f64::from(n)) as f32,
                    (sum[1] / f64::from(n)) as f32,
                    mean([sum[2], sum[3], sum[4]], n),
                );
            }
        }
        if iteration >= 2 && changed * 20 < lab.len() {
            break;
        }
    }
    for _ in 0..100 {
        let mut pending = false;
        let mut changed = false;
        for i in 0..labels.len() {
            if visible[i] && labels[i] == HIDDEN {
                if let Some(label) = eight_neighbors(i, w, h)
                    .map(|n| labels[n])
                    .find(|&label| label != HIDDEN)
                {
                    labels[i] = label;
                    changed = true;
                } else {
                    pending = true;
                }
            }
        }
        if !pending || !changed {
            break;
        }
    }
    tidy_clusters(&mut labels, w, centers.len(), &detailed);
    (labels, centers.len())
}

struct Regions {
    parent: Vec<usize>,
    size: Vec<u32>,
    threshold: Vec<f32>,
}

impl Regions {
    fn root(&mut self, mut i: usize) -> usize {
        while self.parent[i] != i {
            self.parent[i] = self.parent[self.parent[i]];
            i = self.parent[i];
        }
        i
    }

    fn merge(&mut self, mut a: usize, mut b: usize) -> usize {
        if self.size[a] < self.size[b] {
            std::mem::swap(&mut a, &mut b);
        }
        self.parent[b] = a;
        self.size[a] += self.size[b];
        a
    }
}

fn regions(input: &RgbaImage, detail: u8) -> (Vec<usize>, usize) {
    let width = input.width() as usize;
    let len = input.len() / 4;
    let blurred = crate::study::smooth(input, 1);
    let mut edges = Vec::with_capacity(2 * len);
    for (i, pixel) in input.pixels().enumerate().filter(|(_, p)| p[3] != 0) {
        let c = &blurred.as_raw()[i * 4..i * 4 + 3];
        let _ = pixel;
        for j in neighbors(i, width, len).filter(|&j| j > i && input.as_raw()[j * 4 + 3] != 0) {
            let d = &blurred.as_raw()[j * 4..j * 4 + 3];
            let weight = c
                .iter()
                .zip(d)
                .map(|(&a, &b)| (f32::from(a) - f32::from(b)).powi(2))
                .sum::<f32>()
                .sqrt();
            edges.push((weight, i, j));
        }
    }
    edges.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let k = 300.0
        - 250.0 * (f32::from(detail.saturating_sub(1)) / 9.0).min(1.0)
        - 7.0 * f32::from(detail.saturating_sub(10));
    let min_size = if detail <= 5 {
        50
    } else if detail <= 10 {
        15
    } else {
        6
    };
    let mut forest = Regions {
        parent: (0..len).collect(),
        size: vec![1; len],
        threshold: vec![k; len],
    };
    for &(weight, left, right) in &edges {
        let (a, b) = (forest.root(left), forest.root(right));
        if a != b && weight <= forest.threshold[a].min(forest.threshold[b]) {
            let root = forest.merge(a, b);
            forest.threshold[root] = weight + k / forest.size[root] as f32;
        }
    }
    for &(_, left, right) in &edges {
        let (a, b) = (forest.root(left), forest.root(right));
        if a != b && forest.size[a].min(forest.size[b]) < min_size {
            forest.merge(a, b);
        }
    }
    let mut count = 0;
    let mut ids = vec![HIDDEN; len];
    let labels = input
        .pixels()
        .enumerate()
        .map(|(i, p)| {
            if p[3] == 0 {
                return HIDDEN;
            }
            let slot = &mut ids[forest.root(i)];
            if *slot == HIDDEN {
                *slot = count;
                count += 1;
            }
            *slot
        })
        .collect();
    (labels, count)
}

pub fn render(input: &RgbaImage, lab: &[Lab], method: Method, detail: u8) -> RgbaImage {
    if input.is_empty() {
        return input.clone();
    }
    const COUNTS: [usize; 15] = [
        25, 50, 100, 200, 350, 500, 750, 1250, 2000, 4000, 6000, 9000, 13000, 18000, 25000,
    ];
    let detail = detail.clamp(1, 15);
    let (labels, count) = match method {
        Method::Clusters => superpixels(input, lab, COUNTS[usize::from(detail - 1)]),
        Method::Regions => regions(input, detail),
        Method::Poster => {
            let fraction = (f64::from(detail.saturating_sub(1)) / 9.0).min(1.0);
            let colors = (4.0 * 25.0_f64.powf(fraction)).round() as usize
                + 20 * usize::from(detail.saturating_sub(10));
            let (mut labels, count) = quantize(input, lab, colors, 100_000, 5, 42);
            let smallest = (lab.len() as f64 * (0.000004 + 0.000146 * (1.0 - fraction).powi(2)))
                .round() as usize;
            tidy_islands(&mut labels, input.width() as usize, smallest);
            (labels, count)
        }
    };
    let rgb = rgb_totals(input, &labels, count)
        .into_iter()
        .map(|(sum, n)| sum.map(|v| ((v + n / 2) / n.max(1)) as u8))
        .collect::<Vec<_>>();
    RgbaImage::from_fn(input.width(), input.height(), |x, y| {
        let original = input.get_pixel(x, y);
        let label = labels[(y * input.width() + x) as usize];
        if label == HIDDEN {
            return *original;
        }
        let [r, g, b] = rgb[label];
        Rgba([r, g, b, original[3]])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clusters_at_detail_five_preserve_local_texture() {
        let input = RgbaImage::from_fn(256, 192, |x, y| {
            let v = if (x as i32 - 134).pow(2) + (y as i32 - 102).pow(2) < 67 * 67 {
                let grain = ((x * 37) ^ (y * 71) ^ (x * y * 3)) % 71;
                55 + grain + ((x / 7 + y / 11) % 2) * 54
            } else {
                215 + (x + y) % 17
            };
            Rgba([
                v as u8,
                (f64::from(v) * 0.94) as u8,
                (f64::from(v) * 0.88) as u8,
                255,
            ])
        });
        let settings = crate::study::Settings {
            mode: crate::study::Mode::Simplify,
            detail: 5,
            ..Default::default()
        };
        let output = crate::study::render(&input, settings, &mut None).image;
        // Samples from the reference Clusters algorithm on this fixture.
        for (x, y, expected) in [
            (44, 64, [222, 209, 195]),
            (74, 83, [157, 147, 137]),
            (102, 95, [86, 81, 76]),
            (132, 102, [146, 137, 128]),
            (162, 99, [74, 69, 65]),
            (181, 125, [128, 120, 112]),
            (195, 113, [142, 133, 125]),
            (148, 161, [135, 126, 118]),
        ] {
            assert!(
                output.get_pixel(x, y).0[..3]
                    .iter()
                    .zip(expected)
                    .all(|(&channel, expected)| channel.abs_diff(expected) <= 1),
                "cluster at ({x}, {y}) returned {:?}",
                output.get_pixel(x, y)
            );
        }
    }

    #[test]
    fn palette_and_methods_preserve_visible_colors_and_alpha() {
        let input = RgbaImage::from_fn(48, 24, |x, y| {
            Rgba(if y == 0 {
                [99, 12, 45, 0]
            } else if x < 24 {
                [255, 0, 0, 255]
            } else {
                [0, 0, 255, 255]
            })
        });
        let lab: Vec<_> = input
            .pixels()
            .map(|p| Lab::from_rgb([p[0], p[1], p[2]]))
            .collect();
        let p = palette(&input, &lab, 6);
        assert_eq!(p.len(), 2);
        assert!(p.iter().all(|c| c.share == 0.5));
        for method in Method::ALL {
            let output = render(&input, &lab, method, 5);
            assert_eq!(output.get_pixel(0, 0)[3], 0);
            assert_eq!(output.get_pixel(7, 15).0, [255, 0, 0, 255]);
            assert_eq!(output.get_pixel(38, 15).0, [0, 0, 255, 255]);
        }
        let finest = render(&input, &lab, Method::Clusters, 15);
        assert_eq!(finest.get_pixel(7, 15).0, [255, 0, 0, 255]);
        assert_eq!(finest.get_pixel(38, 15).0, [0, 0, 255, 255]);
    }
}
