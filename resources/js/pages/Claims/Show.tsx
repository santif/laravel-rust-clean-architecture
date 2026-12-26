import { router, useForm } from '@inertiajs/react';
import { type FormEvent, useState } from 'react';

import Field from '../../components/Field';
import Layout from '../../components/Layout';
import Sheet from '../../components/Sheet';
import {
    amount,
    capitalize,
    type Claim,
    day,
    type Expense,
    money,
    paper,
    type ReviewReason,
    statusLabel,
} from '../../lib/claims';

function rate(expense: Expense): string {
    return expense.currency === 'EUR' ? '' : `1 EUR = ${Number(expense.exchangeRate).toFixed(4)} ${expense.currency}`;
}

function explain(reason: ReviewReason, expenses: Expense[]): string {
    switch (reason.kind) {
        case 'above_auto_approval_limit':
            return `The total is above ${money(reason.limitCents)}, the limit for approval without a review.`;
        case 'missing_receipt':
            return `“${expenses[reason.line]?.description}” has no receipt.`;
    }
}

function Decision({ claim }: { claim: Claim }) {
    if (!claim.decidedAt) {
        return null;
    }

    const decision = claim.status === 'approved' ? 'Approved' : 'Rejected';

    return (
        <section className="mt-9">
            <h2 className="text-xl font-semibold">{decision}</h2>
            <p className="mt-1">
                {claim.reviewer
                    ? `${claim.reviewer} decided on ${day(claim.decidedAt)}.`
                    : `The claim was within policy and did not need a review.`}
            </p>
            {claim.explanation && (
                <blockquote className="mt-3 bg-pink-copy/45 px-5 py-4">{claim.explanation}</blockquote>
            )}
        </section>
    );
}

function Review({ claim }: { claim: Claim }) {
    const [rejecting, setRejecting] = useState(false);
    const [approving, setApproving] = useState(false);
    const { data, setData, post, processing, errors } = useForm({ explanation: '' });

    function reject(event: FormEvent) {
        event.preventDefault();
        post(`/claims/${claim.id}/rejection`);
    }

    if (!rejecting) {
        return (
            <div className="mt-9 flex gap-3">
                <button
                    type="button"
                    className="button button-primary"
                    disabled={approving}
                    onClick={() =>
                        router.post(
                            `/claims/${claim.id}/approval`,
                            {},
                            { onStart: () => setApproving(true), onFinish: () => setApproving(false) },
                        )
                    }
                >
                    Approve claim
                </button>
                <button type="button" className="button button-plain" onClick={() => setRejecting(true)}>
                    Reject claim
                </button>
            </div>
        );
    }

    return (
        <form onSubmit={reject} className="mt-9 max-w-xl space-y-4">
            <Field id="explanation" label={`Explanation for ${claim.claimant}`} error={errors.explanation}>
                {(attributes) => (
                    <textarea
                        {...attributes}
                        rows={3}
                        autoFocus
                        className="field"
                        value={data.explanation}
                        onChange={(event) => setData('explanation', event.target.value)}
                    />
                )}
            </Field>
            <div className="flex gap-3">
                <button type="submit" className="button button-primary" disabled={processing}>
                    Reject claim
                </button>
                <button type="button" className="button button-plain" onClick={() => setRejecting(false)}>
                    Go back
                </button>
            </div>
        </form>
    );
}

