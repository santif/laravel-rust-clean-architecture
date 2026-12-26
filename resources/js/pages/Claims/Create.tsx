import { Link, useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import Field from '../../components/Field';
import Layout from '../../components/Layout';
import Sheet from '../../components/Sheet';
import { amount, capitalize, money } from '../../lib/claims';

interface Props {
    categories: string[];
    currencies: string[];
    today: string;
    autoApprovalLimitCents: number;
    receiptRequiredFromCents: number;
}

type ExpenseField = 'description' | 'category' | 'amount' | 'currency' | 'incurred_on' | 'receipt';
type ExpenseInput = Record<ExpenseField, string>;

/** Adds up the amounts that are already numbers, for each currency. The server is the one that judges them. */
function subtotals(expenses: ExpenseInput[]): [string, number][] {
    const totals = new Map<string, number>();

    for (const { amount: written, currency } of expenses) {
        const cents = Math.round(Number(written) * 100);

        if (cents > 0) {
            totals.set(currency, (totals.get(currency) ?? 0) + cents);
        }
    }

    return [...totals];
}

export default function Create(props: Props) {
    const blank: ExpenseInput = {
        description: '',
        category: props.categories[0],
        amount: '',
        currency: props.currencies[0],
        incurred_on: props.today,
        receipt: '',
    };
    const { data, setData, post, processing, errors } = useForm({ title: '', expenses: [blank] });
    const messages = errors as Record<string, string | undefined>;
    const totals = subtotals(data.expenses);

    function change(line: number, field: ExpenseField, value: string) {
        setData(
            'expenses',
            data.expenses.map((expense, index) => (index === line ? { ...expense, [field]: value } : expense)),
        );
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        post('/claims', { preserveScroll: 'errors' });
    }

    return (
        <Layout>
            <Sheet
                paper="bg-carbon-copy"
                stub={
                    <div className="space-y-6">
                        <div>
                            <p className="text-lg font-semibold">Total so far</p>
                            {totals.length > 0 ? (
                                totals.map(([currency, cents]) => (
                                    <p key={currency} className="mt-1 text-3xl font-bold">
                                        {amount(cents, currency)}
                                    </p>
                                ))
                            ) : (
                                <p className="mt-1">Add the amount of each expense.</p>
                            )}
                        </div>
                        <p>
                            Claims of up to {money(props.autoApprovalLimitCents)} are approved at once when every
                            expense of {money(props.receiptRequiredFromCents)} or more has a receipt. A manager reviews
                            the others.
                        </p>
                    </div>
                }
            >
                <form onSubmit={submit} noValidate>
                    <h1 className="text-3xl font-bold">New claim</h1>

                    {messages.form && (
                        <p role="alert" className="mt-5 bg-pink-copy px-4 py-3 font-medium">
                            {messages.form}
                        </p>
                    )}

                    <Field
                        id="title"
                        label="What the expenses were for"
                        error={messages.title}
                        className="mt-6 max-w-xl"
                    >
                        {(attributes) => (
                            <input
                                {...attributes}
                                className="field"
                                value={data.title}
                                onChange={(event) => setData('title', event.target.value)}
                            />
                        )}
                    </Field>

                    {messages.expenses && <p className="mt-4 font-medium text-alert">{messages.expenses}</p>}

                    {data.expenses.map((expense, line) => {
                        const bind = (field: ExpenseField) => ({
                            className: 'field',
                            value: expense[field],
                            onChange: (event: { target: { value: string } }) => change(line, field, event.target.value),
                        });
                        const field = (name: ExpenseField) => ({
                            id: `expense-${line}-${name}`,
                            error: messages[`expenses.${line}.${name}`],
                        });

                        return (
                            <fieldset key={line} className="mt-8 border-t-2 border-ink pt-4">
                                <legend className="float-left w-full text-xl font-semibold">Expense {line + 1}</legend>
                                {data.expenses.length > 1 && (
                                    <button
                                        type="button"
                                        className="float-right -mt-7 font-medium text-carbon hover:underline"
                                        onClick={() =>
                                            setData(
                                                'expenses',
                                                data.expenses.filter((_, index) => index !== line),
                                            )
                                        }
                                    >
                                        Remove expense {line + 1}
                                    </button>
                                )}
                                <div className="clear-both grid gap-4 pt-3 sm:grid-cols-6">
                                    <Field {...field('description')} label="Description" className="sm:col-span-4">
                                        {(attributes) => <input {...attributes} {...bind('description')} />}
                                    </Field>
                                    <Field {...field('category')} label="Category" className="sm:col-span-2">
                                        {(attributes) => (
                                            <select {...attributes} {...bind('category')}>
                                                {props.categories.map((category) => (
                                                    <option key={category} value={category}>
                                                        {capitalize(category)}
                                                    </option>
                                                ))}
                                            </select>
                                        )}
                                    </Field>
                                    <Field {...field('incurred_on')} label="Date" className="sm:col-span-2">
                                        {(attributes) => (
                                            <input
                                                type="date"
                                                max={props.today}
                                                {...attributes}
                                                {...bind('incurred_on')}
                                            />
                                        )}
                                    </Field>
                                    <Field {...field('amount')} label="Amount">
                                        {(attributes) => (
                                            <input
                                                inputMode="decimal"
                                                placeholder="0.00"
                                                {...attributes}
                                                {...bind('amount')}
                                            />
                                        )}
                                    </Field>
                                    <Field {...field('currency')} label="Currency">
                                        {(attributes) => (
                                            <select {...attributes} {...bind('currency')}>
                                                {props.currencies.map((currency) => (
                                                    <option key={currency}>{currency}</option>
                                                ))}
                                            </select>
                                        )}
                                    </Field>
                                    <Field {...field('receipt')} label="Receipt number" className="sm:col-span-2">
                                        {(attributes) => <input {...attributes} {...bind('receipt')} />}
                                    </Field>
                                </div>
                            </fieldset>
                        );
                    })}

                    <div className="mt-8 flex flex-wrap items-center gap-3">
                        <button type="submit" className="button button-primary" disabled={processing}>
                            Submit claim
                        </button>
                        <button
                            type="button"
                            className="button button-plain"
                            onClick={() => setData('expenses', [...data.expenses, blank])}
                        >
                            Add another expense
                        </button>
                        <Link href="/" className="ml-auto font-medium text-carbon hover:underline">
                            Cancel
                        </Link>
                    </div>
                </form>
            </Sheet>
        </Layout>
    );
}
