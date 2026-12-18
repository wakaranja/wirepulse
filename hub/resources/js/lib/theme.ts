import { useEffect, useState } from 'react';

export type Theme = 'dark' | 'light';

const KEY = 'wirepulse-theme';

function stored(): Theme {
    try {
        const value = window.localStorage.getItem(KEY);
        if (value === 'dark' || value === 'light') return value;
    } catch {
        // Storage can be unavailable (private windows); fall back to the system preference...
    }
    return 'dark';
}

/** Apply the saved theme as early as possible, so pages don't flash dark before switching. */
export function applyStoredTheme() {
    if (typeof document === 'undefined') return;
    const theme = stored();
    document.documentElement.classList.toggle('light', theme === 'light');
    document.documentElement.classList.toggle('dark', theme === 'dark');
}

export function useTheme(): [Theme, () => void] {
    const [theme, setTheme] = useState<Theme>(() => (typeof window === 'undefined' ? 'dark' : stored()));

    useEffect(() => {
        document.documentElement.classList.toggle('light', theme === 'light');
        document.documentElement.classList.toggle('dark', theme === 'dark');
        try {
            window.localStorage.setItem(KEY, theme);
        } catch {
            // Not saved: the choice lasts for this visit only...
        }
    }, [theme]);

    return [theme, () => setTheme((t) => (t === 'dark' ? 'light' : 'dark'))];
}
