// Import frontend modules
import { AudioVisualizer } from './audio/audio-visualizer.js';
import { animateCompactSurface } from './compact-spring.js';
import { AudioCaptureManager } from './audio/audio-capture.js';
import { createProvider } from './providers/provider-factory.js';

import { RecordingSession } from './recording-session.js';
import { PRESET_PROMPTS } from '../shared/prompts.js';
import { i18n } from '../shared/i18n.js';

// Check if Tauri APIs are available
if (!window.__TAURI__) {
    console.error('Tauri APIs not found!');
    document.getElementById('status').textContent = 'Tauri APIs not loaded';
}

const { invoke } = window.__TAURI__?.core || {};
const { listen } = window.__TAURI__?.event || {};
const { getCurrentWindow } = window.__TAURI__?.window || {};

listen('live-composition-warning', event => {
    const { owner, message } = event.payload;
    if (currentSession?.compositionOwner === owner) showErrorOverlay(message);
});

listen('live-composition-error', async event => {
    const { owner, operation, message } = event.payload;
    if (currentSession && currentSession.compositionOwner !== owner) return;
    console.error('[Live composition] %s failed: %s', operation, message);
    showErrorOverlay(message);
    if (isRecording && currentSession?.compositionOwner === owner) {
        await stopRecording('live composition ' + operation + ' failed');
    }
});

listen('gemini-dictation-warning', event => {
    showErrorOverlay(String(event.payload), 5000);
});

let isRecording = false;
let recordingStartId = 0;

// Unified audio capture manager
const audioCaptureManager = new AudioCaptureManager();
let micReleaseTimer = null;
const MIC_RELEASE_DELAY_MS = 8000; // release mic after stopping to speed up re-starts
let ignoreNextMicClick = false; // suppress click after pointerdown-start
let ignoreNextSettingsClick = false;
let ignoreNextRewriteClick = false;

// Active recording session (unified lifecycle management)
let currentSession = null;
// Audio can be released before the provider finishes inserting text.
let finalizing = null;

// Track if window was auto-shown for dictation (to auto-hide on stop)
let windowAutoShownForDictation = false;

const micButton = document.getElementById('micButton');
const settingsBtn = document.getElementById('settingsBtn');
const rewriteBtn = document.getElementById('rewriteBtn');
const closeBtnTop = document.getElementById('close-btn-top');
const closeBtnCompact = document.getElementById('close-btn-compact');
const visualizerContainer = document.getElementById('audioVisualizer');
const micWrapper = document.querySelector('.mic-button-wrapper');
const mainContainer = document.querySelector('.container');

function setMicrophoneHovered(hovered) {
    micWrapper?.classList.toggle('microphone-hover', hovered);
    if (!hovered) micWrapper?.classList.remove('shimmer-reset');
}

micWrapper?.addEventListener('pointerenter', () => setMicrophoneHovered(true));
micWrapper?.addEventListener('pointerleave', () => setMicrophoneHovered(false));


if (/Mac/i.test(navigator.platform)) {
    document.documentElement.classList.add('macos-vibrancy');
    let previousMaterialBounds = '';
    let materialUpdatePending = false;
    const syncMaterial = () => {
        const compact = document.body.classList.contains('compact-mode');
        const surface = compact ? document.querySelector('.compact-handle') : mainContainer;
        const rect = surface?.getBoundingClientRect();
        if (rect && rect.width > 0 && rect.height > 0 && !materialUpdatePending) {
            const bounds = { x: rect.x, y: rect.y, width: rect.width, height: rect.height,
                radius: compact ? Math.min(30, rect.height / 2) : 14 };
            const signature = JSON.stringify(bounds);
            if (signature !== previousMaterialBounds) {
                materialUpdatePending = true;
                invoke('update_main_material_bounds', bounds).then(() => {
                    previousMaterialBounds = signature;
                }).catch(error => console.warn('Failed to update main material:', error))
                    .finally(() => { materialUpdatePending = false; });
            }
        }
        requestAnimationFrame(syncMaterial);
    };
    requestAnimationFrame(syncMaterial);
}
const compactHandle = document.querySelector('.compact-handle');
animateCompactSurface(compactHandle, document.querySelector('.main-content'));
const status = { textContent: '' }; // Dummy status object since we don't have a status element

let compactGesture = null;
let suppressCompactClick = false;

// Compact controls decide between a click and a drag before acting.
mainContainer?.addEventListener('pointerdown', event => {
    if (!isCompactMode()) return;
    suppressCompactClick = false;
    if (event.button !== 0 || !event.isPrimary ||
        event.target.closest('.icon-button, .close-button') ||
        document.body.classList.contains('compact-idle')) return;

    const bounds = mainContainer.getBoundingClientRect();
    if (Math.abs(event.clientX - (bounds.left + bounds.width / 2)) > 72.5 ||
        Math.abs(event.clientY - (bounds.top + bounds.height / 2)) > 17.5) return;

    event.preventDefault();
    event.stopImmediatePropagation();
    ignoreNextMicClick = false;
    suppressCompactClick = true;
    compactGesture = {
        pointerId: event.pointerId, x: event.clientX, y: event.clientY,
        recording: isRecording
    };
    mainContainer.setPointerCapture(event.pointerId);
}, true);

mainContainer?.addEventListener('pointermove', event => {
    const gesture = compactGesture;
    if (!gesture || event.pointerId !== gesture.pointerId ||
        Math.hypot(event.clientX - gesture.x, event.clientY - gesture.y) < 5) return;

    compactGesture = null;
    mainContainer.releasePointerCapture(event.pointerId);
    getCurrentWindow?.().startDragging().catch(error => {
        console.error('Failed to drag compact window:', error);
    });
});

mainContainer?.addEventListener('pointerup', event => {
    const gesture = compactGesture;
    if (!gesture || event.pointerId !== gesture.pointerId) return;
    compactGesture = null;
    if (mainContainer.hasPointerCapture(event.pointerId)) {
        mainContainer.releasePointerCapture(event.pointerId);
    }
    event.preventDefault();
    event.stopImmediatePropagation();
    if (isCompactMode() && gesture.recording === isRecording) {
        toggleRecording();
    }
}, true);

