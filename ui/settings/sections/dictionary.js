import { SliderField } from '../components/slider-field.js';
import { DictionaryReplacements } from '../components/dictionary-replacements.js';
import { CustomWordsList } from '../components/custom-words-list.js';
import { ToggleSwitch } from '../components/toggle-switch.js';
import { Tooltip } from '../../shared/tooltip.js';
import { i18n } from '../../shared/i18n.js';

export class DictionarySection {
    constructor() {
        this.provider = '';
        // Word correction components
        this.wordCorrectionToggle = new ToggleSwitch('word-correction-enabled', i18n.t('transcription.useDictionary'));
        
        this.wordCorrectionThreshold = new SliderField(
            'word-correction-threshold',
            i18n.t('transcription.threshold'),
            0.05, // min
            0.50, // max
            0.01, // step
            0.18, // default
            'transcription.tooltips.threshold' // tooltip key
        );

        this.customWordsList = new CustomWordsList('custom-words', i18n.t('transcription.customWords'));
        this.replacements = new DictionaryReplacements();
    }

    render() {
        const section = document.createElement('div');
        section.className = 'settings-section';
        section.id = 'dictionary-section';
        const title = document.createElement('h2');
        title.className = 'section-title';
        title.textContent = i18n.t('transcription.dictionary');
        section.appendChild(title);
        // Word Correction section
        const wordCorrectionGroup = document.createElement('div');
        wordCorrectionGroup.className = 'settings-group';

        wordCorrectionGroup.appendChild(this.wordCorrectionToggle.render());

        const wordCorrectionBody = document.createElement('div');
        wordCorrectionBody.className = 'settings-group-body';
        wordCorrectionBody.id = 'word-correction-body';
        wordCorrectionBody.style.transition = 'opacity 0.2s ease, pointer-events 0.2s ease';
        
        const description = document.createElement('p');
        description.className = 'dictionary-description';
        description.textContent = i18n.t('transcription.dictionaryHelp');
        wordCorrectionBody.appendChild(description);
        wordCorrectionBody.appendChild(this.wordCorrectionThreshold.render());
        wordCorrectionBody.appendChild(this.customWordsList.render());
        wordCorrectionBody.appendChild(this.replacements.render());
        wordCorrectionGroup.appendChild(wordCorrectionBody);

        section.appendChild(wordCorrectionGroup);
        
        return section;
    }

    initialize() {
        const label = document.getElementById('word-correction-enabled')?.closest('.toggle-row')?.querySelector('.toggle-label');
        new Tooltip(i18n.t('transcription.dictionaryTooltip'), 'top').attachTo(label);
        this.customWordsList.onChange(() => this.updateDictionaryMode());
        this.wordCorrectionToggle.onChange(enabled => this.updateWordCorrectionState(enabled));
    }

    setProvider(provider) {
        this.provider = provider;
        this.updateDictionaryMode();
    }

    updateDictionaryMode(provider = this.provider) {
        const usesHints = ['gemini', 'gemini-transcribe', 'gemini-live', 'gemini-transcribe-live-1'].includes(provider)
            && this.customWordsList.getValue().some(word => word.trim());
        const slider = document.getElementById(this.wordCorrectionThreshold.id);
        const container = document.getElementById(`${this.wordCorrectionThreshold.id}-container`);
        if (slider) slider.disabled = usesHints;
        if (container) { container.style.opacity = usesHints ? '0.5' : '1'; }
    }

    updateWordCorrectionState(enabled) {
        const body = document.getElementById('word-correction-body');
        if (body) {
            if (enabled) {
                body.style.opacity = '1';
                body.style.pointerEvents = 'auto';
            } else {
                body.style.opacity = '0.5';
                body.style.pointerEvents = 'none';
            }
        }
    }

    loadValues(settings) {
        this.provider = settings.provider;
        if (settings.wordCorrectionThreshold !== undefined) {
            this.wordCorrectionThreshold.setValue(settings.wordCorrectionThreshold);
        }
        if (settings.customWords) {
            this.customWordsList.setValue(settings.customWords);
        }
        this.replacements.setValue(settings.dictionaryReplacements || []);
        this.updateDictionaryMode();
        if (settings.wordCorrectionEnabled !== undefined) {
            this.wordCorrectionToggle.setValue(settings.wordCorrectionEnabled);
            requestAnimationFrame(() => {
                this.updateWordCorrectionState(settings.wordCorrectionEnabled);
            });
        }
    }

    getValues() {
        return {
            wordCorrectionThreshold: this.wordCorrectionThreshold.getValue(),
            customWords: this.customWordsList.getValue(),
            dictionaryReplacements: this.replacements.getValue(),
            wordCorrectionEnabled: this.wordCorrectionToggle.getValue()
        };
    }
}
