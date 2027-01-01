import { createOnboarding } from './onboarding.js';
import { createSettingsOpening } from './opening.js';
import { Sidebar } from './components/sidebar.js';
import { DictionarySection } from './sections/dictionary.js';
import { TranscriptionSection } from './sections/transcription.js';
import { RewriteSection } from './sections/rewrite.js';
import { GeneralSection } from './sections/general.js';
import { ShortcutsSection } from './sections/shortcuts.js';
import { UISection } from './sections/ui.js';
import { BackupSection } from './sections/backup.js';
import { AboutSection } from './sections/about.js';
import { i18n } from '../shared/i18n.js';

const { invoke } = window.__TAURI__?.core || {};
const { getCurrentWindow } = window.__TAURI__?.window || {};
const settingsOpening = createSettingsOpening(invoke);

// Decorate content actions, including dynamically added dictionary controls.
// Existing shimmer wrappers already cover About/Donate and input accessories.
const settingsActions = document.querySelector('.settings-content');
const pacedShimmerFields = new WeakSet();
function syncFieldShimmerPace(field) {
    const wrapper = field.closest('.focus-gradient-border');
    const { width, height } = field.getBoundingClientRect();
    if (!wrapper || width <= 0 || height <= 0) return;
    const sizeAdjustedDuration = Math.max(0.6, 0.6 * (width + height) / 135);
    const duration = 0.6 + (sizeAdjustedDuration - 0.6) * 0.35;
    wrapper.style.setProperty('--shimmer-duration', `${duration.toFixed(3)}s`);
}
const fieldShimmerObserver = window.ResizeObserver
    ? new ResizeObserver(entries => entries.forEach(entry => syncFieldShimmerPace(entry.target))) : null;
function registerFieldShimmer(field) {
    if (pacedShimmerFields.has(field)) return;
    pacedShimmerFields.add(field);
    fieldShimmerObserver?.observe(field);
    syncFieldShimmerPace(field);
}

function applyActionShimmers() {
    settingsActions?.querySelectorAll('button').forEach(button => {
        if (button.closest('.focus-gradient-border, .setup-control')) return;
        const wrapper = document.createElement('span');
        wrapper.className = 'focus-gradient-border settings-button-shimmer';
        const radius = getComputedStyle(button).borderTopLeftRadius;
        if (radius.includes('%')) wrapper.style.borderRadius = radius;
        else wrapper.style.setProperty('--shimmer-inner-radius', radius);
        button.before(wrapper);
        wrapper.appendChild(button);
    });
    settingsActions?.querySelectorAll('input:not([type="checkbox"]):not([type="radio"]), textarea, .custom-select-trigger')
        .forEach(field => {
            if (field.matches('input, textarea')) {
                field.spellcheck = false;
                field.setAttribute('autocorrect', 'off');
                field.setAttribute('autocapitalize', 'off');
                field.setAttribute('autocomplete', 'off');
                field.setAttribute('writingsuggestions', 'false');
            }
            registerFieldShimmer(field);
        });
}
if (settingsActions) {
    new MutationObserver(applyActionShimmers).observe(settingsActions, { childList: true, subtree: true });
    applyActionShimmers();
}


// Match the main window: drag headings and unused space, while controls keep
// their normal pointer and editing behavior.
document.querySelector('.window-frame')?.addEventListener('pointerdown', event => {
    if (event.button !== 0 || !event.isPrimary) return;

    const target = event.target;
    if (!(target instanceof Element)) return;
    if (target.closest(
        'button, a, input, textarea, select, label, [role="button"], [role="slider"], ' +
        '[contenteditable]:not([contenteditable="false"]), .close-button, ' +
        '.sidebar-item, .custom-select-wrapper, .custom-options'
    )) return;

    // Some settings actions are clickable spans or divs.
    for (let element = target; element; element = element.parentElement) {
        const style = getComputedStyle(element);
        if (style.cursor === 'pointer' || style.cursor === 'text' ||
            style.userSelect === 'text') return;

        // Leave the scrollbar gutter available for normal scrolling.
        if (element.scrollHeight > element.clientHeight &&
            element.offsetWidth > element.clientWidth) {
            const rect = element.getBoundingClientRect();
            if (event.clientX >= rect.left + element.clientLeft + element.clientWidth) return;
        }
    }

    event.preventDefault();
    getCurrentWindow?.().startDragging().catch(error => {
        console.error('Failed to drag Settings window:', error);
    });
});

if (/Mac/i.test(navigator.platform)) {
    document.documentElement.classList.add('macos-vibrancy');
}

// State management
let isLoadingSettings = false;
let isSavingSettings = false;
let currentSection = 'general';
let saveTimeout;
let saveQueue = Promise.resolve(true);
let backupBusy = false;
let settingsLoadFailed = false;
let promptDictionary = {};
let sections = {}; // Will be initialized after i18n

let onboardingController = null;
let settingsPresentationReady = false;
let initialCredentialsRequested = false;
let credentialsRefresh = null;
let settingsSizeTimer;
let lastOnboardingLayout = false;
let settingsSizing = false;
function scheduleSettingsSize() {
    clearTimeout(settingsSizeTimer);
    settingsSizeTimer = setTimeout(measureSettingsSize, 80);
}

