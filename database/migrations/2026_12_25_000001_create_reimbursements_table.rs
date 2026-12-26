use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("reimbursements", |table| {
            table.id();
            table.foreign_id("claim_id").unique().constrained();
            table.foreign_id("employee_id").references("users");
            table.big_integer("amount_cents");
            table.timestamps();
        })
        .await
}
