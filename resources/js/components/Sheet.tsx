import type { ReactNode } from 'react';

interface Props {
    /** The colour of the stub. */
    paper: string;
    stub: ReactNode;
    children: ReactNode;
}

/** A form with a stub that tears off along a perforated line. */
export default function Sheet({ paper, stub, children }: Props) {
    return (
        <div className="grid items-stretch lg:grid-cols-[17rem_1fr]">
            <aside className={`perforated rounded-t-[3px] p-7 lg:rounded-l-[3px] lg:rounded-tr-none ${paper}`}>
                {stub}
            </aside>
            <div className="min-w-0 rounded-b-[3px] bg-sheet p-7 lg:rounded-r-[3px] lg:rounded-bl-none">{children}</div>
        </div>
    );
}
