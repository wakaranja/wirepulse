use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia::{self, props};
use laravel::model::create;
use laravel::prelude::*;

use crate::http::handlers::dashboard;
use crate::models::User;

/// First run: create the one account that can see the dashboard.
#[laravel::input]
#[validate(anyone)]
pub struct Owner {
    #[validate(required, max_length(255))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required, password, confirmed)]
    password: Password,
}

pub async fn create() -> laravel::Result<Response> {
    if User::query().count().await? > 0 {
        return Ok(Redirect::to("/login").into_response());
    }

    Ok(inertia::render("Auth/Setup", props! {}).into_response())
}

pub async fn store(auth: Auth<User>, Valid(form): Valid<Owner>) -> laravel::Result<Redirect> {
    if User::query().count().await? > 0 {
        return Ok(Redirect::to("/login"));
    }

    let user = create!(User {
        name: &form.name,
        email: &form.email,
        password: &form.password,
        email_verified_at: laravel::now(),
    })
    .await?;
    auth.login(&user).remember(true).await?;

    Ok(redirect!(dashboard::show))
}