mainContainer?.addEventListener('pointercancel', () => { compactGesture = null; });
mainContainer?.addEventListener('lostpointercapture', () => { compactGesture = null; });
mainContainer?.addEventListener('click', event => {
    if (!suppressCompactClick) return;
    suppressCompactClick = false;
    event.preventDefault();
    event.stopImmediatePropagation();
}, true);

// Drag unused window space manually so interactive controls retain WebView2's
// normal hover cursor and pointer handling.
mainContainer?.addEventListener('pointerdown', (event) => {
    if (event.button !== 0 || event.target.closest('.icon-button, .mic-button, .close-button')) {
        return;
    }

    // With a fixed compact window, keep its invisible surrounding area inert
    // while idle: only the visible handle can begin a drag.
    if (document.body.classList.contains('compact-idle') && !event.target.closest('.compact-handle')) {
        return;
    }

    // The open compact pill uses the click-versus-drag handler above.
    if (isCompactMode() && !document.body.classList.contains('compact-idle')) {
        return;
    }

    getCurrentWindow?.().startDragging().catch((error) => {
        console.error('Failed to start window dragging:', error);
    });
});


// API key and insertion mode will be loaded from settings
let GROQ_API_KEY = '';
let SAMBANOVA_API_KEY = '';
let FIREWORKS_API_KEY = '';
let GEMINI_API_KEY = '';
let MISTRAL_API_KEY = '';
let DEEPGRAM_API_KEY = '';
let CARTESIA_API_KEY = '';
let ELEVENLABS_API_KEY = '';
let INCEPTION_API_KEY = '';
let CRISPERWHISPER_API_KEY = '';
let API_SERVICE = 'groq';
let SMART_TRANSCRIPTION_ENABLED = true;

// Frontend visualizer instance
let visualizer = null;

let INSERTION_MODE = 'typing';
let LANGUAGE = 'multilingual';
let TEXT_FORMATTED = true;
let VOICE_COMMANDS_ENABLED = true;
let AUDIO_CUES_ENABLED = true;
let PUSH_TO_TALK_ENABLED = false;
let REWRITE_MODE = 'grammar_correction';
let REWRITE_PROVIDER = 'groq';
let CUSTOM_REWRITE_PROMPT = '';
let SHOW_TRANSCRIPT_OVERLAY = true;

// Audio cues (loaded at startup)
let beepSound = null;
let clackSound = null;
let startCueFinished = Promise.resolve();

function loadAudioCues() {
    if (/Mac/i.test(navigator.platform)) return;
    try {
        // main/index.html -> assets are at ../assets/
        beepSound = new Audio('../assets/audio/beep.mp3');
        clackSound = new Audio('../assets/audio/clack.mp3');

        // Preload and basic error logging
        if (beepSound) {
            beepSound.addEventListener('error', (e) => console.error('[AUDIO] beep load/play error', e));
            try { beepSound.load(); } catch (_) {}
        }
        if (clackSound) {
            clackSound.addEventListener('error', (e) => console.error('[AUDIO] clack load/play error', e));
            try { clackSound.load(); } catch (_) {}
        }
    } catch (e) {
        console.error('[AUDIO] Failed to initialize audio cues:', e);
    }
}

function playBeep() {
    startCueFinished = Promise.resolve();
    if (!AUDIO_CUES_ENABLED) return;

    if (/Mac/i.test(navigator.platform)) {
        startCueFinished = invoke('play_audio_cue', { cue: 'start' })
            .then(duration => new Promise(resolve => setTimeout(resolve, duration)))
            .catch(error => console.warn('Start cue failed:', error));
        return;
    }
    try {
        if (beepSound) {
            try { beepSound.currentTime = 0; } catch (_) {}
            beepSound.play().catch(() => {});
        }
    } catch (_) {}
}

function playClack() {
    if (!AUDIO_CUES_ENABLED) return;
    if (/Mac/i.test(navigator.platform)) {
        invoke('play_audio_cue', { cue: 'stop' }).catch(error => console.warn('Stop cue failed:', error));
        return;
    }
    try {
        if (clackSound) {
            try { clackSound.currentTime = 0; } catch (_) {}
            clackSound.play().catch(() => {});
        }
    } catch (_) {}
}

// Audio processing helper functions (exported for providers)
const audioHelpers = {
    dbfsFromRms(rms) {
        if (rms <= 1e-9) return -120;
        return 20 * Math.log10(rms);
    },
    
    mixToMonoFloat32(audioBuffer) {
        const ch = audioBuffer.numberOfChannels;
        if (ch === 1) {
            return audioBuffer.getChannelData(0);
        }
        const len = audioBuffer.length;
        const out = new Float32Array(len);
        for (let c = 0; c < ch; c++) {
            const data = audioBuffer.getChannelData(c);
            for (let i = 0; i < len; i++) out[i] += data[i];
        }
        for (let i = 0; i < len; i++) out[i] /= ch;
        return out;
    },
    
    downsampleTo16kInt16(float32Mono, inputSampleRate) {
        const targetRate = 16000;
        const ratio = inputSampleRate / targetRate;
        const newLength = Math.floor(float32Mono.length / ratio);
        const out = new Int16Array(newLength);
        let iOut = 0;
        for (let i = 0; i < newLength; i++) {
            const start = Math.floor(i * ratio);
            const end = Math.floor((i + 1) * ratio);
            let sum = 0;
            let count = 0;
            for (let j = start; j < end && j < float32Mono.length; j++) {
                sum += float32Mono[j];
                count++;
            }
            const sample = count ? sum / count : float32Mono[Math.min(start, float32Mono.length - 1)];
            const s = Math.max(-1, Math.min(1, sample));
            out[iOut++] = s < 0 ? s * 0x8000 : s * 0x7fff;
        }
        return out;
    },
    
    encodeWav16kMono(int16Samples) {
        const numSamples = int16Samples.length;
        const headerSize = 44;
        const dataSize = numSamples * 2;
        const buffer = new ArrayBuffer(headerSize + dataSize);
        const view = new DataView(buffer);
        const writeString = (offset, str) => {
            for (let i = 0; i < str.length; i++) view.setUint8(offset + i, str.charCodeAt(i));
        };
        writeString(0, 'RIFF');
        view.setUint32(4, 36 + dataSize, true);
        writeString(8, 'WAVE');
        writeString(12, 'fmt ');
        view.setUint32(16, 16, true);
        view.setUint16(20, 1, true);
        view.setUint16(22, 1, true);
        view.setUint32(24, 16000, true);
        view.setUint32(28, 16000 * 2, true);
        view.setUint16(32, 2, true);
        view.setUint16(34, 16, true);
        writeString(36, 'data');
        view.setUint32(40, dataSize, true);
        let off = 44;
        for (let i = 0; i < numSamples; i++, off += 2) view.setInt16(off, int16Samples[i], true);
        return new Uint8Array(buffer);
    }
};

