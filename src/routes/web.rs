use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::head::Head;
use laravel::prelude::*;

use crate::http::handlers::{auth, claims, reviews};

pub fn routes(route: &mut Router) {
    route.middleware(RedirectIfAuthenticated).group(|route| {
        route
            .get("/login", auth::create)
            .with_head(Head::new().title("Sign in"));
        route.post("/login", auth::store);
    });

    route.middleware(Authenticate).group(|route| {
        route.post("/logout", auth::destroy);

        route.get("/", claims::index).with_head(Head::new().title("My claims"));
        route
            .get("/claims/new", claims::create)
            .with_head(Head::new().title("New claim"));
        route.post("/claims", claims::store);
        route.get("/claims/{claim}", claims::show);

        route
            .get("/reviews", reviews::index)
            .with_head(Head::new().title("To review"));
        route.post("/claims/{claim}/approval", reviews::approve);
        route.post("/claims/{claim}/rejection", reviews::reject);
    });

    route.fallback(async || laravel::abort(404));
}
