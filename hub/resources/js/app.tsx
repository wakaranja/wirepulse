import '@fontsource/public-sans/400.css';
import '@fontsource/public-sans/500.css';
import '@fontsource/public-sans/600.css';
import '@fontsource/public-sans/700.css';
import '@fontsource/jetbrains-mono/400.css';
import '@fontsource/jetbrains-mono/500.css';
import '../css/app.css';
import { createInertiaApp, router } from '@inertiajs/react';

import { applyStoredTheme } from './lib/theme';

applyStoredTheme();

void createInertiaApp({
    serverHead: true,
    progress: {
        color: '#00DC82',
    },
});

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}
