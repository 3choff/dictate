export function createSettingsBackup() {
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
    for (const [action, title] of [['export_settings', 'Export'], ['import_settings', 'Import'], ['reset_settings', 'Reset']]) {
        const button = document.createElement('button');
        button.type = 'button';
        button.className = 'settings-action-button';
        button.textContent = title;
        button.addEventListener('click', () => document.dispatchEvent(new CustomEvent('settings-backup-action', { detail: action })));
        actions.append(button);
    }
    const status = document.createElement('p');
    status.id = 'settings-operation-status';
    status.className = 'settings-description';
    status.setAttribute('role', 'status');
    body.append(description, actions, status);
    group.append(heading, body);
    return group;
}
