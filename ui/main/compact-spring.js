import { BLOOM, SETTLE, CONTENT, CONTENT_DELAY_MS, advanceSpring as advance } from '../shared/spring.js';

export function animateCompactSurface(handle, content) {
    if (!handle || !content) return;
    const reduced = matchMedia('(prefers-reduced-motion: reduce)');
    const shape = { position: 0, velocity: 0 };
    const text = { position: 0, velocity: 0 };
    let compact = false;
    let target = 0;
    let frame = null;
    let lastTime = 0;
    let contentAfter = 0;
    let idleWidth = 41;
    let idleHeight = 9;

    function draw() {
        handle.style.width = `${idleWidth + (145 - idleWidth) * shape.position}px`;
        handle.style.height = `${idleHeight + (35 - idleHeight) * shape.position}px`;
        content.style.opacity = Math.max(0, Math.min(1, text.position));
        content.style.transform = `scale(${0.4 + 0.6 * text.position})`;
        // Keep glyphs sharp as the content spring overshoots and settles.
        content.style.filter = 'none';
        document.dispatchEvent(new Event('compact-surface-frame'));
    }

    function tick(now) {
        frame = null;
        const elapsed = Math.min(0.05, Math.max(0, (now - lastTime) / 1000));
        const contentElapsed = Math.max(0, (now - Math.max(lastTime, contentAfter)) / 1000);
        lastTime = now;
        advance(shape, target, target ? BLOOM : SETTLE, elapsed);
        if (now >= contentAfter) {
            advance(text, target, target ? CONTENT : SETTLE, Math.min(0.05, contentElapsed));
        }
        draw();
        if (shape.position !== target || text.position !== target || shape.velocity || text.velocity) {
            frame = requestAnimationFrame(tick);
        }
    }

    function update() {
        const nextCompact = document.body.classList.contains('compact-mode');
        const nextTarget = document.body.classList.contains('compact-idle') ? 0 : 1;
        if (!nextCompact) {
            if (frame !== null) cancelAnimationFrame(frame);
            frame = null;
            compact = false;
            handle.style.removeProperty('width');
            handle.style.removeProperty('height');
            for (const property of ['opacity', 'transform', 'filter']) content.style.removeProperty(property);
            return;
        }
        const entering = !compact;
        compact = true;
        if (!entering && nextTarget === target && !reduced.matches) return;
        target = nextTarget;
        if (entering) {
            const style = getComputedStyle(document.body);
            idleWidth = parseFloat(style.getPropertyValue('--compact-idle-width'));
            idleHeight = parseFloat(style.getPropertyValue('--compact-idle-height'));
        }
        if (entering || reduced.matches) {
            if (frame !== null) cancelAnimationFrame(frame);
            frame = null;
            shape.position = text.position = target;
            shape.velocity = text.velocity = 0;
            draw();
            return;
        }
        const now = performance.now();
        contentAfter = now + (target ? CONTENT_DELAY_MS : 0);
        if (frame === null) {
            lastTime = now;
            frame = requestAnimationFrame(tick);
        }
    }
    new MutationObserver(update).observe(document.body, { attributes: true, attributeFilter: ['class'] });
    reduced.addEventListener('change', update);
    update();
}
