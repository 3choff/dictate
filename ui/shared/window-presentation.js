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