function dbfsFromRms(rms) {
    return audioHelpers.dbfsFromRms(rms);
}

function mixToMonoFloat32(audioBuffer) {
    const ch = audioBuffer.numberOfChannels;
    if (ch === 1) {
        return audioBuffer.getChannelData(0);
    }
    const len = audioBuffer.length;
    const out = new Float32Array(len);
    for (let c = 0; c < ch; c++) {
        const data = audioBuffer.getChannelData(c);
        for (let i = 0; i < len; i++) out[i] += data[i];
    }
    for (let i = 0; i < len; i++) out[i] /= ch;
    return out;
}

function downsampleTo16kInt16(float32Mono, inputSampleRate) {
    const targetRate = 16000;
    const ratio = inputSampleRate / targetRate;
    const newLength = Math.floor(float32Mono.length / ratio);
    const out = new Int16Array(newLength);
    let iOut = 0;
    for (let i = 0; i < newLength; i++) {
        const start = Math.floor(i * ratio);
        const end = Math.floor((i + 1) * ratio);
        let sum = 0;
        let count = 0;
        for (let j = start; j < end && j < float32Mono.length; j++) {
            sum += float32Mono[j];
            count++;
        }
        const sample = count ? sum / count : float32Mono[Math.min(start, float32Mono.length - 1)];
        const s = Math.max(-1, Math.min(1, sample));
        out[iOut++] = s < 0 ? s * 0x8000 : s * 0x7fff;
    }
    return out;
}

function encodeWav16kMono(int16Samples) {
    const numSamples = int16Samples.length;
    const headerSize = 44;
    const dataSize = numSamples * 2;
    const buffer = new ArrayBuffer(headerSize + dataSize);
    const view = new DataView(buffer);
    const writeString = (offset, str) => {
        for (let i = 0; i < str.length; i++) view.setUint8(offset + i, str.charCodeAt(i));
    };
    writeString(0, 'RIFF');
    view.setUint32(4, 36 + dataSize, true);
    writeString(8, 'WAVE');
    writeString(12, 'fmt ');
    view.setUint32(16, 16, true);
    view.setUint16(20, 1, true);
    view.setUint16(22, 1, true);
    view.setUint32(24, 16000, true);
    view.setUint32(28, 16000 * 2, true);
    view.setUint16(32, 2, true);
    view.setUint16(34, 16, true);
    writeString(36, 'data');
    view.setUint32(40, dataSize, true);
    let off = 44;
    for (let i = 0; i < numSamples; i++, off += 2) view.setInt16(off, int16Samples[i], true);
    return new Uint8Array(buffer);
}

// Guard to prevent duplicate loads
let isLoadingSettings = false;

// Load API key from settings and restore compact mode
async function loadSettings() {
    if (isLoadingSettings) {
        console.log('[Settings] Skipping duplicate load (already in progress)');
        return;
    }
    
    isLoadingSettings = true;
    try {
        const settings = await invoke('get_settings');
        // Initialize i18n
        await i18n.init(settings.app_language);

        GROQ_API_KEY = settings.groq_api_key || '';
        SAMBANOVA_API_KEY = settings.sambanova_api_key || '';
        FIREWORKS_API_KEY = settings.fireworks_api_key || '';
        GEMINI_API_KEY = settings.gemini_api_key || '';
        MISTRAL_API_KEY = settings.mistral_api_key || '';
        DEEPGRAM_API_KEY = settings.deepgram_api_key || '';
        CARTESIA_API_KEY = settings.cartesia_api_key || '';
        ELEVENLABS_API_KEY = settings.elevenlabs_api_key || '';
        INCEPTION_API_KEY = settings.inception_api_key || '';
        CRISPERWHISPER_API_KEY = settings.crisperwhisper_api_key || '';
        API_SERVICE = settings.api_service || 'groq';
        INSERTION_MODE = settings.insertion_mode || 'typing';
        if (INSERTION_MODE === 'live_composition' && !/Mac/i.test(navigator.platform)) INSERTION_MODE = 'typing';
        LANGUAGE = (settings.transcription_language || 'multilingual');
        TEXT_FORMATTED = (settings.text_formatted !== false);  // Default true
        SMART_TRANSCRIPTION_ENABLED = (settings.smart_transcription_enabled !== false); // Default true
        VOICE_COMMANDS_ENABLED = (settings.voice_commands_enabled !== false);  // Default true
        AUDIO_CUES_ENABLED = (settings.audio_cues_enabled !== false);  // Default true
        PUSH_TO_TALK_ENABLED = (settings.push_to_talk_enabled === true);  // Default false
        REWRITE_MODE = settings.rewrite_mode || 'grammar_correction';
        REWRITE_PROVIDER = settings.rewrite_provider || 'groq';
        CUSTOM_REWRITE_PROMPT = settings.custom_rewrite_prompt || '';
        const overlayWasEnabled = SHOW_TRANSCRIPT_OVERLAY;
        // Keep the saved preference intact while native marked text is in use.
        SHOW_TRANSCRIPT_OVERLAY = settings.show_transcript_overlay !== false
            && INSERTION_MODE !== 'live_composition';
        if (overlayWasEnabled && !SHOW_TRANSCRIPT_OVERLAY) {
            ++overlayPositionRevision;
            needsOverlayReposition = false;
            await invoke('close_transcript_overlay').catch(() => {});
        }
        
        console.log(`[Settings] Loaded: provider=${API_SERVICE} lang=${LANGUAGE} formatted=${TEXT_FORMATTED} voiceCmds=${VOICE_COMMANDS_ENABLED} audioCues=${AUDIO_CUES_ENABLED} pushToTalk=${PUSH_TO_TALK_ENABLED} rewriteMode=${REWRITE_MODE} groqKeySet=${Boolean(GROQ_API_KEY)} sambaKeySet=${Boolean(SAMBANOVA_API_KEY)} fireworksKeySet=${Boolean(FIREWORKS_API_KEY)} geminiKeySet=${Boolean(GEMINI_API_KEY)} mistralKeySet=${Boolean(MISTRAL_API_KEY)} deepgramKeySet=${Boolean(DEEPGRAM_API_KEY)} cartesiaKeySet=${Boolean(CARTESIA_API_KEY)}`);
        
        // Restore/sync compact mode state (without animation when loading from settings)
        const isCurrentlyCompact = document.body.classList.contains('compact-mode');
        if (settings.compact_mode && !isCurrentlyCompact) {
            document.body.classList.add('compact-mode', COMPACT_IDLE_CLASS);
        } else if (!settings.compact_mode && isCurrentlyCompact) {
            document.body.classList.remove('compact-mode', COMPACT_IDLE_CLASS);
        }
        
        // Apply theme
        const theme = (settings.dark_mode_enabled !== false) ? 'dark' : 'light';
        document.documentElement.setAttribute('data-theme', theme);
        if (!visualizer) {
            visualizer = new AudioVisualizer(visualizerContainer?.querySelectorAll('.bar') || []);
        }
        visualizer.setStyle(settings.visualization_style || 'bars');
    } catch (error) {
        console.error('Failed to load settings:', error);
    } finally {
        isLoadingSettings = false;
    }
}

