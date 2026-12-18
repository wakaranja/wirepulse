/// Current time in Unix milliseconds, read through `laravel::now()` so tests can move the clock.
pub fn now_ms() -> u64 {
    laravel::now().timestamp().as_millisecond().max(0) as u64
}
