import { ToggleSwitch } from '../components/toggle-switch.js';
import { SelectField } from '../components/select-field.js';
import { Tooltip } from '../../shared/tooltip.js';
import { i18n } from '../../shared/i18n.js';

/**
 * UI settings section
 */
export class UISection {
    constructor() {
        this.darkModeToggle = new ToggleSwitch('dark-mode-enabled', i18n.t('interface.darkMode'));
        this.compactModeToggle = new ToggleSwitch('compact-mode-enabled', i18n.t('interface.compactMode'));
        this.visualizationField = new SelectField('visualization-style', i18n.t('interface.visualization'), [
            { value: 'bars', label: i18n.t('interface.visualizationBars') },
            { value: 'glowing_wave', label: i18n.t('interface.visualizationWave') }
        ]);
        this.startHiddenToggle = new ToggleSwitch('start-hidden', i18n.t('interface.startHidden'));
        this.closeToTrayToggle = new ToggleSwitch('close-to-tray', i18n.t('interface.closeToTray'));
        this.autostartToggle = new ToggleSwitch('autostart-enabled', /Mac/i.test(navigator.platform)
            ? 'Launch at login' : i18n.t('interface.autostart'));
        this.transcriptOverlayPreference = true;
        this.transcriptOverlayToggle = new ToggleSwitch('show-transcript-overlay', i18n.t('interface.transcriptOverlay', 'Transcript Overlay'));
        
        this.languageField = new SelectField('app-language-select', i18n.t('interface.language'), [
            { value: 'en', label: 'English' },
            { value: 'it', label: 'Italiano' },
            { value: 'es', label: 'Español' },
            { value: 'fr', label: 'Français' },
            { value: 'de', label: 'Deutsch' },
            { value: 'nl', label: 'Nederlands' },
            { value: 'pt', label: 'Português' },
            { value: 'zh', label: '中文' },
            { value: 'ja', label: '日本語' },
            { value: 'ru', label: 'Русский' }
        ]);
    }

    render() {
        const section = document.createElement('div');
        section.className = 'settings-section';
        section.id = 'ui-section';
        
        const title = document.createElement('h2');
        title.textContent = i18n.t('interface.title');
        title.className = 'section-title';
        section.appendChild(title);
        
        // Appearance group
        const appearanceGroup = document.createElement('div');
        appearanceGroup.className = 'settings-group';

        const appearanceLabel = document.createElement('div');
        appearanceLabel.className = 'settings-group-label';
        appearanceLabel.textContent = i18n.t('interface.appearance');
        appearanceGroup.appendChild(appearanceLabel);

        const appearanceBody = document.createElement('div');
        appearanceBody.className = 'settings-group-body';
        appearanceBody.appendChild(this.languageField.render());
        appearanceBody.appendChild(this.darkModeToggle.render());
        appearanceBody.appendChild(this.compactModeToggle.render());
        appearanceBody.appendChild(this.visualizationField.render());
        appearanceGroup.appendChild(appearanceBody);
        section.appendChild(appearanceGroup);
        
        // Behavior group
        const behaviorGroup = document.createElement('div');
        behaviorGroup.className = 'settings-group';

        const behaviorLabel = document.createElement('div');
        behaviorLabel.className = 'settings-group-label';
        behaviorLabel.textContent = i18n.t('interface.behavior');
        behaviorGroup.appendChild(behaviorLabel);

        const behaviorBody = document.createElement('div');
        behaviorBody.className = 'settings-group-body';
        behaviorBody.appendChild(this.startHiddenToggle.render());
        behaviorBody.appendChild(this.autostartToggle.render());
        behaviorBody.appendChild(this.closeToTrayToggle.render());
        behaviorBody.appendChild(this.transcriptOverlayToggle.render());
        behaviorGroup.appendChild(behaviorBody);
        section.appendChild(behaviorGroup);
        
        return section;
    }