async function measureSettingsSize() {
    if (!settingsPresentationReady) return;
    if (settingsSizing) { scheduleSettingsSize(); return; }
    const content = document.querySelector('.settings-content');
    const footer = document.querySelector('.settings-footer');
    const container = document.getElementById('content-container');
    if (!content || !footer || !container) return;
    const padding = getComputedStyle(content);
    const horizontalPadding = parseFloat(padding.paddingLeft) + parseFloat(padding.paddingRight);
    // Measure at the width without a scrollbar, independent of the current
    // viewport height. Restore all live styles before the browser paints.
    const width = content.getBoundingClientRect().width - horizontalPadding;
    let tallest = 0;
    const footerStyle = footer.style.cssText;
    try {
        footer.style.display = 'flex';
        const footerHeight = footer.getBoundingClientRect().height;
        for (const section of container.children) {
            const original = section.style.cssText;
            try {
                Object.assign(section.style, {
                    display: 'block', position: 'absolute', visibility: 'hidden',
                    height: 'auto', width: `${width}px`, pointerEvents: 'none'
                });
                const height = Math.max(section.scrollHeight, section.getBoundingClientRect().height);
                tallest = Math.max(tallest, height + (section.id === 'about-section' ? 0 : footerHeight));
            } finally {
                section.style.cssText = original;
            }
        }
    } finally {
        footer.style.cssText = footerStyle;
    }
    const top = document.querySelector('.top-bar').getBoundingClientRect().height;
    const height = Math.ceil(top + tallest + parseFloat(padding.paddingTop) + parseFloat(padding.paddingBottom) + 4);
    document.documentElement.classList.remove('window-initializing');
    settingsSizing = true;
    try {
        const onboarding = document.body.classList.contains('onboarding-active');
        const needsPresentation = await invoke('update_settings_size', {
            width: onboarding ? 660 : 450, height: onboarding ? 660 : height + 20,
            onboarding, center: onboarding !== lastOnboardingLayout,
        });
        lastOnboardingLayout = onboarding;
        if (needsPresentation) await settingsOpening.present();
        else await settingsOpening.refresh();
        // Secret reads may open a system Keychain prompt. Start them only after
        // the prepared window is visible, so approval never gates presentation.
        if (!initialCredentialsRequested) {
            initialCredentialsRequested = true;
            void refreshCredentials();
        }
    } catch (error) {
        console.error('Failed to size or present settings:', error);
    } finally {
        settingsSizing = false;
    }
}

window.__measureSettingsSize = scheduleSettingsSize;

