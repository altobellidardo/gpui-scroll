#![allow(missing_docs)]

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use gpui_scroll::{
    Easing, ScrollPhysics, ScrollRange, ScrollSnap, ScrollState, ScrollTimeline, ScrollbarGeometry,
    ScrollbarStyle, SmoothScrollConfig, TimelineCache, ViewTimeline, VirtualMetrics, WheelDelta,
};

fn build_variable_metrics(n: usize) -> VirtualMetrics {
    let mut metrics = VirtualMetrics::new(n, 48.0);
    // Simulate ~10% of items measured with variable heights.
    let step = (n / 1_000).max(1);
    let mut i = 0;
    while i < n {
        let h = 32.0 + ((i * 37) % 140) as f32;
        metrics.set_measured_height(i, h);
        i += step;
    }
    metrics
}

fn bench_virtual_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("virtual_metrics");

    for &n in &[10_000usize, 100_000, 1_000_000] {
        group.bench_with_input(BenchmarkId::new("new", n), &n, |b, &count| {
            b.iter(|| black_box(VirtualMetrics::new(black_box(count), 48.0)));
        });
    }

    for &n in &[100_000usize, 1_000_000] {
        let metrics = build_variable_metrics(n);
        let mid_offset = metrics.total_height() * 0.5;
        let mid_idx = n / 2;

        group.bench_with_input(BenchmarkId::new("item_offset", n), &n, |b, _| {
            b.iter(|| black_box(metrics.item_offset(black_box(mid_idx))));
        });

        group.bench_with_input(BenchmarkId::new("index_at_offset", n), &n, |b, _| {
            b.iter(|| black_box(metrics.index_at_offset(black_box(mid_offset))));
        });

        group.bench_with_input(BenchmarkId::new("visible_range", n), &n, |b, _| {
            b.iter(|| {
                black_box(metrics.visible_range(
                    black_box(mid_offset),
                    black_box(800.0),
                    black_box(4),
                ))
            });
        });

        let mid_offset_f64 = metrics.total_height_f64() * 0.5;
        group.bench_with_input(
            BenchmarkId::new("visible_range_with_origin_f64", n),
            &n,
            |b, _| {
                b.iter(|| {
                    black_box(metrics.visible_range_with_origin_f64(
                        black_box(mid_offset_f64),
                        black_box(800.0),
                        black_box(4),
                    ))
                });
            },
        );

        group.bench_with_input(BenchmarkId::new("snap_offset", n), &n, |b, _| {
            b.iter(|| {
                black_box(metrics.snap_offset(
                    black_box(mid_offset),
                    black_box(800.0),
                    ScrollSnap::Center,
                ))
            });
        });

        // 1,000 sticky section headers across the list
        let sticky_step = (n / 1_000).max(1);
        let stickies: Vec<usize> = (0..n).step_by(sticky_step).collect();
        group.bench_with_input(
            BenchmarkId::new("active_sticky_header_1k", n),
            &n,
            |b, _| {
                b.iter(|| {
                    black_box(
                        metrics.active_sticky_header(black_box(mid_offset), black_box(&stickies)),
                    )
                });
            },
        );

        let mut mut_metrics = metrics.clone();
        let mut toggle = false;
        group.bench_with_input(BenchmarkId::new("set_measured_height", n), &n, |b, _| {
            b.iter(|| {
                toggle = !toggle;
                let h = if toggle { 72.0 } else { 64.0 };
                black_box(mut_metrics.set_measured_height(black_box(mid_idx), black_box(h)))
            });
        });

        let mut noop_metrics = metrics.clone();
        let current_h = noop_metrics.item_height(mid_idx).unwrap_or(48.0);
        group.bench_with_input(
            BenchmarkId::new("set_measured_height_anchored_noop", n),
            &n,
            |b, _| {
                b.iter(|| {
                    black_box(noop_metrics.set_measured_height_anchored(
                        black_box(mid_idx),
                        black_box(current_h),
                        black_box(mid_offset),
                    ))
                });
            },
        );

        let mut grow_metrics = metrics.clone();
        group.bench_with_input(BenchmarkId::new("resize_append_1", n), &n, |b, &count| {
            b.iter(|| {
                grow_metrics.resize(count + 1);
                grow_metrics.resize(count);
                black_box(grow_metrics.total_height())
            });
        });
    }

    group.finish();
}