// Toggle settings window on pointerdown for faster response
settingsBtn.addEventListener('pointerdown', async (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    ignoreNextSettingsClick = true;
    try {
        await invoke('open_settings_window');
    } catch (error) {
        console.error('Failed to open settings:', error);
    }
});
settingsBtn.addEventListener('pointercancel', () => { ignoreNextSettingsClick = false; });
settingsBtn.addEventListener('click', async (e) => {
    if (ignoreNextSettingsClick) {
        e.preventDefault();
        e.stopPropagation();
        ignoreNextSettingsClick = false;
        return;
    }
    e.preventDefault();
    e.stopPropagation();
    try {
        await invoke('open_settings_window');
    } catch (error) {
        console.error('Failed to open settings:', error);
    }
});

// Close button handlers - exit on click (not pointerdown)
const handleCloseClick = async (e) => {
    e.preventDefault();
    e.stopPropagation();
    try {
        await getCurrentWindow().close();
    } catch (error) {
        console.error('Failed to close window:', error);
    }
};

// Attach to both close buttons
if (closeBtnTop) {
    closeBtnTop.addEventListener('click', handleCloseClick);
}
if (closeBtnCompact) {
    closeBtnCompact.addEventListener('click', handleCloseClick);
}

// Instant pressed-state feedback for all buttons
for (const el of [micButton, settingsBtn, rewriteBtn]) {
    if (!el) continue;
    el.addEventListener('pointerdown', (e) => {
        if (e.button === 0) el.classList.add('pressed');
    });
    el.addEventListener('pointerup', () => el.classList.remove('pressed'));
    el.addEventListener('pointercancel', () => el.classList.remove('pressed'));
    el.addEventListener('mouseleave', () => el.classList.remove('pressed'));
}

// Start/stop on pointerdown for faster response
micButton.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    ignoreNextMicClick = true; // prevent the synthesized click from toggling again
    if (!isRecording) {
        if (currentSession) return;
        // Play start cue
        playBeep();
        // Immediate visual response
        isRecording = true;
        micButton.classList.add('recording');
        visualizerContainer?.classList.add('active');
        status.textContent = i18n.t('main.starting');
        // Start asynchronously and revert if it fails
        startRecording().catch((err) => {
            console.error('Error starting recording:', err);
            isRecording = false;
            micButton.classList.remove('recording');
            visualizerContainer?.classList.remove('active');
            status.textContent = i18n.t('main.micAccessDenied');
        });
    } else {
        // Play stop cue
        playClack();
        // Immediate visual response for stopping
        stopRecording();
    }
});

// In case of pointer cancellation, allow next click
micButton.addEventListener('pointercancel', () => { ignoreNextMicClick = false; });

// Fallback click handler (suppressed after pointerdown)
micButton.addEventListener('click', (e) => {
    if (ignoreNextMicClick) {
        e.preventDefault();
        e.stopPropagation();
        ignoreNextMicClick = false;
        return;
    }
    e.preventDefault();
    e.stopPropagation();
    if (!isRecording) {
        if (currentSession) return;
        // Play start cue
        playBeep();
        // Immediate visual response
        isRecording = true;
        micButton.classList.add('recording');
        visualizerContainer?.classList.add('active');
        status.textContent = i18n.t('main.starting');
        // Start asynchronously and revert if it fails
        startRecording().catch((err) => {
            console.error('Error starting recording:', err);
            isRecording = false;
            micButton.classList.remove('recording');
            visualizerContainer?.classList.remove('active');
            status.textContent = i18n.t('main.micAccessDenied');
        });
    } else {
        // Play stop cue
        playClack();
        // Immediate visual response for stopping
        stopRecording();
    }
});

// Listen for global shortcuts with debounce to prevent double-firing
let lastShortcutTime = 0;
listen('toggle-recording', () => {
    const now = Date.now();
    if (now - lastShortcutTime < 500) return;
    lastShortcutTime = now;
    toggleRecording();
});

