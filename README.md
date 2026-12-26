# Clean Architecture in Laravel Rust

An expense claims application for the article [Laravel Rust | Clean Architecture and Functional Domain-Driven Design](https://medium.com/@santif/laravel-rust-clean-architecture-and-functional-domain-driven-design-d72d419b5014). Employees submit expenses in four currencies. The application converts them to euros and checks the total and receipts to determine whether a manager needs to review the claim.

Running the application starts the layered implementation. The HTTP tests also exercise a baseline that implements the same three commands and three queries directly in Laravel handlers.

![The claims of an employee, with the colour of each one showing its state](docs/images/my-claims.png)

The example uses Laravel Rust 0.5.0, a beta release.

## Requirements

- Rust 1.99 or later
- Node.js 22 or later
- SQLite, which the application uses by default

## Setup

```bash
cp .env.example .env
npm install
npm run build
cargo run -- key:generate
cargo run -- migrate --seed
cargo run -- serve
```

The application listens on <http://localhost:8000>. The rejection emails go through the queue, which `cargo run -- queue:work` processes. With the default configuration they are written to the log.

## Demo accounts

The seeder creates these accounts, all with the password `password`. They are for local use only.

| Email | Role | Claims |
| --- | --- | --- |
| `ana@example.com` | Staff | Approved, rejected and waiting for review |
| `bruno@example.com` | Staff | One without receipts |
| `marta@example.com` | Manager | Reviews the claims of the others. The one submitted from this account needs another manager |

## Structure

| Path | Layer | Depends on |
| --- | --- | --- |
| `crates/domain` | Domain types, rules and workflow steps | `jiff` |
| `crates/application` | Command and query use cases, ports and read models | `domain`, `jiff`, `thiserror`, `async-trait` |
| `src/infrastructure` | Claim storage and queries, exchange rates, clock, events and email | `application`, `domain`, `laravel-rust` |
| `src/http`, `resources/js` | HTTP handlers, validation messages, response DTOs and React pages | Use cases, domain types and Laravel authentication |
| `tests/baseline` | Direct handlers for all six operations, registered only in tests | Laravel, shared models, events, `Currency` and `ExchangeRates` |

The [query use cases](crates/application/src/queries.rs) provide an employee’s claims, the review queue and the detail of a single claim. The [database adapter](src/infrastructure/claims/queries.rs) projects list summaries and reconstructs individual claims. The [HTTP views](src/http/views.rs) define the Inertia props independently of the stored JSON.

## Configuration

| Variable | Default | Meaning |
| --- | --- | --- |
| `EXPENSES_MAX_AGE_DAYS` | `90` | Oldest expense that can be claimed |
| `EXPENSES_AUTO_APPROVAL_LIMIT` | `25000` | Largest total, in euro cents, that is approved without a review |
| `EXPENSES_RECEIPT_REQUIRED_FROM` | `2500` | Value, in euro cents, from which an expense needs a receipt |
| `EXCHANGE_RATES` | `fixed` | `fixed` for constant demo rates, `frankfurter` for the public [Frankfurter](https://frankfurter.dev) API |

## Checks

```bash
cargo test --locked --workspace
npm run types:check
npm run check
node scripts/count-claim-lines.mjs --check
```

The last command verifies the article’s Rust line counts. Run it without `--check` to print the comparison after a change. The diagrams in `docs/images` have editable SVG sources and PNG exports at twice their original width.

## Licenses

The source code, including the code examples in the article, is available under the [MIT License](LICENSE). The project builds on the [Laravel Rust application skeleton](https://github.com/laravel/rust).

The article text, diagrams and screenshots © 2026 Santiago Fernandez are licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
