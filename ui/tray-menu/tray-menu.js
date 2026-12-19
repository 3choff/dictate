import { waitForPaint } from '../shared/window-presentation.js';
import { BLOOM, CONTENT, advanceSpring } from '../shared/spring.js';

const { invoke } = window.__TAURI__?.core || {};
const { getCurrentWindow } = window.__TAURI__?.window || {};

if (/Mac/i.test(navigator.platform)) {
    document.documentElement.classList.add('macos-vibrancy');
}

const nativeGlass = document.documentElement.classList.contains('macos-vibrancy');
const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)');
let opening = 0;
let animationFrame = null;
let warming = false;

function cancelOpening() {
    opening++;
    warming = false;
    if (animationFrame !== null) cancelAnimationFrame(animationFrame);
    animationFrame = null;
}

async function drawOpening(shape, text, fromBottom) {
    const surface = document.querySelector('.menu-surface');
    const content = document.querySelector('.menu-content');
    surface.style.transformOrigin = fromBottom ? 'center bottom' : 'center top';
    surface.style.transform = `scale(${0.9 + shape * 0.1}, ${0.84 + shape * 0.16})`;
    content.style.opacity = Math.max(0, Math.min(1, text));
    if (nativeGlass && invoke) {
        const rect = surface.getBoundingClientRect();
        await invoke('update_main_material_bounds', {
            x: rect.x, y: rect.y, width: rect.width, height: rect.height,
            radius: 12, shown: true,
        });
    }
}

function animateOpening(token, fromBottom) {
    const shape = { position: 0, velocity: 0 };
    const text = { position: 0, velocity: 0 };
    let last = performance.now();
    const contentAfter = last + 50;
    async function tick(now) {
        animationFrame = null;
        if (token !== opening) return;
        const elapsed = Math.min(0.05, Math.max(0, (now - last) / 1000));
        const contentElapsed = Math.min(0.05, Math.max(0, (now - Math.max(last, contentAfter)) / 1000));
        last = now;
        advanceSpring(shape, 1, BLOOM, elapsed);
        advanceSpring(text, 1, CONTENT, contentElapsed);
        try {
            // Await native bounds before scheduling another frame: never queue stale masks.
            await drawOpening(shape.position, text.position, fromBottom);
        } catch (error) {
            console.error('Could not animate menu material:', error);
            await safeHide();
            return;
        }
        if (token === opening && (shape.position !== 1 || text.position !== 1)) {
            animationFrame = requestAnimationFrame(tick);
        }
    }
    animationFrame = requestAnimationFrame(tick);
}

async function safeHide() {
    cancelOpening();
    try {
        const w = getCurrentWindow();
        await w.hide();
    } catch (_) {}
}

async function safeInvoke(cmd, payload) {
    if (!invoke) return undefined;
    try {
        return await invoke(cmd, payload);
    } catch (_) {
        return undefined;
    }
}

function applyLabels() {
    const labels = window.__TRAY_LABELS__;
    if (!labels) return;

    const toggleBtn = document.getElementById('tray-action-toggle');
    const viewBtn = document.getElementById('tray-action-view');
    const settingsBtn = document.getElementById('tray-action-settings');
    const quitBtn = document.getElementById('tray-action-quit');

    if (toggleBtn && labels.show) toggleBtn.textContent = labels.show;
    if (viewBtn && labels.view) viewBtn.textContent = labels.view;
    if (settingsBtn && labels.settings) settingsBtn.textContent = labels.settings;
    if (quitBtn && labels.quit) quitBtn.textContent = labels.quit;
}

window.__applyTrayLabels__ = applyLabels;

let lastSentSize = { width: 0, height: 0 };
let sizeRaf = null;

async function sendMenuSize() {
    const el = document.querySelector('.menu');
    if (!el) return;

    const r = el.getBoundingClientRect();
    const width = Math.ceil(r.width) + 20;
    const height = Math.ceil(r.height) + 20;

    if (Math.abs(width - lastSentSize.width) < 1 && Math.abs(height - lastSentSize.height) < 1) return;
    lastSentSize = { width, height };
    await safeInvoke('update_tray_menu_size', { width, height });
}