// Listen for push-to-talk start (no debounce for immediate response)
listen('start-recording', async () => {
    if (!isRecording) {
        if (currentSession) {
            if (/Mac/i.test(navigator.platform)) {
                invoke('set_fn_recording_state', { active: false }).catch(() => {});
            }
            return;
        }
        playBeep();
        isRecording = true;
        micButton.classList.add('recording');
        visualizerContainer?.classList.add('active');
        status.textContent = i18n.t('main.recording');
        try {
            await startRecording();
        } catch (err) {
            console.error('Error starting recording:', err);
            isRecording = false;
            micButton.classList.remove('recording');
            visualizerContainer?.classList.remove('active');
            status.textContent = i18n.t('main.micAccessDenied');
        }
    }
});

// Listen for push-to-talk stop (no debounce for immediate response)
listen('stop-recording', async () => {
    if (isRecording) {
        playClack();
        await stopRecording();
    }
});

listen('toggle-settings', async () => {
    const now = Date.now();
    if (now - lastShortcutTime < 500) return;
    lastShortcutTime = now;
    try {
        await invoke('open_settings_window');
    } catch (error) {
        console.error('Failed to open settings:', error);
    }
});

async function performRewrite() {
    let windowAutoShownForRewrite = false;
    
    try {
        // Determine the correct API key based on the selected rewrite provider
        const rewriteApiKeyMap = {
            'groq': GROQ_API_KEY,
            'sambanova': SAMBANOVA_API_KEY,
            'fireworks': FIREWORKS_API_KEY,
            'gemini-flash': GEMINI_API_KEY,
            'gemini-flash-lite': GEMINI_API_KEY,
            'gemini-hydrogen': GEMINI_API_KEY,
            'mistral': MISTRAL_API_KEY,
            'inception': INCEPTION_API_KEY,
            'inception-mercury-3': INCEPTION_API_KEY
        };
        
        const rewriteApiKey = rewriteApiKeyMap[REWRITE_PROVIDER];
        
        if (!rewriteApiKey) {
            showErrorOverlay(i18n.t('main.apiKeyMissing'));
            console.warn(`API key not set for rewrite provider: ${REWRITE_PROVIDER}`);
            return;
        }
        
        // Auto-show window if it was hidden when rewrite started
        try {
            const win = getCurrentWindow();
            const isVisible = await win.isVisible();
            if (!isVisible) {
                await win.show();
                windowAutoShownForRewrite = true;
            }
        } catch (e) {
            console.error('[AUTO-SHOW] Failed to check/show window for rewrite:', e);
        }
        
        // Show loading state
        rewriteBtn.classList.add('loading');
        
        // Copy selected text, or select-all + copy if nothing is selected
        // Backend uses a sentinel string to detect selection vs no-selection
        const selectedText = await invoke('copy_selected_or_all_text');
        
        // If text area is completely empty, nothing to rewrite
        if (!selectedText || !selectedText.trim()) {
            console.warn('No text available for rewrite');
            showErrorOverlay(i18n.t('main.noTextSelected'));
            rewriteBtn.classList.remove('loading');
            return;
        }
        
        // Call backend to rewrite text
        // Determine prompt based on loaded settings
        let prompt = '';
        if (REWRITE_MODE === 'custom') {
            prompt = CUSTOM_REWRITE_PROMPT;
        } else {
            prompt = PRESET_PROMPTS[REWRITE_MODE] || PRESET_PROMPTS['grammar_correction'];
        }

        const correctedText = await invoke('rewrite_text', {
            text: selectedText,
            prompt: prompt,
            apiKey: rewriteApiKey
        });
        // Insert corrected text via clipboard regardless of settings
        await invoke('insert_text', { 
            text: correctedText,
            insertionMode: 'clipboard'
        });
    } catch (error) {
        console.error('Text rewrite error:', error);
        showErrorOverlay(String(error));
    } finally {
        rewriteBtn.classList.remove('loading');
        
        // Auto-hide window if it was auto-shown for this rewrite operation
        if (windowAutoShownForRewrite) {
            try {
                const win = getCurrentWindow();
                await win.hide();
            } catch (e) {
                console.error('[AUTO-HIDE] Failed to hide window after rewrite:', e);
            }
        }
    }
}

// Text rewrite on pointerdown for faster response
rewriteBtn.addEventListener('pointerdown', async (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    ignoreNextRewriteClick = true;
    await performRewrite();
});
rewriteBtn.addEventListener('pointercancel', () => { ignoreNextRewriteClick = false; });
rewriteBtn.addEventListener('click', async (e) => {
    if (ignoreNextRewriteClick) {
        e.preventDefault();
        e.stopPropagation();
        ignoreNextRewriteClick = false;
        return;
    }
    e.preventDefault();
    e.stopPropagation();
    await performRewrite();
});

async function toggleRecording() {
    // Compact clicks and keyboard toggles share the same recording action.
    if (!isRecording) {
        if (currentSession) return;
        // Play start cue (may be blocked if not a user gesture)
        playBeep();
        // Mirror click behavior
        isRecording = true;
        micButton.classList.add('recording');
        micWrapper?.classList.add('active');
        visualizerContainer?.classList.add('active');
        status.textContent = i18n.t('main.starting');
        try {
            await startRecording();
        } catch (err) {
            console.error('Error starting recording:', err);
            isRecording = false;
            micButton.classList.remove('recording');
            micWrapper?.classList.remove('active');
            visualizerContainer?.classList.remove('active');
            status.textContent = i18n.t('main.micAccessDenied');
        }
    } else {
        // Play stop cue (may be blocked if not a user gesture)
        playClack();
        // Stop recording
        await stopRecording();
    }
}

