export function waitForPaint() {
    return new Promise(resolve => {
        // Hidden/occluded WebViews can throttle rAF; keep preload bounded.
        const timeout = setTimeout(resolve, 120);
        requestAnimationFrame(() => requestAnimationFrame(() => {
            clearTimeout(timeout);
            resolve();
        }));
    });
}

// At most one native update in flight. Intermediate animation frames are
// replaced by the newest bounds; callers can still await preload/final paint.
export function createMaterialUpdater(invoke) {
    let latest = null;
    let running = null;
    let previous = '';
    return {
        update(bounds) {
            latest = bounds;
            if (!running) {
                running = (async () => {
                    while (latest) {
                        const next = latest;
                        latest = null;
                        const signature = JSON.stringify(next);
                        if (signature === previous) continue;
                        await invoke('update_main_material_bounds', next);
                        previous = signature;
                    }
                })().catch(error => { latest = null; throw error; })
                    .finally(() => { running = null; });
            }
            return running;
        },
        clear() { latest = null; },
    };
}
