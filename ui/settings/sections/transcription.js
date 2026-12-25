import { SelectField } from '../components/select-field.js';
import { PasswordField } from '../components/password-field.js';
import { i18n } from '../../shared/i18n.js';

/**
 * Transcription settings section
 */
export class TranscriptionSection {
    constructor() {
        this.languageField = new SelectField('language-select', i18n.t('transcription.language'), [
            { value: 'multilingual', label: i18n.t('transcription.languages.multilingual') },
            { value: 'en', label: i18n.t('transcription.languages.en') },
            { value: 'it', label: i18n.t('transcription.languages.it') },
            { value: 'es', label: i18n.t('transcription.languages.es') },
            { value: 'fr', label: i18n.t('transcription.languages.fr') },
            { value: 'de', label: i18n.t('transcription.languages.de') },
            { value: 'pt', label: i18n.t('transcription.languages.pt') },
            { value: 'ja', label: i18n.t('transcription.languages.ja') },
            { value: 'nl', label: i18n.t('transcription.languages.nl') },
            { value: 'zh', label: i18n.t('transcription.languages.zh') },
            { value: 'ru', label: i18n.t('transcription.languages.ru') }
        ]);

        this.providerField = new SelectField('api-service', i18n.t('transcription.model'), [
            { value: 'deepgram', label: 'Deepgram Nova 3 (Real-time)' },
            { value: 'elevenlabs', label: 'ElevenLabs Scribe v2 (Real-time)' },
            { value: 'cartesia', label: 'Cartesia Ink Whisper (Real-time)' },
            { value: 'voxtral', label: 'Mistral Voxtral (Real-time)' },
            { value: 'gemini-live', label: 'Gemini 3.5 Transcribe Live' },
            { value: 'gemini-transcribe-live-1', label: 'Gemini Transcribe Live 1' },
            { value: 'groq', label: 'Groq Whisper' },
            { value: 'sambanova', label: 'SambaNova Whisper' },
            { value: 'fireworks', label: 'Fireworks Whisper' },
            { value: 'crisperwhisper', label: 'CrisperWhisper 2.0' },
            { value: 'gemini', label: 'Gemini 3.5 Flash Lite' },
            { value: 'gemini-transcribe', label: 'Gemini 3.5 Transcribe' },
            { value: 'mistral', label: 'Mistral Voxtral' }
        ]);

        // API key fields
        const placeholder = i18n.t('transcription.apiKeys.placeholder');
        const apiKeyLabel = i18n.t('apiKey.label');
        this.apiKeyFields = {
            groq: new PasswordField('groqApiKey', `Groq ${apiKeyLabel}`, placeholder),
            deepgram: new PasswordField('deepgramApiKey', `Deepgram ${apiKeyLabel}`, placeholder),
            cartesia: new PasswordField('cartesiaApiKey', `Cartesia ${apiKeyLabel}`, placeholder),
            gemini: new PasswordField('geminiApiKey', `Gemini ${apiKeyLabel}`, placeholder),
            mistral: new PasswordField('mistralApiKey', `Mistral ${apiKeyLabel}`, placeholder),
            sambanova: new PasswordField('sambanovaApiKey', `SambaNova ${apiKeyLabel}`, placeholder),
            fireworks: new PasswordField('fireworksApiKey', `Fireworks ${apiKeyLabel}`, placeholder),
            elevenlabs: new PasswordField('elevenlabsApiKey', `ElevenLabs ${apiKeyLabel}`, placeholder),
            crisperwhisper: new PasswordField('crisperwhisperApiKey', `CrisperWhisper ${apiKeyLabel} (Optional)`, placeholder)
        };


    }

    render() {
        const section = document.createElement('div');
        section.className = 'settings-section';
        section.id = 'transcription-section';
        
        const title = document.createElement('h2');
        title.textContent = i18n.t('transcription.title');
        title.className = 'section-title';
        section.appendChild(title);
        
        section.appendChild(this.languageField.render());
        section.appendChild(this.providerField.render());
        
        // Add all API key fields (initially hidden)
        Object.entries(this.apiKeyFields).forEach(([provider, field]) => {
            const fieldEl = field.render();
            fieldEl.style.display = 'none';
            fieldEl.dataset.provider = provider;
            section.appendChild(fieldEl);
        });

        return section;
    }

    initialize(generalSection, dictionarySection) {
        // Store reference to general section for PTT warning updates
        this.generalSection = generalSection;
        
        // Set up change listener after DOM insertion
        this.providerField.onChange((value) => {
            this.updateApiKeyVisibility(value);
            this.updateLanguageLock(value);
            dictionarySection.setProvider(value);
            if (this.generalSection && this.generalSection.updatePttWarning) {
                this.generalSection.updatePttWarning();
            }
            if (this.generalSection && this.generalSection.updateSmartTranscriptionVisibility) {
                this.generalSection.updateSmartTranscriptionVisibility(value);
            }
        });

    }

    updateApiKeyVisibility(provider) {
        // Map providers sharing the same API key
        const keyMap = {
            'voxtral': 'mistral',
            'gemini-transcribe': 'gemini',
            'gemini-live': 'gemini',
            'gemini-transcribe-live-1': 'gemini'
        };
        const mappedProvider = keyMap[provider] || provider;

        Object.entries(this.apiKeyFields).forEach(([p, field]) => {
            const fieldEl = document.querySelector(`#${field.id}-group`);
            if (fieldEl) {
                fieldEl.style.display = 'none';
            }
        });
        
        const relevantField = this.apiKeyFields[mappedProvider];
        if (relevantField) {
            const fieldEl = document.querySelector(`#${relevantField.id}-group`);
            if (fieldEl) {
                fieldEl.style.display = 'block';
            }
        }
    }

    /**
     * Lock language to multilingual when Voxtral is selected (auto-detects language)
     */
    updateLanguageLock(provider) {
        const languageSelect = document.getElementById('language-select');
        if (!languageSelect) return;

        // Walk up to the .focus-gradient-border wrapper — this exists even before
        // createCustomSelect runs (it's created by SelectField.render())
        // so it works both at startup (loadValues) and on model-switch.
        const gradientBorder = languageSelect.closest('.focus-gradient-border');

        if (provider === 'voxtral') {
            this.languageField.setValue('multilingual');
            languageSelect.disabled = true;
            if (gradientBorder) gradientBorder.classList.add('select-disabled');
        } else {
            languageSelect.disabled = false;
            if (gradientBorder) gradientBorder.classList.remove('select-disabled');
        }
    }

    loadValues(settings) {
        if (settings.provider) {
            this.providerField.setValue(settings.provider);
            this.updateApiKeyVisibility(settings.provider);
            this.updateLanguageLock(settings.provider);
        }
        if (settings.language) {
            this.languageField.setValue(settings.language);
        }
        
        Object.entries(this.apiKeyFields).forEach(([provider, field]) => {
            field.setSaved(Boolean(settings.credentials?.[provider]));
        });

    }

    getValues() {
        const values = {
            provider: this.providerField.getValue(),
            language: this.languageField.getValue()
        };
        
        return values;
    }
}
