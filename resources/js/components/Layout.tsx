import { Link, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

interface SharedProps {
    user: { name: string; isManager: boolean } | null;
    [key: string]: unknown;
}

function Tab({ href, children }: { href: string; children: ReactNode }) {
    const current = usePage().url.split('?')[0] === href;

    return (
        <Link
            href={href}
            aria-current={current ? 'page' : undefined}
            className="border-y-3 border-transparent py-4 font-medium text-ink-soft hover:text-ink aria-[current]:border-b-carbon aria-[current]:text-ink"
        >
            {children}
        </Link>
    );
}

export default function Layout({ children }: { children: ReactNode }) {
    const { props, flash } = usePage<SharedProps>();
    const toast = flash.toast;

    return (
        <div className="min-h-screen">
            <header className="bg-sheet">
                <div className="mx-auto flex max-w-6xl flex-wrap items-center gap-x-8 px-5">
                    <Link href="/" className="py-4 text-lg font-bold" style={{ fontStretch: '112%' }}>
                        Expense claims
                    </Link>
                    <nav aria-label="Main" className="flex gap-6">
                        <Tab href="/">My claims</Tab>
                        {props.user?.isManager && <Tab href="/reviews">To review</Tab>}
                    </nav>
                    <div className="ml-auto flex items-center gap-5 py-3">
                        <span className="text-ink-soft">{props.user?.name}</span>
                        <Link
                            href="/logout"
                            method="post"
                            as="button"
                            className="font-medium text-carbon hover:underline"
                        >
                            Sign out
                        </Link>
                    </div>
                </div>
            </header>

            <main className="mx-auto max-w-6xl px-5 py-10">
                {typeof toast === 'string' && (
                    <p role="status" className="mb-6 rounded-[3px] bg-ink px-4 py-3 font-medium text-white">
                        {toast}
                    </p>
                )}
                {children}
            </main>
        </div>
    );
}
