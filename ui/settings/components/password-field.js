const eyeIcon = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12Z"/><circle cx="12" cy="12" r="3"/></svg>';
const eyeOffIcon = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10.6 5.1A11 11 0 0 1 12 5c6.5 0 10 7 10 7a17 17 0 0 1-3.1 3.9M6.2 6.2A18 18 0 0 0 2 12s3.5 7 10 7a11 11 0 0 0 5.8-1.8M9.9 9.9a3 3 0 0 0 4.2 4.2M3 3l18 18"/></svg>';

export class PasswordField {
    constructor(id, label, placeholder) {
        this.id = id;
        this.label = label;
        this.placeholder = placeholder;
        this.provider = id.replace(/^rewrite/, '').replace(/ApiKey$/, '').toLowerCase();
        this.saved = false;
        this.storedValue = '';
    }

    render() {
        const container = document.createElement('div');
        container.className = 'form-group credential-field';
        container.id = this.id + '-group';
        const label = document.createElement('label');
        label.htmlFor = this.id;
        label.textContent = this.label;
        const wrapper = document.createElement('div');
        wrapper.className = 'focus-gradient-border';
        const inputWrapper = document.createElement('div');
        inputWrapper.className = 'input-with-eye';
        this.input = document.createElement('input');
        Object.assign(this.input, { id: this.id, type: 'password', placeholder: this.placeholder, autocomplete: 'off', spellcheck: false });
        this.input.dataset.credentialInput = 'true';
        this.input.setAttribute('aria-describedby', this.id + '-status');
        const eye = document.createElement('button');
        eye.type = 'button';
        eye.className = 'eye-toggle';
        eye.innerHTML = eyeIcon;
        this.eye = eye;
        eye.setAttribute('aria-label', 'Show API key');
        eye.setAttribute('aria-pressed', 'false');
        eye.addEventListener('click', () => {
            this.input.type = this.input.type === 'password' ? 'text' : 'password';
            this.updateVisibilityControl();
        });
        inputWrapper.append(this.input, eye);
        wrapper.append(inputWrapper);
        const actions = document.createElement('div');
        actions.className = 'credential-actions';
        this.save = document.createElement('button');
        this.save.type = 'button';
        this.save.className = 'settings-action-button';
        this.remove = document.createElement('button');
        this.remove.type = 'button';
        this.remove.className = 'settings-action-button';
        this.remove.textContent = 'Delete saved key…';
        this.status = document.createElement('p');
        this.status.id = this.id + '-status';
        this.status.className = 'settings-description';
        this.status.setAttribute('role', 'status');
        this.input.addEventListener('input', () => this.updateSaveState());
        this.save.addEventListener('click', () => this.change('save_api_key'));
        this.remove.addEventListener('click', () => this.change('delete_api_key'));
        actions.append(this.save, this.remove);
        container.append(label, wrapper, actions, this.status);
        this.setSaved(this.saved);
        return container;
    }

    async change(command) {
        const enteredKey = this.input.value.trim();
        this.save.disabled = this.remove.disabled = this.input.disabled = this.eye.disabled = true;
        try {
            const result = await window.__TAURI__.core.invoke(command, {
                provider: this.provider, ...(command === 'save_api_key' ? { key: enteredKey } : {})
            });
            if (result !== false) {
                this.setSaved(command === 'save_api_key');
                this.setStoredValue(command === 'save_api_key' ? enteredKey : '');
                document.dispatchEvent(new CustomEvent('credential-updated'));
            }
        } catch (error) {
            this.status.classList.remove("setup-success");
            this.status.textContent = String(error);
        } finally {
            this.input.disabled = this.eye.disabled = false;
            this.updateSaveState();
            this.remove.disabled = !this.saved;
        }
    }

    setSaved(saved, clear = true) {
        this.saved = saved;
        if (!this.input) return;
        if (clear) { this.input.value = ''; this.storedValue = ''; this.mask(); }
        this.input.placeholder = this.placeholder;
        this.save.textContent = saved ? 'Replace key' : 'Save key';
        this.updateSaveState();
        this.remove.disabled = !saved;
        this.status.classList.toggle('setup-success', saved);
        this.status.textContent = saved ? 'API key saved.' : 'No API key saved.';
    }

    updateSaveState() {
        if (this.save && this.input) {
            this.save.disabled = !this.input.value.trim() || this.input.value.trim() === this.storedValue;
        }
    }

    mask() {
        this.input.type = 'password';
        this.updateVisibilityControl();
    }

    updateVisibilityControl() {
        if (!this.eye) return;
        const revealed = this.input.type === 'text';
        this.eye.innerHTML = revealed ? eyeOffIcon : eyeIcon;
        this.eye.setAttribute('aria-label', revealed ? 'Hide API key' : 'Show API key');
        this.eye.setAttribute('aria-pressed', String(revealed));
    }

    setStoredValue(value) {
        if (!this.input) return;
        const edited = this.input.value !== this.storedValue;
        this.storedValue = value || '';
        if (!edited) { this.input.value = this.storedValue; this.mask(); }
        this.updateSaveState();
    }

}
