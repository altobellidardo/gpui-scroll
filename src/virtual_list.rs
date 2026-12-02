//! `O(log n)` variable-height virtualization index backed by a Fenwick tree.

use std::ops::Range;

/// Tracks estimated and measured item heights for a virtualized list.
///
/// Supports `O(log n)` height updates, `O(log n)` offset queries, and `O(log n)`
/// scroll-offset-to-index lookups — even for hundreds of thousands of variable-height items.
#[derive(Debug, Clone)]
pub struct VirtualMetrics {
    heights: Vec<f32>,
    fenwick: Vec<f64>,
    estimated_height: f32,
    total_height: f64,
}

impl VirtualMetrics {
    /// Creates a new virtualization index with `item_count` items initialized to `estimated_height`.
    #[must_use]
    pub fn new(item_count: usize, estimated_height: f32) -> Self {
        let est = estimated_height.max(1.0);
        let heights = vec![est; item_count];
        let mut metrics = Self {
            heights,
            fenwick: vec![0.0; item_count + 1],
            estimated_height: est,
            total_height: 0.0,
        };
        metrics.rebuild_fenwick();
        metrics
    }

    /// Returns the number of items tracked.
    #[must_use]
    pub fn len(&self) -> usize {
        self.heights.len()
    }

    /// Returns `true` if there are no items.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.heights.is_empty()
    }

    /// Returns the total content height across all items in `O(1)`.
    #[must_use]
    pub fn total_height(&self) -> f32 {
        self.total_height as f32
    }

    /// Returns the current height (measured or estimated) of `index`.
    #[must_use]
    pub fn item_height(&self, index: usize) -> Option<f32> {
        self.heights.get(index).copied()
    }

    /// Updates the measured height of `index` in `O(log n)`.
    ///
    /// Non-finite heights (`NaN`, `±Infinity`) are ignored. Returns the signed height delta
    /// (`new_height - old_height`), which callers can use to preserve scroll anchoring when
    /// items above the viewport resize.
    pub fn set_measured_height(&mut self, index: usize, height: f32) -> f32 {
        if !height.is_finite() {
            return 0.0;
        }
        let Some(slot) = self.heights.get_mut(index) else {
            return 0.0;
        };
        let clamped = height.max(0.0);
        let delta = clamped - *slot;
        if delta.abs() < 1e-4 {
            return 0.0;
        }
        *slot = clamped;
        let delta_f64 = f64::from(delta);
        self.total_height += delta_f64;
        self.fenwick_add(index, delta_f64);
        delta
    }

    /// Resizes the item list while preserving existing measured heights.
    pub fn resize(&mut self, new_count: usize) {
        self.heights.resize(new_count, self.estimated_height);
        self.fenwick.resize(new_count + 1, 0.0);
        self.rebuild_fenwick();
    }

    /// Returns the top pixel offset of `index` in `O(log n)`.
    #[must_use]
    pub fn item_offset(&self, index: usize) -> f32 {
        let clamped = index.min(self.heights.len());
        self.prefix_sum(clamped) as f32
    }

    /// Finds the first item index whose bottom edge is strictly greater than `scroll_offset`.
    ///
    /// Runs in `O(log n)` using binary lifting over the Fenwick tree.
    #[must_use]
    pub fn index_at_offset(&self, scroll_offset: f32) -> usize {
        if self.heights.is_empty() || !scroll_offset.is_finite() || scroll_offset <= 0.0 {
            return 0;
        }
        let target = f64::from(scroll_offset);
        if target >= self.total_height {
            return self.heights.len().saturating_sub(1);
        }

        let n = self.heights.len();
        let mut idx = 0usize;
        let mut acc = 0.0_f64;
        let mut bit = 1usize << (usize::BITS - 1 - n.leading_zeros());

        while bit > 0 {
            let next = idx + bit;
            if next <= n && acc + self.fenwick[next] <= target {
                acc += self.fenwick[next];
                idx = next;
            }
            bit >>= 1;
        }

        idx.min(n - 1)
    }

    /// Computes the range of item indices visible within `[scroll_offset, scroll_offset + viewport_height]`,
    /// expanded on both sides by `overscan` items.
    #[must_use]
    pub fn visible_range(
        &self,
        scroll_offset: f32,
        viewport_height: f32,
        overscan: usize,
    ) -> Range<usize> {
        if self.heights.is_empty() || viewport_height <= 0.0 {
            return 0..0;
        }

        let first = self.index_at_offset(scroll_offset);
        let last = self.index_at_offset(scroll_offset + viewport_height);

        let start = first.saturating_sub(overscan);
        let end = (last + 1 + overscan).min(self.heights.len());
        start..end
    }

    fn rebuild_fenwick(&mut self) {
        self.fenwick.fill(0.0);
        let n = self.heights.len();
        let mut total = 0.0_f64;
        for (i, &h) in self.heights.iter().enumerate() {
            let val = f64::from(h);
            total += val;
            let idx = i + 1;
            self.fenwick[idx] += val;
            let parent = idx + (idx & idx.wrapping_neg());
            if parent <= n {
                self.fenwick[parent] += self.fenwick[idx];
            }
        }
        self.total_height = total;
    }

    fn fenwick_add(&mut self, index: usize, delta: f64) {
        let mut i = index + 1;
        let n = self.heights.len();
        while i <= n {
            self.fenwick[i] += delta;
            i += i & i.wrapping_neg();
        }
    }

    fn prefix_sum(&self, count: usize) -> f64 {
        let mut sum = 0.0_f64;
        let mut i = count;
        while i > 0 {
            sum += self.fenwick[i];
            i -= i & i.wrapping_neg();
        }
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variable_heights_and_binary_lifting_match_linear_scan() {
        let mut metrics = VirtualMetrics::new(100, 40.0);
        metrics.set_measured_height(0, 100.0);
        metrics.set_measured_height(1, 25.0);
        metrics.set_measured_height(50, 240.0);

        assert!((metrics.item_offset(0)).abs() < 1e-3);
        assert!((metrics.item_offset(1) - 100.0).abs() < 1e-3);
        assert!((metrics.item_offset(2) - 125.0).abs() < 1e-3);

        assert_eq!(metrics.index_at_offset(0.0), 0);
        assert_eq!(metrics.index_at_offset(99.9), 0);
        assert_eq!(metrics.index_at_offset(100.0), 1);
        assert_eq!(metrics.index_at_offset(124.9), 1);
        assert_eq!(metrics.index_at_offset(125.0), 2);
    }

    #[test]
    fn visible_range_respects_overscan_and_bounds() {
        let metrics = VirtualMetrics::new(10_000, 50.0);
        let range = metrics.visible_range(500.0, 200.0, 2);
        // 500..700 covers items 10..=14; with overscan 2 -> 8..17
        assert_eq!(range, 8..17);
    }

    #[test]
    fn non_finite_heights_and_offsets_are_ignored() {
        let mut metrics = VirtualMetrics::new(10, 40.0);
        assert!((metrics.set_measured_height(0, f32::NAN)).abs() < f32::EPSILON);
        assert!((metrics.set_measured_height(1, f32::INFINITY)).abs() < f32::EPSILON);
        assert!((metrics.total_height() - 400.0).abs() < f32::EPSILON);
        assert_eq!(metrics.index_at_offset(f32::NAN), 0);
    }
}