async function startRecording() {
    const startId = ++recordingStartId;
    const insertionMode = INSERTION_MODE;
    let session;
    try {
        await invoke('ensure_input_permission');
        // Cancel any scheduled microphone release
        if (micReleaseTimer) {
            clearTimeout(micReleaseTimer);
            micReleaseTimer = null;
        }
        
        // Get API key for selected service
        const apiKeyMap = {
            'groq': GROQ_API_KEY,
            'gemini': GEMINI_API_KEY,
            'gemini-transcribe': GEMINI_API_KEY,
            'gemini-live': GEMINI_API_KEY,
            'gemini-transcribe-live-1': GEMINI_API_KEY,
            'mistral': MISTRAL_API_KEY,
            'sambanova': SAMBANOVA_API_KEY,
            'fireworks': FIREWORKS_API_KEY,
            'deepgram': DEEPGRAM_API_KEY,
            'cartesia': CARTESIA_API_KEY,
            'elevenlabs': ELEVENLABS_API_KEY,
            'voxtral': MISTRAL_API_KEY,
            'crisperwhisper': CRISPERWHISPER_API_KEY || 'none'
        };
        
        const apiKey = apiKeyMap[API_SERVICE];
        if (!apiKey) {
            throw new Error(i18n.t('main.apiKeyMissing'));
        }
        
        // Create provider instance
        const provider = createProvider(API_SERVICE, {
            apiKey: apiKey,
            language: LANGUAGE,
            smartFormat: TEXT_FORMATTED,
            smartTranscription: SMART_TRANSCRIPTION_ENABLED,
            insertionMode,
            voiceCommandsEnabled: VOICE_COMMANDS_ENABLED,
            pushToTalkEnabled: PUSH_TO_TALK_ENABLED,
            invoke: invoke,
            audioHelpers: audioHelpers
        });
        
        // Initialize visualizer if needed
        if (!visualizer) {
            const barElements = visualizerContainer?.querySelectorAll('.bar') || [];
            visualizer = new AudioVisualizer(barElements);
        }
        
        if (/Mac/i.test(navigator.platform)) {
            await startCueFinished;
        }

        // The user may release push-to-talk or stop while the cue plays.
        if (!isRecording || startId !== recordingStartId) return;
        session = new RecordingSession(provider, audioCaptureManager, visualizer);
        currentSession = session;
        await session.start(finalizing, async () => {
            if (insertionMode === 'live_composition') {
                session.compositionOwner = await invoke('begin_live_composition');
            }
        });
        if (!isRecording || startId !== recordingStartId) return;
        
        // Auto-show window if it was hidden when dictation started
        try {
            const win = getCurrentWindow();
            const isVisible = await win.isVisible();
            if (!isRecording || startId !== recordingStartId) return;
            if (!isVisible) {
                await win.show();
                windowAutoShownForDictation = true;
            } else {
                windowAutoShownForDictation = false;
            }
        } catch (e) {
            console.error('[AUTO-SHOW] Failed to check/show window:', e);
        }
        
        if (!isRecording || startId !== recordingStartId) return;

        // UI was already set by the caller for immediate feedback
        status.textContent = i18n.t('main.recording');
        
        // Open transcript overlay for streaming providers with partial support
        if ((API_SERVICE === 'elevenlabs' || API_SERVICE === 'deepgram' || API_SERVICE === 'cartesia' || API_SERVICE === 'gemini-live' || API_SERVICE === 'gemini-transcribe-live-1') && SHOW_TRANSCRIPT_OVERLAY) {
            needsOverlayReposition = true;
            lastOverlayReposition = 0;
            ++overlayPositionRevision;
            invoke('open_transcript_overlay').catch(e => 
                console.error('[Overlay] Failed to open:', e)
            );
        }
    } catch (error) {
        if (!isRecording || startId !== recordingStartId) return;
        console.error('Error starting recording:', error);
        if (session) {
            await session.releaseCapture();
            if (session.provider.active) await session.provider.stop().catch(console.error);
            if (session.compositionOwner) {
                await invoke('end_live_composition', { owner: session.compositionOwner }).catch(() => {});
            }
            if (startId !== recordingStartId) return;
        }
        currentSession = null;
        scheduleMicRelease();
        showErrorOverlay(String(error), 5000);
        throw error;
    }
}

// User-facing errors use a separate native surface, sized for the message.
function showErrorOverlay(message, duration = 5000) {
    invoke('show_error_overlay', { message, duration })
        .catch(error => console.error('Failed to display message overlay:', error));
}

// Get display name for provider
function getProviderDisplayName(provider) {
    const names = {
        'groq': 'Groq',
        'gemini': 'Gemini',
        'mistral': 'Mistral',
        'sambanova': 'SambaNova',
        'fireworks': 'Fireworks',
        'deepgram': 'Deepgram',
        'cartesia': 'Cartesia',
        'elevenlabs': 'ElevenLabs',
        'voxtral': 'Voxtral',
        'crisperwhisper': 'CrisperWhisper 2.0',
        'gemini-transcribe': 'Gemini 3.5 Transcribe',
        'gemini-live': 'Gemini 3.5 Transcribe Live',
        'gemini-transcribe-live-1': 'Gemini Transcribe Live 1'
    };
    return names[provider] || provider;
}

function scheduleMicRelease() {
    clearTimeout(micReleaseTimer);
    micReleaseTimer = setTimeout(() => {
        if (!isRecording && !currentSession) audioCaptureManager.cleanup();
    }, MIC_RELEASE_DELAY_MS);
}

async function stopRecording(reason = 'recording control') {
    console.info('[Session] Stop requested:', reason);
    ++recordingStartId;
    
    // Immediate UI feedback
    isRecording = false;
    micButton.classList.remove('recording');
    micWrapper?.classList.remove('active');
    micWrapper?.classList.add('shimmer-reset');
    visualizerContainer?.classList.remove('active');
    status.textContent = i18n.t('main.pressToRecord');
    visualizer?.stop();
    scheduleCompactWindowCollapse();

    const stopId = recordingStartId;
    const session = currentSession;
    currentSession = null;
    if (session) {
        const previous = finalizing;
        const released = session.releaseCapture();
        const finished = (async () => {
            await released;
            await previous?.finished;
            try {
                await session.finish();
            } catch (error) {
                console.error('Error stopping session:', error);
                showErrorOverlay(String(error));
            } finally {
                if (session.compositionOwner && (session.getProviderType() !== 'streaming' || !session.started)) {
                    await invoke('end_live_composition', { owner: session.compositionOwner }).catch(() => {});
                }
            }
        })();
        finalizing = { released, finished };
        await finished;
        if (finalizing?.finished === finished) finalizing = null;
    }

    // An older Stop must never hide or release a restarted recording.
    if (stopId !== recordingStartId) return;

    scheduleMicRelease();
    
    // Auto-hide window if it was auto-shown for this dictation session
    if (windowAutoShownForDictation) {
        try {
            const win = getCurrentWindow();
            await win.hide();
        } catch (e) {
            console.error('[AUTO-HIDE] Failed to hide window:', e);
        }
        windowAutoShownForDictation = false;
    }
    
    // Close transcript overlay
    invoke('close_transcript_overlay').catch(e => 
        console.error('[Overlay] Failed to close:', e)
    );
}