// Sidebar navigation items with SVG icons
function getSidebarItems() {
    return [
    {
        id: 'general',
        label: i18n.t('sidebar.general'),
        icon: `<svg class="sidebar-icon" width="24" height="24" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
            <path d="M20 7h-9" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"></path>
            <path d="M14 17H5" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"></path>
            <circle cx="17" cy="17" r="3" stroke="currentColor" stroke-width="2"></circle>
            <circle cx="7" cy="7" r="3" stroke="currentColor" stroke-width="2"></circle>
        </svg>`
    },
    {
        id: 'transcription',
        label: i18n.t('sidebar.transcription'),
        icon: `<svg class="sidebar-icon" width="24" height="24" viewBox="0 0 20 20" fill="currentColor" xmlns="http://www.w3.org/2000/svg"><path d="M17.919 9.335c.367 0 .665.298.665.665v1.296a.665.665 0 0 1-1.33 0v-.631H15.25v5.337h.585l.135.014a.665.665 0 0 1 0 1.302l-.135.014h-2.5a.666.666 0 0 1 0-1.33h.585v-5.337h-2.003v.63a.665.665 0 0 1-1.33 0V10c0-.367.298-.665.665-.665zM5.419 2.668c.367 0 .665.298.665.665v10a.665.665 0 0 1-1.33 0v-10c0-.367.298-.665.665-.665M8.335 5.168c.367 0 .665.298.665.665v5a.665.665 0 0 1-1.33 0v-5c0-.367.298-.665.665-.665M2.502 6.835c.367 0 .665.298.665.665v1.666a.665.665 0 0 1-1.33 0V7.5c0-.367.298-.665.665-.665M11.252 3.501c.367 0 .665.298.665.665v2.917a.665.665 0 0 1-1.33 0V4.166c0-.367.298-.665.665-.665"></path></svg>`
    },
    {
        id: 'dictionary',
        label: i18n.t('transcription.dictionary'),
        icon: `<svg class="sidebar-icon" width="24" height="24" viewBox="0 0 20 20" fill="currentColor" xmlns="http://www.w3.org/2000/svg" aria-hidden="true"><path d="M16.397 5.011a.17.17 0 0 0-.104-.157l-.058-.01c-2.304.074-3.673.477-5.57 1.503v10.025c.72-.373 1.404-.66 2.121-.87 1.043-.306 2.125-.439 3.454-.459l.058-.012a.17.17 0 0 0 .099-.155zM3.544 14.877c0 .095.077.165.156.166l.495.013c1.745.069 3.064.364 4.463.992-.604-.877-1.512-1.612-2.48-1.937v-.001a1.49 1.49 0 0 1-1.011-1.411v-7.71a10 10 0 0 0-.886-.114l-.554-.03a.173.173 0 0 0-.183.167zm14.182-.002c0 .756-.566 1.4-1.315 1.488l-.152.01c-1.248.02-2.205.143-3.1.405-.897.262-1.763.673-2.823 1.296a.67.67 0 0 1-.674 0c-1.948-1.146-3.343-1.605-5.533-1.689l-.448-.011a1.495 1.495 0 0 1-1.467-1.497V5.012c0-.858.718-1.525 1.557-1.497l.626.034c.282.023.525.055.77.093V2.51c0-1.06 1.122-1.864 2.143-1.353v-.001c1.476.74 2.755 2.174 3.224 3.759 1.825-.926 3.334-1.327 5.657-1.402l.159.004a1.497 1.497 0 0 1 1.376 1.494zM6.498 12.7c0 .073.046.13.105.15l.36.137c.89.373 1.718.999 2.372 1.764V5.582c-.247-1.204-1.199-2.425-2.377-3.106l-.242-.13c-.038-.02-.082-.021-.133.012a.18.18 0 0 0-.085.152z"></path></svg>`
    },
    {
        id: 'rewrite',
        label: i18n.t('sidebar.rewrite'),
        icon: `<svg class="sidebar-icon" width="24" height="24" viewBox="0 0 20 20" fill="none" xmlns="http://www.w3.org/2000/svg">
            <path fill="currentColor" d="M12.03 4.113a3.612 3.612 0 0 1 5.108 5.108l-6.292 6.29c-.324.324-.56.561-.791.752l-.235.176q-.308.21-.65.36l-.229.093c-.181.066-.369.115-.586.16l-.764.134-2.394.4c-.142.024-.294.05-.423.06-.098.007-.232.01-.378-.026l-.149-.05a1.08 1.08 0 0 1-.521-.474l-.046-.093a1.1 1.1 0 0 1-.075-.527c.01-.129.035-.28.06-.422l.398-2.394c.1-.602.162-.987.295-1.35l.093-.23q.15-.342.36-.65l.176-.235c.19-.232.428-.467.751-.79zM6.68 11.345c-.35.35-.534.535-.66.688l-.11.147a2.7 2.7 0 0 0-.24.433l-.062.154c-.08.22-.124.462-.232 1.112l-.398 2.394-.001.001h.003l2.393-.399.717-.126a3 3 0 0 0 .394-.105l.154-.063q.228-.1.433-.24l.147-.11c.153-.126.339-.31.688-.66l4.988-4.988-3.227-3.226zm9.517-6.291a2.28 2.28 0 0 0-3.225 0l-.364.362 3.226 3.227.363-.364c.89-.89.89-2.334 0-3.225M4.583 1.783a.3.3 0 0 1 .294.241c.117.585.347 1.092.707 1.48.357.385.859.668 1.549.783a.3.3 0 0 1 0 .592c-.69.115-1.192.398-1.549.783-.315.34-.53.77-.657 1.265l-.05.215a.3.3 0 0 1-.588 0c-.117-.585-.347-1.092-.707-1.48-.357-.384-.859-.668-1.549-.783a.3.3 0 0 1 0-.592c.69-.115 1.192-.398 1.549-.783.36-.388.59-.895.707-1.48l.015-.05a.3.3 0 0 1 .279-.19"/>
            <path fill="currentColor" d="M16.9 19.065H9.75l1.415-1.415H16.9a.7075.7075 0 0 1 0 1.415Z"/>
        </svg>`
    },
    {
        id: 'shortcuts',
        label: i18n.t('sidebar.shortcuts'),
        icon: `<svg class="sidebar-icon" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
            <g id="SVGRepo_bgCarrier" stroke-width="0"></g>
            <g id="SVGRepo_tracerCarrier" stroke-linecap="round" stroke-linejoin="round"></g>
            <g id="SVGRepo_iconCarrier"> <path d="M17.5 5.00006H6.5C5.37366 4.93715 4.2682 5.32249 3.42505 6.07196C2.5819 6.82143 2.06958 7.87411 2 9.00006V15.0001C2.06958 16.126 2.5819 17.1787 3.42505 17.9282C4.2682 18.6776 5.37366 19.0628 6.5 18.9999H17.5C18.6263 19.0628 19.7319 18.6776 20.575 17.9282C21.4182 17.1787 21.9304 16.126 22 15.0001V9.00006C21.9304 7.87411 21.4182 6.82143 20.575 6.07196C19.7319 5.32249 18.6263 4.93715 17.5 5.00006V5.00006Z" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"></path> 
            <path d="M6 15H18" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"></path> <path d="M6 12H8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"></path> <path d="M6 9H8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"></path> <path d="M11 12H13" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"></path> <path d="M11 9H13" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"></path> <path d="M16 12H18" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"></path> <path d="M16 9H18" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"></path> </g></svg>`
    },
    {
        id: 'ui',
        label: i18n.t('interface.appearance'),
        icon: `<svg class="sidebar-icon" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><g id="SVGRepo_bgCarrier" stroke-width="0"></g><g id="SVGRepo_tracerCarrier" stroke-linecap="round" stroke-linejoin="round"></g><g id="SVGRepo_iconCarrier"> <path d="M3.77 15.56L7.23 19.02C9.66 21.45 10.49 21.41 12.89 19.02L18.46 13.45C20.4 11.51 20.89 10.22 18.46 7.78996L15 4.32996C12.41 1.73996 11.28 2.38996 9.34 4.32996L3.77 9.89996C1.38 12.3 1.18 12.97 3.77 15.56Z" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"></path> <path d="M19.2 16.79L18.54 17.88C17.61 19.43 18.33 20.7 20.14 20.7C21.95 20.7 22.67 19.43 21.74 17.88L21.08 16.79C20.56 15.93 19.71 15.93 19.2 16.79Z" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"></path> <path d="M2 12.2401C7.56 10.7301 13.42 10.6801 19 12.1101L19.5 12.2401" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"></path> </g></svg>`
    },
    {
        id: 'backup',
        label: 'Backup',
        icon: `<svg class="sidebar-icon" width="24" height="24" viewBox="0 0 20 20" fill="currentColor" xmlns="http://www.w3.org/2000/svg" aria-hidden="true"><path d="M14 13.333a1.25 1.25 0 1 1 0 2.5 1.25 1.25 0 0 1 0-2.5"></path><path fill-rule="evenodd" clip-rule="evenodd" d="M14.626 10.195c.353.05.668.247.87.54l.09.153.253.507.567-.034c.482-.028.94.217 1.18.635l.448.774.08.162c.132.33.12.702-.033 1.022l-.088.156-.312.473.312.473.088.156c.152.32.165.692.032 1.022l-.079.162-.447.774c-.211.366-.588.6-1.001.633l-.18.002-.567-.035-.252.507c-.189.378-.55.635-.961.694l-.179.012h-.895c-.483 0-.923-.274-1.139-.705l-.255-.508-.564.035a1.27 1.27 0 0 1-1.18-.635v-.001l-.447-.773a1.28 1.28 0 0 1 .039-1.34l.312-.473-.311-.474-.001.001a1.28 1.28 0 0 1-.04-1.34l.448-.774c.241-.417.696-.663 1.179-.635l.566.034.254-.507.09-.154a1.27 1.27 0 0 1 1.049-.551h.895zM13.13 12.36a.65.65 0 0 1-.62.358l-.979-.059-.431.748.54.82a.65.65 0 0 1 0 .714l-.54.819.431.748.979-.059.096.001a.65.65 0 0 1 .524.357l.438.877h.863l.437-.876.05-.083a.65.65 0 0 1 .571-.276l.98.059.431-.746-.54-.82a.65.65 0 0 1 0-.716l.54-.82-.431-.747-.98.059a.65.65 0 0 1-.62-.359l-.438-.875h-.863z"></path><path fill-rule="evenodd" clip-rule="evenodd" d="M10 1.835c1.666 0 3.204.24 4.349.65.569.203 1.078.46 1.456.78.375.316.694.76.694 1.318v3.75a.666.666 0 0 1-1.33 0V6.324c-.251.135-.528.254-.82.359-1.145.408-2.683.649-4.349.649s-3.203-.24-4.348-.65a6 6 0 0 1-.82-.358V10l.016.06a.5.5 0 0 0 .095.137c.112.123.305.267.6.415.516.26 1.254.483 2.15.628l.393.058.132.031a.666.666 0 0 1-.17 1.292l-.134-.004-.43-.062c-.987-.16-1.866-.416-2.538-.753q-.058-.03-.114-.063v3.678c0 .015.005.079.111.196.112.123.305.268.6.416.59.296 1.47.546 2.543.686a.666.666 0 0 1-.172 1.32c-1.162-.152-2.2-.432-2.968-.817-.383-.192-.728-.426-.986-.71-.262-.287-.458-.656-.458-1.091V4.583c0-.559.32-1.002.694-1.318.378-.32.887-.577 1.456-.78 1.145-.41 2.682-.65 4.348-.65m0 1.33c-1.555 0-2.934.226-3.9.571-.486.174-.833.365-1.045.544-.214.18-.223.286-.223.303 0 .016.008.121.223.303.212.179.559.371 1.045.545.966.345 2.345.57 3.9.57s2.935-.225 3.901-.57c.486-.174.833-.366 1.045-.545.215-.182.223-.287.223-.303s-.01-.122-.223-.303c-.212-.179-.559-.37-1.045-.544-.966-.345-2.346-.57-3.901-.571"></path></svg>`
    },
    {
        id: 'about',
        label: i18n.t('sidebar.about'),
        icon: `<svg class="sidebar-icon" width="24" height="24" viewBox="0 0 16 16" fill="currentColor" xmlns="http://www.w3.org/2000/svg"><path d="M8 7.333c.368 0 .667.299.667.667v2.667a.667.667 0 0 1-1.334 0V8c0-.368.299-.667.667-.667M8 4.667A.767.767 0 1 1 8 6.2a.767.767 0 0 1 0-1.533"></path><path fill-rule="evenodd" d="M8 1.333a6.667 6.667 0 1 1 0 13.334A6.667 6.667 0 0 1 8 1.333m0 1.334a5.333 5.333 0 1 0 0 10.666A5.333 5.333 0 0 0 8 2.667" clip-rule="evenodd"></path></svg>`
    }
];
}

