import { ShortcutInput } from '../components/shortcut-input.js';
import { i18n } from '../../shared/i18n.js';

const globePath = 'M10 2.125a7.875 7.875 0 1 1 0 15.75 7.875 7.875 0 0 1 0-15.75m-2.113 8.5c.056 1.691.338 3.188.753 4.28.233.614.495 1.068.755 1.358s.465.362.605.362.346-.073.605-.362c.26-.29.522-.744.755-1.358.415-1.092.697-2.589.753-4.28zm-4.482 0a6.63 6.63 0 0 0 4.493 5.657 7 7 0 0 1-.427-.933c-.477-1.257-.777-2.91-.834-4.724zm9.958 0c-.057 1.814-.357 3.467-.834 4.724a7 7 0 0 1-.428.933 6.63 6.63 0 0 0 4.494-5.657zm-1.262-6.908c.157.285.301.6.428.934.477 1.257.777 2.91.834 4.724h3.232A6.63 6.63 0 0 0 12.1 3.717M10 3.375c-.14 0-.346.073-.605.362-.26.29-.522.744-.755 1.358-.415 1.092-.697 2.589-.753 4.28h4.226c-.056-1.691-.338-3.188-.753-4.28-.233-.614-.495-1.068-.755-1.358s-.465-.362-.605-.362m-2.102.342a6.63 6.63 0 0 0-4.493 5.658h3.232c.057-1.814.357-3.467.834-4.724q.191-.504.427-.934';

// Keep defaults in step with the backend; saved custom bindings are preserved.
const defaultShortcut = key => `Ctrl+Shift+${key}`;

/**
 * Keyboard Shortcuts settings section
 */
export class ShortcutsSection {
    constructor() {
        this.saveCallback = null;
        
        this.toggleRecordingInput = new ShortcutInput(
            'shortcut-toggle-recording',
            i18n.t('shortcuts.toggleRecording'),
            defaultShortcut('D'),
            i18n.t('shortcuts.tooltips.toggleRecording')
        );
        
        this.rewriteInput = new ShortcutInput(
            'shortcut-rewrite',
            i18n.t('shortcuts.rewrite'),
            defaultShortcut('R'),
            i18n.t('shortcuts.tooltips.rewrite')
        );
        
        this.toggleViewInput = new ShortcutInput(
            'shortcut-toggle-view',
            i18n.t('shortcuts.toggleView'),
            defaultShortcut('V'),
            i18n.t('shortcuts.tooltips.toggleView')
        );
        
        this.toggleSettingsInput = new ShortcutInput(
            'shortcut-toggle-settings',
            i18n.t('shortcuts.toggleSettings'),
            defaultShortcut('S'),
            i18n.t('shortcuts.tooltips.toggleSettings')
        );
        
        this.toggleDebugInput = new ShortcutInput(
            'shortcut-toggle-debug',
            i18n.t('shortcuts.toggleDebug'),
            defaultShortcut('L'),
            i18n.t('shortcuts.tooltips.toggleDebug')
        );
        
        this.closeAppInput = new ShortcutInput(
            'shortcut-close-app',
            i18n.t('shortcuts.closeApp'),
            defaultShortcut('X'),
            i18n.t('shortcuts.tooltips.closeApp')
        );
    }

