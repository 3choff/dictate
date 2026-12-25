import { i18n } from '../../shared/i18n.js';

/**
 * Custom Words List component for managing word corrections
 */
export class CustomWordsList {
    constructor(id, label) {
        this.id = id;
        this.label = label;
        this.words = [];
        this.onChangeCallback = null;
    }

    render() {
        const container = document.createElement('div');
        container.className = 'custom-words-container';
        container.id = `${this.id}-container`;

        // Label
        const labelEl = document.createElement('label');
        labelEl.className = 'custom-words-label';
        labelEl.htmlFor = this.id;
        labelEl.textContent = this.label;
        container.appendChild(labelEl);

        // Input row
        const inputRow = document.createElement('div');
        inputRow.className = 'custom-words-input-row';

        // Gradient border wrapper for input
        const wrapper = document.createElement('div');
        wrapper.className = 'focus-gradient-border custom-word-entry';

        const input = document.createElement('input');
        input.type = 'text';
        input.id = this.id;
        input.className = 'custom-words-input';
        input.placeholder = i18n.t('transcription.customWordsPlaceholder');
        
        wrapper.appendChild(input);
        inputRow.appendChild(wrapper);

        const addButton = document.createElement('button');
        addButton.type = 'button';
        addButton.className = 'custom-words-add-btn';
        addButton.setAttribute('aria-label', i18n.t('transcription.addButton'));
        addButton.title = i18n.t('transcription.addButton');
        addButton.innerHTML = '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg>';
        addButton.addEventListener('click', () => { this.addWord(); input.focus(); });
        wrapper.appendChild(addButton);

        container.appendChild(inputRow);

        // Enter key to add
        input.addEventListener('keydown', (e) => {
            if (e.key === 'Enter') {
                e.preventDefault();
                this.addWord();
            }
        });

        // Words list
        const wordsList = document.createElement('div');
        wordsList.className = 'custom-words-list';
        wordsList.id = `${this.id}-list`;
        container.appendChild(wordsList);

        return container;
    }

    addWord() {
        const input = document.getElementById(this.id);
        const word = input.value.trim();
        
        if (word && !this.words.includes(word)) {
            this.words.push(word);
            this.renderWordsList();
            input.value = '';
            input.dispatchEvent(new Event('change', { bubbles: true }));
            
            if (this.onChangeCallback) {
                this.onChangeCallback(this.words);
            }
        }
    }

    removeWord(word) {
        this.words = this.words.filter(w => w !== word);
        document.getElementById(this.id)?.dispatchEvent(new Event('change', { bubbles: true }));
        this.renderWordsList();
        
        if (this.onChangeCallback) {
            this.onChangeCallback(this.words);
        }
    }

    renderWordsList() {
        const listEl = document.getElementById(`${this.id}-list`);
        if (!listEl) return;

        listEl.innerHTML = '';

        if (this.words.length === 0) {
            const emptyMsg = document.createElement('div');
            emptyMsg.className = 'custom-words-empty';
            emptyMsg.textContent = i18n.t('transcription.noCustomWords');
            listEl.appendChild(emptyMsg);
            return;
        }

        this.words.forEach(word => {
            const border = document.createElement('div');
            border.className = 'focus-gradient-border dictionary-chip-border';
            const wordTag = document.createElement('div');
            wordTag.className = 'custom-words-tag';

            const wordText = document.createElement('span');
            wordText.className = 'custom-words-tag-text';
            wordText.textContent = word;
            wordText.title = word;
            wordTag.appendChild(wordText);

            const removeBtn = document.createElement('button');
            removeBtn.type = 'button';
            removeBtn.className = 'custom-words-remove-btn';
            removeBtn.innerHTML = '×';
            removeBtn.setAttribute('aria-label', `${i18n.t('transcription.removeReplacement')}: ${word}`);
            removeBtn.addEventListener('click', () => this.removeWord(word));
            wordTag.appendChild(removeBtn);

            border.appendChild(wordTag);
            listEl.appendChild(border);
        });
    }

    setValue(words) {
        this.words = Array.isArray(words) ? [...words] : [];
        this.renderWordsList();
    }

    getValue() {
        return [...this.words];
    }

    onChange(callback) {
        this.onChangeCallback = callback;
    }
}