function createSections() {
    const interfaceSection = new UISection();
    sections = {
        general: new GeneralSection(interfaceSection),
        transcription: new TranscriptionSection(),
        dictionary: new DictionarySection(),
        rewrite: new RewriteSection(),
        shortcuts: new ShortcutsSection(),
        ui: interfaceSection,
        backup: new BackupSection(),
        about: new AboutSection()
    };
}

// Initialize UI
function initializeUI() {
    // Create and render sidebar
    const sidebar = new Sidebar(getSidebarItems(), handleSectionChange);
    document.getElementById('sidebar-container').appendChild(sidebar.render());
    
    // Render all sections (initially hidden)
    const contentContainer = document.getElementById('content-container');
    const errorBanner = document.createElement('p');
    errorBanner.id = 'settings-save-error';
    errorBanner.className = 'settings-error';
    errorBanner.setAttribute('role', 'alert');
    errorBanner.hidden = true;
    contentContainer.append(errorBanner);
    Object.entries(sections).forEach(([id, section]) => {
        const sectionEl = section.render();
        sectionEl.style.display = id === currentSection ? 'block' : 'none';
        contentContainer.appendChild(sectionEl);
    });
    
    // Initialize sections after DOM insertion
    Object.entries(sections).forEach(([id, section]) => {
        if (section.initialize) {
            if (id === 'transcription') {
                section.initialize(sections.general, sections.dictionary);
            } else if (id === 'ui') {
                section.initialize(saveSettings); // Pass save function to UI
            } else {
                section.initialize();
            }
        }
    });
    
    setupEventListeners();
    setupBackupActions();
    updateFooterVisibility();
}

// Handle section navigation
function handleSectionChange(sectionId) {
    if (sectionId === currentSection) return;
    
    const currentEl = document.getElementById(`${currentSection}-section`);
    if (currentEl) currentEl.style.display = 'none';
    
    const newEl = document.getElementById(`${sectionId}-section`);
    if (newEl) newEl.style.display = 'block';
    
    currentSection = sectionId;
    updateFooterVisibility();
}

function updateFooterVisibility() {
    const footer = document.querySelector('.settings-footer');
    if (!footer) return;
    footer.style.display = currentSection === 'about' ? 'none' : 'flex';
}

function reportSettingsError(error) {
    const target = document.getElementById('settings-operation-status');
    if (target) target.textContent = String(error);
    const banner = document.getElementById('settings-save-error');
    if (banner) { banner.textContent = String(error); banner.hidden = false; }
    console.error('[Settings]', error);
}

