import { SelectField } from '../components/select-field.js';
import { ToggleSwitch } from '../components/toggle-switch.js';
import { Tooltip } from '../../shared/tooltip.js';
import { i18n } from '../../shared/i18n.js';

/**
 * Customize settings section
 */
export class GeneralSection {
    constructor(behaviorSettings) {
        this.behaviorSettings = behaviorSettings;
        this.insertionModeField = new SelectField('insertion-mode', i18n.t('general.insertionMode'), [
            { value: 'typing', label: i18n.t('general.typing') },
            { value: 'clipboard', label: i18n.t('general.clipboard') },
            ...(/Mac/i.test(navigator.platform) ? [{ value: 'live_composition', label: 'Live composition' }] : [])
        ]);
        
        this.textFormattedToggle = new ToggleSwitch('text-formatted', i18n.t('general.textFormatted'));
        this.smartTranscriptionToggle = new ToggleSwitch('smart-transcription-enabled', i18n.t('general.smartTranscription'));
        this.voiceCommandsToggle = new ToggleSwitch('voice-commands-enabled', i18n.t('general.voiceCommands'));
        this.audioCuesToggle = new ToggleSwitch('audio-cues-enabled', i18n.t('general.audioCues'));
        this.pushToTalkToggle = new ToggleSwitch('push-to-talk-enabled', i18n.t('general.pushToTalk'));
        
        this.warningTimeout = null;
    }

    render() {
        const section = document.createElement('div');
        section.className = 'settings-section';
        section.id = 'general-section';
        
        const title = document.createElement('h2');
        title.textContent = i18n.t('general.title');
        title.className = 'section-title';
        section.appendChild(title);
        
        section.appendChild(this.behaviorSettings.renderBehavior());

        // Input group
        const inputGroup = document.createElement('div');
        inputGroup.className = 'settings-group';

        const inputLabel = document.createElement('div');
        inputLabel.className = 'settings-group-label';
        inputLabel.textContent = i18n.t('general.input');
        inputGroup.appendChild(inputLabel);

        const inputBody = document.createElement('div');
        inputBody.className = 'settings-group-body';
        inputBody.appendChild(this.voiceCommandsToggle.render());
        inputBody.appendChild(this.pushToTalkToggle.render());
        inputGroup.appendChild(inputBody);
        section.appendChild(inputGroup);

        // Output group
        const outputGroup = document.createElement('div');
        outputGroup.className = 'settings-group';

        const outputLabel = document.createElement('div');
        outputLabel.className = 'settings-group-label';
        outputLabel.textContent = i18n.t('general.output');
        outputGroup.appendChild(outputLabel);

        const smartToggleEl = this.smartTranscriptionToggle.render();
        smartToggleEl.id = 'smart-transcription-group';
        smartToggleEl.style.display = 'none';

        const outputBody = document.createElement('div');
        outputBody.className = 'settings-group-body';
        outputBody.appendChild(this.insertionModeField.render());
        if (/Mac/i.test(navigator.platform)) {
            const setup = document.createElement('div');
            setup.id = 'live-composition-setup';
            setup.className = 'live-composition-setup';
            const instructions = document.createElement('p');
            instructions.className = 'live-composition-instructions';
            instructions.textContent = 'Dictate Live shows interim text as you speak with streaming models. Setup selects it as your macOS input source.';
            const actions = document.createElement('div');
            actions.className = 'live-composition-actions';
            const status = document.createElement('p');
            status.setAttribute('role', 'status');
            const button = document.createElement('button');
            button.type = 'button';
            const invokeSetup = action => window.__TAURI__.core.invoke('setup_live_composition', { action });
            const refreshButton = async () => {
                button.disabled = true;
                button.textContent = 'Checking…';
                const installed = await invokeSetup('installed').catch(() => false);
                button.textContent = installed ? 'Activate Dictate Live' : 'Install Dictate Live';
                button.disabled = false;
            };
            button.addEventListener('click', async () => {
                button.disabled = true;
                status.classList.remove('setup-success');
                status.textContent = 'Setting up Dictate Live…';
                try {
                    await invokeSetup('activate');
                    button.textContent = 'Activate Dictate Live';
                    setup.dispatchEvent(new Event('live-composition-ready', { bubbles: true }));
                    button.disabled = false;
                    status.classList.add('setup-success');
                    status.textContent = document.body.classList.contains('onboarding-active') ? 'Dictate Live is ready.' : 'Dictate Live selected. If another app switches keyboards, choose Dictate Live in its input menu.';
                } catch (error) {
                    status.classList.remove('setup-success');
                    const detail = String(error);
                    status.textContent = document.body.classList.contains('onboarding-active')
                        ? /install|register|log out/i.test(detail)
                            ? 'Add Dictate Live in System Settings → Keyboard → Input Sources, then try again.'
                            : /select|activate|input source/i.test(detail)
                                ? 'Choose Dictate Live from the macOS input menu, then try again.'
                                : /permission|access|authoriz/i.test(detail)
                                    ? 'Allow access in System Settings, then try again.'
                                    : 'Setup could not finish. Please try again.'
                        : detail;
                    await refreshButton();
                } finally {
                    document.dispatchEvent(new Event('change', { bubbles: true }));
                }
            });
            actions.appendChild(button);
            refreshButton();
            setup.append(instructions, actions, status);
            outputBody.appendChild(setup);
        }
        outputBody.appendChild(this.textFormattedToggle.render());
        outputBody.appendChild(smartToggleEl);
        outputBody.appendChild(this.audioCuesToggle.render());
        outputGroup.appendChild(outputBody);
        section.appendChild(outputGroup);
        
        // Add warning message
        const pttWarning = document.createElement('div');
        pttWarning.id = 'ptt-warning';
        pttWarning.className = 'setting-warning';
        pttWarning.style.display = 'none';
        pttWarning.innerHTML = `
            <span style="color: white; font-size: 0.85em; margin-left: 10px;">
                ⚠️ ${i18n.t('general.pttWarning')}
            </span>
        `;
        section.appendChild(pttWarning);
        
        return section;
    }

