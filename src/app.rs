use laravel::foundation::ApplicationBuilder;
use laravel::head::Head;
use laravel::{Application, inertia, model};

use crate::http::middleware::HandleInertiaRequests;
use crate::infrastructure::users::User;
use crate::{infrastructure, routes};

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_services(infrastructure::register)
        .with_head(|head, _| {
            head.defaults(Head::new().title_template("%s | Expense claims"));
        })
        .with_routing(|routing, _| {
            routing.web(routes::web::routes).health("/up");
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