function setupBackupActions() {
    document.addEventListener('credential-updated', refreshCredentials);
    window.__TAURI__.event.listen('credentials-changed', refreshCredentials);
    document.addEventListener('settings-backup-action', async event => {
        if (backupBusy) return;
        backupBusy = true;
        clearTimeout(saveTimeout);
        const content = document.getElementById('content-container');
        try {
            if (!await saveSettings()) throw new Error('Settings could not be saved. Please resolve the error before continuing.');
            content.inert = true;
            const result = await invoke(event.detail);
            if (result === false || result === null) return;
            document.getElementById('settings-operation-status').textContent = '';
            if (event.detail === 'import_settings' && document.body.classList.contains('onboarding-active')) {
                // Import completed setup on the backend. Destroy this setup
                // window so the next Settings open creates the normal view.
                await getCurrentWindow().close();
                return;
            }
            if (event.detail !== 'export_settings') {
                // Reset schedules setup for the next app launch, rather than
                // opening it as a side effect of refreshing Settings now.
                if (event.detail === 'reset_settings') sessionStorage.setItem('setup-after-reset', '1');
                // Rebuild labels and dropdowns too, including a changed UI language.
                window.location.reload();
            }
        } catch (error) {
            reportSettingsError(error);
        } finally {
            content.inert = false;
            backupBusy = false;
        }
    });
}

function refreshCredentials() {
    // Saving a key emits both a local and a backend event. Share the same read.
    if (credentialsRefresh) return credentialsRefresh;
    credentialsRefresh = readCredentials().finally(() => { credentialsRefresh = null; });
    return credentialsRefresh;
}

async function readCredentials() {
    try {
        const keys = await invoke('get_saved_api_keys');
        for (const section of [sections.transcription, sections.rewrite]) {
            for (const [provider, field] of Object.entries(section.apiKeyFields)) {
                field.setSaved(Boolean(keys[provider]), false);
                field.setStoredValue(keys[provider] || '');
            }
        }
    } catch (error) { reportSettingsError(error); }
}

function setupEventListeners() {
    const closeBtn = document.getElementById('close-settings-btn');
    closeBtn.addEventListener('click', async () => {
        const saved = document.body.classList.contains('onboarding-active')
            ? await onboardingController?.suspend()
            : await saveSettings();
        if (saved) await getCurrentWindow().close();
    });
    
    const openExternal = (url, errorMessage) => {
        if (window.__TAURI__?.core?.invoke) {
            window.__TAURI__.core.invoke('plugin:opener|open_url', { url })
                .catch((error) => console.error(errorMessage, error));
        }
    };
    const openHelp = () => openExternal('https://github.com/3choff/dictate/issues', 'Failed to open help link:');
    const openDonate = () => openExternal('https://ko-fi.com/3choff', 'Failed to open support link:');
    
    const updateNotice = document.getElementById('update-notice');
    const aboutUpdateNotice = document.getElementById('about-update-notice');
    const openReleasesPage = () => {
        const url = 'https://github.com/3choff/dictate/releases';
        openExternal(url, 'Failed to open releases link:');
    };
    
    if (updateNotice) {
        updateNotice.addEventListener('click', (e) => {
            e.preventDefault(); e.stopPropagation(); openReleasesPage();
        });
        updateNotice.addEventListener('pointerdown', (e) => { e.preventDefault(); e.stopPropagation(); });
    }

    if (aboutUpdateNotice) {
        aboutUpdateNotice.addEventListener('click', (e) => {
            e.preventDefault(); e.stopPropagation(); openReleasesPage();
        });
        aboutUpdateNotice.addEventListener('pointerdown', (e) => { e.preventDefault(); e.stopPropagation(); });
    }

    const aboutSourceButton = document.getElementById('about-source-code');
    if (aboutSourceButton) {
        aboutSourceButton.addEventListener('click', () => {
            openExternal('https://github.com/3choff/dictate', 'Failed to open source link:');
        });
    }

    const donateButton = document.getElementById('settings-donate');
    if (donateButton) donateButton.addEventListener('click', openDonate);

    const aboutDonateButton = document.getElementById('about-donate');
    if (aboutDonateButton) aboutDonateButton.addEventListener('click', openDonate);

    const aboutHelpButton = document.getElementById('about-help');
    if (aboutHelpButton) aboutHelpButton.addEventListener('click', openHelp);
    
    // Auto-save
    const debouncedSave = () => {
        clearTimeout(saveTimeout);
        saveTimeout = setTimeout(() => saveSettings(), 500);
    };
    
    document.addEventListener('change', (e) => {
        if (backupBusy || e.target.closest('.credential-field')) return;
        if (e.target.tagName === 'INPUT' || e.target.tagName === 'SELECT' || e.target.tagName === 'TEXTAREA') {
            // Compact mode toggle is handled separately by its own command
            if (e.target.id === 'compact-mode-enabled') return;
            debouncedSave();
        }
    });
    document.addEventListener('input', (e) => {
        if (backupBusy || e.target.closest('.credential-field')) return;
        if (e.target.tagName === 'INPUT' || e.target.tagName === 'TEXTAREA') {
            debouncedSave();
        }
    });
}

