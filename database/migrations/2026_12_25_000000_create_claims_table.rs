use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("claims", |table| {
            table.id();
            table.foreign_id("claimant_id").references("users");
            table.string("title");
            table.string("status").index();
            table.timestamp("submitted_at");
            table.json("expenses");
            table.big_integer("total_cents");
            table.json("review_reasons").nullable();
            table.foreign_id("reviewer_id").nullable().references("users");
            table.timestamp("decided_at").nullable();
            table.text("explanation").nullable();
            table.big_integer("version");
            table.timestamps();
        })
        .await
}