    render() {
        const section = document.createElement('div');
        section.className = 'settings-section';
        section.id = 'shortcuts-section';
        
        const title = document.createElement('h2');
        title.textContent = i18n.t('shortcuts.title');
        title.className = 'section-title';
        section.appendChild(title);
        
        section.appendChild(this.toggleRecordingInput.render());
        section.appendChild(this.rewriteInput.render());
        section.appendChild(this.toggleViewInput.render());
        section.appendChild(this.toggleSettingsInput.render());
        section.appendChild(this.toggleDebugInput.render());
        section.appendChild(this.closeAppInput.render());
        if (/Mac/i.test(navigator.platform)) {
            const setup = document.createElement('div');
            setup.className = 'shortcut-fn-setup';
            const row = document.createElement('div');
            row.className = 'about-row about-row-button';
            const label = document.createElement('span');
            label.className = 'about-label';
            label.textContent = 'Toggle Recording with Fn';
            const button = document.createElement('button');
            button.type = 'button';
            button.className = 'settings-action-button about-button';
            button.innerHTML = `<svg class="about-icon" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true"><path d="${globePath}"/></svg><span>Set Fn</span>`;
            button.addEventListener('click', () => {
                const input = document.getElementById('shortcut-toggle-recording');
                this.toggleRecordingInput.setValue('Fn');
                input.blur();
                this.toggleRecordingInput.changeCallback?.('Fn');
                input.dispatchEvent(new Event('change', { bubbles: true }));
            });
            const help = document.createElement('div');
            help.id = 'shortcut-toggle-recording-fn-help';
            help.className = 'settings-description';
            help.hidden = true;
            const macSetup = document.createElement('p');
            macSetup.append(document.createTextNode('In macOS System Settings → Keyboard, set “Press '));
            const globe = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
            globe.setAttribute('viewBox', '0 0 20 20');
            globe.setAttribute('fill', 'currentColor');
            globe.setAttribute('aria-label', 'Globe');
            globe.setAttribute('role', 'img');
            globe.classList.add('fn-inline-globe');
            const globeShape = document.createElementNS('http://www.w3.org/2000/svg', 'path');
            globeShape.setAttribute('d', globePath);
            globe.append(globeShape);
            macSetup.append(globe, document.createTextNode(' key to” to “Do Nothing”.'));
            const usage = document.createElement('p');
            usage.textContent = 'Press Fn to start or stop recording. With Push-to-Talk on, hold Fn to record and release to stop. To keep recording hands-free, press Space while holding Fn; press Fn again to stop.';
            help.append(macSetup, usage);
            row.append(label, button);
            setup.append(row, help);
            section.appendChild(setup);
        }
        
        return section;
    }

    initialize() {
        // Set up onChange handlers to trigger auto-save
        const inputs = [
            this.toggleRecordingInput,
            this.rewriteInput,
            this.toggleViewInput,
            this.toggleSettingsInput,
            this.toggleDebugInput,
            this.closeAppInput
        ];
        
        const recordingField = document.getElementById('shortcut-toggle-recording');
        recordingField?.addEventListener('change', () => {
            const help = document.getElementById('shortcut-toggle-recording-fn-help');
            if (help) help.hidden = this.toggleRecordingInput.getValue() !== 'Fn';
        });
        inputs.forEach(input => {
            input.onChange(() => {
                if (this.saveCallback) {
                    this.saveCallback();
                }
            });
        });
    }
    
    setSaveCallback(callback) {
        this.saveCallback = callback;
    }

    loadValues(settings) {
        if (settings.keyboardShortcuts) {
            const shortcuts = settings.keyboardShortcuts;
            this.toggleRecordingInput.setValue(shortcuts.toggleRecording || '');
            this.rewriteInput.setValue(shortcuts.rewrite || '');
            this.toggleViewInput.setValue(shortcuts.toggleView || '');
            this.toggleSettingsInput.setValue(shortcuts.toggleSettings || '');
            this.toggleDebugInput.setValue(shortcuts.toggleDebug || '');
            this.closeAppInput.setValue(shortcuts.closeApp || '');
        }
    }

    getValues() {
        return {
            keyboardShortcuts: {
                toggleRecording: this.toggleRecordingInput.getValue(),
                rewrite: this.rewriteInput.getValue(),
                toggleView: this.toggleViewInput.getValue(),
                toggleSettings: this.toggleSettingsInput.getValue(),
                toggleDebug: this.toggleDebugInput.getValue(),
                closeApp: this.closeAppInput.getValue(),
            }
        };
    }
}
