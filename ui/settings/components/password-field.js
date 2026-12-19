export class PasswordField {
    constructor(id, label, placeholder) {
        this.id = id;
        this.label = label;
        this.placeholder = placeholder;
        this.provider = id.replace(/^rewrite/, '').replace(/ApiKey$/, '').toLowerCase();
        this.saved = false;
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
        eye.innerHTML = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12Z"/><circle cx="12" cy="12" r="3"/></svg>';
        eye.setAttribute('aria-label', 'Show or hide the new API key');
        eye.addEventListener('click', () => {
            this.input.type = this.input.type === 'password' ? 'text' : 'password';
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
        this.input.addEventListener('input', () => { this.save.disabled = !this.input.value.trim(); });
        this.save.addEventListener('click', () => this.change('save_api_key'));
        this.remove.addEventListener('click', () => this.change('delete_api_key'));
        actions.append(this.save, this.remove);
        container.append(label, wrapper, actions, this.status);
        this.setSaved(this.saved);
        return container;
    }

    async change(command) {
        this.save.disabled = this.remove.disabled = this.input.disabled = true;
        try {
            const result = await window.__TAURI__.core.invoke(command, {
                provider: this.provider, ...(command === 'save_api_key' ? { key: this.input.value.trim() } : {})
            });
            if (result !== false) {
                this.setSaved(command === 'save_api_key');
                document.dispatchEvent(new CustomEvent('credential-updated'));
            }
        } catch (error) {
            this.status.textContent = String(error);
        } finally {
            this.input.disabled = false;
            this.save.disabled = !this.input.value.trim();
            this.remove.disabled = !this.saved;
        }
    }

    setSaved(saved, clear = true) {
        this.saved = saved;
        if (!this.input) return;
        if (clear) { this.input.value = ''; this.input.type = 'password'; }
        this.input.placeholder = saved ? 'Enter a replacement API key' : this.placeholder;
        this.save.textContent = saved ? 'Replace key' : 'Save key';
        this.save.disabled = !this.input.value.trim();
        this.remove.disabled = !saved;
        this.status.textContent = saved ? 'API key saved in the system credential store.' : 'No API key saved.';
    }

}
