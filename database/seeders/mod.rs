//! Demo data. The claims go through the use cases, so they obey the same rules as the ones that people submit.

use std::sync::Arc;

use application::{Clock, ReviewClaim, SubmitClaim};
use domain::{UnvalidatedClaim, UnvalidatedExpense};
use laravel::db::seeder;
use laravel::model::create;
use laravel::time::{Timestamp, ToSpan};

use crate::config::Expenses;
use crate::infrastructure::claims::DatabaseClaims;
use crate::infrastructure::exchange_rates::FixedRates;
use crate::infrastructure::users::{RoleColumn, User};

/// A clock that runs some days late, so that the demo claims have different ages.
struct DaysAgo(i64);

impl Clock for DaysAgo {
    fn now(&self) -> Timestamp {
        laravel::now().timestamp() - (self.0 * 24).hours()
    }
}

struct Line(
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    i64,
    Option<&'static str>,
);

#[seeder(default)]
pub async fn database() -> laravel::Result<()> {
    let ana = person("Ana Ferrer", "ana@example.com", RoleColumn::Staff).await?;
    let bruno = person("Bruno Keller", "bruno@example.com", RoleColumn::Staff).await?;
    let marta = person("Marta Olsen", "marta@example.com", RoleColumn::Manager).await?;

    let conference = submit(
        &ana,
        24,
        "RustConf talk in Montreal",
        &[
            Line(
                "Flight Madrid to Montreal",
                "travel",
                "412.60",
                "EUR",
                4,
                Some("IB-88213"),
            ),
            Line("Conference ticket", "equipment", "349.00", "USD", 9, Some("RC-1042")),
        ],
    )
    .await?;
    review(24 - 2)
        .approve(conference, marta.employee())
        .await
        .map_err(laravel::Error::from)?;

    submit(
        &ana,
        15,
        "Team lunch after the release",
        &[Line(
            "Lunch for six people",
            "meals",
            "138.50",
            "EUR",
            1,
            Some("T-5521"),
        )],
    )
    .await?;

    let chair = submit(
        &ana,
        9,
        "Desk chair for the home office",
        &[Line("Office chair", "equipment", "389.00", "EUR", 3, Some("OF-7730"))],
    )
    .await?;
    review(9 - 1)
        .reject(
            chair,
            marta.employee(),
            "Furniture is ordered through the facilities team. Please open a request there.",
        )
        .await
        .map_err(laravel::Error::from)?;

    submit(
        &ana,
        2,
        "Customer workshop in Zurich",
        &[
            Line("Train Milan to Zurich", "travel", "79.00", "CHF", 3, Some("SBB-40917")),
            Line(
                "Two nights near the customer's office",
                "lodging",
                "318.00",
                "CHF",
                1,
                Some("H-2207"),
            ),
            Line("Dinner with the customer's team", "meals", "96.40", "CHF", 2, None),
            Line("Adapter for the projector", "equipment", "18.90", "EUR", 4, None),
        ],
    )
    .await?;

    submit(
        &bruno,
        1,
        "Training materials",
        &[
            Line("Printed workbooks", "equipment", "64.00", "GBP", 6, None),
            Line("Courier to the London office", "travel", "21.30", "GBP", 5, None),
        ],
    )
    .await?;

    submit(
        &marta,
        0,
        "Offsite with the managers",
        &[Line(
            "Meeting room for one day",
            "lodging",
            "310.00",
            "EUR",
            2,
            Some("MR-118"),
        )],
    )
    .await?;

    Ok(())
}

async fn person(name: &str, email: &str, role: RoleColumn) -> laravel::Result<User> {
    create!(User {
        name,
        email,
        role,
        password: "password"
    })
    .await
}

/// Submits a claim some days ago. The number in each line says how many days before that the expense took place.
async fn submit(claimant: &User, days_ago: i64, title: &str, lines: &[Line]) -> laravel::Result<domain::ClaimId> {
    let clock = DaysAgo(days_ago);
    let command = UnvalidatedClaim {
        claimant: claimant.employee().id,
        title: title.to_owned(),
        expenses: lines
            .iter()
            .map(
                |Line(description, category, amount, currency, days_before, receipt)| UnvalidatedExpense {
                    description: (*description).to_owned(),
                    category: (*category).to_owned(),
                    amount: (*amount).to_owned(),
                    currency: (*currency).to_owned(),
                    incurred_on: DaysAgo(days_ago + days_before).now().strftime("%Y-%m-%d").to_string(),
                    receipt: receipt.map(str::to_owned),
                },
            )
            .collect(),
    };
    let submit = SubmitClaim {
        claims: Arc::new(DatabaseClaims),
        rates: Arc::new(FixedRates),
        clock: Arc::new(clock),
        policy: laravel::config().section::<Expenses>().policy(),
    };

    Ok(submit.handle(command).await.map_err(laravel::Error::from)?.id)
}

fn review(days_ago: i64) -> ReviewClaim {
    ReviewClaim {
        claims: Arc::new(DatabaseClaims),
        clock: Arc::new(DaysAgo(days_ago)),
    }
}
