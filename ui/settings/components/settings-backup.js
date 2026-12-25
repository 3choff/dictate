import { resetIcon } from './reset-icon.js';

const folderPath = 'M2.12 12.7V7.3c0-.654 0-1.185.034-1.614.036-.437.112-.828.297-1.19l.117-.21a3.04 3.04 0 0 1 1.212-1.12l.138-.064c.324-.14.67-.202 1.053-.233.429-.035.96-.034 1.614-.034h.695c.143 0 .243 0 .341.006l.254.026a3.04 3.04 0 0 1 1.582.738l.245.24c.112.113.149.15.185.181l.11.091c.268.2.588.32.923.34l.26.003h2.511c.559 0 1.012 0 1.38.025.375.027.712.082 1.031.218l.264.128a3.04 3.04 0 0 1 1.34 1.477l.088.242c.074.245.11.503.13.782.026.366.026.815.026 1.368a.665.665 0 0 1-.665.665H3.45V12.7c0 .676 0 1.143.03 1.506.03.355.083.55.157.695l.065.119c.164.267.4.485.682.628l.12.052c.132.048.31.083.575.105.363.03.83.03 1.506.03h2.824l.135.014a.665.665 0 0 1 0 1.302l-.135.014H6.585c-.654 0-1.185 0-1.614-.034-.383-.031-.73-.094-1.053-.233l-.138-.064c-.5-.255-.92-.643-1.212-1.12l-.117-.21c-.185-.362-.261-.753-.297-1.19-.035-.429-.034-.96-.034-1.614m1.33-4.665h13.167a10 10 0 0 0-.02-.608 2.3 2.3 0 0 0-.077-.493l-.037-.105A1.7 1.7 0 0 0 15.73 6l-.148-.072c-.127-.054-.298-.093-.603-.114-.31-.022-.71-.023-1.287-.023H11.18l-.342-.006a3.04 3.04 0 0 1-1.639-.603l-.197-.161c-.074-.066-.143-.138-.244-.24L8.572 4.6a1.7 1.7 0 0 0-.89-.416l-.142-.015c-.048-.003-.1-.003-.26-.003h-.695c-.676 0-1.143 0-1.506.03a2.3 2.3 0 0 0-.575.105l-.12.052a1.7 1.7 0 0 0-.682.628l-.065.119c-.074.144-.128.34-.157.695-.03.363-.03.83-.03 1.506z';
const arrowPath = 'M15.031 12.168a.665.665 0 0 1 1.33 0v3.56l1.197-1.197.105-.085a.666.666 0 0 1 .837 1.026l-2.334 2.333a.665.665 0 0 1-.94 0l-2.334-2.333-.085-.105a.665.665 0 0 1 .921-.92l.105.084 1.198 1.198z';
function backupIcon(action) {
    if (action === 'reset_settings') return resetIcon('about-icon');
    const transform = action === 'import_settings' ? ' transform="translate(0 30) scale(1 -1)"' : '';
    return `<svg class="about-icon" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true"><path d="${folderPath}"/><path d="${arrowPath}"${transform}/></svg>`;
}

export function createSettingsBackup({ showHeading = true } = {}) {
    const group = document.createElement('div');
    group.className = 'settings-group settings-backup';
    const heading = document.createElement('div');
    heading.className = 'settings-group-label';
    heading.textContent = 'Backup';
    const body = document.createElement('div');
    body.className = 'settings-group-body';
    const description = document.createElement('p');
    description.className = 'settings-description';
    description.textContent = 'API keys are stored securely on this device and aren’t included in exported settings.';
    const actions = document.createElement('div');
    actions.className = 'settings-backup-actions';
    for (const [action, title, labelText] of [['export_settings', 'Export', 'Export settings'], ['import_settings', 'Import', 'Import settings'], ['reset_settings', 'Reset', 'Reset settings']]) {
        const row = document.createElement('div');
        row.className = 'about-row about-row-button';
        const label = document.createElement('span');
        label.className = 'about-label';
        label.textContent = labelText;
        const button = document.createElement('button');
        button.type = 'button';
        button.className = 'settings-action-button about-button';
        button.innerHTML = backupIcon(action);
        const buttonLabel = document.createElement('span');
        buttonLabel.textContent = title;
        button.append(buttonLabel);
        button.addEventListener('click', () => document.dispatchEvent(new CustomEvent('settings-backup-action', { detail: action })));
        row.append(label, button);
        actions.append(row);
    }
    const status = document.createElement('p');
    status.id = 'settings-operation-status';
    status.className = 'settings-description';
    status.setAttribute('role', 'status');
    body.append(description, actions, status);
    if (showHeading) group.append(heading);
    group.append(body);
    return group;
}
