import { Link } from '@inertiajs/react';

import { type ClaimSummary, day, money, paper, statusLabel } from '../lib/claims';

/** Claims as a stack of forms. The tab on the left has the colour of the copy. */
export default function ClaimList({ claims }: { claims: ClaimSummary[] }) {
    return (
        <ul className="space-y-2">
            {claims.map((claim) => (
                <li key={claim.id}>
                    <Link
                        href={`/claims/${claim.id}`}
                        className="group grid grid-cols-[1fr_auto] items-center gap-x-6 bg-sheet sm:grid-cols-[11rem_1fr_auto]"
                    >
                        <span
                            className={`col-span-2 px-5 py-2 font-medium sm:col-span-1 sm:self-stretch sm:py-4.5 ${paper[claim.status]}`}
                        >
                            {statusLabel[claim.status]}
                        </span>
                        <span className="min-w-0 py-4 pl-5 sm:pl-0">
                            <span className="block text-lg font-semibold group-hover:text-carbon group-hover:underline">
                                {claim.title}
                            </span>
                            <span className="text-ink-soft">
                                {claim.claimant && `${claim.claimant}, `}
                                {day(claim.submittedAt)}, {claim.expenseCount}{' '}
                                {claim.expenseCount === 1 ? 'expense' : 'expenses'}
                            </span>
                        </span>
                        <span className="pr-5 text-xl font-semibold sm:pr-6">{money(claim.totalCents)}</span>
                    </Link>
                </li>
            ))}
        </ul>
    );
}
