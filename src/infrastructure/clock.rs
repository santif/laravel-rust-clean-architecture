use application::Clock;
use laravel::time::Timestamp;

/// Laravel's clock, which tests can stop and move.
pub struct LaravelClock;

impl Clock for LaravelClock {
    fn now(&self) -> Timestamp {
        laravel::now().timestamp()
    }
}
