import { createSettingsOpening } from './opening.js';
import { Sidebar } from './components/sidebar.js';
import { TranscriptionSection } from './sections/transcription.js';
import { RewriteSection } from './sections/rewrite.js';
import { GeneralSection } from './sections/general.js';
import { ShortcutsSection } from './sections/shortcuts.js';
import { UISection } from './sections/ui.js';
import { AboutSection } from './sections/about.js';
import { i18n } from '../shared/i18n.js';

const { invoke } = window.__TAURI__?.core || {};
const { getCurrentWindow } = window.__TAURI__?.window || {};
const settingsOpening = createSettingsOpening(invoke);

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

let settingsPresentationReady = false;
let settingsSizeTimer;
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
        const needsPresentation = await invoke('update_settings_size', {
            width: Math.ceil(document.body.getBoundingClientRect().width), height: height + 20,
        });
        if (needsPresentation) await settingsOpening.present();
        else await settingsOpening.refresh();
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
        icon: `<svg class="sidebar-icon" width="24" height="24" viewBox="0 0 20 20" fill="none" xmlns="http://www.w3.org/2000/svg">
            <path d="M9.94073 1.34948C10.7047 0.902375 11.6503 0.90248 12.4143 1.34948C12.706 1.52022 12.9687 1.79124 13.3104 2.1329C13.652 2.47454 13.9231 2.73727 14.0938 3.029C14.5408 3.79301 14.5409 4.73862 14.0938 5.50257C13.9231 5.79422 13.652 6.0571 13.3104 6.39867L6.65929 13.0498C6.28065 13.4284 6.00692 13.7108 5.6654 13.9097C5.32388 14.1085 4.94312 14.2074 4.42702 14.3498L3.24391 14.6762C2.77524 14.8054 2.34535 14.9263 2.00128 14.9685C1.65193 15.0112 1.17961 15.0014 0.810733 14.6326C0.44189 14.2637 0.432076 13.7914 0.474829 13.442C0.517004 13.098 0.63787 12.668 0.767151 12.1994L1.09349 11.0163C1.23585 10.5002 1.33478 10.1194 1.53356 9.77791C1.73246 9.43639 2.01487 9.16266 2.39352 8.78402L9.04463 2.1329C9.38622 1.79132 9.64908 1.52023 9.94073 1.34948ZM15.5427 14.8399H7.5522L8.96704 13.425H15.5427V14.8399ZM3.39379 9.78429C2.96497 10.2131 2.84241 10.3437 2.75706 10.4901C2.6718 10.6366 2.61858 10.8079 2.4573 11.3926L2.13096 12.5757C2.0018 13.0439 1.92191 13.3419 1.8886 13.5536C2.10038 13.5204 2.39869 13.4417 2.86761 13.3123L4.05072 12.986C4.63541 12.8247 4.80666 12.7715 4.9532 12.6862C5.09965 12.6009 5.23019 12.4783 5.65902 12.0495L10.721 6.9865L8.45574 4.72128L3.39379 9.78429ZM11.7 2.57085C11.3774 2.38205 10.9777 2.38205 10.6551 2.57085C10.5602 2.62653 10.4487 2.72937 10.0449 3.13317L9.45601 3.72101L11.7212 5.98623L12.3101 5.3984C12.7139 4.99464 12.8168 4.88314 12.8725 4.78825C13.0612 4.46567 13.0612 4.06592 12.8725 3.74333C12.8168 3.64834 12.7145 3.53758 12.3101 3.13317C11.9057 2.72869 11.795 2.62647 11.7 2.57085Z" fill="currentColor"></path>
        </svg>`
    },
    {
        id: 'rewrite',
        label: i18n.t('sidebar.rewrite'),
        icon: `<svg class="sidebar-icon" width="24" height="24" viewBox="0 0 20 20" fill="none" xmlns="http://www.w3.org/2000/svg">
            <path d="M16.3206 1.36075C16.2973 1.15542 16.1237 1.00021 15.9171 1C15.7104 0.999789 15.5365 1.15464 15.5128 1.35993C15.365 2.64161 14.6416 3.36501 13.3599 3.51284C13.1546 3.53652 12.9998 3.71044 13 3.91708C13.0002 4.12373 13.1554 4.29733 13.3608 4.32059C14.6243 4.4637 15.3978 5.18014 15.5118 6.4628C15.5304 6.67271 15.7064 6.83357 15.9171 6.83333C16.1279 6.8331 16.3035 6.67184 16.3217 6.46189C16.4311 5.19736 17.1974 4.43112 18.4619 4.32166C18.6718 4.30348 18.8331 4.12787 18.8333 3.91712C18.8336 3.70638 18.6727 3.5304 18.4628 3.51176C17.1801 3.39782 16.4637 2.62425 16.3206 1.36075Z" fill="currentColor"></path>
            <path d="M9.50016 3C9.53056 7.05405 12.9459 10.4786 17 10.4999C12.9459 10.4999 9.53056 13.9459 9.50016 18C9.46975 13.9459 6.05405 10.4999 2 10.4999C6.05405 10.4999 9.46975 7.05405 9.50016 3Z" stroke="currentColor" stroke-width="1.33" stroke-linejoin="round"></path>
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
        label: i18n.t('sidebar.ui'),
        icon: `<svg class="sidebar-icon" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><g id="SVGRepo_bgCarrier" stroke-width="0"></g><g id="SVGRepo_tracerCarrier" stroke-linecap="round" stroke-linejoin="round"></g><g id="SVGRepo_iconCarrier"> <path d="M3.77 15.56L7.23 19.02C9.66 21.45 10.49 21.41 12.89 19.02L18.46 13.45C20.4 11.51 20.89 10.22 18.46 7.78996L15 4.32996C12.41 1.73996 11.28 2.38996 9.34 4.32996L3.77 9.89996C1.38 12.3 1.18 12.97 3.77 15.56Z" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"></path> <path d="M19.2 16.79L18.54 17.88C17.61 19.43 18.33 20.7 20.14 20.7C21.95 20.7 22.67 19.43 21.74 17.88L21.08 16.79C20.56 15.93 19.71 15.93 19.2 16.79Z" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"></path> <path d="M2 12.2401C7.56 10.7301 13.42 10.6801 19 12.1101L19.5 12.2401" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"></path> </g></svg>`
    },
    {
        id: 'about',
        label: i18n.t('sidebar.about'),
        icon: `<svg class="sidebar-icon" width="24" height="24" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
            <circle cx="12" cy="12" r="10" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"></circle>
            <line x1="12" y1="8" x2="12" y2="12" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"></line>
            <line x1="12" y1="16" x2="12.01" y2="16" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"></line>
        </svg>`
    }
];
}

