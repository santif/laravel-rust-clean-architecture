import { useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import Field from '../../components/Field';

export default function Login() {
    const { data, setData, post, processing, errors } = useForm({ email: '', password: '', remember: false });

    function submit(event: FormEvent) {
        event.preventDefault();
        post('/login');
    }

    return (
        <main className="grid min-h-screen place-items-center px-5 py-12">
            <div className="relative w-full max-w-md">
                {/* The copies under the original. */}
                <div aria-hidden className="absolute inset-0 translate-x-6 translate-y-6 rounded-[3px] bg-pink-copy" />
                <div aria-hidden className="absolute inset-0 translate-x-4 translate-y-4 rounded-[3px] bg-green-copy" />
                <div aria-hidden className="absolute inset-0 translate-x-2 translate-y-2 rounded-[3px] bg-canary" />

                <form onSubmit={submit} className="relative space-y-5 rounded-[3px] bg-sheet p-9" noValidate>
                    <div>
                        <h1 className="text-3xl font-bold">Expense claims</h1>
                        <p className="mt-2 text-ink-soft">Sign in to submit your expenses or to review a claim.</p>
                    </div>

                    <Field id="email" label="Email" error={errors.email}>
                        {(attributes) => (
                            <input
                                {...attributes}
                                type="email"
                                autoComplete="username"
                                className="field"
                                value={data.email}
                                onChange={(event) => setData('email', event.target.value)}
                            />
                        )}
                    </Field>
                    <Field id="password" label="Password" error={errors.password}>
                        {(attributes) => (
                            <input
                                {...attributes}
                                type="password"
                                autoComplete="current-password"
                                className="field"
                                value={data.password}
                                onChange={(event) => setData('password', event.target.value)}
                            />
                        )}
                    </Field>
                    <label className="flex items-center gap-2">
                        <input
                            type="checkbox"
                            className="size-4 accent-carbon"
                            checked={data.remember}
                            onChange={(event) => setData('remember', event.target.checked)}
                        />
                        Keep me signed in
                    </label>
                    <button type="submit" className="button button-primary w-full" disabled={processing}>
                        Sign in
                    </button>
                </form>
            </div>
        </main>
    );
}
