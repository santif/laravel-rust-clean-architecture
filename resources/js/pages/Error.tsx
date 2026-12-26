import { Link } from '@inertiajs/react';

interface Props {
    error: { status: number; message: string };
}

const explanations: Record<number, string> = {
    403: 'Your account does not have access to this page.',
    404: 'This page does not exist, or it belongs to someone else.',
    503: 'The application is being updated. Try again in a few minutes.',
};

export default function Error({ error }: Props) {
    return (
        <main className="grid min-h-screen place-items-center px-5">
            <div className="max-w-md rounded-[3px] bg-sheet p-9">
                <h1 className="text-3xl font-bold">{error.message}</h1>
                <p className="mt-3 text-lg">
                    {explanations[error.status] ??
                        'The server could not finish the request. Check your claims before you try again.'}
                </p>
                <Link href="/" className="button button-primary mt-6">
                    Go to my claims
                </Link>
            </div>
        </main>
    );
}
