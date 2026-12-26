use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use serde_json::json;

use crate::infrastructure::users::User;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<User> = request.user().await?;

        Ok(props! {
            user => user.map(|user| json!({ "name": user.name, "isManager": user.is_manager() })),
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }

    // After signing out, the back button must not show the claims that were on screen.
    fn configure(&self, config: inertia::Config) -> inertia::Config {
        config.encrypt_history(true)
    }
}
