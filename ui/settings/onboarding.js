import { rewriteIcon } from '../shared/rewrite-icon.js';
import { GlowingWave } from '../main/audio/glowing-wave.js';

// Original page IDs remain stable in onboarding.json.
const WELCOME = 5, ACCESS = 6, DONE = 7;
const TITLES = ['Choose a model', 'Check your microphone', 'Your recording shortcut', 'How should Dictate type?', 'Try dictation', 'Welcome to Dictate', 'Let Dictate type for you', "You're set!"];
const pages = [WELCOME, 0, 1, ...(/Mac/i.test(navigator.platform) ? [ACCESS] : []), 2, 3, 4, DONE];
const KEY_URLS = {
    gemini: 'https://aistudio.google.com/apikey', groq: 'https://console.groq.com/keys',
    mistral: 'https://console.mistral.ai/api-keys', deepgram: 'https://console.deepgram.com/',
    cartesia: 'https://play.cartesia.ai/keys', elevenlabs: 'https://elevenlabs.io/app/settings/api-keys',
    sambanova: 'https://cloud.sambanova.ai/apis', fireworks: 'https://fireworks.ai/account/api-keys',
    crisperwhisper: 'https://nyra-labs.com/',
};

export async function createOnboarding({ invoke, saveSettings, sections }) {
    let preview, wave;
    function showPreview(parent, simulated = true) {
        if (!preview) {
            preview = element('div', '', 'setup-preview');
            preview.setAttribute('aria-hidden', 'true');
            const rewrite = element('span', '', 'preview-spark');
            rewrite.innerHTML = rewriteIcon;
            preview.append(element('span', '', 'preview-stop'), rewrite);
            parent.append(preview);
            try { wave = new GlowingWave(preview, { activeFrom: { r: 0, g: 160, b: 255 } }); }
            catch { preview.classList.add('preview-fallback'); }
        } else parent.append(preview);
        if (!simulated) { wave?.reset(); return preview; }
        if (!wave) return preview;
        const motion = matchMedia('(prefers-reduced-motion: reduce)');
        let frame, last = performance.now();
        function draw(now) {
            if (!document.hidden && !motion.matches) {
                const t = now / 1000;
                wave.update(.46 + .24 * Math.sin(t * 4) + .18 * Math.cos(t * 7), (now - last) / 1000);
            }
            last = now;
            if (!motion.matches && !document.hidden) frame = requestAnimationFrame(draw);
        }
        function restart() {
            cancelAnimationFrame(frame);
            if (motion.matches) {
                for (let i = 0; i < 6; i++) wave.update(.55, .05);
            } else draw(performance.now());
        }
        const signal = stepController.signal;
        signal.addEventListener('abort', () => cancelAnimationFrame(frame));
        document.addEventListener('visibilitychange', restart, { signal });
        motion.addEventListener('change', restart, { signal });
        restart();
    }
    let state = await invoke('onboarding_status');
    let active = false, step = 0, busy = false, recording = false, verified = false, skipped = false;
    let stream = null, audio = null, meterFrame = null, generation = 0;
    let configurationBusy = false;
    let practiceError = false;
    let micReady = false;
    let permissionTimer = null, permissionChecking = false, practiceTimer = null;
    let insertionReady = false;
    let practice = null, practiceStatus = null, receivedInsertion = false;
    const content = document.getElementById('content-container');
    const moved = [];
    const panel = document.createElement('section');
    panel.className = 'settings-section onboarding-panel';
    panel.id = 'onboarding-panel';
    panel.hidden = true;
    panel.style.display = 'none';
    content.append(panel);
    const element = (tag, text, className) => {
        const node = document.createElement(tag);
        if (text) node.textContent = text;
        if (className) node.className = className;
        return node;
    };
    const button = (text, action) => {
        const node = element('button', text, 'settings-action-button');
        node.type = 'button';
        node.addEventListener('click', () => Promise.resolve().then(action).catch(showError));
        return node;
    };
    const message = text => element('p', text, 'settings-description');
    const resize = () => window.__measureSettingsSize?.();
    function showError(error) {
        const status = panel.querySelector('.onboarding-status');
        if (status) { status.textContent = String(error); status.setAttribute('role', 'alert'); }
        busy = false; updateNavigation(); resize();
    }
    async function save() {
        if (!await saveSettings()) throw new Error('Settings could not be saved. Please resolve the error before continuing.');
    }
    function take(node, parent) {
        if (!node) return;
        const marker = document.createComment('setup control position');
        node.before(marker); moved.push([node, marker]); parent.append(node);
    }
    function restore() {
        for (const [node, marker] of moved.splice(0)) { marker.replaceWith(node); }
    }
    async function stopMic() {
        generation++;
        if (step === 1) { wave?.reset(); micReady = false; updateNavigation(); }
        if (meterFrame !== null) cancelAnimationFrame(meterFrame);
        meterFrame = null;
        stream?.getTracks().forEach(track => track.stop()); stream = null;
        if (audio) { const previous = audio; audio = null; await previous.close().catch(() => {}); }
    }
    function signature() { return sections.transcription.getValues().provider; }
    async function persist(completed = false, suspended = false, target = step) {
        await invoke('save_onboarding_progress', { step: target, completed, skippedTest: target === DONE ? !verified : skipped, suspended });
    }
    function updateNavigation() {
        const next = panel.querySelector('[data-setup-next]');
        if (next) next.disabled = busy || recording || configurationBusy || (step === 1 && !micReady) || (step === 3 && !insertionReady) || (step === 4 && !verified && !skipped);
        const back = panel.querySelector('[data-setup-back]');
        if (back) back.disabled = busy || recording || configurationBusy || step === WELCOME;
        for (const dot of panel.querySelectorAll('.setup-dot')) dot.disabled = busy || recording || configurationBusy;
        const skip = panel.querySelector('[data-setup-skip]');
        if (skip) skip.disabled = busy || recording || configurationBusy;
    }
    async function navigate(next) {
        if (busy || recording || configurationBusy || next === step || !pages.includes(next)) return;
        busy = true; updateNavigation();
        try {
            await save();
            await persist(false, false, next);
            await stopMic();
            restore(); step = next; render();
        } finally { busy = false; updateNavigation(); }
    }
    async function finish() {
        if (busy || recording || configurationBusy || step !== DONE) return;
        await save(); await persist(true); await close();
    }
    async function close() {
        clearInterval(permissionTimer); clearTimeout(practiceTimer);
        await stopMic(); stepController.abort(); restore(); active = false;
        panel.replaceChildren(); panel.hidden = true; panel.style.display = 'none';
        document.body.classList.remove('onboarding-active');
        for (const node of content.querySelectorAll('.settings-section')) {
            if (node === panel) continue;
            node.style.display = node.dataset.beforeSetupDisplay || 'none';
        }
        resize();
    }
    async function checkAccessibility(request = false) {
        const status = panel.querySelector('[data-accessibility-status]');
        if (!status) return;
        try {
            const granted = await invoke('onboarding_accessibility', { request });
            status.classList.toggle('setup-success', granted);
            status.textContent = granted ? 'Accessibility is ready.' : 'Allow Dictate in System Settings → Privacy & Security → Accessibility, then return here.';
            const action = panel.querySelector('[data-accessibility-action]');
            if (action) { action.hidden = granted; action.closest('.settings-button-shimmer')?.toggleAttribute('hidden', granted); }
        } catch (error) { status.classList.remove('setup-success'); status.textContent = String(error); }
    }
    function render() {
        generation++;
        panel.replaceChildren(); panel.hidden = false; panel.style.display = 'block';
        const index = pages.indexOf(step);
        const back = button('Back', () => navigate(pages[index - 1]));
        back.className = 'setup-control setup-back'; back.dataset.setupBack = '';
        back.hidden = step === WELCOME;
        const scroll = element('div', '', 'setup-scroll');
        const card = element('div', '', 'setup-card');
        const heading = element('h2', TITLES[step], 'section-title');
        heading.tabIndex = -1;
        const body = element('div', '', 'onboarding-body');
        card.append(heading, body); scroll.append(card); panel.append(back, scroll);
        if (step === WELCOME) {
            body.append(message('Speak naturally. Write effortlessly.'));
            showPreview(body);
            body.append(element('p', "“Let's meet after lunch. Actually, let's do after 2 pm.”", 'setup-example'),
                element('p', "Let's meet after 2 pm.", 'setup-result'));
        }
        if (step === 0) {
            body.append(message('Add your provider’s API key. It stays in secure storage on this device.'));
            take(document.getElementById('api-service')?.closest('.form-group'), body);
            for (const node of [...document.getElementById('transcription-section').children]) {
                if (node.classList.contains('credential-field')) take(node, body);
            }
            const link = element('a', 'Get an API key', 'onboarding-key-link');
            link.addEventListener('click', event => { event.preventDefault(); invoke('plugin:opener|open_url', { url: link.href }).catch(showError); });
            const updateLink = () => {
                const provider = signature();
                const base = provider.startsWith('gemini') ? 'gemini' : provider === 'voxtral' ? 'mistral' : provider;
                link.href = KEY_URLS[base] || KEY_URLS.gemini;
                verified = false; updateNavigation();
            };
            updateLink();
            document.getElementById('api-service').addEventListener('change', updateLink, { signal: stepController.signal });
            body.append(link);
        }
        if (step === 1) {
            micReady = false;
            body.append(message('Allow microphone access, then say a few words. This check stays on your device.'));
            const livePreview = showPreview(body, false);
            const status = message('Microphone not checked.'); status.setAttribute('role', 'status'); status.dataset.microphoneStatus = '';
            let checkingMicrophone = false;
            const check = button('Check microphone', async () => {
                if (checkingMicrophone) return;
                checkingMicrophone = true; check.disabled = true;
                try {
                status.classList.remove('setup-success');
                micReady = false; updateNavigation();
                await stopMic(); const token = generation;
                let captured;
                try { captured = await navigator.mediaDevices.getUserMedia({ audio: true }); }
                catch (error) {
                    status.textContent = error.name === 'NotAllowedError' ? 'Microphone access is blocked. Open microphone permissions, allow Dictate, then return and check again.' : 'The microphone could not start. Check that it is connected and try again.';
                    await stopMic(); updateNavigation(); return;
                }
                if (!active || step !== 1 || generation !== token) { captured.getTracks().forEach(t => t.stop()); return; }
                stream = captured;
                audio = new AudioContext(); await audio.resume();
                const source = audio.createMediaStreamSource(stream), analyser = audio.createAnalyser();
                analyser.fftSize = 512; source.connect(analyser);
                const samples = new Float32Array(analyser.fftSize);
                const started = performance.now(); let heard = false, lastFrame = started;
                micReady = true; updateNavigation();
                const tick = (now = performance.now()) => {
                    if (!active || step !== 1 || token !== generation) return;
                    analyser.getFloatTimeDomainData(samples);
                    const rms = Math.sqrt(samples.reduce((sum, sample) => sum + sample * sample, 0) / samples.length);
                    const level = Math.min(1, Math.max(0, rms - 0.003) * 12);
                    heard ||= rms > 0.008;
                    const track = stream?.getAudioTracks()[0];
                    const delivering = track?.readyState === 'live' && !track.muted && audio?.state === 'running';
                    if (delivering) wave?.update(level, Math.min(.05, (now - lastFrame) / 1000));
                    else wave?.reset();
                    if (!wave) livePreview.style.opacity = delivering ? String(.5 + level * .5) : '.5';
                    lastFrame = now;
                    status.textContent = !delivering ? 'No microphone audio is arriving. Check your input device.' : heard ? 'Microphone ready — speech detected.' : performance.now() - started > 3000 ? 'The microphone is connected, but it is quiet. Try speaking or check the selected input.' : 'Listening… say a few words.';
                    status.classList.toggle('setup-success', delivering && heard);
                    micReady = delivering; updateNavigation(); meterFrame = requestAnimationFrame(tick);
                };
                tick();
                } catch (error) {
                    await stopMic();
                    status.classList.remove('setup-success');
                    status.textContent = 'The microphone could not start. Check permissions and try again.';
                } finally { checkingMicrophone = false; check.disabled = false; }
            });
            body.append(check, status, button('Open microphone permissions', () => invoke('onboarding_microphone_settings')));
        }
        if (step === 2) {
            body.append(message('Use this shortcut to start and stop dictation.'));
            take(document.getElementById('shortcut-toggle-recording')?.closest('.shortcut-group'), body);
            const advanced = element('div', '', 'onboarding-options');
            body.append(advanced);
            take(document.querySelector('.shortcut-fn-setup'), advanced);
            take(document.getElementById('push-to-talk-enabled')?.closest('.toggle-row'), advanced);
        }
        if (step === ACCESS) {
                body.append(message('Accessibility permission lets Dictate type into your other apps and run voice commands.'));
                const permission = message('Checking Accessibility access…'); permission.dataset.accessibilityStatus = '';
                const allow = button('Allow Accessibility', () => checkAccessibility(true)); allow.dataset.accessibilityAction = '';
                body.append(allow, permission);
                permissionTimer = setInterval(async () => {
                    if (document.hidden || permissionChecking) return;
                    permissionChecking = true;
                    try { await checkAccessibility(); } finally { permissionChecking = false; }
                }, 1500);
                checkAccessibility();
        }
        if (step === 3) {
            body.append(message('Choose how your words appear in other apps. You can change this later.'));
            take(document.getElementById('insertion-mode')?.closest('.form-group'), body);
            take(document.getElementById('live-composition-setup'), body);
            const explanation = message(''); body.append(explanation);
            const current = () => document.getElementById('insertion-mode').value;
            const explain = () => { explanation.textContent = current() === 'live_composition' ? 'See words as you speak. Dictate Live replaces them with the finished text.' : current() === 'clipboard' ? 'Paste each finished transcription into your text field.' : 'Type each finished transcription into your text field.'; };
            explain();
            insertionReady = current() !== 'live_composition';
            document.getElementById('insertion-mode').addEventListener('change', () => {
                explanation.hidden = false;
                insertionReady = current() !== 'live_composition'; explain(); updateNavigation();
            }, { signal: stepController.signal });
            document.getElementById('live-composition-setup')?.addEventListener('live-composition-ready', () => {
                insertionReady = current() === 'live_composition';
                explanation.hidden = true;
                // The setup control shows its own single success message.
                updateNavigation();
            }, { signal: stepController.signal });
        }
        if (step === 4) {
            verified = false;
            skipped = false; receivedInsertion = false;
            const shortcut = sections.shortcuts.getValues().keyboardShortcuts.toggleRecording;
            body.append(message(`Click in the field below and use ${shortcut}. ${sections.general.getValues().pushToTalkEnabled ? 'Hold your shortcut while speaking, then release.' : 'Press once to start, and again to stop.'}`));
            const wrapper = element('div', '', 'focus-gradient-border');
            practice = element('textarea'); practice.rows = 4; practice.placeholder = 'Dictate something here…';
            practice.setAttribute('aria-label', 'Practice dictation'); practice.spellcheck = false;
            wrapper.append(practice);
            const checkPractice = () => {
                if (receivedInsertion && practice.value.trim()) {
                    verified = true; skipped = false;
                    practiceStatus.classList.add('setup-success');
                    practiceStatus.textContent = 'Dictation is working.';
                    updateNavigation();
                }
            };
            practice.addEventListener('input', checkPractice);
            practiceStatus = message(''); practiceStatus.classList.add('practice-status'); practiceStatus.setAttribute('role', 'status');
            body.append(wrapper, practiceStatus);
            practice.checkResult = checkPractice;
        }
        if (step === DONE) {
            const shortcut = sections.shortcuts.getValues().keyboardShortcuts.toggleRecording;
            body.append(element('p', sections.general.getValues().pushToTalkEnabled ? `Hold ${shortcut} while speaking.` : `Press ${shortcut} to start and stop.`, 'setup-result'));
            const preferences = element('div', '', 'onboarding-options'); body.append(preferences);
            take(document.getElementById('autostart-enabled')?.closest('.toggle-row'), preferences);
            take(document.getElementById('compact-mode-enabled')?.closest('.toggle-row'), preferences);
        }
        const status = message(''); status.classList.add('onboarding-status'); status.setAttribute('role', 'status');
        const next = button(step === WELCOME ? 'Get started' : step === DONE ? 'Finish setup' : 'Continue',
            () => step === DONE ? finish() : navigate(pages[index + 1]));
        next.className = 'setup-control setup-primary'; next.dataset.setupNext = '';
        card.append(status);
        const footer = element('div', '', 'setup-footer');
        const secondary = element('div', '', 'setup-secondary-slot');
        footer.append(next, secondary);
        if (step === WELCOME || step === 1 || step === 3 || step === 4) {
            const skip = button(step === WELCOME ? 'Import settings' : step === 4 ? 'Skip test' : 'Skip for now', () => {
                if (step === WELCOME) return document.dispatchEvent(new CustomEvent('settings-backup-action', { detail: 'import_settings' }));
                return navigate(pages[index + 1]);
            });
            skip.className = 'setup-control setup-secondary'; skip.dataset.setupSkip = '';
            secondary.append(skip);
        }
        const nav = element('nav', '', 'onboarding-navigation');
        nav.setAttribute('aria-label', 'Setup pages');
        pages.forEach((id, i) => {
            const dot = button('', () => navigate(id));
            dot.className = 'setup-control setup-dot';
            dot.title = TITLES[id];
            dot.setAttribute('aria-label', `Page ${i + 1} of ${pages.length}, ${TITLES[id]}`);
            if (id === step) dot.setAttribute('aria-current', 'step');
            nav.append(dot);
        });
        footer.append(nav);
        panel.append(footer);
        heading.focus({ preventScroll: true });
        updateNavigation(); resize();
    }
    let stepController = new AbortController();
    const renderStep = render;
    // Dispose step-specific listeners before controls are restored and moved again.
    render = function () { clearInterval(permissionTimer); clearTimeout(practiceTimer); stepController.abort(); stepController = new AbortController(); renderStep(); };
    async function start(restart = false) {
        if (active) return;
        await save(); state = await invoke('onboarding_status');
        step = restart || !pages.includes(state.step) ? WELCOME : state.step;
        skipped = false; verified = step === DONE && !state.skipped_test;
        active = true; await persist();
        for (const node of content.querySelectorAll('.settings-section')) {
            if (node === panel) continue;
            node.dataset.beforeSetupDisplay = node.style.display; node.style.display = 'none';
        }
        document.body.classList.add('onboarding-active'); render();
    }
    window.addEventListener('focus', async () => {
        if (active && step === ACCESS) checkAccessibility();
        if (active && step === 1 && !stream && navigator.permissions?.query) {
            try {
                const permission = await navigator.permissions.query({ name: 'microphone' });
                const status = panel.querySelector('[data-microphone-status]');
                if (status && permission.state === 'granted') status.textContent = 'Microphone access is allowed. Click Check microphone to test the level.';
            } catch { /* WebKit versions without microphone permission queries can retry the check. */ }
        }
    });
    document.addEventListener('visibilitychange', () => { if (document.hidden) stopMic(); });
    window.addEventListener('pagehide', () => { clearInterval(permissionTimer); clearTimeout(practiceTimer); stopMic(); if (active && recording) invoke('onboarding_record', { action: 'stop' }).catch(() => {}); });
    const { listen } = window.__TAURI__.event;
    await listen('setup-practice-error', event => {
        if (!active || step !== 4) return;
        clearTimeout(practiceTimer); practiceError = true;
        practiceStatus.classList.remove('setup-success');
        practiceStatus.textContent = String(event.payload);
    });
    await listen('setup-text-inserted', () => {
        if (!active || step !== 4) return;
        receivedInsertion = true;
        if (practice && document.activeElement !== practice) {
            receivedInsertion = false;
            practiceStatus.textContent = 'Text was sent to another field. Click in the practice box and try again.';
            return;
        }
        setTimeout(() => { if (active && step === 4) practice?.checkResult(); }, 150);
    });
    function applyRecordingState(state) {
        const wasRecording = recording;
        recording = Boolean(state.recording);
        configurationBusy = Boolean(state.busy);
        if (!active) return;
        clearTimeout(practiceTimer);
        if (step === 4 && recording && !wasRecording) {
            receivedInsertion = false; verified = false; skipped = false; practiceError = false;
            practiceStatus.classList.remove('setup-success');
            practiceStatus.textContent = 'Listening…';
        } else if (step === 4 && wasRecording && !recording && !verified && !practiceError) {
            practiceStatus.textContent = 'Finishing your transcription…';
            const attempt = generation;
            practiceTimer = setTimeout(() => {
                if (active && step === 4 && generation === attempt && !recording && !verified)
                    practiceStatus.textContent = receivedInsertion ? 'Click in the practice box and try again.' : 'No text has arrived yet. If this continues, check your connection and API key, then try again.';
            }, 8000);
        }
        updateNavigation();
    }
    await listen('setup-recording-state', event => applyRecordingState(event.payload));
    applyRecordingState(await invoke('get_setup_recording_state'));
    document.getElementById('about-run-setup')?.addEventListener('click', () => start(true).catch(showError));
    document.addEventListener('credential-updated', () => { verified = false; updateNavigation(); });
    const resetReload = sessionStorage.getItem('setup-after-reset') === '1';
    sessionStorage.removeItem('setup-after-reset');
    if (!state.completed && !resetReload) await start();
    let suspending = false;
    async function suspend() {
        if (!active) return true;
        if (suspending) return false;
        suspending = true;
        try {
            clearInterval(permissionTimer); clearTimeout(practiceTimer);
            await stopMic();
            if (recording) await invoke('onboarding_record', { action: 'stop' });
            await save();
            // Suspending only records an incomplete step; a final transcript can
            // finish in the background without blocking the close control.
            await persist(false, true);
            return true;
        } catch (error) { showError(error); return false; }
        finally { suspending = false; }
    }
    return { start, suspend };
}
