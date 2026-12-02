//! `O(log n)` variable-height virtualization index backed by a Fenwick tree.

use std::ops::Range;

/// Alignment strategy when programmatically scrolling to an item index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

    /// Updates the measured height of `index` and returns the scroll offset delta
    /// needed to preserve visual scroll anchoring if `index` lies above `scroll_offset`.
    pub fn set_measured_height_anchored(
        &mut self,
        index: usize,
        height: f32,
        scroll_offset: f32,
    ) -> f32 {
        let item_top = self.item_offset(index);
        let delta = self.set_measured_height(index, height);
        if delta != 0.0 && scroll_offset.is_finite() && item_top < scroll_offset {
            delta
        } else {
            0.0
        }
    }

    /// Computes the target scroll offset to bring `index` into view according to `align`.
    #[must_use]
    pub fn offset_for_index(
        &self,
        index: usize,
        current_offset: f32,
        viewport_height: f32,
        align: ScrollAlign,
    ) -> f32 {
        if self.heights.is_empty() {
            return 0.0;
        }
        let idx = index.min(self.heights.len() - 1);
        let top = self.item_offset(idx);
        let height = self.heights[idx];
        let max_offset = (self.total_height() - viewport_height.max(0.0)).max(0.0);

        let raw = match align {
            ScrollAlign::Start => top,
            ScrollAlign::Center => top - (viewport_height - height) * 0.5,
            ScrollAlign::End => top + height - viewport_height,
            ScrollAlign::Nearest => {
                let bottom = top + height;
                if top < current_offset {
                    top
                } else if bottom > current_offset + viewport_height {
                    bottom - viewport_height
                } else {
                    current_offset
                }
            }
        };

        raw.clamp(0.0, max_offset)
    }

    /// Computes the nearest snapped scroll offset for `scroll_offset` using [`ScrollSnap`].
    #[must_use]
    pub fn snap_offset(&self, scroll_offset: f32, viewport_height: f32, snap: ScrollSnap) -> f32 {
        if self.heights.is_empty() || !scroll_offset.is_finite() || !viewport_height.is_finite() {
            return 0.0;
        }
        let vh = viewport_height.max(0.0);
        let probe = match snap {
            ScrollSnap::Start => scroll_offset,
            ScrollSnap::Center => scroll_offset + vh * 0.5,
            ScrollSnap::End => scroll_offset + vh,
        };
        let ix = self.index_at_offset(probe);
        let align = match snap {
            ScrollSnap::Start => ScrollAlign::Start,
            ScrollSnap::Center => ScrollAlign::Center,
            ScrollSnap::End => ScrollAlign::End,
        };
        // Pick between `ix` and `ix + 1` (whichever snap target is closer to `scroll_offset`).
        let cand_a = self.offset_for_index(ix, scroll_offset, vh, align);
        if ix + 1 < self.heights.len() {
            let cand_b = self.offset_for_index(ix + 1, scroll_offset, vh, align);
            if (cand_b - scroll_offset).abs() < (cand_a - scroll_offset).abs() {
                return cand_b;
            }
        }
        cand_a
    }

    /// Computes the active sticky section header and its push-up offset for `scroll_offset`.
    ///
    /// `sticky_indices` must be sorted in ascending order. Returns `None` if no sticky
    /// header has scrolled to or past the top of the viewport yet.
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

        // Find the last sticky header whose top <= scroll.
        let mut active_pos = None;
        for (pos, &ix) in sticky_indices.iter().enumerate() {
            if ix < self.heights.len() && self.item_offset(ix) <= scroll {
                active_pos = Some(pos);
            } else {
                break;
            }
        }

        let pos = active_pos?;
        let active_ix = sticky_indices[pos];
        let active_h = self.heights[active_ix];

        let mut top_offset = 0.0_f32;
        if let Some(&next_ix) = sticky_indices.get(pos + 1)
            && next_ix < self.heights.len()
        {
            let next_top_in_viewport = self.item_offset(next_ix) - scroll;
            if next_top_in_viewport < active_h {
                top_offset = (next_top_in_viewport - active_h).min(0.0);
            }
        }

        Some(StickyHeaderLayout {
            index: active_ix,
            top_offset,
        })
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
}
