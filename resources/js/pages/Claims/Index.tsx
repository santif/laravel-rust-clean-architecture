import { Link } from '@inertiajs/react';

import ClaimList from '../../components/ClaimList';
import Layout from '../../components/Layout';
import { type ClaimSummary, money } from '../../lib/claims';

export default function Index({ claims }: { claims: ClaimSummary[] }) {
    const total = (status: ClaimSummary['status']) =>
        money(claims.filter((claim) => claim.status === status).reduce((sum, claim) => sum + claim.totalCents, 0));

    return (
        <Layout>
            <div className="mb-8 flex flex-wrap items-end justify-between gap-4">
                <div>
                    <h1 className="text-4xl font-bold">My claims</h1>
                    {claims.length > 0 && (
                        <p className="mt-2 text-lg text-ink-soft">
                            {total('approved')} approved and {total('pending_review')} waiting for review.
                        </p>
                    )}
                </div>
                <Link href="/claims/new" className="button button-primary">
                    New claim
                </Link>
            </div>

            {claims.length > 0 ? (
                <ClaimList claims={claims} />
            ) : (
                <p className="bg-sheet p-9 text-lg">
                    You have no claims yet. Create one with the expenses that you paid for work.
                </p>
            )}
        </Layout>
    );
}
