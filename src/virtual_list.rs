//! `O(log n)` variable-height virtualization index backed by a Fenwick tree.
//!
//! # Example
//! ```rust
//! use gpui_scroll::{ScrollSnap, VirtualMetrics};
//!
//! let mut metrics = VirtualMetrics::new(100_000, 48.0);
//! metrics.set_measured_height(500, 120.0);
//!
//! let visible = metrics.visible_range(24_000.0, 800.0, 2);
//! assert!(!visible.is_empty());
//!
//! let snapped = metrics.snap_offset(110.0, 800.0, ScrollSnap::Start);
//! assert!((snapped - 96.0).abs() < 1e-3);
//! ```

use std::ops::Range;

/// Alignment strategy when programmatically scrolling to an item index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ScrollAlign {
    /// Align the item's top edge with the top of the viewport.
    #[default]
    Start,
    /// Center the item vertically inside the viewport.
    Center,
    /// Align the item's bottom edge with the bottom of the viewport.
    End,
    /// Scroll the minimal distance needed to bring the item fully into view.
    Nearest,
}

/// CSS-like scroll snap alignment for virtualized lists and carousels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScrollSnap {
    /// Snap the nearest item's top edge to the viewport start.
    Start,
    /// Snap the nearest item's center to the viewport center.
    Center,
    /// Snap the nearest item's bottom edge to the viewport end.
    End,
}

/// Computed layout for the active sticky section header in a [`VirtualMetrics`] list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StickyHeaderLayout {
    /// Item index of the active sticky header.
    pub index: usize,
    /// Vertical offset (in pixels, `<= 0.0`) relative to the viewport top.
    /// Becomes negative as the next sticky header pushes this one upward.
    pub top_offset: f32,
}