// Load settings from backend
async function loadSettings(loadedSettings) {
    if (isLoadingSettings) return;
    
    isLoadingSettings = true;
    try {
        const settings = loadedSettings || await invoke('get_settings');
        if (/Mac/i.test(navigator.platform)) {
            settings.autostart_enabled = await invoke('get_autostart_enabled').catch(error => {
                console.error('Failed to read login-item status:', error);
                return false;
            });
        }
        
        promptDictionary = settings.prompts || {};
        settingsLoadFailed = false;
        const normalizedSettings = {
            credentials: settings.credentials || {},
            provider: settings.api_service || 'groq',
            language: settings.transcription_language || 'multilingual',
            appLanguage: settings.app_language || 'en',
            rewriteProvider: settings.rewrite_provider || 'gemini-flash-lite',
            rewriteMode: settings.rewrite_mode || 'grammar_correction',
            customRewritePrompt: settings.custom_rewrite_prompt || '',
            insertionMode: settings.insertion_mode || 'typing',
            formatted: settings.text_formatted !== false,
            smartTranscriptionEnabled: settings.smart_transcription_enabled !== false,
            voiceCommandsEnabled: settings.voice_commands_enabled !== false,
            audioCuesEnabled: settings.audio_cues_enabled !== false,
            pushToTalkEnabled: settings.push_to_talk_enabled || false,
            darkModeEnabled: settings.dark_mode_enabled !== false,
            startHidden: settings.start_hidden || false,
            closeToTray: settings.close_to_tray !== false,
            showTranscriptOverlay: settings.show_transcript_overlay !== false,
            autostartEnabled: settings.autostart_enabled || false,
            compactMode: settings.compact_mode || false,
            visualizationStyle: settings.visualization_style || 'bars',
            keyboardShortcuts: {
                toggleRecording: settings.keyboard_shortcuts?.toggle_recording || 'Ctrl+Shift+D',
                rewrite: settings.keyboard_shortcuts?.rewrite || 'Ctrl+Shift+R',
                toggleView: settings.keyboard_shortcuts?.toggle_view || 'Ctrl+Shift+V',
                toggleSettings: settings.keyboard_shortcuts?.toggle_settings || 'Ctrl+Shift+S',
                toggleDebug: settings.keyboard_shortcuts?.toggle_debug || 'Ctrl+Shift+L',
                closeApp: settings.keyboard_shortcuts?.close_app || 'Ctrl+Shift+X'
            },
            customWords: settings.custom_words || [],
            dictionaryReplacements: settings.dictionary_replacements || [],
            wordCorrectionThreshold: settings.word_correction_threshold ?? 0.18,
            wordCorrectionEnabled: settings.word_correction_enabled ?? true,
            prompts: settings.prompts || {}
        };
        
        sections.transcription.loadValues(normalizedSettings);
        sections.dictionary.loadValues(normalizedSettings);
        sections.rewrite.loadValues(normalizedSettings);
        sections.general.loadValues(normalizedSettings);
        sections.shortcuts.loadValues(normalizedSettings);
        sections.ui.loadValues(normalizedSettings);
        const theme = normalizedSettings.darkModeEnabled ? 'dark' : 'light';
        document.documentElement.setAttribute('data-theme', theme);
        if (invoke) {
            await invoke('apply_theme', { theme });
        }
        
        console.log('[Settings] Loaded settings:', {
            provider: normalizedSettings.provider,
            rewriteProvider: normalizedSettings.rewriteProvider,
            hasGroqKey: !!normalizedSettings.credentials.groq,
            hasGeminiKey: !!normalizedSettings.credentials.gemini
        });
    } catch (error) {
        settingsLoadFailed = true;
        reportSettingsError(error);
    } finally {
        isLoadingSettings = false;
    }
}

// Save settings to backend
function saveSettings() {
    clearTimeout(saveTimeout);
    saveQueue = saveQueue.then(persistSettings, persistSettings);
    return saveQueue;
}

async function persistSettings() {
    if (settingsLoadFailed) return false;
    if (isLoadingSettings || !sections.ui) return true;
    
    isSavingSettings = true;
    try {
        const transcriptionValues = sections.transcription.getValues();
        const dictionaryValues = sections.dictionary.getValues();
        const rewriteValues = sections.rewrite.getValues();
        const generalValues = sections.general.getValues();
        const shortcutValues = sections.shortcuts.getValues();
        const uiValues = sections.ui.getValues();
        
        const settings = {
            prompts: promptDictionary,
            api_service: transcriptionValues.provider,
            transcription_language: transcriptionValues.language,
            app_language: uiValues.appLanguage,
            rewrite_provider: rewriteValues.rewriteProvider,
            rewrite_mode: rewriteValues.rewriteMode,
            custom_rewrite_prompt: rewriteValues.customRewritePrompt,
            insertion_mode: generalValues.insertionMode,
            text_formatted: generalValues.formatted,
            smart_transcription_enabled: generalValues.smartTranscriptionEnabled,
            voice_commands_enabled: generalValues.voiceCommandsEnabled,
            audio_cues_enabled: generalValues.audioCuesEnabled,
            push_to_talk_enabled: generalValues.pushToTalkEnabled,
            dark_mode_enabled: uiValues.darkModeEnabled,
            visualization_style: uiValues.visualizationStyle || 'bars',
            start_hidden: uiValues.startHidden,
            close_to_tray: uiValues.closeToTray,
            show_transcript_overlay: uiValues.showTranscriptOverlay ?? true,
            autostart_enabled: uiValues.autostartEnabled,
            keyboard_shortcuts: {
                toggle_recording: shortcutValues.keyboardShortcuts.toggleRecording,
                rewrite: shortcutValues.keyboardShortcuts.rewrite,
                toggle_view: shortcutValues.keyboardShortcuts.toggleView,
                toggle_settings: shortcutValues.keyboardShortcuts.toggleSettings,
                toggle_debug: shortcutValues.keyboardShortcuts.toggleDebug,
                close_app: shortcutValues.keyboardShortcuts.closeApp
            },
            custom_words: dictionaryValues.customWords || [],
            dictionary_replacements: dictionaryValues.dictionaryReplacements || [],
            word_correction_threshold: dictionaryValues.wordCorrectionThreshold ?? 0.18,
            word_correction_enabled: dictionaryValues.wordCorrectionEnabled ?? true
        };
        
        await invoke('save_settings', { settings });
        await invoke('reregister_shortcuts');
        const banner = document.getElementById('settings-save-error');
        if (banner) banner.hidden = true;
        
        console.log('[Settings] Saved:', {
            provider: settings.api_service,
            rewriteProvider: settings.rewrite_provider,
            closeToTray: settings.close_to_tray,
        });
    } catch (error) {
        reportSettingsError(error);
        return false;
    } finally {
        isSavingSettings = false;
    }
    return true;
}

