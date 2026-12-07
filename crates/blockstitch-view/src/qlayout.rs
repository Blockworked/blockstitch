//! Qt Quick Layouts along one axis: how a `RowLayout`, `ColumnLayout` or a
//! `GridLayout`'s columns share out space, ported from `QGridLayoutEngine`
//! (`calculateGeometries`) and `QQuickLayout`'s size hints, pixel snapping
//! included. Only what blockstitch's QML uses: no stretch factors, spans or
//! baselines.

/// One visible item (or a grid column) along the layout's axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cell {
    /// `implicitWidth` or `implicitHeight`.
    pub implicit: f64,
    /// `Layout.minimumWidth` and friends, when set.
    pub min: Option<f64>,
    pub preferred: Option<f64>,
    pub max: Option<f64>,
    /// `Layout.fillWidth` or `fillHeight`.
    pub fill: bool,
}

impl Cell {
    pub fn fixed(implicit: f64) -> Self {
        Cell {
            implicit,
            min: None,
            preferred: None,
            max: None,
            fill: false,
        }
    }

    pub fn fill(implicit: f64) -> Self {
        Cell {
            fill: true,
            ..Cell::fixed(implicit)
        }
    }

    /// Minimum, preferred and maximum, as the engine's box holds them.
    pub fn hints(&self) -> (f64, f64, f64) {
        let max = self.max.unwrap_or(f64::INFINITY);
        let mut pref = match self.preferred {
            Some(p) => p,
            // Fractional hints are ceiled to give pixel snapping some slack.
            None if self.implicit > 0.0 => self.implicit.ceil(),
            None => 0.0,
        };
        // Qt grows the others to a minimum over them.
        let min = self.min.unwrap_or(0.0).max(0.0);
        let max = max.max(pref).max(min);
        pref = pref.max(min).min(max);
        if self.fill {
            (min.ceil(), pref, max)
        } else {
            (pref.ceil(), pref, pref)
        }
    }

    /// The item's size in a cell of `size`.
    pub fn size_in(&self, size: f64) -> f64 {
        let (_, pref, max) = self.hints();
        if self.fill {
            max.min(size)
        } else {
            pref.min(size)
        }
    }
}

/// The layout's implicit size: preferred sizes and the spacing between.
pub fn implicit(cells: &[Cell], spacing: f64) -> f64 {
    let n = cells.len();
    cells.iter().map(|c| c.hints().1).sum::<f64>() + spacing * n.saturating_sub(1) as f64
}

fn round(f: f64) -> f64 {
    (f + 0.5).floor()
}

/// Each cell's start and size over `target`, spaced by `spacing`.
pub fn distribute(cells: &[Cell], target: f64, spacing: f64) -> Vec<(f64, f64)> {
    let n = cells.len();
    if n == 0 {
        return vec![];
    }
    let hints: Vec<(f64, f64, f64)> = cells.iter().map(Cell::hints).collect();
    let gaps = spacing * (n - 1) as f64;
    let total_min = hints.iter().map(|h| h.0).sum::<f64>() + gaps;
    let total_pref = hints.iter().map(|h| h.1).sum::<f64>() + gaps;
    let total_max = hints.iter().map(|h| h.2).sum::<f64>() + gaps;
    let target = target.max(total_min);
    let steal = |which: usize| -> (Vec<f64>, Vec<f64>) {
        let mut at = 0.0;
        let (mut pos, mut size) = (vec![], vec![]);
        for (i, h) in hints.iter().enumerate() {
            if i > 0 {
                at += spacing;
            }
            let s = [h.0, h.1, h.2][which];
            pos.push(at);
            size.push(s);
            at += s;
        }
        (pos, size)
    };
    let (mut positions, mut sizes);
    let mut new_sizes = vec![0.0; n];
    let available;
    if target < total_pref {
        (positions, sizes) = steal(0);
        available = target - total_min;
        if available > 0.0 {
            let sum_desired = total_pref - total_min;
            let factors: Vec<f64> = hints
                .iter()
                .map(|h| {
                    let desired = h.1 - h.0;
                    desired * (available / sum_desired).powf(desired / sum_desired)
                })
                .collect();
            let sum: f64 = factors.iter().sum();
            for i in 0..n {
                new_sizes[i] = sizes[i] + available * factors[i] / sum;
            }
        }
    } else {
        let larger = target > total_max;
        (positions, sizes) = steal(if larger { 2 } else { 1 });
        available = target - if larger { total_max } else { total_pref };
        if available > 0.0 {
            let mut current = available;
            let mut has_max = false;
            let mut factors = vec![0.0; n];
            let mut sum_factors = 0.0;
            for i in 0..n {
                // Past every maximum, a cell grows toward the row's own (none).
                let desired = if larger {
                    f64::MAX
                } else {
                    hints[i].2 - hints[i].1
                };
                if desired == 0.0 {
                    new_sizes[i] = sizes[i];
                    continue;
                }
                factors[i] = if sizes[i] == 0.0 { 1.0 } else { sizes[i] };
                sum_factors += factors[i];
                if desired < current {
                    has_max = true;
                }
                new_sizes[i] = -1.0;
            }
            let mut going = has_max;
            while going {
                going = false;
                for i in 0..n {
                    if new_sizes[i] >= 0.0 {
                        continue;
                    }
                    let max = if larger {
                        f64::MAX
                    } else {
                        hints[i].0.max(hints[i].2.floor())
                    };
                    let avail = current * factors[i] / sum_factors;
                    if sizes[i] + avail >= max {
                        new_sizes[i] = max;
                        current -= max - sizes[i];
                        sum_factors -= factors[i];
                        going = current > 0.0;
                        if !going {
                            break;
                        }
                    }
                }
            }
            for i in 0..n {
                if new_sizes[i] < 0.0 {
                    let d = if sum_factors == 0.0 {
                        0.0
                    } else {
                        current * factors[i] / sum_factors
                    };
                    new_sizes[i] = sizes[i] + d;
                }
            }
        }
    }
    if available > 0.0 {
        let mut offset = 0.0;
        for i in 0..n {
            let d = new_sizes[i] - sizes[i];
            positions[i] += offset;
            sizes[i] += d;
            offset += d;
        }
    }
    // Snap to the pixel grid.
    for i in 0..n {
        let old = positions[i];
        positions[i] = round(old);
        let d = positions[i] - old;
        sizes[i] -= d;
        if i > 0 {
            sizes[i - 1] += d;
        }
    }
    sizes[n - 1] = target - positions[n - 1];
    for i in 0..n {
        sizes[i] = hints[i].0.max(round(sizes[i]));
    }
    positions.into_iter().zip(sizes).collect()
}

/// Where an item of `size` sits in a cell, centred across the axis as a
/// layout's default `AlignVCenter` puts it, snapped to a whole pixel.
pub fn centre(cell: f64, size: f64) -> f64 {
    round((cell - size) / 2.0)
}
