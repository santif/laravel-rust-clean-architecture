use domain::{Employee, EmployeeId, Role};
use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::PasswordHash;
use laravel::mail::Address;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub role: RoleColumn,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RoleColumn {
    Staff,
    Manager,
}

impl User {
    pub fn is_manager(&self) -> bool {
        self.role == RoleColumn::Manager
    }

    /// The signed-in user as the domain knows them.
    pub fn employee(&self) -> Employee {
        let role = match self.role {
            RoleColumn::Staff => Role::Staff,
            RoleColumn::Manager => Role::Manager,
        };

        Employee {
            id: EmployeeId(self.id),
            role,
        }
    }
}

impl From<&User> for Address {
    fn from(user: &User) -> Self {
        Self::new(&user.email).with_name(&user.name)
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            email: fake.unique().email(),
            role: RoleColumn::Staff,
            password: "password",
        })
    }

    pub fn manager(self) -> Self {
        self.state(|user, _| user.role(RoleColumn::Manager))
    }
}