    initialize(saveSettingsFn) {
        // Language - trigger save and reload on change
        this.languageField.onChange(async (value) => {
            if (saveSettingsFn) {
                await saveSettingsFn();
                window.location.reload();
            }
        });

        // Add tooltip to language label
        const languageLabel = document.querySelector('label[for="app-language-select"]');
        if (languageLabel) {
            new Tooltip(i18n.t('interface.tooltips.language'), 'top').attachTo(languageLabel);
        }
        
        // Add tooltip to dark mode toggle
        const darkModeToggleElement = document.getElementById('dark-mode-enabled');
        if (darkModeToggleElement) {
            const labelElement = darkModeToggleElement.closest('.toggle-row')?.querySelector('.toggle-label');
            if (labelElement) {
                new Tooltip(i18n.t('interface.tooltips.darkMode'), 'top').attachTo(labelElement);
            }
            
            // Handle theme change
            darkModeToggleElement.addEventListener('change', (e) => {
                this.handleThemeToggle(e.target.checked);
            });
        }
        
        // Add tooltip to start hidden toggle
        this.addTooltip('start-hidden', i18n.t('interface.tooltips.startHidden'));
        
        // Add tooltip to close to tray toggle
        this.addTooltip('close-to-tray', i18n.t('interface.tooltips.closeToTray'));
        
        document.getElementById('insertion-mode')?.addEventListener('change', () => {
            this.updateTranscriptOverlayAvailability();
        });
        this.transcriptOverlayToggle.onChange(value => {
            this.transcriptOverlayPreference = value;
        });

        // Add tooltip to transcript overlay toggle
        this.addTooltip('show-transcript-overlay', i18n.t('interface.tooltips.transcriptOverlay', 'Show partial transcription as a subtitle overlay while recording'));
        
        // Add tooltip to autostart toggle and handle change
        const autostartToggleElement = document.getElementById('autostart-enabled');
        if (autostartToggleElement) {
            const labelElement = autostartToggleElement.closest('.toggle-row')?.querySelector('.toggle-label');
            if (labelElement) {
                new Tooltip(/Mac/i.test(navigator.platform)
                    ? 'Open Dictate automatically when you log in to macOS'
                    : i18n.t('interface.tooltips.autostart'), 'top').attachTo(labelElement);
            }
            
            autostartToggleElement.addEventListener('change', (e) => {
                this.handleAutostartToggle(e.target.checked);
            });
        }
        
        // Add tooltip and handler for compact mode toggle
        const compactModeToggleElement = document.getElementById('compact-mode-enabled');
        if (compactModeToggleElement) {
            const labelElement = compactModeToggleElement.closest('.toggle-row')?.querySelector('.toggle-label');
            if (labelElement) {
                new Tooltip(i18n.t('interface.tooltips.compactMode'), 'top').attachTo(labelElement);
            }
            
            compactModeToggleElement.addEventListener('change', (e) => {
                this.handleCompactModeToggle(e.target.checked);
            });
        }
    }
    
    addTooltip(id, text) {
        const el = document.getElementById(id);
        if (el) {
             const label = el.closest('.toggle-row')?.querySelector('.toggle-label');
             if (label) new Tooltip(text, 'top').attachTo(label);
        }
    }

    updateTranscriptOverlayAvailability() {
        const input = document.getElementById('show-transcript-overlay');
        if (!input) return;
        const liveComposition = /Mac/i.test(navigator.platform)
            && document.getElementById('insertion-mode')?.value === 'live_composition';
        input.disabled = liveComposition;
        input.checked = liveComposition ? false : this.transcriptOverlayPreference;
        input.closest('.toggle-row')?.classList.toggle('toggle-row-disabled', liveComposition);
    }

    loadValues(settings) {
        this.visualizationField.setValue(settings.visualizationStyle || 'bars');
        if (settings.darkModeEnabled !== undefined) {
            this.darkModeToggle.setValue(settings.darkModeEnabled);
        }
        if (settings.startHidden !== undefined) {
            this.startHiddenToggle.setValue(settings.startHidden);
        }
        if (settings.closeToTray !== undefined) {
            this.closeToTrayToggle.setValue(settings.closeToTray);
        }
        if (settings.autostartEnabled !== undefined) {
            this.autostartToggle.setValue(settings.autostartEnabled);
        }
        if (settings.appLanguage !== undefined) {
            this.languageField.setValue(settings.appLanguage);
        }
        if (settings.compactMode !== undefined) {
            this.compactModeToggle.setValue(settings.compactMode);
        }
        if (settings.showTranscriptOverlay !== undefined) {
            this.transcriptOverlayPreference = settings.showTranscriptOverlay;
        }
        this.updateTranscriptOverlayAvailability();
    }

    getValues() {
        // Note: compactMode is NOT included here - it's handled by toggle_compact_mode command
        return {
            darkModeEnabled: this.darkModeToggle.getValue(),
            visualizationStyle: this.visualizationField.getValue(),
            startHidden: this.startHiddenToggle.getValue(),
            closeToTray: this.closeToTrayToggle.getValue(),
            autostartEnabled: this.autostartToggle.getValue(),
            appLanguage: this.languageField.getValue(),
            // Save the user's preference even when the control is disabled.
            showTranscriptOverlay: this.transcriptOverlayPreference
        };
    }
    
    handleThemeToggle(isDarkMode) {
        const theme = isDarkMode ? 'dark' : 'light';
        document.documentElement.setAttribute('data-theme', theme);
        if (window.__TAURI__?.core?.invoke) {
            window.__TAURI__.core.invoke('apply_theme', { theme });
        }
    }
    
    handleAutostartToggle(enabled) {
        if (window.__TAURI__?.core?.invoke) {
            window.__TAURI__.core.invoke('set_autostart_enabled', { enabled })
                .catch((error) => {
                    console.error('Failed to set autostart:', error);
                    this.autostartToggle.setValue(!enabled);
                    if (/Mac/i.test(navigator.platform)) {
                        window.alert(String(error));
                        window.__TAURI__.core.invoke('get_autostart_enabled')
                            .then(actual => this.autostartToggle.setValue(actual))
                            .catch(() => {});
                    }
                });
        }
    }
    
    handleCompactModeToggle(enabled) {
        // Emit the same toggle-view event that the keyboard shortcut uses
        // This ensures consistent behavior and proper sync
        if (window.__TAURI__?.core?.invoke) {
            window.__TAURI__.core.invoke('emit_toggle_view')
                .catch((error) => {
                    console.error('Failed to emit toggle view:', error);
                    this.compactModeToggle.setValue(!enabled);
                });
        }
    }
}