fn bench_physics_and_state(c: &mut Criterion) {
    let mut group = c.benchmark_group("physics_state");

    group.bench_function("physics_step_wheel_120fps", |b| {
        let mut physics = ScrollPhysics::new(SmoothScrollConfig::default());
        physics.set_max_offset(1_000_000.0);
        b.iter(|| {
            physics.apply_wheel(WheelDelta::Pixels(12.0));
            black_box(physics.step(black_box(1.0 / 120.0)))
        });
    });

    group.bench_function("physics_step_tween_120fps", |b| {
        let mut physics = ScrollPhysics::new(SmoothScrollConfig::default());
        physics.set_max_offset(1_000_000.0);
        physics.scroll_to(500_000.0);
        b.iter(|| {
            if !physics.step(black_box(1.0 / 120.0)) {
                physics.jump_to(0.0);
                physics.scroll_to(500_000.0);
            }
            black_box(physics.current())
        });
    });

    group.bench_function("state_tick_and_geometry", |b| {
        let mut state = ScrollState::new();
        state.update_bounds(800.0, 500_000.0);
        b.iter(|| {
            state.on_wheel(WheelDelta::Pixels(8.0));
            state.tick(black_box(1.0 / 120.0));
            black_box(state.scrollbar_geometry())
        });
    });

    group.bench_function("scrollbar_geometry_compute", |b| {
        let style = ScrollbarStyle::default();
        b.iter(|| {
            black_box(ScrollbarGeometry::compute(
                black_box(123_456.0),
                black_box(800.0),
                black_box(4_800_000.0),
                black_box(&style),
            ))
        });
    });

    group.finish();
}

fn bench_timeline(c: &mut Criterion) {
    let mut group = c.benchmark_group("timeline");

    let range = ScrollRange::Pixels(0.0..200.0);
    group.bench_function("scroll_timeline_map", |b| {
        let tl = ScrollTimeline::new(75.0, 10_000.0);
        b.iter(|| {
            black_box(tl.map(
                black_box(&range),
                black_box(120.0..48.0),
                Easing::EaseOutCubic,
            ))
        });
    });

    group.bench_function("view_timeline_entry_exit_opacity", |b| {
        let vt = ViewTimeline::new(1000.0, 120.0, 560.0, 800.0);
        b.iter(|| black_box(vt.entry_exit_opacity(Easing::EaseInOutCubic)));
    });

    // Stress test: 1,000 subscribed elements in a 120 FPS frame (800px viewport).
    let item_tops: Vec<f32> = (0..1_000).map(|i| i as f32 * 64.0).collect();
    group.bench_function("view_timeline_1k_culled_and_cached", |b| {
        let mut caches = vec![TimelineCache::default(); 1_000];
        let mut scroll_y = 20_000.0_f32;
        b.iter(|| {
            scroll_y += 12.0;
            if scroll_y > 50_000.0 {
                scroll_y = 20_000.0;
            }
            let mut updated = 0usize;
            for (&top, cache) in item_tops.iter().zip(caches.iter_mut()) {
                let vt = ViewTimeline::new(top, 64.0, scroll_y, 800.0);
                let opacity = if vt.is_visible() {
                    vt.entry_exit_opacity(Easing::EaseOutCubic)
                } else {
                    0.0
                };
                if cache.update(opacity).is_some() {
                    updated += 1;
                }
            }
            black_box(updated)
        });
    });

    let pct_range = ScrollRange::Percent(0.0..1.0);
    group.bench_function("scroll_timeline_1k_percent_subscribers", |b| {
        let tl = ScrollTimeline::new(12_345.0, 64_000.0);
        b.iter(|| {
            let mut acc = 0.0_f32;
            for _ in 0..1_000 {
                acc += tl.map(
                    black_box(&pct_range),
                    black_box(0.0..1.0),
                    Easing::EaseOutCubic,
                );
            }
            black_box(acc)
        });
    });

    group.finish();
}

criterion_group!(
    benches,
    bench_virtual_metrics,
    bench_physics_and_state,
    bench_timeline
);
criterion_main!(benches);