function createSections() {
    sections = {
        general: new GeneralSection(),
        transcription: new TranscriptionSection(),
        rewrite: new RewriteSection(),
        shortcuts: new ShortcutsSection(),
        ui: new UISection(),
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
                section.initialize(sections.general);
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
            if (event.detail !== 'export_settings') {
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

async function refreshCredentials() {
    try {
        const saved = await invoke('credential_status');
        for (const section of [sections.transcription, sections.rewrite]) {
            for (const [provider, field] of Object.entries(section.apiKeyFields)) {
                field.setSaved(Boolean(saved[provider]), false);
            }
        }
    } catch (error) { reportSettingsError(error); }
}

function setupEventListeners() {
    const closeBtn = document.getElementById('close-settings-btn');
    closeBtn.addEventListener('click', async () => {
        if (await saveSettings()) getCurrentWindow().close();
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
            rewriteProvider: settings.rewrite_provider || 'groq',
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
            wordCorrectionThreshold: settings.word_correction_threshold ?? 0.18,
            wordCorrectionEnabled: settings.word_correction_enabled ?? true,
            prompts: settings.prompts || {}
        };
        
        sections.transcription.loadValues(normalizedSettings);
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
            custom_words: transcriptionValues.customWords || [],
            word_correction_threshold: transcriptionValues.wordCorrectionThreshold ?? 0.18,
            word_correction_enabled: transcriptionValues.wordCorrectionEnabled ?? true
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
