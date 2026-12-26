import type { ReactNode } from 'react';

interface Props {
    id: string;
    label: string;
    error?: string;
    className?: string;
    children: (attributes: { id: string; 'aria-invalid': boolean; 'aria-describedby'?: string }) => ReactNode;
}

/** A labelled control with the message that the server returned for it. */
export default function Field({ id, label, error, className, children }: Props) {
    const messageId = `${id}-error`;

    return (
        <div className={className}>
            <label htmlFor={id} className="mb-1 block font-medium text-ink-soft">
                {label}
            </label>
            {children({ id, 'aria-invalid': Boolean(error), 'aria-describedby': error ? messageId : undefined })}
            {error && (
                <p id={messageId} className="mt-1 text-sm font-medium text-alert">
                    {error}
                </p>
            )}
        </div>
    );
}
