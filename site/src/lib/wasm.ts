export interface GpuiScrollWasm {
  scroll_create(): number;
  scroll_update_bounds(id: number, viewport: number, content: number): void;
  scroll_on_wheel_px(id: number, deltaPx: number): number;
  scroll_scroll_to(id: number, offset: number): void;
  scroll_jump_to(id: number, offset: number): void;
  scroll_tick(id: number, dtSecs: number): number;
  scroll_offset(id: number): number;
  scroll_max_offset(id: number): number;
  scroll_is_animating(id: number): number;
  scroll_set_hovered(id: number, hovered: number): void;
  scroll_set_dragging(id: number, dragging: number): void;
  scroll_opacity(id: number): number;
  scroll_thumb_start(id: number): number;
  scroll_thumb_length(id: number): number;
  scroll_drag_delta(id: number, dragPx: number): number;

  vlist_create(count: number, defaultHeight: number): number;
  vlist_total_height(id: number): number;
  vlist_item_offset(id: number, index: number): number;
  vlist_item_height(id: number, index: number): number;
  vlist_visible_start(id: number, offset: number, viewport: number, overscan: number): number;
  vlist_visible_end(id: number, offset: number, viewport: number, overscan: number): number;
  vlist_index_at_offset(id: number, offset: number): number;
  vlist_offset_for_index(id: number, index: number, current: number, viewport: number): number;
  vlist_set_height(id: number, index: number, height: number): void;

  timeline_progress(offset: number, maxOffset: number, reduced: number): number;
  timeline_map_px(
    offset: number,
    maxOffset: number,
    startPx: number,
    endPx: number,
    from: number,
    to: number,
    reduced: number,
  ): number;
  view_entry_exit_opacity(
    itemTop: number,
    itemH: number,
    scrollOffset: number,
    viewportH: number,
    reduced: number,
  ): number;
  view_map_entry(
    itemTop: number,
    itemH: number,
    scrollOffset: number,
    viewportH: number,
    from: number,
    to: number,
    reduced: number,
  ): number;
}

let cachedPromise: Promise<GpuiScrollWasm> | null = null;

export function loadGpuiScrollWasm(): Promise<GpuiScrollWasm> {
  if (!cachedPromise) {
    cachedPromise = (async () => {
      const url = '/wasm/gpui_scroll_wasm.wasm';
      try {
        const res = await fetch(url);
        if ('instantiateStreaming' in WebAssembly) {
          try {
            const { instance } = await WebAssembly.instantiateStreaming(res.clone());
            return instance.exports as unknown as GpuiScrollWasm;
          } catch {
            // Fallback when dev server does not send application/wasm
          }
        }
        const bytes = await res.arrayBuffer();
        const { instance } = await WebAssembly.instantiate(bytes);
        return instance.exports as unknown as GpuiScrollWasm;
      } catch (err) {
        cachedPromise = null;
        throw err;
      }
    })();
  }
  return cachedPromise;
}
