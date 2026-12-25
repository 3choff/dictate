import { i18n } from '../../shared/i18n.js';

export class DictionaryReplacements {
    constructor() { this.rules = []; }

    render() {
        const container = document.createElement('div');
        container.className = 'dictionary-replacements';
        const label = document.createElement('label');
        label.className = 'custom-words-label';
        label.htmlFor = 'dictionary-wrong';
        label.textContent = i18n.t('transcription.replacements');
        container.append(label);
        const row = document.createElement('div');
        row.className = 'focus-gradient-border dictionary-replacement-entry';
        const fields = document.createElement('div');
        fields.className = 'dictionary-replacement-fields';
        row.append(fields);
        const field = (id, key) => {
            const input = document.createElement('input');
            input.type = 'text'; input.id = id; input.maxLength = 250;
            input.className = 'custom-words-input';
            input.placeholder = i18n.t(`transcription.${key}`);
            input.setAttribute('aria-label', input.placeholder);
            fields.append(input);
            input.addEventListener('keydown', event => {
                if (event.key === 'Enter' && !event.isComposing) { event.preventDefault(); this.add(); }
            });
            return input;
        };
        this.wrong = field('dictionary-wrong', 'replaceFrom');
        const arrow = document.createElement('span');
        arrow.className = 'dictionary-replacement-arrow';
        arrow.textContent = '→';
        arrow.setAttribute('aria-hidden', 'true');
        fields.append(arrow);
        this.right = field('dictionary-right', 'replaceWith');
        const add = document.createElement('button');
        add.type = 'button'; add.className = 'custom-words-add-btn';
        add.innerHTML = '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg>';
        add.setAttribute('aria-label', i18n.t('transcription.addButton'));
        add.addEventListener('click', () => this.add());
        row.append(add);
        this.list = document.createElement('div');
        this.list.className = 'dictionary-replacement-list custom-words-list';
        container.append(row, this.list);
        this.renderList();
        return container;
    }

    add() {
        const wrong = this.wrong.value.trim(); const right = this.right.value.trim();
        if (!wrong || !right || this.rules.length >= 1000) return;
        const existing = this.rules.findIndex(rule => rule.wrong.toLocaleLowerCase() === wrong.toLocaleLowerCase());
        if (existing >= 0) this.rules[existing] = { wrong, right };
        else this.rules.push({ wrong, right });
        this.wrong.value = ''; this.right.value = '';
        this.renderList(); this.changed(); this.wrong.focus();
    }

    changed() { this.wrong.dispatchEvent(new Event('change', { bubbles: true })); }
    renderList() {
        if (!this.list) return;
        this.list.replaceChildren();
        this.rules.forEach((rule, index) => {
            const border = document.createElement('div');
            border.className = 'focus-gradient-border dictionary-chip-border';
            const row = document.createElement('div');
            row.className = 'custom-words-tag dictionary-replacement-row';
            const text = document.createElement('span');
            text.textContent = `${rule.wrong} → ${rule.right}`;
            text.title = text.textContent;
            const remove = document.createElement('button');
            remove.type = 'button'; remove.className = 'custom-words-remove-btn'; remove.textContent = '×';
            remove.setAttribute('aria-label', `${i18n.t('transcription.removeReplacement')}: ${rule.wrong}`);
            remove.addEventListener('click', () => {
                this.rules.splice(index, 1); this.renderList(); this.changed();
            });
            row.append(text, remove); border.append(row); this.list.append(border);
        });
    }
    setValue(rules) { this.rules = Array.isArray(rules) ? rules.map(rule => ({ ...rule })) : []; this.renderList(); }
    getValue() { return this.rules.map(rule => ({ ...rule })); }
}
