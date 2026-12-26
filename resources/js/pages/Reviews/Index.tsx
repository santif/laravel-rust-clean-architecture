import ClaimList from '../../components/ClaimList';
import Layout from '../../components/Layout';
import type { ClaimSummary } from '../../lib/claims';

export default function Index({ claims }: { claims: ClaimSummary[] }) {
    return (
        <Layout>
            <h1 className="text-4xl font-bold">To review</h1>
            <p className="mt-2 mb-8 text-lg text-ink-soft">
                Claims from other people that the policy did not approve, oldest first.
            </p>

            {claims.length > 0 ? (
                <ClaimList claims={claims} />
            ) : (
                <p className="bg-sheet p-9 text-lg">No claims are waiting for a review.</p>
            )}
        </Layout>
    );
}
