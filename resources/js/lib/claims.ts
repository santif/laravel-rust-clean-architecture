export type Status = 'pending_review' | 'approved' | 'rejected';

export interface ClaimSummary {
    id: number;
    title: string;
    status: Status;
    claimant: string | null;
    submittedAt: string;
    expenseCount: number;
    totalCents: number;
}

export interface Expense {
    description: string;
    category: string;
    amountCents: number;
    currency: string;
    incurredOn: string;
    receipt: string | null;
    exchangeRate: string;
    valueCents: number;
}

export type ReviewReason =
    | { kind: 'above_auto_approval_limit'; limitCents: number }
    | { kind: 'missing_receipt'; line: number };

export interface Claim extends ClaimSummary {
    expenses: Expense[];
    reviewReasons: ReviewReason[];
    reviewer: string | null;
    decidedAt: string | null;
    explanation: string | null;
}

export const statusLabel: Record<Status, string> = {
    pending_review: 'Waiting for review',
    approved: 'Approved',
    rejected: 'Rejected',
};

export const paper: Record<Status, string> = {
    pending_review: 'bg-canary',
    approved: 'bg-green-copy',
    rejected: 'bg-pink-copy',
};

export function money(cents: number, currency = 'EUR'): string {
    return new Intl.NumberFormat('en-IE', { style: 'currency', currency, currencyDisplay: 'narrowSymbol' }).format(
        cents / 100,
    );
}

/** Writes an amount with the code of its currency, for lists that mix several. */
export function amount(cents: number, currency: string): string {
    const number = new Intl.NumberFormat('en-IE', { minimumFractionDigits: 2 }).format(cents / 100);

    return `${number} ${currency}`;
}

/** Accepts a calendar date or a timestamp. Both are read in UTC, as the server does. */
export function day(value: string): string {
    return new Intl.DateTimeFormat('en-GB', {
        day: 'numeric',
        month: 'short',
        year: 'numeric',
        timeZone: 'UTC',
    }).format(new Date(value));
}

export function capitalize(text: string): string {
    return text.charAt(0).toUpperCase() + text.slice(1);
}
