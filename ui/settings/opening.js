import { waitForPaint, createMaterialUpdater } from '../shared/window-presentation.js';
import { BLOOM, CONTENT, CONTENT_DELAY_MS, advanceSpring } from '../shared/spring.js';

// Use the context menu's motion, with a smaller expansion on this larger surface.
export function createSettingsOpening(invoke) {
    const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)');
    const nativeGlass = document.documentElement.classList.contains('macos-vibrancy');
    const surface = document.querySelector('.settings-surface');
    const content = document.querySelector('.settings-content-frame');
    const material = createMaterialUpdater(invoke);
    let generation = 0;
    let frame = null;
    let animating = false;
    let warming = false;

    function cancel() {
        generation++;
        material.clear();
        if (frame !== null) cancelAnimationFrame(frame);
        frame = null;
        animating = false;
    }

    async function draw(shape, text) {
        surface.style.transform = `scale(${0.94 + shape * 0.06}, ${0.96 + shape * 0.04})`;
        content.style.opacity = Math.max(0, Math.min(1, text));
        if (nativeGlass) {
            const rect = surface.getBoundingClientRect();
            await material.update({
                x: rect.x, y: rect.y, width: rect.width, height: rect.height,
                radius: 14, shown: true,
            });
        }
    }

    async function present() {
        cancel();
        const token = generation;
        let reduced = reducedMotion.matches;
        warming = true;
        document.documentElement.classList.add('settings-preloading');
        await document.fonts.ready;
        await draw(reduced ? 1 : 0, reduced ? 1 : 0);
        if (token !== generation) return;
        // Warm the native glass while transparent, then allow the WebView's
        // prepared first frame to commit before making the window visible.
        await invoke('present_settings_window', { preload: true });
        document.documentElement.classList.remove('settings-preloading');
        await waitForPaint();
        if (token !== generation) return;
        if (reduced !== reducedMotion.matches) {
            reduced = reducedMotion.matches;
            await draw(reduced ? 1 : 0, reduced ? 1 : 0);
            await waitForPaint();
        }
        await invoke('present_settings_window', { preload: false });
        warming = false;
        if (token !== generation || reduced) return;
        animating = true;
        const shape = { position: 0, velocity: 0 };
        const text = { position: 0, velocity: 0 };
        let last = performance.now();
        const contentAfter = last + CONTENT_DELAY_MS;
        function tick(now) {
            frame = null;
            if (token !== generation) return;
            const elapsed = Math.min(0.05, Math.max(0, (now - last) / 1000));
            const contentElapsed = Math.min(0.05, Math.max(0, (now - Math.max(last, contentAfter)) / 1000));
            last = now;
            advanceSpring(shape, 1, BLOOM, elapsed);
            advanceSpring(text, 1, CONTENT, contentElapsed);
            draw(shape.position, text.position).catch(error => {
                if (token !== generation) return;
                cancel();
                surface.style.transform = 'none';
                content.style.opacity = '1';
                console.error('Could not animate Settings:', error);
            });
            if (token !== generation) return;
            if (shape.position !== 1 || text.position !== 1) frame = requestAnimationFrame(tick);
            else animating = false;
        }
        frame = requestAnimationFrame(tick);
    }

    reducedMotion.addEventListener('change', () => {
        if (warming) return; // The preload path applies the latest preference before reveal.
        cancel();
        draw(1, 1).catch(error => console.error('Could not update Settings material:', error));
    });
    window.addEventListener('pagehide', cancel);
    return {
        present,
        // Update the native mask after a real resize, without interrupting opening.
        refresh: () => (animating || warming) ? Promise.resolve() : draw(1, 1),
    };
}
