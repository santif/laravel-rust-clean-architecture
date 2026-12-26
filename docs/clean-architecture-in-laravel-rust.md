# Laravel Rust | Clean Architecture and Functional Domain-Driven Design

*An expense claims case study examining type safety, transactional boundaries, and the cost of architectural separation.*

This article examines how Clean Architecture and functional domain-driven design apply to a [Laravel Rust](https://laravel.com/rust) application. Drawing on [Scott Wlaschin’s work](https://pragprog.com/titles/swdddf/domain-modeling-made-functional/), it considers which business rules Rust can enforce at compile time and which depend on runtime checks or database transactions.

The [example application](https://github.com/santif/laravel-rust-clean-architecture/blob/main/README.md) handles expense claims. The analysis follows a claim from validation to persistence and examines how much of the domain model the list and detail pages need. It then compares two implementations of submission, approval, rejection and three queries. The running application uses separate Rust crates for the domain and the use cases. The [direct Laravel handlers](https://github.com/santif/laravel-rust-clean-architecture/blob/main/tests/baseline/mod.rs) used as a baseline run only in the HTTP tests.

Laravel Rust is a full-stack web framework built on Axum and Tokio. The examples use version 0.5.0, a [beta release](https://laravel.com/rust/docs). The pages are React components served through [Inertia](https://laravel.com/inertia), which passes the data from each handler to its page as props.

## Architecture and dependencies

In Robert C. Martin’s [Clean Architecture](https://blog.cleancoder.com/uncle-bob/2012/08/13/the-clean-architecture.html), source code dependencies point toward the business rules. Here, an HTTP handler imports a use case, and the use case imports domain types. The domain has no reference to either the handler or the use case.

Persistence illustrates how the direction of a call can differ from the direction of a dependency. At runtime, the use case calls a database adapter to save a claim. In the source code, both depend on a trait in the application layer. The trait describes the operations the use case needs from storage. It serves as a *port* in Alistair Cockburn’s [Hexagonal Architecture](https://alistair.cockburn.us/hexagonal-architecture/).

![The Laravel app calls the use cases and implements their ports. The domain uses jiff for dates and timestamps.](images/layers.png)

*[Source dependencies across the three Rust crates](https://github.com/santif/laravel-rust-clean-architecture/blob/main/docs/images/layers.png)*

The [Cargo workspace](https://github.com/santif/laravel-rust-clean-architecture/blob/main/Cargo.toml) contains three packages. The Laravel library, `app`, depends on `application` and `domain`. The [`application` crate](https://github.com/santif/laravel-rust-clean-architecture/blob/main/crates/application/Cargo.toml) uses `domain`, `async-trait`, `jiff` and `thiserror`. The [`domain` crate](https://github.com/santif/laravel-rust-clean-architecture/blob/main/crates/domain/Cargo.toml) declares a single dependency.

```toml
# crates/domain/Cargo.toml

[dependencies]
jiff.workspace = true
```

The workspace specifies the version of `jiff`. Laravel re-exports its `Date` and `Timestamp` types, so they cross crate boundaries without conversion. An import of `laravel::db` in `domain` would fail to compile.

Presentation and infrastructure share the `app` crate. The handlers call the use cases, but Cargo would also allow them to import `ClaimRecord` and write directly to the database. Keeping persistence out of the handlers is a convention within this crate.

## The expense claims domain

An employee submits a title and one or more expenses. Each expense has a description, a category, a date and a positive amount in EUR, USD, GBP or CHF. Under the [default policy](https://github.com/santif/laravel-rust-clean-architecture/blob/main/src/config/expenses.rs), the date must fall between 90 days before submission and the submission date, inclusive.

The company approves a claim automatically if the total is at most €250 and every expense worth €25 or more has a receipt number. Otherwise, the claim goes to a manager with the reasons for review.

![A pending claim with expenses in Swiss francs and euros. The total exceeds €250 and one expense above the receipt threshold has no receipt.](images/claim-review.png)

*[A claim awaiting review for two reasons](https://github.com/santif/laravel-rust-clean-architecture/blob/main/docs/images/claim-review.png)*

Managers can approve a pending claim or reject it with an explanation. They cannot review their own claims. Only one decision can take effect, and each approval must create exactly one reimbursement record in the same transaction.

An expense dated 91 days ago prevents submission. A missing receipt leaves the expense valid and may affect who approves it. The date check can run as soon as the form arrives. The receipt rule has to wait until the application knows the expense’s value in euros.

## Domain types

### Values and constraints

A claim title and an expense description can both contain the word “Taxi”. The workflow gives each a distinct type.

```rust
// crates/domain/src/text.rs

#[derive(Clone, Debug, PartialEq, Eq)]
struct Text<const MAX: usize>(String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Title(Text<80>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Description(Text<120>);
```

Each newtype wraps a private `Text` value. [`Text::parse`](https://github.com/santif/laravel-rust-clean-architecture/blob/main/crates/domain/src/text.rs) trims the input, rejects blank strings and checks the character limit. `ReceiptNumber` and `RejectionReason` use the same parser with limits of 40 and 500 characters.

Even if both limits were 80 characters, passing a `Description` to a function that expects a `Title` would still fail to compile. Rust distinguishes the two structs regardless of the type they wrap.

[`Money`](https://github.com/santif/laravel-rust-clean-architecture/blob/main/crates/domain/src/money.rs) represents an amount in its original currency. `Euros` represents an amount in the reimbursement currency. Both store integer cents, but the compiler rejects a direct comparison between a `Money` value and a policy threshold expressed in `Euros`. Selecting the correct exchange rate remains a runtime operation.

### Claim states

Each variant of [`Claim`](https://github.com/santif/laravel-rust-clean-architecture/blob/main/crates/domain/src/claim.rs) carries the data specific to that state.

```rust
// crates/domain/src/claim.rs

pub enum Claim {
    PendingReview(PendingClaim),
    Approved(ApprovedClaim),
    Rejected(RejectedClaim),
}

// ...

#[non_exhaustive]
pub struct PendingClaim {
    pub details: ClaimDetails,
    pub reasons: NonEmpty<ReviewReason>,
}

// ...

#[non_exhaustive]
pub struct RejectedClaim {
    pub details: ClaimDetails,
    pub reasons: NonEmpty<ReviewReason>,
    pub reviewer: EmployeeId,
    pub explanation: RejectionReason,
    pub rejected_at: Timestamp,
}
```

A rejection requires a reviewer and an explanation. `PendingClaim` has no field for either. Its `NonEmpty<ReviewReason>` guarantees at least one reason for review.

`Approval::WithinPolicy` represents automatic approval. `Approval::ByManager` records the reviewer and the original reasons for review. A single struct with optional fields would leave callers to interpret which combinations of status, reviewer and reasons were valid.

Only a `PendingClaim` can be passed to [`approve`](https://github.com/santif/laravel-rust-clean-architecture/blob/main/crates/domain/src/review.rs).

```rust
// crates/domain/src/review.rs

pub fn approve(
    claim: PendingClaim,
    reviewer: Employee,
    now: Timestamp,
) -> Result<(ApprovedClaim, ClaimEvent), ReviewRefused> {
    claim.reviewable_by(reviewer)?;

    // ...
}
```

Passing an `ApprovedClaim` produces a type mismatch (E0308). Calling `reject` with the same `PendingClaim` after moving it into `approve` produces a use-after-move error (E0382). The review module has `compile_fail` tests for both cases.

Ownership applies to one value in memory. `PendingClaim` implements `Clone`, and two requests can load separate copies of the same row.

The [`#[non_exhaustive]` attribute](https://doc.rust-lang.org/reference/attributes/type_system.html) prevents other crates from constructing these structs with a literal. They can still call the public `restore` functions used by the persistence adapter, or replace public fields on a mutable value. For a manual approval, the type records who approved the claim. Only the workflow checks that the reviewer was allowed to do so.

## Submission workflow

`ValidatedClaim` and `ValuedClaim` describe intermediate results during submission. Neither corresponds to a status in the database. The initial write records the claim as pending or approved. A manager can later approve or reject a pending claim.

![Validation returns a typed claim or a list of errors for the HTTP layer. Valid claims proceed to valuation, assessment and persistence. A missing exchange rate stops the submission before assessment.](images/submission-workflow.png)

*[From raw input to a stored claim](https://github.com/santif/laravel-rust-clean-architecture/blob/main/docs/images/submission-workflow.png)*

The [function signatures](https://github.com/santif/laravel-rust-clean-architecture/blob/main/crates/domain/src/submission.rs) specify the order of the steps.

```rust
// crates/domain/src/submission.rs

pub fn validate(
    claim: UnvalidatedClaim,
    policy: &Policy,
    today: Date,
) -> Result<ValidatedClaim, NonEmpty<ValidationError>> {
    // ...
}

pub fn value(
    claim: ValidatedClaim,
    rates: &Rates,
) -> Result<ValuedClaim, MissingRate> {
    // ...
}

pub fn assess(
    claim: ValuedClaim,
    policy: &Policy,
    now: Timestamp,
) -> (Claim, NonEmpty<ClaimEvent>) {
    // ...
}
```

`value` takes the output of `validate`. `assess` requires a `ValuedClaim`, so calling it before conversion would fail to compile.

Validation can report several input errors. Conversion stops at the first missing exchange rate. Assessment has no error variant because automatic approval and referral to a manager are both successful outcomes.

### Accumulating validation errors

Applying Rust’s `?` operator to each field would stop at the first error. To show errors in independent fields together, the domain uses [applicative validation](https://fsharpforfunandprofit.com/posts/elevated-world-3/).

The [validation module](https://github.com/santif/laravel-rust-clean-architecture/blob/main/crates/domain/src/validation.rs) defines `Validation<T>` as an alias for `Result<T, NonEmpty<ValidationError>>`. The function `both` combines two such results.

```rust
// crates/domain/src/validation.rs

pub(crate) fn both<A, B>(
    a: Validation<A>,
    b: Validation<B>,
) -> Validation<(A, B)> {
    match (a, b) {
        (Ok(a), Ok(b)) => Ok((a, b)),
        (Err(mut a), Err(b)) => {
            a.rest.extend(b);
            Err(a)
        }
        (Err(errors), _) | (_, Err(errors)) => Err(errors),
    }
}
```

The second match arm combines the errors when both checks fail. `all` does the same across expenses. Only then does the [workflow](https://github.com/santif/laravel-rust-clean-architecture/blob/main/crates/domain/src/submission.rs) use `?`.

```rust
// crates/domain/src/submission.rs

let (title, expenses) = both(title, expenses)?;
```

A `ValidationError` pairs a `ValidationLocation` with a `ValidationErrorKind`. If the second expense exceeds the age limit, the domain returns `TooOld { max_age_days: 90 }` for its date. The [HTTP layer](https://github.com/santif/laravel-rust-clean-architecture/blob/main/src/http/errors.rs) formats the message and assigns it to `expenses.1.incurred_on`.

### Currency conversion and assessment

The exchange rate records units of foreign currency per euro, in millionths. The application rounds each converted expense to the nearest cent, with half a cent rounded up, then adds the results.

At USD 1.08 per euro, two expenses of USD 135.07 and USD 134.94 convert to €125.06 and €124.94. With receipts for both, the €250 total qualifies for automatic approval. A single expense for the same USD 270.01 converts to €250.01 and goes to a manager, even with a receipt.

```rust
// crates/domain/src/submission.rs

fn review_reasons(
    details: &ClaimDetails,
    policy: &Policy,
) -> Vec<ReviewReason> {
    let limit = policy.auto_approval_limit;
    let above_limit = (details.total > limit)
        .then_some(ReviewReason::AboveAutoApprovalLimit { limit });
    let missing_receipts = details
        .expenses
        .iter()
        .enumerate()
        .filter(|(_, line)| line.expense.receipt.is_none()
            && line.value >= policy.receipt_required_from)
        .map(|(line, _)| ReviewReason::MissingReceipt { line });

    above_limit.into_iter().chain(missing_receipts).collect()
}
```

A total above €250 triggers review (`>`). The receipt rule applies at the threshold itself (`>=`), so a €25 expense without a receipt already requires review. [`review_reasons`](https://github.com/santif/laravel-rust-clean-architecture/blob/main/crates/domain/src/submission.rs) can return a reason for the total and one for each expense that requires a receipt and lacks one.

`assess` returns the claim and a nonempty sequence of domain events. A pending claim produces `Submitted`. Automatic approval produces `Submitted` followed by `Approved`. The adapter determines what happens to those events.

## Use cases and ports

The [`SubmitClaim` use case](https://github.com/santif/laravel-rust-clean-architecture/blob/main/crates/application/src/submit_claim.rs) coordinates the domain functions with a clock, an exchange rate provider and a claim store. It reads the clock once, using the UTC date to check the age of each expense and the same instant to timestamp the claim.

```rust
// crates/application/src/submit_claim.rs

impl SubmitClaim {
    pub async fn handle(
        &self,
        command: UnvalidatedClaim,
    ) -> Result<Stored<Claim>, SubmitClaimError> {
        let now = self.clock.now();
        let today = now.to_zoned_datetime(TimeZone::UTC).date();

        let validated = validate(command, &self.policy, today)
            .map_err(SubmitClaimError::Invalid)?;

        let currencies = validated.foreign_currencies();
        let rates = if currencies.is_empty() {
            Rates::default()
        } else {
            self.rates
                .current(&currencies)
                .await
                .map_err(SubmitClaimError::RatesUnavailable)?
        };

        let valued = value(validated, &rates)
            .map_err(SubmitClaimError::MissingRate)?;
        let (claim, events) = assess(valued, &self.policy, now);

        let id = self
            .claims
            .add(&claim, &events.into_iter().collect::<Vec<_>>())
            .await?;

        // ...
    }
}
```

Wlaschin’s F# examples use function parameters to supply dependencies to workflow steps. Here `SubmitClaim` fetches exchange rates asynchronously and passes the resulting `Rates` to `value`. The domain functions remain synchronous and perform no I/O.

The provider receives a request only for a valid claim containing foreign expenses. If it is unavailable, the use case can return an error before opening a transaction. A submission entirely in euros can still proceed.

### Persistence contract

Of the [three command ports](https://github.com/santif/laravel-rust-clean-architecture/blob/main/crates/application/src/ports.rs), `Clock` and `ExchangeRates` supply inputs that can change between submissions. `ClaimStore` handles persistence.

```rust
// crates/application/src/ports.rs

#[async_trait]
pub trait ClaimStore: Send + Sync {
    async fn add(
        &self,
        claim: &Claim,
        events: &[ClaimEvent],
    ) -> Result<ClaimId, PortFailure>;

    async fn find(
        &self,
        id: ClaimId,
    ) -> Result<Option<Stored<Claim>>, PortFailure>;

    async fn save(
        &self,
        claim: &Stored<Claim>,
        events: &[ClaimEvent],
    ) -> Result<(), SaveError>;
}
```

`add` returns the new claim ID. `find` returns a `Stored<Claim>` containing the state, ID and version. `save` succeeds only if the version still matches. Both writes accept the events produced by the workflow.

The lists and the detail page use a separate [`ClaimQueries` port](https://github.com/santif/laravel-rust-clean-architecture/blob/main/crates/application/src/queries.rs). Both adapters read from the same table.

### Service registration

The [service factories](https://github.com/santif/laravel-rust-clean-architecture/blob/main/src/infrastructure/services.rs) in `app` bind `ClaimStore` to `DatabaseClaims`. Laravel’s [service container](https://laravel.com/rust/docs/main/container) resolves the arguments to `submit_claim` and supplies the resulting `SubmitClaim` to the handler.

```rust
// src/infrastructure/services.rs

#[singleton(as = dyn ClaimStore)]
async fn claims() -> laravel::Result<DatabaseClaims> {
    Ok(DatabaseClaims)
}

// ...

#[singleton]
async fn submit_claim(
    claims: Arc<dyn ClaimStore>,
    rates: Arc<dyn ExchangeRates>,
    clock: Arc<dyn Clock>,
    expenses: Section<Expenses>,
) -> laravel::Result<SubmitClaim> {
    // ...
}
```

`Expenses` is a Laravel configuration section. The factory calls `expenses.policy()` to pass the limits to `SubmitClaim` as a domain `Policy`. The same module registers `DatabaseClaimQueries` for the three query use cases.

The application uses a [fixed exchange rate provider](https://github.com/santif/laravel-rust-clean-architecture/blob/main/src/infrastructure/exchange_rates.rs) by default. Setting `EXCHANGE_RATES=frankfurter` selects the latest [daily reference rates](https://frankfurter.dev/v1/) available at submission. The [seeder](https://github.com/santif/laravel-rust-clean-architecture/blob/main/database/seeders/mod.rs) creates historical claims through the same use cases, with fixed rates and a clock set in the past.

## Persistence

### Mapping database rows to domain states

The [Laravel model](https://github.com/santif/laravel-rust-clean-architecture/blob/main/src/infrastructure/claims/record.rs), `ClaimRecord`, maps each claim to one row. The reviewer, decision time, explanation and reasons for review are nullable. The expenses and reasons occupy JSON columns.

`From` maps a domain value to columns. The reverse mapping uses [`TryFrom`](https://github.com/santif/laravel-rust-clean-architecture/blob/main/src/infrastructure/claims/record.rs) because some combinations of columns have no corresponding domain state.

```rust
// src/infrastructure/claims/record.rs

match (
    record.status,
    reasons,
    reviewer,
    record.decided_at,
    &record.explanation,
) {
    (StatusColumn::PendingReview, Some(reasons), None, None, None) => {
        Ok(Claim::PendingReview(PendingClaim::restore(
            details, reasons,
        )))
    }
    (StatusColumn::Approved, None, None, Some(at), None) => Ok(
        Claim::Approved(ApprovedClaim::restore(
            details,
            Approval::WithinPolicy,
            at,
        )),
    ),
    // ...
    _ => Err(Defect::Columns),
}
```

The omitted arms handle approval by a manager and rejection. A pending row with a rejection explanation falls through to `Defect::Columns`. The mapper checks the stored total against the sum of the euro values. It preserves each expense’s original rate and converted amount even if rates or rounding rules change.

`AboveAutoApprovalLimit` records the limit in effect at submission. `MissingReceipt` records only the expense index. If the receipt threshold changes, an auditor cannot recover the original threshold from the claim alone. That would require storing the threshold or a policy version.

### Transactions and concurrent reviews

Each command writes through a single call to `add` or `save`. The [database adapter](https://github.com/santif/laravel-rust-clean-architecture/blob/main/src/infrastructure/claims/store.rs) owns the transaction and uses optimistic concurrency control for reviews.

```rust
// src/infrastructure/claims/store.rs

let saved = commit(async || {
    let same_version = ClaimRecord::query()
        .filter(ClaimRecord::id.eq(claim.id.0))
        .filter(ClaimRecord::version.eq(claim.version));

    if update!(same_version {
        version: claim.version + 1,
        ..columns
    })
    .await?
        == 0
    {
        return Ok(false);
    }

    publish(claim.id, events).await?;

    Ok(true)
})
.await
.map_err(failure("the claim could not be saved"))?;

if saved { Ok(()) } else { Err(SaveError::Conflict) }
```

Suppose two managers load version 1 and reach different decisions. Once the first update commits, the row has version 2. An update using version 1 then matches no rows and publishes no events. The use case maps `SaveError::Conflict` to `ReviewClaimError::NotPending`. The second manager sees “This claim was already reviewed. Nothing changed.”

### Event dispatch and transaction boundaries

Inside the transaction, [`publish`](https://github.com/santif/laravel-rust-clean-architecture/blob/main/src/infrastructure/events.rs) ignores `Submitted` and dispatches Laravel events for `Approved` and `Rejected`. The adapter keeps no event log.

```rust
// src/infrastructure/events.rs

#[listener(at_dispatch)]
pub async fn request_reimbursement(
    event: Event<ClaimApproved>,
) -> laravel::Result<()> {
    // ...
}

// ...

#[listener(queued)]
pub async fn notify_rejection(
    event: Event<ClaimRejected>,
) -> laravel::Result<()> {
    // ...
}
```

The [approval listener](https://laravel.com/rust/docs/main/events) inserts the reimbursement at dispatch time, in the same transaction as the claim. A [unique constraint on `claim_id`](https://github.com/santif/laravel-rust-clean-architecture/blob/main/database/migrations/2026_12_25_000001_create_reimbursements_table.rs) prevents duplicate reimbursements. If the insert fails, the transaction rolls back.

Laravel enqueues the [rejection email](https://laravel.com/rust/docs/main/queues) after the transaction commits. If the queue fails at that point, `db::transaction` returns an [`AfterCommitError`](https://laravel.com/rust/docs/main/database) even though the rejection is already in the database.

The adapter’s [`commit`](https://github.com/santif/laravel-rust-clean-architecture/blob/main/src/infrastructure/claims/store.rs) helper logs the error and returns the recorded decision. The email can be lost. A [transactional outbox](https://microservices.io/patterns/data/transactional-outbox.html) would store the notification request alongside the rejection, leaving delivery and retries to a separate process.

## HTTP boundary

### Input and error handling

The [submission handler](https://github.com/santif/laravel-rust-clean-architecture/blob/main/src/http/handlers/claims.rs) accepts a `StoreClaim` form with optional text fields. `#[validate(authenticated)]` requires a signed-in user. `into_command` takes the claimant’s ID from that user and passes the raw field values to the domain for validation.

```rust
// src/http/handlers/claims.rs

pub async fn store(
    user: Authenticated<User>,
    submit: Inject<SubmitClaim>,
    Valid(form): Valid<StoreClaim>,
) -> laravel::Result<Redirect> {
    let claim = submit
        .handle(form.into_command(&user))
        .await
        .map_err(errors::submission)?;

    // ...
}
```

The [`errors` module](https://github.com/santif/laravel-rust-clean-architecture/blob/main/src/http/errors.rs) maps validation errors to fields and messages. For missing or unavailable exchange rates, it logs the failure and returns a form-level message. The employee can retry without reentering the expenses.

![The form reports an invalid amount, a missing description and a date outside the permitted range in the same response.](images/new-claim.png)

*[Field errors returned in one response](https://github.com/santif/laravel-rust-clean-architecture/blob/main/docs/images/new-claim.png)*

Rust’s [orphan rules](https://doc.rust-lang.org/reference/items/implementations.html) prevent `app` from implementing `From<SubmitClaimError> for laravel::Error` because the trait and both types belong to other crates. The conversion functions match exhaustively, so a new error variant requires a change to the HTTP adapter.

### Permission to read and permission to review

Laravel manages sessions, password hashing and the [login attempt limit](https://github.com/santif/laravel-rust-clean-architecture/blob/main/src/http/handlers/auth.rs). The [`User` model](https://github.com/santif/laravel-rust-clean-architecture/blob/main/src/infrastructure/users.rs) maps the signed-in user to an `Employee` with an ID and a role.

A manager can open a claim they submitted but cannot review it. The detail page uses `canReview` to show or hide the controls. By the time the browser submits a decision, another manager may already have acted.

The [review use case](https://github.com/santif/laravel-rust-clean-architecture/blob/main/crates/application/src/review_claim.rs) checks the role before loading the claim. If the claim is pending, `approve` and `reject` call `reviewable_by` to check the role and the claimant’s identity.

```rust
// crates/application/src/review_claim.rs

reviewer.reviews_claims()?;

let Stored { id, version, state } = self.claims
    .find(id)
    .await?
    .ok_or(ReviewClaimError::NotFound)?;

match state {
    Claim::PendingReview(state) => Ok(Stored { id, version, state }),
    Claim::Approved(_) | Claim::Rejected(_) => Err(
        ReviewClaimError::NotPending,
    ),
}
```

In the [HTTP test](https://github.com/santif/laravel-rust-clean-architecture/blob/main/tests/claims.rs), a staff member submits valid approval and rejection requests for a pending claim, an approved claim and a nonexistent ID. All six return 403, so the responses disclose neither the existence nor the state of the claim.

## Queries and presentation models

The [query use cases](https://github.com/santif/laravel-rust-clean-architecture/blob/main/crates/application/src/queries.rs) need two kinds of results. The lists display summaries. The detail page also needs to determine whether the viewer can review the claim.

```rust
// crates/application/src/queries.rs

#[async_trait]
pub trait ClaimQueries: Send + Sync {
    async fn list_by_claimant(&self, claimant: EmployeeId)
        -> Result<Vec<ClaimSummary>, PortFailure>;

    async fn pending_reviews(&self, reviewer: EmployeeId)
        -> Result<Vec<ClaimSummary>, PortFailure>;

    async fn details(&self, id: ClaimId, scope: ClaimScope)
        -> Result<Option<NamedClaim>, PortFailure>;
}
```

![The list queries project summaries. The scoped detail query restores the domain claim to determine review permission. The HTTP layer maps both results to Inertia props.](images/claim-queries.png)

*[How the list and detail queries reach Inertia](https://github.com/santif/laravel-rust-clean-architecture/blob/main/docs/images/claim-queries.png)*

### Lists and detail

`ListMyClaims` returns the employee’s claims in descending ID order. `ListPendingReviews` checks the manager role before calling the port. Staff receive a 403. Managers see other employees’ pending claims in ascending ID order, with the claimant’s name beside each title.

The [database adapter](https://github.com/santif/laravel-rust-clean-architecture/blob/main/src/infrastructure/claims/queries.rs) maps each row directly to a `ClaimSummary` using the stored total. The list needs only an expense count, yet the adapter loads the entire expense JSON to compute it. It avoids constructing domain values for individual expenses, but the amount of data read still grows with the number of expenses.

For a single claim, [`GetClaimDetails`](https://github.com/santif/laravel-rust-clean-architecture/blob/main/crates/application/src/queries.rs) selects a scope from the viewer’s role.

```rust
// crates/application/src/queries.rs

let scope = match viewer.role {
    Role::Staff => ClaimScope::OwnedBy(viewer.id),
    Role::Manager => ClaimScope::All,
};
let row = self
    .queries
    .details(id, scope)
    .await?
    .ok_or(QueryError::NotFound)?;
```

The adapter applies the owner filter in SQL before reconstructing the claim. Missing and out-of-scope rows both yield `None` and a 404 response. The use case checks the owner again for any row returned under `OwnedBy`.

A `NamedClaim` pairs the domain `Claim` with the names of the claimant and, where applicable, the reviewer. When building the `ClaimDetailsReadModel`, the application calls `reviewable_by` for pending claims and sets `can_review` to false for decided claims. If a manager approved the claim, the detail page can still show the reasons it originally went to review.

### From a stored expense to an Inertia prop

The [detail handler](https://github.com/santif/laravel-rust-clean-architecture/blob/main/src/http/handlers/claims.rs) builds the two props that the page expects.

```rust
// src/http/handlers/claims.rs

let details = get
    .handle(ClaimId(id), user.employee())
    .await
    .map_err(errors::query)?;
head::merge(Head::new().title(&details.summary.title));
let can_review = details.can_review;
let page = ClaimPage::from(details);

Ok(inertia::render(
    "Claims/Show",
    props! { claim => page, canReview => can_review },
))
```

Consider an expense of USD 324 at USD 1.08 per euro. The reimbursement value is €300. The rate and the amount pass through three representations on the way to the page.

- **Database JSON in `ExpenseJson`** — `"rate_millionths": 1080000` and `"value_cents": 30000`
- **Domain value in `ValuedExpense`** — `Rate` and `Euros`
- **Inertia prop from `ExpenseView`** — `"exchangeRate": "1.080000"` and `"valueCents": 30000`

The [HTTP views](https://github.com/santif/laravel-rust-clean-architecture/blob/main/src/http/views.rs) define the data transfer objects (DTOs) for the [React page](https://github.com/santif/laravel-rust-clean-architecture/blob/main/resources/js/pages/Claims/Show.tsx). `ClaimPage` combines the summary, expenses, reasons and decision. `ExpenseView` formats the rate with six decimal places. The page displays four. `ReviewReasonView` supplies the limit in cents or the index of the expense with a missing receipt.

The database has its own DTOs. Renaming `exchangeRate` affects the HTTP mapping and the TypeScript client. Changing how rates are stored affects the persistence mapping and may require a migration. A second reimbursement currency could affect both mappings as well as the policy itself.

## Tests and comparison

The [domain tests](https://github.com/santif/laravel-rust-clean-architecture/blob/main/crates/domain/tests/submission.rs) cover boundary cases such as expenses exactly 90 days old, the two policy thresholds and the maximum lengths of titles and descriptions. The [use case tests](https://github.com/santif/laravel-rust-clean-architecture/blob/main/crates/application/tests/workflows.rs) use in-memory adapters. They check that invalid input stops submission before a rate lookup or write. One test deliberately supplies an adapter that ignores the owner filter to verify that the use case still withholds another employee’s claim.

The [adapter tests](https://github.com/santif/laravel-rust-clean-architecture/blob/main/tests/adapters.rs) use SQLite in memory. One sends two approval events for a single claim. The second reimbursement insert fails, and both tables remain empty. Another attempts two successive updates with the same version. It detects a stale write without running simultaneous transactions.

### Behavior of the two implementations

The [direct handlers](https://github.com/santif/laravel-rust-clean-architecture/blob/main/tests/baseline/mod.rs) use Laravel’s validation attributes and perform conversion and assessment inline. The review transaction calls `lock_for_update()`. Because SQLite [lacks row-level locks](https://laravel.com/rust/docs/main/queries), these tests cannot establish how the two concurrency strategies compare under load.

The [baseline queries](https://github.com/santif/laravel-rust-clean-architecture/blob/main/tests/baseline/reads.rs) build Inertia props directly from ORM records and decide locally whether to show the review controls.

[`tests/claims.rs`](https://github.com/santif/laravel-rust-clean-architecture/blob/main/tests/claims.rs) runs fourteen HTTP scenarios against each implementation, including the [USD 270.01 rounding example](https://github.com/santif/laravel-rust-clean-architecture/blob/main/tests/claims.rs). Both use the same schema and return props for the same React pages. The tests check list membership and order, access to individual claims, redirects and the values sent to the page. They stop short of rendering React. Three further tests compare cases where the responses differ.

**[Inconsistent totals](https://github.com/santif/laravel-rust-clean-architecture/blob/main/tests/claims.rs).** The test changes the stored total of a €400 claim to one cent. The layered detail handler fails to reconstruct the claim and returns 500. The baseline displays a one-cent total alongside the €400 expense. Both return 404 to another staff member.

**[Validation order](https://github.com/santif/laravel-rust-clean-architecture/blob/main/tests/claims.rs).** A claim has a blank title and a 91-day-old expense. The domain reports both errors together. In the baseline, attribute validation stops the request before the handler can check the age limit. The date error appears after the employee corrects the title.

**[Queue failure](https://github.com/santif/laravel-rust-clean-architecture/blob/main/tests/claims.rs).** The test removes the `jobs` table before a manager rejects a claim. Both implementations commit the rejection. The layered handler redirects the manager to the claim. The baseline propagates the error from `db::transaction` and returns HTTP 500.

The first and third differences do not depend on the layers. The direct handlers could compare the stored total with the expenses and use a helper like `commit`, which takes 17 lines. The second comes from dividing the rules between validation attributes and the handler.

### Code size

The line counts correspond to [commit 872d7f4](https://github.com/santif/laravel-rust-clean-architecture/tree/872d7f457ab33c175964692e4d0f92328b82e179). To reproduce them, check out that revision and run `node scripts/count-claim-lines.mjs` from the repository root. The [script](https://github.com/santif/laravel-rust-clean-architecture/blob/main/scripts/count-claim-lines.mjs) counts physical lines of Rust for the six operations.

```text
Rust source       Commands  Queries  Total
Domain                 690        0    690
Application            128      132    260
Infrastructure         348       81    429
HTTP                   160      134    294

Layered               1326      347   1673
Direct handlers        211       85    296

Layered / direct     6.28×    4.08×  5.65×
```

The count includes attributes, braces and the direct handlers in `tests/baseline`. It excludes blank lines, comment lines, imports, re-exports, module declarations, routes and tests. Authentication, ORM records, JSON types, event listeners and exchange rate providers are common to both implementations. The script excludes them along with the registration of the rate provider.

The commands column counts the domain types and mappings once, including `User::employee` and `Expenses::policy`. The queries column measures the additional code for the three reads. That accounts for the zero in the domain row even though the detail query reconstructs a `Claim`.

Of the 347 lines for queries, 266 belong to the application and HTTP layers. They define the query port, use cases, read models and typed Inertia responses. The baseline queries the ORM and builds the page props in 85 lines.

The domain and application totals include the definitions of `Currency` and `ExchangeRates`. The direct handlers reuse them, so their 296 lines measure the additional code for the baseline within this project. A standalone implementation would need to supply its own equivalents. Neither count measures development time or maintenance effort.

## Conclusions

The rules of the example are enforced in four places.

- **Function signatures** — `approve` and `reject` accept only a `PendingClaim`. The compiler rejects an `ApprovedClaim` or a `RejectedClaim`.
- **Constructors** — A `NonEmpty` value cannot be built without an element, so every pending claim has at least one reason for review.
- **Runtime checks** — `validate` applies the limits to the input, and `reviewable_by` confirms that the reviewer is a manager and did not submit the claim.
- **Database** — The version check determines which of two competing decisions takes effect. The transaction and the unique constraint on `claim_id` tie each successful approval to exactly one reimbursement.

The notification has no equivalent guarantee. A rejection can reach the database even when the notification never reaches the queue.

The check on function signatures would survive a move to a single crate. The separate domain crate adds two restrictions. With its current manifest, the workflow cannot import Laravel’s ORM, and `#[non_exhaustive]` stops other crates from building a claim state with a struct literal. The attribute has no effect inside the crate that defines the type, so a single-crate version would need private fields to keep that protection.

The layered implementation contains 5.65 times as many lines as the direct handlers. The two implementations also differ in their domain types, workflows, query models and mappings, so the counts cannot isolate the cost of separating the crates. A more specific comparison would keep those elements intact and move them into a single Laravel crate.

## References

- Scott Wlaschin, [*Domain Modeling Made Functional*](https://pragprog.com/titles/swdddf/domain-modeling-made-functional/), Pragmatic Bookshelf. Chapters 5–7 cover domain types and workflows, chapter 9 covers the pipeline and its dependencies, chapter 10 covers error handling, chapter 11 covers serialization and DTOs, and chapter 12 covers persistence.
- Alistair Cockburn, [Hexagonal Architecture](https://alistair.cockburn.us/hexagonal-architecture/), 2005.
- Robert C. Martin, [The Clean Architecture](https://blog.cleancoder.com/uncle-bob/2012/08/13/the-clean-architecture.html), 2012.
- [Laravel Rust documentation](https://laravel.com/rust/docs), particularly the guides on the service container, events and database transactions.
- Gabriel Anhaia, [Hexagonal Architecture in PHP, Without the Astronaut Talk](https://dev.to/gabrielanhaia/hexagonal-architecture-in-php-without-the-astronaut-talk-k96).
- How To Code It, [Master hexagonal architecture in Rust](https://www.howtocodeit.com/guides/master-hexagonal-architecture-in-rust).