// ... checkForUpdates, cmpSemver, createCustomSelect ...
async function checkForUpdates() {
    // ... same as before
    try {
        const versionLabel = document.getElementById('app-version');
        const updateNotice = document.getElementById('update-notice');
        const aboutVersion = document.getElementById('about-version');
        const aboutUpdateNotice = document.getElementById('about-update-notice');
        
        if (!versionLabel || !window.__TAURI__?.core?.invoke) return;
        
        const currentVersion = await invoke('get_app_version');
        if (currentVersion) {
            versionLabel.textContent = `v${currentVersion}`;
            if (aboutVersion) aboutVersion.textContent = `v${currentVersion}`;
        }
        
        // Ask backend for per-run cached latest tag
        const tag = await invoke('get_latest_release_tag');
        console.log('[Settings] Version check - Current:', currentVersion, 'Latest:', tag);
        
        if (tag && cmpSemver(tag, currentVersion) === 1) {
            console.log('[Settings] Update available, showing notice');
            if (updateNotice) updateNotice.style.display = 'inline';
            if (aboutUpdateNotice) aboutUpdateNotice.style.display = 'inline';
        } else {
            if (updateNotice) updateNotice.style.display = 'none';
            if (aboutUpdateNotice) aboutUpdateNotice.style.display = 'none';
        }
    } catch (error) {
        console.error('[Settings] Version check failed:', error);
        const updateNotice = document.getElementById('update-notice');
        if (updateNotice) updateNotice.style.display = 'none';
        const aboutVersion = document.getElementById('about-version');
        if (aboutVersion) {
            aboutVersion.textContent = '—';
        }
        const aboutUpdateNotice = document.getElementById('about-update-notice');
        if (aboutUpdateNotice) aboutUpdateNotice.style.display = 'none';
    }
}

function cmpSemver(a, b) {
    const aParts = a.replace(/^v/, '').split('.').map(Number);
    const bParts = b.replace(/^v/, '').split('.').map(Number);
    for (let i = 0; i < 3; i++) {
        if (aParts[i] > bParts[i]) return 1;
        if (aParts[i] < bParts[i]) return -1;
    }
    return 0;
}

// Global registry for all custom dropdowns
const customDropdowns = [];

// Dropdowns are portalled to body, above the native material. Cut the covered
// HTML content out of the inner frame so labels do not bleed through the glass.
const dropdownMaskProperties = ['mask-image', 'mask-size', 'mask-position', 'mask-repeat', 'mask-composite',
    '-webkit-mask-image', '-webkit-mask-size', '-webkit-mask-position', '-webkit-mask-repeat', '-webkit-mask-composite'];
function clearDropdownCutout() {
    const frame = document.querySelector('.settings-content-frame');
    if (frame) dropdownMaskProperties.forEach(property => frame.style.removeProperty(property));
}
function updateDropdownCutout(options) {
    clearDropdownCutout();
    if (!document.documentElement.classList.contains('macos-vibrancy') ||
        matchMedia('(prefers-reduced-transparency: reduce)').matches) return;
    const frame = document.querySelector('.settings-content-frame');
    if (!frame) return;
    const host = frame.getBoundingClientRect();
    const popup = options.getBoundingClientRect();
    const image = 'linear-gradient(#000, #000), linear-gradient(#000, #000)';
    const size = `100% 100%, ${popup.width}px ${popup.height}px`;
    const position = `0 0, ${popup.left - host.left}px ${popup.top - host.top}px`;
    for (const prefix of ['-webkit-', '']) {
        frame.style.setProperty(`${prefix}mask-image`, image);
        frame.style.setProperty(`${prefix}mask-size`, size);
        frame.style.setProperty(`${prefix}mask-position`, position);
        frame.style.setProperty(`${prefix}mask-repeat`, 'no-repeat');
        frame.style.setProperty(`${prefix}mask-composite`, prefix ? 'xor' : 'exclude');
    }
}