// Compact mode toggle functionality
const COMPACT_CLASS = 'compact-mode';
const COMPACT_IDLE_CLASS = 'compact-idle';
const TRANSITIONING_CLASS = 'transitioning';
const ENTER_CLASS = 'compact-enter';
const EXIT_CLASS = 'compact-exit';
const COMPACT_COLLAPSE_DELAY_MS = 250;
let compactCollapseTimer = null;
let compactPointerInside = false;
let mainContextMenuOpen = false;
const usesNativeCompactHover = /Mac/i.test(navigator.platform);

function setMainContextMenuOpen(open) {
    mainContextMenuOpen = open;
    if (open) {
        expandCompactWindow();
    } else if (!compactPointerInside) {
        scheduleCompactWindowCollapse();
    }
}

function isCompactMode() {
    return document.body.classList.contains(COMPACT_CLASS);
}

function isCompactActivityActive() {
    return micButton.classList.contains('recording') || rewriteBtn.classList.contains('loading');
}

function beginCompactCollapse() {
    if (!isCompactMode() || isCompactActivityActive() || mainContextMenuOpen) {
        return;
    }

    // The compact window remains at its pill dimensions. Only this centered
    // surface morphs, so native window positioning cannot affect the animation.
    document.body.classList.add(COMPACT_IDLE_CLASS);
}

function expandCompactWindow() {
    clearTimeout(compactCollapseTimer);
    if (isCompactMode()) {
        document.body.classList.remove(COMPACT_IDLE_CLASS);
    }
}

function scheduleCompactWindowCollapse() {
    clearTimeout(compactCollapseTimer);
    if (!isCompactMode() || isCompactActivityActive() || mainContextMenuOpen) {
        return;
    }

    compactCollapseTimer = setTimeout(() => {
        if (!compactPointerInside && !isCompactActivityActive() && !mainContextMenuOpen) {
            beginCompactCollapse();
        }
    }, COMPACT_COLLAPSE_DELAY_MS);
}

mainContainer?.addEventListener('pointerenter', (event) => {
    if (usesNativeCompactHover && isCompactMode()) return;
    // In idle mode the dedicated handle listener below is the only wake target.
    if (isCompactMode() && document.body.classList.contains(COMPACT_IDLE_CLASS)) {
        return;
    }
    compactPointerInside = true;
    expandCompactWindow();
});

compactHandle?.addEventListener('pointerenter', () => {
    if (usesNativeCompactHover) return;
    if (!isCompactMode() || !document.body.classList.contains(COMPACT_IDLE_CLASS)) {
        return;
    }

    compactPointerInside = true;
    expandCompactWindow();
});

mainContainer?.addEventListener('pointerleave', () => {
    if (usesNativeCompactHover && isCompactMode()) return;
    compactPointerInside = false;
    scheduleCompactWindowCollapse();
});

// An unfocused macOS panel may not get WebKit pointer-enter/leave events.
// Compare native cursor coordinates with CSS bounds (both in logical pixels)
// without activating the app. Also drive the expanded microphone shimmer.
if (usesNativeCompactHover) {
    let pointerCheckPending = false;
    setInterval(async () => {
        if (pointerCheckPending) return;
        pointerCheckPending = true;
        try {
            const pointer = await invoke('compact_pointer_position');
            const target = pointer ? document.elementFromPoint(pointer.x, pointer.y) : null;
            const pillBounds = mainContainer?.getBoundingClientRect();
            const overDictateArea = Boolean(pointer && pillBounds && isCompactMode()
                && !document.body.classList.contains(COMPACT_IDLE_CLASS)
                && Math.abs(pointer.x - (pillBounds.left + pillBounds.width / 2)) <= 72.5
                && Math.abs(pointer.y - (pillBounds.top + pillBounds.height / 2)) <= 17.5);
            await invoke('update_main_cursor', {
                pointer: overDictateArea ||
                    Boolean(target && getComputedStyle(target).cursor === 'pointer')
            });
            const micBounds = micWrapper?.getBoundingClientRect();
            setMicrophoneHovered(Boolean(pointer && micBounds
                && pointer.x >= micBounds.left && pointer.x <= micBounds.right
                && pointer.y >= micBounds.top && pointer.y <= micBounds.bottom));
            if (!isCompactMode()) return;
            const idle = document.body.classList.contains(COMPACT_IDLE_CLASS);
            const host = mainContainer?.getBoundingClientRect();
            // Hit-test the final centered shapes, never the animated handle's
            // intermediate size. A collapsing pill must not immediately wake
            // itself because the cursor is inside its disappearing shoulders.
            const compactStyle = getComputedStyle(document.body);
            const width = idle ? parseFloat(compactStyle.getPropertyValue('--compact-idle-width')) : 145;
            const height = idle ? parseFloat(compactStyle.getPropertyValue('--compact-idle-height')) : 35;
            const bounds = host ? {
                left: host.left + (host.width - width) / 2,
                right: host.left + (host.width + width) / 2,
                top: host.top + (host.height - height) / 2,
                bottom: host.top + (host.height + height) / 2
            } : null;
            const inside = Boolean(pointer && bounds
                && pointer.x >= bounds.left && pointer.x <= bounds.right
                && pointer.y >= bounds.top && pointer.y <= bounds.bottom);
            if (inside !== compactPointerInside) {
                compactPointerInside = inside;
                if (inside) expandCompactWindow();
                else scheduleCompactWindowCollapse();
            } else if (inside && document.body.classList.contains(COMPACT_IDLE_CLASS)) {
                expandCompactWindow();
            }
        } catch (error) {
            console.warn('[COMPACT] Native pointer check failed:', error);
        } finally {
            pointerCheckPending = false;
        }
    }, 75);
}

