#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EmployeeId(pub i64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Staff,
    Manager,
}

/// The person who runs a workflow. How that person proved their identity is not a concern of the domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Employee {
    pub id: EmployeeId,
    pub role: Role,
}
