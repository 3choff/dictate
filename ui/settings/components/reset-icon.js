export const resetIconPaths = `<path d="M15.8 7.4A6.25 6.25 0 1 1 10 3.75h3.5"/><path d="M11.4 1.65l2.1 2.1-2.1 2.1"/>`;
export function resetIcon(className = '', size = 20) {
    return `<svg class="${className}" width="${size}" height="${size}" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.33" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${resetIconPaths}</svg>`;
}