export default function Show({ claim, canReview }: { claim: Claim; canReview: boolean }) {
    const missing = new Set(
        claim.reviewReasons.flatMap((reason) => (reason.kind === 'missing_receipt' ? reason.line : [])),
    );

    return (
        <Layout>
            <Sheet
                paper={paper[claim.status]}
                stub={
                    <div className="flex h-full flex-col gap-6">
                        <div>
                            <p className="text-lg font-semibold">{statusLabel[claim.status]}</p>
                            <p className="mt-1 text-4xl font-bold">{money(claim.totalCents)}</p>
                        </div>
                        <dl className="space-y-3">
                            <div>
                                <dt>Claim number</dt>
                                <dd className="font-semibold">{claim.id}</dd>
                            </div>
                            <div>
                                <dt>Submitted by</dt>
                                <dd className="font-semibold">{claim.claimant}</dd>
                            </div>
                            <div>
                                <dt>Submitted on</dt>
                                <dd className="font-semibold">{day(claim.submittedAt)}</dd>
                            </div>
                        </dl>
                    </div>
                }
            >
                <h1 className="text-3xl font-bold">{claim.title}</h1>

                <div className="mt-6">
                    <table className="w-full border-collapse text-left">
                        <thead>
                            <tr className="border-b-2 border-ink text-ink-soft">
                                <th className="py-2 pr-4 font-medium max-md:hidden">Date</th>
                                <th className="py-2 pr-4 font-medium">Expense</th>
                                <th className="py-2 pr-4 font-medium max-md:hidden">Receipt</th>
                                <th className="py-2 pr-4 text-right font-medium max-md:hidden">Paid</th>
                                <th className="py-2 text-right font-medium">In euros</th>
                            </tr>
                        </thead>
                        <tbody>
                            {claim.expenses.map((expense, line) => (
                                <tr key={line} className="border-b border-rule align-top">
                                    <td className="py-3 pr-4 whitespace-nowrap max-md:hidden">
                                        {day(expense.incurredOn)}
                                    </td>
                                    <td className="py-3 pr-4">
                                        <span className="font-semibold">{expense.description}</span>
                                        <span className="block text-ink-soft">{capitalize(expense.category)}</span>
                                        <span className="block text-ink-soft md:hidden">
                                            {day(expense.incurredOn)},{' '}
                                            {expense.receipt ? `receipt ${expense.receipt}` : 'no receipt'}
                                        </span>
                                    </td>
                                    <td className="py-3 pr-4 whitespace-nowrap max-md:hidden">
                                        {expense.receipt ?? (
                                            <span
                                                className={
                                                    missing.has(line) ? 'bg-canary px-1.5 py-0.5' : 'text-ink-soft'
                                                }
                                            >
                                                No receipt
                                            </span>
                                        )}
                                    </td>
                                    <td className="py-3 pr-4 text-right whitespace-nowrap max-md:hidden">
                                        {amount(expense.amountCents, expense.currency)}
                                        <span className="block text-sm text-ink-soft">{rate(expense)}</span>
                                    </td>
                                    <td className="py-3 text-right font-semibold whitespace-nowrap">
                                        {money(expense.valueCents)}
                                        {expense.currency !== 'EUR' && (
                                            <span className="block font-normal text-ink-soft md:hidden">
                                                {amount(expense.amountCents, expense.currency)}
                                            </span>
                                        )}
                                    </td>
                                </tr>
                            ))}
                        </tbody>
                        <tfoot>
                            <tr className="text-lg">
                                <th scope="row" className="py-3 pr-4 font-medium md:hidden">
                                    Total
                                </th>
                                <th scope="row" colSpan={4} className="py-3 pr-4 text-right font-medium max-md:hidden">
                                    Total
                                </th>
                                <td className="py-3 text-right font-bold">{money(claim.totalCents)}</td>
                            </tr>
                        </tfoot>
                    </table>
                </div>

                {claim.reviewReasons.length > 0 && (
                    <section className="mt-7">
                        <h2 className="text-xl font-semibold">Reasons for the review</h2>
                        <ul className="mt-1 list-disc space-y-1 pl-5">
                            {claim.reviewReasons.map((reason, index) => (
                                <li key={index}>{explain(reason, claim.expenses)}</li>
                            ))}
                        </ul>
                    </section>
                )}

                <Decision claim={claim} />
                {canReview && <Review claim={claim} />}
            </Sheet>
        </Layout>
    );
}
