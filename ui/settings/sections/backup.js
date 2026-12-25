import { createSettingsBackup } from '../components/settings-backup.js';

export class BackupSection {
    render() {
        const section = document.createElement('div');
        section.className = 'settings-section';
        section.id = 'backup-section';
        const title = document.createElement('h2');
        title.className = 'section-title';
        title.textContent = 'Backup';
        section.append(title, createSettingsBackup({ showHeading: false }));
        return section;
    }
}