function scheduleSendMenuSize() {
    if (sizeRaf) return;
    sizeRaf = requestAnimationFrame(async () => {
        sizeRaf = null;
        await sendMenuSize();
    });
}

async function init() {
    reducedMotion.addEventListener('change', async () => {
        if (warming) return;
        cancelOpening();
        try { await drawOpening(1, 1, !!window.__TRAY_OPEN_FROM_BOTTOM__); } catch (_) {}
    });
    window.addEventListener('blur', () => {
        safeHide();
    });

    document.addEventListener('pointerdown', (e) => {
        const menu = document.querySelector('.menu');
        if (!menu) return;
        if (!menu.contains(e.target)) {
            safeHide();
        }
    }, { capture: true });

    window.addEventListener('keydown', (e) => {
        if (e.key === 'Escape') {
            e.preventDefault();
            safeHide();
        }
    });


    const settings = await safeInvoke('get_settings');
    const theme = (settings?.dark_mode_enabled !== false) ? 'dark' : 'light';
    document.documentElement.setAttribute('data-theme', theme);

    applyLabels();

    await document.fonts.ready;
    await sendMenuSize();
    document.documentElement.classList.remove("window-initializing");
    try {
        const menu = document.querySelector('.menu');
        if (menu && window.ResizeObserver) {
            const ro = new ResizeObserver(() => scheduleSendMenuSize());
            ro.observe(menu);
        }
    } catch (_) {}

    const toggleBtn = document.getElementById('tray-action-toggle');
    const viewBtn = document.getElementById('tray-action-view');
    const settingsBtn = document.getElementById('tray-action-settings');
    const quitBtn = document.getElementById('tray-action-quit');

    toggleBtn?.addEventListener('click', async () => {
        await safeHide();
        await safeInvoke('toggle_main_window');
    });

    viewBtn?.addEventListener('click', async () => {
        await safeHide();
        // Reuse the main window's existing transition and preference-saving path.
        await safeInvoke('emit_toggle_view');
    });

    settingsBtn?.addEventListener('click', async () => {
        await safeHide();
        await safeInvoke('open_settings_window');
    });

    quitBtn?.addEventListener('click', async () => {
        await safeHide();
        await safeInvoke('exit_app');
    });
    window.__presentTrayMenu = async () => {
        if (!window.__TRAY_PRESENT_REQUESTED__) return;
        window.__TRAY_PRESENT_REQUESTED__ = false;
        cancelOpening();
        const token = opening;
        const fromBottom = !!window.__TRAY_OPEN_FROM_BOTTOM__;
        applyLabels();
        await sendMenuSize();
        if (token !== opening) return;
        let reduced = reducedMotion.matches;
        warming = true;
        document.documentElement.classList.add('menu-preloading');
        try {
            await document.fonts.ready;
            await drawOpening(reduced ? 1 : 0, reduced ? 1 : 0, fromBottom);
            if (token !== opening) return;
            document.documentElement.classList.remove('window-initializing');
            await invoke('present_tray_menu', { preload: true });
            if (token !== opening) return;
            document.documentElement.classList.remove('menu-preloading');
            await waitForPaint();
            if (token !== opening) return;
            if (reduced !== reducedMotion.matches) {
                reduced = reducedMotion.matches;
                await drawOpening(reduced ? 1 : 0, reduced ? 1 : 0, fromBottom);
                await waitForPaint();
                if (token !== opening) return;
            }
            const visible = await invoke('present_tray_menu', { preload: false });
            if (token !== opening) return;
            warming = false;
            if (visible && !reduced) animateOpening(token, fromBottom);
        } catch (error) {
            console.error('Could not present menu:', error);
            await safeHide();
        }
    };
    await window.__presentTrayMenu();

}

init();