/// Tracks estimated and measured item heights for a virtualized list.
///
/// Supports `O(log n)` height updates, `O(log n)` offset queries, and `O(log n)`
/// scroll-offset-to-index lookups — even for hundreds of thousands of variable-height items.
#[derive(Debug, Clone, PartialEq)]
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
        let est_f64 = f64::from(est);
        let heights = vec![est; item_count];
        // When every item has the same estimated height, bucket `i` of the Fenwick tree
        // covers exactly `lowbit(i)` items, so we can fill it sequentially with zero
        // scattered parent updates.
        let mut fenwick = Vec::with_capacity(item_count + 1);
        fenwick.push(0.0);
        fenwick.extend((1..=item_count).map(|i| (i & i.wrapping_neg()) as f64 * est_f64));
        Self {
            heights,
            fenwick,
            estimated_height: est,
            total_height: item_count as f64 * est_f64,
        }
    }

    /// Returns the number of items tracked.
    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.heights.len()
    }

    /// Returns `true` if there are no items.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.heights.is_empty()
    }

    /// Returns the total content height across all items in `O(1)`.
    #[inline]
    #[must_use]
    pub fn total_height(&self) -> f32 {
        self.total_height as f32
    }

    /// Returns the total content height across all items in `f64` precision (`O(1)`).
    #[inline]
    #[must_use]
    pub const fn total_height_f64(&self) -> f64 {
        self.total_height
    }

    /// Returns the current height (measured or estimated) of `index`.
    #[inline]
    #[must_use]
    pub fn item_height(&self, index: usize) -> Option<f32> {
        self.heights.get(index).copied()
    }

    /// Updates the measured height of `index` in `O(log n)`.
    ///
    /// Non-finite heights (`NaN`, `±Infinity`) are ignored. Returns the signed height delta
    /// (`new_height - old_height`), which callers can use to preserve scroll anchoring when
    /// items above the viewport resize.
    #[inline]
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
        self.total_height = (self.total_height + delta_f64).max(0.0);
        self.fenwick_add(index, delta_f64);
        delta
    }

    /// Resizes the item list while preserving existing measured heights.
    ///
    /// Appending runs in `O(1)` amortized time per added item (no full Fenwick rebuild);
    /// shrinking runs in `O(log n)`.
    pub fn resize(&mut self, new_count: usize) {
        let old_count = self.heights.len();
        if new_count == old_count {
            return;
        }
        if new_count > old_count {
            let added = new_count - old_count;
            let est = self.estimated_height;
            let est_f64 = f64::from(est);
            self.heights.resize(new_count, est);
            self.fenwick.reserve(added);
            for k in (old_count + 1)..=new_count {
                // Bucket `k` covers `(k - lowbit(k))..k`. Since `k` is appended at the tail,
                // all sub-buckets in `(k - lowbit(k))..(k - 1)` already exist and no parent
                // exists above `k` yet.
                let mut sum = est_f64;
                let stop = k - (k & k.wrapping_neg());
                let mut child = k - 1;
                while child > stop {
                    sum += self.fenwick[child];
                    child -= child & child.wrapping_neg();
                }
                self.fenwick.push(sum);
            }
            self.total_height += added as f64 * est_f64;
        } else {
            self.heights.truncate(new_count);
            self.fenwick.truncate(new_count + 1);
            // Release excess heap capacity on large shrinks (e.g. 1M -> 10 rows) while
            // avoiding reallocations during small fluctuations.
            if self.heights.capacity() > 4096
                && new_count.saturating_mul(4) < self.heights.capacity()
            {
                self.heights.shrink_to(new_count.max(64));
                self.fenwick.shrink_to((new_count + 1).max(65));
            }
            self.total_height = self.prefix_sum(new_count);
        }
    }

    /// Shrinks the internal `heights` and Fenwick tree buffers as closely as possible to
    /// the current item count, releasing retained heap memory after clearing or filtering
    /// a large list.
    pub fn shrink_to_fit(&mut self) {
        self.heights.shrink_to_fit();
        self.fenwick.shrink_to_fit();
    }

    /// Prepends `count` items (initialized to `estimated_height`) to the start of the list,
    /// preserving all existing measured heights at shifted indices.
    ///
    /// Returns the total added height in pixels, which callers can pass to
    /// [`crate::ScrollPhysics::apply_anchor`] to keep the viewport anchored on the same item.
    pub fn prepend(&mut self, count: usize) -> f32 {
        if count == 0 {
            return 0.0;
        }
        self.heights
            .splice(0..0, std::iter::repeat_n(self.estimated_height, count));
        self.fenwick.resize(self.heights.len() + 1, 0.0);
        self.rebuild_fenwick();
        (count as f64 * f64::from(self.estimated_height)) as f32
    }

    /// Returns the top pixel offset of `index` in `O(log n)`.
    #[inline]
    #[must_use]
    pub fn item_offset(&self, index: usize) -> f32 {
        self.item_offset_f64(index) as f32
    }

    /// Returns the top pixel offset of `index` in `f64` precision (`O(log n)`).
    ///
    /// Preserves exact sub-pixel relative offsets even when `total_height` exceeds
    /// `f32`'s exact integer limit (`16,777,216 px`, e.g. lists with 10M+ items).
    #[inline]
    #[must_use]
    pub fn item_offset_f64(&self, index: usize) -> f64 {
        let clamped = index.min(self.heights.len());
        self.prefix_sum(clamped)
    }

    /// Finds the first item index whose bottom edge is strictly greater than `scroll_offset`.
    ///
    /// Runs in `O(log n)` using binary lifting over the Fenwick tree.
    #[inline]
    #[must_use]
    pub fn index_at_offset(&self, scroll_offset: f32) -> usize {
        self.index_at_offset_f64(f64::from(scroll_offset))
    }

    /// Finds the first item index whose bottom edge is strictly greater than `scroll_offset` (`f64`).
    #[inline]
    #[must_use]
    pub fn index_at_offset_f64(&self, scroll_offset: f64) -> usize {
        self.index_at_offset_with_prefix(scroll_offset).0
    }

    /// Computes the range of item indices visible within `[scroll_offset, scroll_offset + viewport_height]`,
    /// expanded on both sides by `overscan` items.
    #[inline]
    #[must_use]
    pub fn visible_range(
        &self,
        scroll_offset: f32,
        viewport_height: f32,
        overscan: usize,
    ) -> Range<usize> {
        self.visible_range_f64(f64::from(scroll_offset), viewport_height, overscan)
    }

    /// Computes the visible item range in `f64` precision (preserves exact row lookup past 16.7M px).
    #[inline]
    #[must_use]
    pub fn visible_range_f64(
        &self,
        scroll_offset: f64,
        viewport_height: f32,
        overscan: usize,
    ) -> Range<usize> {
        self.visible_range_with_origin_f64(scroll_offset, viewport_height, overscan)
            .0
    }

    /// Computes `(visible_range, top_index, visible_start_offset_f64)` in a single `O(log n)`
    /// Fenwick traversal.
    ///
    /// Avoids redundant `index_at_offset_f64` and `item_offset_f64(visible.start)` lookups
    /// on the 120 FPS render hot path by stepping backward across `overscan` contiguous items
    /// in L1 cache.
    #[inline]
    #[must_use]
    pub fn visible_range_with_origin_f64(
        &self,
        scroll_offset: f64,
        viewport_height: f32,
        overscan: usize,
    ) -> (Range<usize>, usize, f64) {
        let n = self.heights.len();
        if n == 0 || !viewport_height.is_finite() || viewport_height <= 0.0 {
            return (0..0, 0, 0.0);
        }

        let (first, first_prefix) = self.index_at_offset_with_prefix(scroll_offset);
        let mut acc = first_prefix;
        let end_target = scroll_offset + f64::from(viewport_height);

        let last = if !end_target.is_finite() || end_target <= 0.0 {
            0
        } else if end_target >= self.total_height {
            n - 1
        } else {
            // Fast L1-sequential scan over contiguous `heights` for typical viewports
            // (usually 5..40 items), avoiding a second O(log n) Fenwick traversal.
            // Falls back to binary lifting if a giant viewport spans > 64 items.
            const LINEAR_SCAN_LIMIT: usize = 64;
            let scan_end = (first + LINEAR_SCAN_LIMIT).min(n);
            let mut found = None;
            for (offset_i, &h) in self.heights[first..scan_end].iter().enumerate() {
                acc += f64::from(h);
                if acc > end_target {
                    found = Some(first + offset_i);
                    break;
                }
            }
            if let Some(ix) = found {
                ix
            } else if scan_end == n {
                n - 1
            } else {
                self.index_at_offset_f64(end_target)
            }
        };

        let start = first.saturating_sub(overscan);
        let end = (last + 1 + overscan).min(n);
        let mut start_y = first_prefix;
        for &h in &self.heights[start..first] {
            start_y -= f64::from(h);
        }
        (start..end, first, start_y.max(0.0))
    }

    /// Updates the measured height of `index` and returns the scroll offset delta
    /// needed to preserve visual scroll anchoring if `index` lies above `scroll_offset`.
    #[inline]
    pub fn set_measured_height_anchored(
        &mut self,
        index: usize,
        height: f32,
        scroll_offset: f32,
    ) -> f32 {
        if !height.is_finite() {
            return 0.0;
        }
        let Some(&old_h) = self.heights.get(index) else {
            return 0.0;
        };
        let clamped = height.max(0.0);
        let delta = clamped - old_h;
        // Fast O(1) exit when measured height hasn't changed (common steady-state case).
        if delta.abs() < 1e-4 {
            return 0.0;
        }
        let above = scroll_offset.is_finite() && self.item_offset(index) < scroll_offset;
        self.heights[index] = clamped;
        let delta_f64 = f64::from(delta);
        self.total_height = (self.total_height + delta_f64).max(0.0);
        self.fenwick_add(index, delta_f64);
        if above { delta } else { 0.0 }
    }

    /// Computes the target scroll offset to bring `index` into view according to `align`.
    #[inline]
    #[must_use]
    pub fn offset_for_index(
        &self,
        index: usize,
        current_offset: f32,
        viewport_height: f32,
        align: ScrollAlign,
    ) -> f32 {
        self.offset_for_index_f64(index, f64::from(current_offset), viewport_height, align) as f32
    }

    /// Computes the target scroll offset in `f64` precision to bring `index` into view.
    #[inline]
    #[must_use]
    pub fn offset_for_index_f64(
        &self,
        index: usize,
        current_offset: f64,
        viewport_height: f32,
        align: ScrollAlign,
    ) -> f64 {
        if self.heights.is_empty() || !viewport_height.is_finite() {
            return 0.0;
        }
        let vh = f64::from(viewport_height.max(0.0));
        let safe_current = if current_offset.is_finite() {
            current_offset.max(0.0)
        } else {
            0.0
        };
        let idx = index.min(self.heights.len() - 1);
        let top = self.item_offset_f64(idx);
        let height = f64::from(self.heights[idx]);
        let max_offset = (self.total_height - vh).max(0.0);

        let raw = match align {
            ScrollAlign::Start => top,
            ScrollAlign::Center => top - (vh - height) * 0.5,
            ScrollAlign::End => top + height - vh,
            ScrollAlign::Nearest => {
                let bottom = top + height;
                if top < safe_current {
                    top
                } else if bottom > safe_current + vh {
                    bottom - vh
                } else {
                    safe_current
                }
            }
        };

        raw.clamp(0.0, max_offset)
    }

    /// Computes the nearest snapped scroll offset for `scroll_offset` using [`ScrollSnap`].
    #[inline]
    #[must_use]
    pub fn snap_offset(&self, scroll_offset: f32, viewport_height: f32, snap: ScrollSnap) -> f32 {
        let n = self.heights.len();
        if n == 0 || !scroll_offset.is_finite() || !viewport_height.is_finite() {
            return 0.0;
        }
        let vh = viewport_height.max(0.0);
        let probe = match snap {
            ScrollSnap::Start => scroll_offset,
            ScrollSnap::Center => scroll_offset + vh * 0.5,
            ScrollSnap::End => scroll_offset + vh,
        };
        let (ix, top_a_f64) = self.index_at_offset_with_prefix(f64::from(probe));
        let max_offset = (self.total_height() - vh).max(0.0);
        let h_a = self.heights[ix];
        let top_a = top_a_f64 as f32;

        let snap_for = |top: f32, h: f32| -> f32 {
            let raw = match snap {
                ScrollSnap::Start => top,
                ScrollSnap::Center => top - (vh - h) * 0.5,
                ScrollSnap::End => top + h - vh,
            };
            raw.clamp(0.0, max_offset)
        };

        let mut best = snap_for(top_a, h_a);
        let mut best_dist = (best - scroll_offset).abs();

        if ix > 0 {
            let h_prev = self.heights[ix - 1];
            let top_prev = (top_a_f64 - f64::from(h_prev)) as f32;
            let cand_prev = snap_for(top_prev, h_prev);
            let dist = (cand_prev - scroll_offset).abs();
            if dist < best_dist {
                best = cand_prev;
                best_dist = dist;
            }
        }
        if ix + 1 < n {
            let top_b = (top_a_f64 + f64::from(h_a)) as f32;
            let cand_b = snap_for(top_b, self.heights[ix + 1]);
            let dist = (cand_b - scroll_offset).abs();
            if dist < best_dist {
                best = cand_b;
            }
        }
        best
    }

    /// Computes the active sticky section header and its push-up offset for `scroll_offset`.
    ///
    /// `sticky_indices` must be sorted in ascending order. Returns `None` if no sticky
    /// header has scrolled to or past the top of the viewport yet.
    #[inline]
    #[must_use]
    pub fn active_sticky_header(
        &self,
        scroll_offset: f32,
        sticky_indices: &[usize],
    ) -> Option<StickyHeaderLayout> {
        if self.heights.is_empty() || sticky_indices.is_empty() || !scroll_offset.is_finite() {
            return None;
        }
        let scroll = scroll_offset.max(0.0);
        let top_ix = self.index_at_offset(scroll);
        self.active_sticky_header_at(f64::from(scroll), top_ix, sticky_indices)
    }

    /// Computes the active sticky section header using a precomputed `top_index`,
    /// avoiding a redundant `O(log n)` Fenwick lookup when `top_index` is already known.
    #[inline]
    #[must_use]
    pub fn active_sticky_header_at(
        &self,
        scroll_offset: f64,
        top_index: usize,
        sticky_indices: &[usize],
    ) -> Option<StickyHeaderLayout> {
        let n = self.heights.len();
        if n == 0 || sticky_indices.is_empty() || !scroll_offset.is_finite() {
            return None;
        }
        let scroll = scroll_offset.max(0.0);
        let pos = sticky_indices.partition_point(|&ix| ix < n && ix <= top_index);
        let active_pos = pos.checked_sub(1)?;
        let active_ix = sticky_indices[active_pos];
        let active_h = self.heights[active_ix];

        let mut top_offset = 0.0_f32;
        if let Some(&next_ix) = sticky_indices.get(pos)
            && next_ix < n
        {
            let next_top_in_viewport = (self.item_offset_f64(next_ix) - scroll) as f32;
            if next_top_in_viewport < active_h {
                top_offset = (next_top_in_viewport - active_h).min(0.0);
            }
        }

        Some(StickyHeaderLayout {
            index: active_ix,
            top_offset,
        })
    }

    #[inline]
    fn index_at_offset_with_prefix(&self, scroll_offset: f64) -> (usize, f64) {
        let n = self.heights.len();
        if n == 0 || !scroll_offset.is_finite() || scroll_offset <= 0.0 {
            return (0, 0.0);
        }
        let target = scroll_offset;
        if target >= self.total_height {
            let last = n - 1;
            return (last, self.total_height - f64::from(self.heights[last]));
        }

        let fenwick = &self.fenwick[..=n];
        let mut idx = 0usize;
        let mut acc = 0.0_f64;
        let mut bit = 1usize << (usize::BITS - 1 - n.leading_zeros());

        while bit > 0 {
            let next = idx + bit;
            if next < fenwick.len() {
                let candidate = acc + fenwick[next];
                if candidate <= target {
                    acc = candidate;
                    idx = next;
                }
            }
            bit >>= 1;
        }

        if idx >= n {
            let last = n - 1;
            (last, self.total_height - f64::from(self.heights[last]))
        } else {
            (idx, acc)
        }
    }

    fn rebuild_fenwick(&mut self) {
        self.fenwick.fill(0.0);
        let n = self.heights.len();
        let fenwick = &mut self.fenwick[..=n];
        let mut total = 0.0_f64;
        for (i, &h) in self.heights.iter().enumerate() {
            let val = f64::from(h);
            total += val;
            let idx = i + 1;
            fenwick[idx] += val;
            let parent = idx + (idx & idx.wrapping_neg());
            if parent < fenwick.len() {
                fenwick[parent] += fenwick[idx];
            }
        }
        self.total_height = total;
    }

    #[inline]
    fn fenwick_add(&mut self, index: usize, delta: f64) {
        let mut i = index + 1;
        let fenwick = self.fenwick.as_mut_slice();
        while i < fenwick.len() {
            fenwick[i] += delta;
            i += i & i.wrapping_neg();
        }
    }

    #[inline]
    fn prefix_sum(&self, count: usize) -> f64 {
        let mut sum = 0.0_f64;
        let fenwick = self.fenwick.as_slice();
        let mut i = count.min(fenwick.len().saturating_sub(1));
        while i > 0 {
            sum += fenwick[i];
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

    #[test]
    fn scroll_align_and_anchoring_compute_exact_offsets() {
        let mut metrics = VirtualMetrics::new(100, 50.0);
        // Item 20 is at top=1000, height=50; viewport=300
        assert!(
            (metrics.offset_for_index(20, 0.0, 300.0, ScrollAlign::Start) - 1000.0).abs() < 1e-3
        );
        assert!(
            (metrics.offset_for_index(20, 0.0, 300.0, ScrollAlign::Center) - 875.0).abs() < 1e-3
        );
        assert!((metrics.offset_for_index(20, 0.0, 300.0, ScrollAlign::End) - 750.0).abs() < 1e-3);
        // Already visible in [900, 1200] -> Nearest keeps current offset
        assert!(
            (metrics.offset_for_index(20, 900.0, 300.0, ScrollAlign::Nearest) - 900.0).abs() < 1e-3
        );

        // Item 5 (top=250) is above scroll_offset=500 -> anchoring returns +30.0
        let anchor = metrics.set_measured_height_anchored(5, 80.0, 500.0);
        assert!((anchor - 30.0).abs() < 1e-3);
        // Item 20 (top=1030) is below scroll_offset=500 -> anchoring returns 0.0
        let below = metrics.set_measured_height_anchored(20, 120.0, 500.0);
        assert!(below.abs() < 1e-3);
    }

    #[test]
    fn snap_offset_and_sticky_header_push_up_work() {
        let metrics = VirtualMetrics::new(50, 100.0);
        // Nearest start snap for 160px -> item 2 (200px)
        assert!((metrics.snap_offset(160.0, 300.0, ScrollSnap::Start) - 200.0).abs() < 1e-3);
        // Nearest start snap for 140px -> item 1 (100px)
        assert!((metrics.snap_offset(140.0, 300.0, ScrollSnap::Start) - 100.0).abs() < 1e-3);

        let stickies = [0usize, 10, 20];
        // At scroll=500 -> header 0 pinned at top_offset=0
        let s1 = metrics.active_sticky_header(500.0, &stickies).unwrap();
        assert_eq!(s1.index, 0);
        assert!(s1.top_offset.abs() < 1e-3);

        // At scroll=960 -> next header (10 at y=1000) is 40px from top, pushing header 0 (h=100) to -60px
        let s2 = metrics.active_sticky_header(960.0, &stickies).unwrap();
        assert_eq!(s2.index, 0);
        assert!((s2.top_offset - (-60.0)).abs() < 1e-3);

        // At scroll=1000 -> header 10 takes over at top_offset=0
        let s3 = metrics.active_sticky_header(1000.0, &stickies).unwrap();
        assert_eq!(s3.index, 10);
        assert!(s3.top_offset.abs() < 1e-3);
    }

    #[test]
    fn zero_height_items_never_loop_or_go_negative() {
        let mut metrics = VirtualMetrics::new(20, 40.0);
        for i in 0..10 {
            metrics.set_measured_height(i, 0.0);
        }
        assert_eq!(metrics.index_at_offset(0.0), 0);
        assert_eq!(metrics.index_at_offset(10.0), 10);
        for i in 10..20 {
            metrics.set_measured_height(i, 0.0);
        }
        assert!(metrics.total_height() >= 0.0);
        assert_eq!(metrics.index_at_offset(5.0), 19);
    }

    #[test]
    fn prepend_shifts_offsets_and_preserves_anchor() {
        let mut metrics = VirtualMetrics::new(100, 50.0);
        metrics.set_measured_height(20, 120.0);
        let old_top_of_20 = metrics.item_offset(20);
        assert!((old_top_of_20 - 1000.0).abs() < 1e-3);

        // Prepend 50 older items (50 * 50px = 2500px)
        let added = metrics.prepend(50);
        assert!((added - 2500.0).abs() < 1e-3);
        assert_eq!(metrics.len(), 150);
        // Old item 20 is now at index 70 with its measured height preserved
        assert!((metrics.item_height(70).unwrap() - 120.0).abs() < 1e-3);
        assert!((metrics.item_offset(70) - (old_top_of_20 + added)).abs() < 1e-3);
    }

    #[test]
    fn fenwick_drift_stays_negligible_after_100k_updates() {
        let n = 2_000;
        let mut metrics = VirtualMetrics::new(n, 48.0);
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        for _ in 0..100_000 {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let ix = (seed as usize) % n;
            let h = 16.0 + ((seed >> 32) % 1985) as f32;
            metrics.set_measured_height(ix, h);
        }
        let exact_sum: f64 = (0..n)
            .map(|i| f64::from(metrics.item_height(i).unwrap()))
            .sum();
        assert!((f64::from(metrics.total_height()) - exact_sum).abs() < 1e-1);
        assert!((f64::from(metrics.item_offset(n)) - exact_sum).abs() < 1e-1);
    }

    #[test]
    fn incremental_resize_grow_and_shrink_matches_linear_sums() {
        let mut metrics = VirtualMetrics::new(32, 40.0);
        for i in 0..32 {
            metrics.set_measured_height(i, 25.0 + (i % 7) as f32 * 11.0);
        }
        // Grow past power-of-two boundaries
        metrics.resize(137);
        for i in [40, 63, 64, 100, 128, 136] {
            metrics.set_measured_height(i, 73.5);
        }
        let mut running = 0.0_f64;
        for i in 0..=137 {
            assert!(
                (metrics.item_offset_f64(i) - running).abs() < 1e-3,
                "offset mismatch after grow at {i}"
            );
            if i < 137 {
                running += f64::from(metrics.item_height(i).unwrap());
            }
        }
        assert!((f64::from(metrics.total_height()) - running).abs() < 1e-2);

        // Shrink and re-grow
        metrics.resize(50);
        let expected_50: f64 = (0..50)
            .map(|i| f64::from(metrics.item_height(i).unwrap()))
            .sum();
        assert!((f64::from(metrics.total_height()) - expected_50).abs() < 1e-2);
        assert!((metrics.item_offset_f64(50) - expected_50).abs() < 1e-3);

        metrics.resize(80);
        let expected_80 = expected_50 + 30.0 * 40.0;
        assert!((f64::from(metrics.total_height()) - expected_80).abs() < 1e-2);
        assert!((metrics.item_offset_f64(80) - expected_80).abs() < 1e-3);
    }

    #[test]
    fn snap_offset_checks_previous_item_on_variable_heights() {
        // Items: [100px, 200px, 100px], viewport = 100px.
        // At scroll_offset = 51.0, center probe is 101.0 (inside item 1, whose center snap is 150.0, dist=99).
        // Item 0's center snap is 0.0 (dist=51), which is strictly closer.
        let mut metrics = VirtualMetrics::new(3, 100.0);
        metrics.set_measured_height(1, 200.0);
        let snapped = metrics.snap_offset(51.0, 100.0, ScrollSnap::Center);
        assert!(snapped.abs() < 1e-3, "expected snap to 0.0, got {snapped}");
    }

    #[test]
    fn nan_viewport_and_offset_return_safe_defaults() {
        let metrics = VirtualMetrics::new(50, 48.0);
        assert_eq!(metrics.visible_range(0.0, f32::NAN, 4), 0..0);
        let off = metrics.offset_for_index(10, f32::NAN, f32::NAN, ScrollAlign::Nearest);
        assert!(off.is_finite());
    }

    #[test]
    fn large_shrink_releases_retained_heap_capacity() {
        let mut metrics = VirtualMetrics::new(100_000, 48.0);
        assert!(metrics.heights.capacity() >= 100_000);
        metrics.resize(10);
        assert!(
            metrics.heights.capacity() < 1_024,
            "expected heights capacity to shrink, got {}",
            metrics.heights.capacity()
        );
        assert!(
            metrics.fenwick.capacity() < 1_024,
            "expected fenwick capacity to shrink, got {}",
            metrics.fenwick.capacity()
        );
        assert!((metrics.total_height() - 480.0).abs() < 1e-3);
    }

    #[test]
    fn shrink_to_fit_releases_excess_capacity() {
        let mut metrics = VirtualMetrics::new(50_000, 48.0);
        metrics.resize(20_000); // Below 4x auto-shrink threshold, still retains 50k capacity
        assert!(metrics.heights.capacity() >= 50_000);
        metrics.shrink_to_fit();
        assert!(metrics.heights.capacity() < 25_000);
        assert!(metrics.fenwick.capacity() < 25_000);
        assert_eq!(metrics.len(), 20_000);
        assert!((metrics.total_height_f64() - 960_000.0).abs() < 1e-6);
    }

    #[test]
    fn f64_virtual_queries_stay_exact_past_50m_px() {
        // 1,200,000 rows * 50px = 60,000,000 px (> f32 exact integer limit 16.7M px)
        let metrics = VirtualMetrics::new(1_200_000, 50.0);
        assert!((metrics.total_height_f64() - 60_000_000.0).abs() < 1e-6);

        let offset = 50_000_025.0_f64; // middle of row 1,000,000
        assert_eq!(metrics.index_at_offset_f64(offset), 1_000_000);

        let range = metrics.visible_range_f64(offset, 500.0, 2);
        assert_eq!(range, 999_998..1_000_013);

        let target = metrics.offset_for_index_f64(1_000_005, offset, 500.0, ScrollAlign::Start);
        assert!((target - 50_000_250.0).abs() < 1e-6);
    }

    #[test]
    fn visible_range_with_origin_f64_matches_separate_queries_on_edge_cases() {
        // 1. Empty list
        let empty = VirtualMetrics::new(0, 48.0);
        let (r, top, start_y) = empty.visible_range_with_origin_f64(0.0, 600.0, 4);
        assert_eq!(r, 0..0);
        assert_eq!(top, 0);
        assert!(start_y.abs() < 1e-9);

        // 2. Single-item list
        let single = VirtualMetrics::new(1, 80.0);
        for &offset in &[0.0_f64, 40.0, 80.0] {
            let (r, top, start_y) = single.visible_range_with_origin_f64(offset, 400.0, 4);
            assert_eq!(r, single.visible_range_f64(offset, 400.0, 4));
            assert_eq!(top, single.index_at_offset_f64(offset));
            assert!((start_y - single.item_offset_f64(r.start)).abs() < 1e-6);
        }

        // 3. Heterogeneous variable heights (12px mixed with 300px) across start, mid, and max_offset
        let mut varied = VirtualMetrics::new(120, 48.0);
        for i in 0..120 {
            let h = match i % 5 {
                1 => 300.0,
                2 => 18.5,
                3 => 240.0,
                _ => 12.0,
            };
            varied.set_measured_height(i, h);
        }
        let vh = 500.0_f32;
        let max_offset = (varied.total_height_f64() - f64::from(vh)).max(0.0);
        for &overscan in &[0usize, 1, 4, 12] {
            for &offset in &[0.0, 12.0, max_offset * 0.5, max_offset, max_offset + 50.0] {
                let (r, top, start_y) = varied.visible_range_with_origin_f64(offset, vh, overscan);
                let expected_r = varied.visible_range_f64(offset, vh, overscan);
                let expected_top = varied.index_at_offset_f64(offset);
                let expected_start_y = varied.item_offset_f64(expected_r.start);
                assert_eq!(
                    r, expected_r,
                    "range mismatch at offset={offset}, overscan={overscan}"
                );
                assert_eq!(top, expected_top, "top_index mismatch at offset={offset}");
                assert!(
                    (start_y - expected_start_y).abs() < 1e-6,
                    "start_y mismatch at offset={offset}, overscan={overscan}: got {start_y}, expected {expected_start_y}"
                );
            }
        }
    }

    #[test]
    fn fenwick_matches_oracle_under_2k_random_ops() {
        let est = 40.0_f32;
        let mut metrics = VirtualMetrics::new(64, est);
        let mut oracle = vec![f64::from(est); 64];

        let mut seed = 0xD1B5_4A32_D192_ED03_u64;
        let mut next_u64 = || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            seed
        };

        for op in 0..2_000 {
            let r = next_u64();
            match r % 5 {
                0..=2 if !oracle.is_empty() => {
                    let ix = ((r >> 8) as usize) % oracle.len();
                    let h = 10.0 + (((r >> 24) % 290) as f32);
                    let delta = metrics.set_measured_height(ix, h);
                    let expected_delta = f64::from(h) - oracle[ix];
                    assert!(
                        (f64::from(delta) - expected_delta).abs() < 1e-3,
                        "delta mismatch at op {op}"
                    );
                    oracle[ix] = f64::from(h);
                }
                3 => {
                    let new_len = ((r >> 8) as usize) % 256;
                    metrics.resize(new_len);
                    oracle.resize(new_len, f64::from(est));
                }
                4 => {
                    let count = ((r >> 8) as usize) % 16;
                    let added = metrics.prepend(count);
                    let expected_added = count as f64 * f64::from(est);
                    assert!(
                        (f64::from(added) - expected_added).abs() < 1e-2,
                        "prepend height mismatch at op {op}"
                    );
                    oracle.splice(0..0, std::iter::repeat_n(f64::from(est), count));
                }
                _ => {}
            }

            // Periodically verify full prefix-sum, binary lifting, visible range, and sticky headers.
            if op % 10 == 0 {
                assert_eq!(metrics.len(), oracle.len());
                let oracle_total: f64 = oracle.iter().sum();
                assert!(
                    (metrics.total_height_f64() - oracle_total).abs() < 1e-3,
                    "total_height mismatch at op {op}"
                );
                if !oracle.is_empty() {
                    let probe_ix = ((r >> 32) as usize) % oracle.len();
                    let oracle_prefix: f64 = oracle[..probe_ix].iter().sum();
                    assert!(
                        (metrics.item_offset_f64(probe_ix) - oracle_prefix).abs() < 1e-3,
                        "item_offset mismatch at op {op}, ix={probe_ix}"
                    );

                    let scroll = (oracle_prefix + 5.0).min((oracle_total - 1.0).max(0.0));
                    let (range, top_ix, start_y) =
                        metrics.visible_range_with_origin_f64(scroll, 320.0, 3);
                    assert_eq!(top_ix, metrics.index_at_offset_f64(scroll));
                    assert_eq!(range, metrics.visible_range_f64(scroll, 320.0, 3));
                    let oracle_start_y: f64 = oracle[..range.start].iter().sum();
                    assert!(
                        (start_y - oracle_start_y).abs() < 1e-3,
                        "start_y mismatch at op {op}"
                    );

                    let stickies: Vec<usize> = (0..oracle.len()).step_by(17).collect();
                    assert_eq!(
                        metrics.active_sticky_header_at(scroll, top_ix, &stickies),
                        metrics.active_sticky_header(scroll as f32, &stickies),
                        "sticky header mismatch at op {op}"
                    );
                }
            }
        }
    }
}