    updateCompositionSetup() {
        const setup = document.getElementById('live-composition-setup');
        if (setup) setup.hidden = this.insertionModeField.getValue() !== 'live_composition';
    }

    initialize() {
        document.getElementById('insertion-mode')?.addEventListener('change', () => this.updateCompositionSetup());
        this.updateCompositionSetup();
        this.addTooltip('audio-cues-enabled', i18n.t('general.tooltips.audioCues'));
        this.addTooltip('text-formatted', i18n.t('general.tooltips.textFormatted'));
        this.addTooltip('smart-transcription-enabled', i18n.t('general.tooltips.smartTranscription'));
        this.addTooltip('voice-commands-enabled', i18n.t('general.tooltips.voiceCommands'));
        
        const pushToTalkToggleElement = document.getElementById('push-to-talk-enabled');
        if (pushToTalkToggleElement) {
            this.addTooltip('push-to-talk-enabled', i18n.t('general.tooltips.pushToTalk'));
            pushToTalkToggleElement.addEventListener('change', (e) => {
                this.handlePttToggle(e);
            });
        }
        
        this.updatePttWarning();

        const validSelectors = ['#general-section .form-group:first-of-type .toggle-label', '#insertion-mode-label', '#general-section .form-group:first-of-type label'];
        for (const sel of validSelectors) {
             const el = document.querySelector(sel);
             if (el) {
                 new Tooltip(i18n.t('general.tooltips.insertionMode'), 'top').attachTo(el);
                 break;
             }
        }
    }
    
    addTooltip(id, text) {
        const el = document.getElementById(id);
        if (el) {
             const label = el.closest('.toggle-row')?.querySelector('.toggle-label');
             if (label) new Tooltip(text, 'top').attachTo(label);
        }
    }

    loadValues(settings) {
        if (settings.insertionMode) {
            const mode = settings.insertionMode === 'live_composition' && !/Mac/i.test(navigator.platform)
                ? 'typing' : settings.insertionMode;
            this.insertionModeField.setValue(mode);
            this.updateCompositionSetup();
        }
        if (settings.formatted !== undefined) {
            this.textFormattedToggle.setValue(settings.formatted);
        }
        if (settings.smartTranscriptionEnabled !== undefined) {
            this.smartTranscriptionToggle.setValue(settings.smartTranscriptionEnabled);
        } else {
            this.smartTranscriptionToggle.setValue(true);
        }
        if (settings.voiceCommandsEnabled !== undefined) {
            this.voiceCommandsToggle.setValue(settings.voiceCommandsEnabled);
        }
        if (settings.audioCuesEnabled !== undefined) {
            this.audioCuesToggle.setValue(settings.audioCuesEnabled);
        }
        if (settings.pushToTalkEnabled !== undefined) {
            this.pushToTalkToggle.setValue(settings.pushToTalkEnabled);
        }
        if (settings.provider) {
            this.updateSmartTranscriptionVisibility(settings.provider);
        }
    }

    getValues() {
        return {
            insertionMode: this.insertionModeField.getValue(),
            formatted: this.textFormattedToggle.getValue(),
            smartTranscriptionEnabled: this.smartTranscriptionToggle.getValue(),
            voiceCommandsEnabled: this.voiceCommandsToggle.getValue(),
            audioCuesEnabled: this.audioCuesToggle.getValue(),
            pushToTalkEnabled: this.pushToTalkToggle.getValue()
        };
    }

    updateSmartTranscriptionVisibility(provider) {
        const smartGroup = document.getElementById('smart-transcription-group');
        if (smartGroup) {
            smartGroup.style.display = (provider === 'gemini-transcribe' || provider === 'gemini-live' || provider === 'gemini-transcribe-live-1') ? 'flex' : 'none';
        }
    }
    
    handlePttToggle(event) {
        const currentProvider = document.getElementById('api-service')?.value || 'groq';
        const streamingProviders = ['deepgram', 'cartesia', 'voxtral', 'elevenlabs'];
        const isStreamingProvider = streamingProviders.includes(currentProvider);
        
        if (event.target.checked && isStreamingProvider) {
            event.preventDefault();
            event.target.checked = false;
            this.showTemporaryWarning();
        } else {
            this.updatePttWarning();
        }
    }
    
    showTemporaryWarning() {
        const pttWarning = document.getElementById('ptt-warning');
        if (pttWarning) {
            pttWarning.style.display = 'block';
            if (this.warningTimeout) {
                clearTimeout(this.warningTimeout);
            }
            this.warningTimeout = setTimeout(() => {
                pttWarning.style.display = 'none';
            }, 6000);
        }
    }
    
    updatePttWarning() {
        const pttWarning = document.getElementById('ptt-warning');
        const pttToggle = document.getElementById('push-to-talk-enabled');
        const pttEnabled = pttToggle?.checked || false;
        const currentProvider = document.getElementById('api-service')?.value || 'groq';
        
        const streamingProviders = ['deepgram', 'cartesia', 'voxtral', 'elevenlabs'];
        const isStreamingProvider = streamingProviders.includes(currentProvider);
        
        if (pttEnabled && isStreamingProvider && pttToggle) {
            pttToggle.checked = false;
            this.showTemporaryWarning();
            return;
        }
        
        if (pttWarning) {
            if (this.warningTimeout) {
                clearTimeout(this.warningTimeout);
                this.warningTimeout = null;
            }
            pttWarning.style.display = 'none';
        }
    }
}
