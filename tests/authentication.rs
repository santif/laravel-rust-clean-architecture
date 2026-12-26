use app::infrastructure::users::User;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

async fn ana() -> User {
    create!(User::factory() { email: "ana@example.com", password: "secret-phrase" })
        .await
        .unwrap()
}

#[laravel::test]
async fn guests_are_sent_to_the_login_page(app: Application) {
    for path in ["/", "/claims/new", "/claims/1", "/reviews"] {
        app.get(path).await.assert_redirect_to("/login").assert_guest();
    }
    for path in ["/claims", "/claims/1/approval", "/claims/1/rejection"] {
        app.post(path).await.assert_redirect_to("/login");
    }

    app.get("/login").await.assert_inertia().component("Auth/Login");
}

#[laravel::test]
async fn a_user_signs_in_and_out(app: Application) {
    let ana = ana().await;

    app.post("/login")
        .form([("email", "Ana@Example.com"), ("password", "secret-phrase")])
        .await
        .assert_redirect_to("/")
        .assert_authenticated_as(&ana);

    app.get("/")
        .acting_as(&ana)
        .await
        .assert_inertia()
        .component("Claims/Index")
        .equals("user.name", &ana.name);
    app.get("/login").acting_as(&ana).await.assert_redirect_to("/");
    app.post("/logout")
        .acting_as(&ana)
        .await
        .assert_redirect_to("/login")
        .assert_guest();
}

#[laravel::test]
async fn a_wrong_password_is_refused(app: Application) {
    ana().await;

    app.post("/login")
        .from("/login")
        .form([("email", "ana@example.com"), ("password", "wrong")])
        .await
        .assert_redirect_back_with_errors(&["email"])
        .assert_guest();
}

#[laravel::test]
async fn repeated_failures_block_further_attempts(app: Application) {
    ana().await;
    let sign_in = async |password: &str| {
        app.post("/login")
            .from("/login")
            .form([("email", "ana@example.com"), ("password", password)])
            .await
    };

    for _ in 0..5 {
        sign_in("wrong").await.assert_redirect_back_with_errors(&["email"]);
    }
    sign_in("secret-phrase")
        .await
        .assert_redirect_back_with_errors(&["email"])
        .assert_guest();

    app.travel(61.seconds());
    sign_in("secret-phrase").await.assert_redirect_to("/");
}