function createCustomSelect(selectElement) {
    const selectWrapper = document.createElement('div');
    selectWrapper.className = 'custom-select-wrapper';

    const trigger = document.createElement('div');
    trigger.className = 'custom-select-trigger';
    trigger.innerHTML = `<span></span><svg width="16" height="16" viewBox="0 0 16 16" fill="currentColor" xmlns="http://www.w3.org/2000/svg" class="icon-sm"><path d="M12.1338 5.94433C12.3919 5.77382 12.7434 5.80202 12.9707 6.02929C13.1979 6.25656 13.2261 6.60807 13.0556 6.8662L12.9707 6.9707L8.47067 11.4706C8.21097 11.7303 7.78896 11.7303 7.52926 11.4706L3.02926 6.9707L2.9443 6.8662C2.77379 6.60807 2.80199 6.25656 3.02926 6.02929C3.25653 5.80202 3.60804 5.77382 3.86617 5.94433L3.97067 6.02929L7.99996 10.0586L12.0293 6.02929L12.1338 5.94433Z"></path></svg>`;
    selectWrapper.appendChild(trigger);
    
    const options = document.createElement('div');
    options.className = 'custom-options';

    Array.from(selectElement.options).forEach(option => {
        const optionEl = document.createElement('div');
        optionEl.className = 'custom-option';
        optionEl.textContent = option.textContent;
        optionEl.dataset.value = option.value;
        options.appendChild(optionEl);
    });

    selectWrapper.appendChild(options);
    selectElement.parentNode.insertBefore(selectWrapper, selectElement);
    selectWrapper.appendChild(selectElement);
    selectElement.style.display = 'none';

    registerFieldShimmer(trigger);

    // Set initial text
    const selectedOption = selectElement.options[selectElement.selectedIndex];
    if (selectedOption) trigger.querySelector('span').textContent = selectedOption.textContent;

    // Dropdown instance object
    const dropdown = {
        trigger,
        options,
        selectWrapper,
        
        isOpen() {
            return options.classList.contains('open');
        },
        
        close() {
            if (!this.isOpen()) return;
            
            options.classList.remove('open');
            clearDropdownCutout();
            const gradientBorder = selectWrapper.closest('.focus-gradient-border');
            if (gradientBorder) {
                gradientBorder.classList.remove('active');
            }
            
            // Move options back to wrapper and reset styles
            if (options.parentElement === document.body) {
                selectWrapper.appendChild(options);
            }
            options.style.position = '';
            options.style.left = '';
            options.style.width = '';
            options.style.top = '';
            options.style.bottom = '';
            options.style.maxHeight = '';
            options.style.overflowY = '';
        },
        
        open() {
            // Close all other dropdowns first
            customDropdowns.forEach(d => {
                if (d !== this) d.close();
            });
            
            // Mark currently selected option
            const currentValue = selectElement.value;
            options.querySelectorAll('.custom-option').forEach(opt => {
                if (opt.dataset.value === currentValue) {
                    opt.classList.add('selected');
                } else {
                    opt.classList.remove('selected');
                }
            });
            
            options.classList.add('open');
            const gradientBorder = selectWrapper.closest('.focus-gradient-border');
            if (gradientBorder) {
                gradientBorder.classList.add('active');
            }

            const rect = trigger.getBoundingClientRect();
            const spaceBelow = window.innerHeight - rect.bottom;
            const spaceAbove = rect.top;
            const optionsHeight = options.scrollHeight;

            // Move options to body to escape stacking context
            document.body.appendChild(options);

            // Use fixed positioning
            options.style.position = 'fixed';
            options.style.left = rect.left + 'px';
            options.style.width = rect.width + 'px';

            // Position above or below based on available space
            if (optionsHeight > spaceBelow - 10 && spaceAbove > spaceBelow) {
                options.style.bottom = (window.innerHeight - rect.top + 2) + 'px';
                options.style.top = 'auto';
                if (optionsHeight > spaceAbove - 10) {
                    options.style.maxHeight = (spaceAbove - 10) + 'px';
                    options.style.overflowY = 'auto';
                }
            } else {
                options.style.top = (rect.bottom + 2) + 'px';
                options.style.bottom = 'auto';
                if (optionsHeight > spaceBelow - 10) {
                    options.style.maxHeight = (spaceBelow - 10) + 'px';
                    options.style.overflowY = 'auto';
                }
            }
            updateDropdownCutout(options);
        },
        
        toggle() {
            if (this.isOpen()) {
                this.close();
            } else {
                this.open();
            }
        },
        
        containsTarget(target) {
            return trigger.contains(target) || options.contains(target);
        }
    };

    // Register in global array
    customDropdowns.push(dropdown);

    // Event Listeners
    trigger.addEventListener('click', () => {
        if (!selectElement.disabled) {
            dropdown.toggle();
        }
    });

    options.addEventListener('click', (e) => {
        if (e.target.classList.contains('custom-option')) {
            selectElement.value = e.target.dataset.value;
            trigger.querySelector('span').textContent = e.target.textContent;
            dropdown.close();
            selectElement.dispatchEvent(new Event('change', { bubbles: true }));
        }
    });
}

// Single global document click listener for all dropdowns
document.addEventListener('click', (e) => {
    customDropdowns.forEach(dropdown => {
        if (dropdown.isOpen() && !dropdown.containsTarget(e.target)) {
            dropdown.close();
        }
    });
});

window.addEventListener('resize', () => customDropdowns.forEach(dropdown => dropdown.close()));
document.addEventListener('scroll', event => {
    customDropdowns.forEach(dropdown => {
        if (!dropdown.options.contains(event.target)) dropdown.close();
    });
}, true);
matchMedia('(prefers-reduced-transparency: reduce)').addEventListener('change', () => {
    customDropdowns.forEach(dropdown => { if (dropdown.isOpen()) updateDropdownCutout(dropdown.options); });
});

function initializeCustomSelects() {
    document.querySelectorAll('.custom-select').forEach(createCustomSelect);
}

// Initialize on page load
document.addEventListener('DOMContentLoaded', async () => {
    let settings;
    try {
        settings = await invoke('get_settings');
    } catch (error) {
        // Keep migration failures visible and retryable without saving defaults.
        const content = document.getElementById('content-container');
        const message = document.createElement('p');
        message.textContent = String(error);
        message.setAttribute('role', 'alert');
        const retry = document.createElement('button');
        retry.type = 'button';
        retry.className = 'settings-action-button';
        retry.textContent = 'Retry secure storage';
        retry.addEventListener('click', () => window.location.reload());
        content.replaceChildren(message, retry);
        document.getElementById('close-settings-btn').addEventListener('click', () => getCurrentWindow().close());
        document.documentElement.classList.remove('window-initializing');
        settingsPresentationReady = true;
        scheduleSettingsSize();
        return;
    }

    // Initialize i18n
    await i18n.init(settings.app_language);
    
    // Create UI sections (using i18n)
    createSections();
    
    initializeUI();
    if (/Mac/i.test(navigator.platform)) {
        window.addEventListener('focus', async () => {
            try {
                const enabled = await invoke('get_autostart_enabled');
                sections.ui.autostartToggle.setValue(enabled);
            } catch (error) {
                console.error('Failed to refresh login-item status:', error);
            }
        });
    }
    await loadSettings(settings);
    initializeCustomSelects();
    await document.fonts.ready;
    document.body.getBoundingClientRect();
    document.documentElement.classList.remove("window-initializing");
    settingsPresentationReady = true;
    try { onboardingController = await createOnboarding({ invoke, saveSettings, sections }); }
    catch (error) { reportSettingsError(error); }
    scheduleSettingsSize();
    // Provider and language choices can change which fields are displayed.
    document.addEventListener('change', scheduleSettingsSize);
    window.addEventListener('resize', scheduleSettingsSize);
    await checkForUpdates();
    scheduleSettingsSize();
    
    // Listen for toggle-view events (from keyboard shortcut) to sync compact mode toggle
    const { listen } = window.__TAURI__?.event || {};
    if (listen && sections.ui) {
        listen('toggle-view', async () => {
            // Small delay to ensure main window has saved the setting
            await new Promise(r => setTimeout(r, 100));
            // Fetch the new compact mode state and update toggle
            try {
                const newSettings = await invoke('get_settings');
                sections.ui.compactModeToggle.setValue(newSettings.compact_mode || false);
            } catch (e) {
                console.error('Failed to sync compact mode toggle:', e);
            }
        });
    }
});