if (/Mac/i.test(navigator.platform)) {
    const syncFnRecording = () => invoke('set_fn_recording_state', {
        active: isRecording
    }).catch(error => console.warn('[Fn] State update failed:', error));
    new MutationObserver(syncFnRecording).observe(micButton, {
        attributes: true, attributeFilter: ['class']
    });
    listen('fn-shortcut-error', event => showErrorOverlay(String(event.payload)));
}

const compactActivityObserver = new MutationObserver(() => {
    if (!isCompactMode()) {
        return;
    }

    if (isCompactActivityActive()) {
        expandCompactWindow();
    } else {
        scheduleCompactWindowCollapse();
    }
});

compactActivityObserver.observe(micButton, { attributes: true, attributeFilter: ['class'] });
compactActivityObserver.observe(rewriteBtn, { attributes: true, attributeFilter: ['class'] });

async function toggleCompactMode(targetState) {
    const isCompact = document.body.classList.contains(COMPACT_CLASS);
    const shouldCompact = typeof targetState === 'boolean' ? targetState : !isCompact;
    
    if (shouldCompact === isCompact) {
        return;
    }
    
    const enteringCompact = shouldCompact;
    // Start UI transition immediately to feel snappier
    document.body.classList.add(TRANSITIONING_CLASS);
    document.body.classList.remove(ENTER_CLASS, EXIT_CLASS);
    document.body.classList.add(enteringCompact ? ENTER_CLASS : EXIT_CLASS);

    requestAnimationFrame(() => {
        if (enteringCompact) {
            document.body.classList.add(COMPACT_CLASS, COMPACT_IDLE_CLASS);
        } else {
            clearTimeout(compactCollapseTimer);
            document.body.classList.remove(COMPACT_CLASS, COMPACT_IDLE_CLASS);
        }

        setTimeout(() => {
            document.body.classList.remove(TRANSITIONING_CLASS, ENTER_CLASS, EXIT_CLASS);
        }, 200);
    });

    // Fire backend resize in parallel; revert UI on failure
    invoke('toggle_compact_mode', { enabled: shouldCompact }).catch((error) => {
        console.error('[COMPACT] Failed to toggle compact mode:', error);
        // Revert UI state if backend failed
        const revertToCompact = !enteringCompact; // reverse of target
        document.body.classList.add(TRANSITIONING_CLASS);
        document.body.classList.remove(ENTER_CLASS, EXIT_CLASS);
        document.body.classList.add(revertToCompact ? ENTER_CLASS : EXIT_CLASS);
        requestAnimationFrame(() => {
            if (revertToCompact) {
                document.body.classList.add(COMPACT_CLASS, COMPACT_IDLE_CLASS);
            } else {
                document.body.classList.remove(COMPACT_CLASS, COMPACT_IDLE_CLASS);
            }
            setTimeout(() => {
                document.body.classList.remove(TRANSITIONING_CLASS, ENTER_CLASS, EXIT_CLASS);
            }, 200);
        });
    });
}

// Reuse the tray menu instead of WebView2's browser context menu in both views.
listen('app-menu-closed', () => setMainContextMenuOpen(false));

document.addEventListener('contextmenu', async (event) => {
    event.preventDefault();
    // Pin immediately, before the pointer can leave for the separate menu window.
    setMainContextMenuOpen(true);
    try {
        const opened = await invoke('show_main_context_menu');
        if (!opened) setMainContextMenuOpen(false);
    } catch (error) {
        setMainContextMenuOpen(false);
        console.error('Failed to open context menu:', error);
    }
});

// Listen for global shortcut (Ctrl+Shift+V) with debounce
let lastToggleTime = 0;
listen('toggle-view', () => {
    const now = Date.now();
    if (now - lastToggleTime < 300) {
        return;
    }
    lastToggleTime = now;
    toggleCompactMode();
});

// Listen for text rewrite shortcut (Ctrl+Shift+R)
let lastRewriteTime = 0;
listen('sparkle-trigger', async () => {
    const now = Date.now();
    if (now - lastRewriteTime < 300) {
        return;
    }
    lastRewriteTime = now;
    
    // Directly call text rewrite function instead of simulating click
    await performRewrite();
});

// Listen for settings changes
listen('settings-changed', async () => {
    await loadSettings();
});

let needsOverlayReposition = true;
let overlayRepositionPending = false;
let lastOverlayReposition = 0;
let overlayPositionRevision = 0;

// Listen for partial transcript events (for overlay display)
listen('streaming-partial-transcript', async (event) => {
    if (SHOW_TRANSCRIPT_OVERLAY) {
        if (needsOverlayReposition && !overlayRepositionPending && Date.now() - lastOverlayReposition > 300) {
            overlayRepositionPending = true;
            lastOverlayReposition = Date.now();
            const revision = overlayPositionRevision;
            invoke('reposition_transcript_overlay').then(foundCaret => {
                // Electron can expose its input asynchronously after enabling AX.
                if (revision === overlayPositionRevision) needsOverlayReposition = !foundCaret;
            }).catch(error => console.warn('Overlay positioning failed:', error))
                .finally(() => { overlayRepositionPending = false; });
        }
        invoke('update_transcript_overlay', { text: event.payload }).catch(() => {});
    }
});

// Listen for partial transcript clear (committed text arrived)
listen('streaming-partial-clear', async () => {
    if (SHOW_TRANSCRIPT_OVERLAY) {
        invoke('update_transcript_overlay', { text: '' }).catch(() => {});
        ++overlayPositionRevision;
        needsOverlayReposition = true;
    }
});

// Load settings on startup
loadSettings().then(async () => {
    await document.fonts.ready;
    const compact = document.body.classList.contains('compact-mode');
    const surface = compact ? compactHandle : mainContainer;
    const rect = surface.getBoundingClientRect();
    if (/Mac/i.test(navigator.platform)) {
        await invoke('update_main_material_bounds', {
            x: rect.x, y: rect.y, width: rect.width, height: rect.height,
            radius: compact ? Math.min(30, rect.height / 2) : 14
        });
    }
    document.documentElement.classList.remove('window-initializing');
    await invoke('frontend_ready');
}).catch(error => console.error('Main window initialization failed:', error));
loadAudioCues();
