import { Logo } from '../components/ui';

interface Props {
    error: {
        status: number;
        message: string;
    };
}

export default function Error({ error }: Props) {
    return (
        <div className="grid-bg flex min-h-screen flex-col items-center justify-center gap-8 px-6">
            <Logo />
            <main className="flex items-center gap-4">
                <span className="border-r border-line-strong pr-4 font-mono text-2xl text-pulse text-glow">
                    {error.status}
                </span>
                <p className="text-sm text-soft">{error.message}</p>
            </main>
            <a href="/" className="text-sm text-muted hover:text-pulse">
                Back to the dashboard
            </a>
        </div>
    );
}
